// One GL surface and independently pausable decoder per Wayland output.
#include <gtk/gtk.h>
#include <gtk-layer-shell.h>
#include <gdk/gdkwayland.h>
#include <epoxy/egl.h>
#include <epoxy/gl.h>
#include <mpv/client.h>
#include <mpv/render_gl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
	GtkGLArea *area;
	mpv_handle *mpv;
	mpv_render_context *render;
	gint queued;
	gint64 last_draw;
	gboolean paused;
	gboolean started;
	int index;
} Output;

static const char *video;
static int result = EXIT_FAILURE;

static int check(int rc) {
	if (rc < 0) {
		g_warning("Amélie video: %s", mpv_error_string(rc));
		exit(EXIT_FAILURE);
	}
	return rc;
}

static void *resolve(void *unused, const char *name) {
	(void)unused;
	return (void *)eglGetProcAddress(name);
}

static gboolean queue_frame(gpointer data) {
	Output *out = data;
	g_atomic_int_set(&out->queued, 0);
	gtk_gl_area_make_current(out->area);
	mpv_render_context_update(out->render);
	gtk_gl_area_queue_render(out->area);
	return G_SOURCE_REMOVE;
}

// Called from libmpv threads. GTK and the GL context belong to the main loop.
static void update(void *data) {
	Output *out = data;
	if (g_atomic_int_compare_and_exchange(&out->queued, 0, 1))
		g_idle_add(queue_frame, out);
}

static void realize(GtkGLArea *area, Output *out) {
	gtk_gl_area_make_current(area);
	if (gtk_gl_area_get_error(area)) {
		g_warning("Amélie GL: %s", gtk_gl_area_get_error(area)->message);
		exit(EXIT_FAILURE);
	}
	mpv_handle *m = out->mpv = mpv_create();
	if (!m) exit(EXIT_FAILURE);
	check(mpv_set_option_string(m, "config", "no"));
	check(mpv_set_option_string(m, "vo", "libmpv"));
	check(mpv_set_option_string(m, "hwdec", "auto"));
	check(mpv_set_option_string(m, "aid", "no"));
	check(mpv_set_option_string(m, "sid", "no"));
	check(mpv_set_option_string(m, "loop-file", "inf"));
	check(mpv_set_option_string(m, "panscan", "1.0"));
	check(mpv_initialize(m));
	mpv_opengl_init_params gl = { .get_proc_address = resolve };
	mpv_render_param params[] = {
		{ MPV_RENDER_PARAM_API_TYPE, MPV_RENDER_API_TYPE_OPENGL },
		{ MPV_RENDER_PARAM_OPENGL_INIT_PARAMS, &gl },
		{ MPV_RENDER_PARAM_WL_DISPLAY, gdk_wayland_display_get_wl_display(gdk_display_get_default()) },
		{ 0 }
	};
	check(mpv_render_context_create(&out->render, m, params));
	mpv_render_context_set_update_callback(out->render, update, out);
	out->last_draw = g_get_monotonic_time();
	const char *cmd[] = { "loadfile", video, NULL };
	check(mpv_command_async(m, 0, cmd));
}

static gboolean draw(GtkGLArea *area, GdkGLContext *context, Output *out) {
	(void)context;
	GtkWidget *widget = GTK_WIDGET(area);
	int scale = gtk_widget_get_scale_factor(widget);
	GLint id;
	glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &id);
	mpv_opengl_fbo fbo = {
		.fbo = id,
		.w = gtk_widget_get_allocated_width(widget) * scale,
		.h = gtk_widget_get_allocated_height(widget) * scale,
	};
	int flip = 1;
	mpv_render_param params[] = {
		{ MPV_RENDER_PARAM_OPENGL_FBO, &fbo },
		{ MPV_RENDER_PARAM_FLIP_Y, &flip },
		{ 0 }
	};
	out->last_draw = g_get_monotonic_time();
	glViewport(0, 0, fbo.w, fbo.h);
	check(mpv_render_context_render(out->render, params));
	glBindFramebuffer(GL_FRAMEBUFFER, id);
#ifdef AMELIE_FRAME_TEST
	static unsigned frames;
	if (frames++ % 12 == 0) {
		unsigned char rgba[4] = {0};
		glReadPixels(fbo.w/2, fbo.h/2, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, rgba);
		g_printerr("frame=%u %dx%d fbo=%d pixel=%u,%u,%u,%u gl_error=%x\n",
			frames, fbo.w, fbo.h, id, rgba[0], rgba[1], rgba[2], rgba[3], glGetError());
	}
#endif
	return TRUE;
}

static gboolean poll_player(gpointer data) {
	Output *out = data;
	if (!out->mpv) return G_SOURCE_CONTINUE;
	for (;;) {
		mpv_event *e = mpv_wait_event(out->mpv, 0);
		if (e->event_id == MPV_EVENT_NONE) break;
		check(e->error);
		if (e->event_id == MPV_EVENT_END_FILE || e->event_id == MPV_EVENT_SHUTDOWN) {
			gtk_main_quit();
			return G_SOURCE_REMOVE;
		}
		if (e->event_id == MPV_EVENT_PLAYBACK_RESTART && !out->started) {
			out->started = TRUE;
			char *hw = mpv_get_property_string(out->mpv, "hwdec-current");
			g_print("output=%d hwdec-current=%s renderer=OpenGL\n", out->index,
				hw ? hw : "unknown");
			fflush(stdout);
			mpv_free(hw);
		}
	}
	// A covered surface stops receiving frame callbacks. Leave one redraw
	// pending so a compositor repaint resumes playback without a window query.
	gboolean hidden = g_get_monotonic_time() - out->last_draw > 2 * G_USEC_PER_SEC;
	if (out->started && hidden != out->paused) {
		out->paused = hidden;
		int pause = hidden;
		check(mpv_set_property_async(out->mpv, 0, "pause", MPV_FORMAT_FLAG, &pause));
		if (hidden) gtk_gl_area_queue_render(out->area);
	}
	return G_SOURCE_CONTINUE;
}

static void open_output(Output *out, GdkMonitor *monitor) {
	GtkWindow *win = GTK_WINDOW(gtk_window_new(GTK_WINDOW_TOPLEVEL));
	gtk_layer_init_for_window(win);
	gtk_layer_set_namespace(win, "amelie-wallpaper");
	gtk_layer_set_monitor(win, monitor);
	gtk_layer_set_layer(win, GTK_LAYER_SHELL_LAYER_BACKGROUND);
	gtk_layer_set_exclusive_zone(win, -1);
	gtk_layer_set_anchor(win, GTK_LAYER_SHELL_EDGE_LEFT, TRUE);
	gtk_layer_set_anchor(win, GTK_LAYER_SHELL_EDGE_RIGHT, TRUE);
	gtk_layer_set_anchor(win, GTK_LAYER_SHELL_EDGE_TOP, TRUE);
	gtk_layer_set_anchor(win, GTK_LAYER_SHELL_EDGE_BOTTOM, TRUE);
	out->area = GTK_GL_AREA(gtk_gl_area_new());
	gtk_gl_area_set_auto_render(out->area, FALSE);
	g_signal_connect(out->area, "realize", G_CALLBACK(realize), out);
	g_signal_connect(out->area, "render", G_CALLBACK(draw), out);
	gtk_container_add(GTK_CONTAINER(win), GTK_WIDGET(out->area));
	gtk_widget_show_all(GTK_WIDGET(win));
	cairo_region_t *empty = cairo_region_create();
	gtk_widget_input_shape_combine_region(GTK_WIDGET(win), empty);
	cairo_region_destroy(empty);
	g_timeout_add(250, poll_player, out);
}

static void outputs_changed(GdkDisplay *display, GdkMonitor *monitor, gpointer data) {
	(void)display;
	(void)monitor;
	(void)data;
	result = 75; // Rebuild all surfaces in the supervisor after a hotplug.
	gtk_main_quit();
}

int main(int argc, char **argv) {
	if (argc == 2 && !strcmp(argv[1], "--check")) {
		printf("libmpv API %lu, OpenGL, hwdec=auto\n", mpv_client_api_version());
		return 0;
	}
	if (argc != 2 || !g_path_is_absolute(argv[1])) return EXIT_FAILURE;
	video = argv[1];
	gdk_set_allowed_backends("wayland");
	if (!gtk_init_check(NULL, NULL) || !gtk_layer_is_supported()) return EXIT_FAILURE;
	GdkDisplay *display = gdk_display_get_default();
	int count = gdk_display_get_n_monitors(display);
	if (!count) return EXIT_FAILURE;
	Output *outputs = g_new0(Output, count);
	for (int i = 0; i < count; ++i) {
		outputs[i].index = i;
		open_output(&outputs[i], gdk_display_get_monitor(display, i));
	}
	g_signal_connect(display, "monitor-added", G_CALLBACK(outputs_changed), NULL);
	g_signal_connect(display, "monitor-removed", G_CALLBACK(outputs_changed), NULL);
	gtk_main();
	for (int i = 0; i < count; ++i) {
		Output *out = &outputs[i];
		if (!out->mpv) continue;
		gtk_gl_area_make_current(out->area);
		mpv_render_context_set_update_callback(out->render, NULL, NULL);
		mpv_render_context_free(out->render);
		mpv_terminate_destroy(out->mpv);
	}
	g_free(outputs);
	return result;
}
