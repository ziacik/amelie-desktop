// The PipeWire stream and all callbacks live on one non-realtime worker.
// No compositor objects or pointers into Rust storage escape a call.
#include <pipewire/pipewire.h>
#include <spa/param/video/format-utils.h>
#include <spa/buffer/meta.h>
#include <spa/utils/result.h>
#include <stdlib.h>
#include <string.h>

struct cast {
	struct pw_loop *loop;
	struct pw_stream *stream;
	uint32_t stride, bytes;
	uint64_t sequence;
	uint8_t *pixels;
	bool failed, streaming, ready;
};

static void state_changed(void *data, enum pw_stream_state old,
		enum pw_stream_state state, const char *error)
{
	struct cast *s = data;
	(void)old;
	(void)error;
	if (state == PW_STREAM_STATE_ERROR || state == PW_STREAM_STATE_UNCONNECTED)
		s->failed = true;
	s->streaming = state == PW_STREAM_STATE_STREAMING;
	if (!s->streaming)
		s->ready = false;
}

static void format_changed(void *data, uint32_t id, const struct spa_pod *format)
{
	struct cast *s = data;
	if (id != SPA_PARAM_Format || !format)
		return;
	uint8_t buf[1024];
	struct spa_pod_builder b = SPA_POD_BUILDER_INIT(buf, sizeof buf);
	const struct spa_pod *params[] = {
		spa_pod_builder_add_object(&b, SPA_TYPE_OBJECT_ParamBuffers, SPA_PARAM_Buffers,
			SPA_PARAM_BUFFERS_buffers, SPA_POD_CHOICE_RANGE_Int(3, 2, 8),
			SPA_PARAM_BUFFERS_blocks, SPA_POD_Int(1),
			SPA_PARAM_BUFFERS_size, SPA_POD_Int((int32_t)s->bytes),
			SPA_PARAM_BUFFERS_stride, SPA_POD_Int((int32_t)s->stride),
			SPA_PARAM_BUFFERS_dataType, SPA_POD_CHOICE_FLAGS_Int(1 << SPA_DATA_MemFd)),
		spa_pod_builder_add_object(&b, SPA_TYPE_OBJECT_ParamMeta, SPA_PARAM_Meta,
			SPA_PARAM_META_type, SPA_POD_Id(SPA_META_Header),
			SPA_PARAM_META_size, SPA_POD_Int(sizeof(struct spa_meta_header))),
	};
	if (pw_stream_update_params(s->stream, params, 2) < 0)
		s->failed = true;
}

static void process(void *data)
{
	struct cast *s = data;
	if (!s->ready || !s->streaming || s->failed)
		return;
	struct pw_buffer *out = pw_stream_dequeue_buffer(s->stream);
	if (!out) {
		s->ready = false;
		return;
	}
	struct spa_buffer *buffer = out->buffer;
	struct spa_data *plane = buffer->n_datas == 1 ? &buffer->datas[0] : NULL;
	if (!plane || !plane->data || !plane->chunk || plane->maxsize < s->bytes) {
		s->failed = true;
		return;
	}
	struct spa_meta_header *header = spa_buffer_find_meta_data(buffer, SPA_META_Header, sizeof *header);
	if (header) {
		struct timespec now;
		clock_gettime(CLOCK_MONOTONIC, &now);
		*header = (struct spa_meta_header){
			.seq = s->sequence++, .pts = SPA_TIMESPEC_TO_NSEC(&now),
		};
	}
	memcpy(plane->data, s->pixels, s->bytes);
	*plane->chunk = (struct spa_chunk){ .size = s->bytes, .stride = (int32_t)s->stride };
	s->ready = false;
	if (pw_stream_queue_buffer(s->stream, out) < 0)
		s->failed = true;
}

static const struct pw_stream_events events = {
	.version = PW_VERSION_STREAM_EVENTS,
	.state_changed = state_changed,
	.param_changed = format_changed,
	.process = process,
};

void amelie_cast_free(struct cast *s)
{
	if (s->stream)
		pw_stream_destroy(s->stream);
	if (s->loop) {
		pw_loop_leave(s->loop);
		pw_loop_destroy(s->loop);
	}
	free(s->pixels);
	free(s);
}

void amelie_cast_init(void)
{
	pw_init(NULL, NULL);
}

struct cast *amelie_cast_new(uint32_t w, uint32_t h)
{
	if (!w || !h || (uint64_t)w * h > 16 * 1024 * 1024)
		return NULL;
	struct cast *s = calloc(1, sizeof *s);
	if (!s)
		return NULL;
	s->stride = w * 4;
	s->bytes = s->stride * h;
	s->pixels = malloc(s->bytes);
	if (!s->pixels || !(s->loop = pw_loop_new(NULL)))
		goto fail;
	pw_loop_enter(s->loop);
	struct pw_properties *props = pw_properties_new(
		PW_KEY_MEDIA_CLASS, "Stream/Output/Video",
		PW_KEY_MEDIA_TYPE, "Video",
		PW_KEY_MEDIA_ROLE, "Screen",
		PW_KEY_MEDIA_CATEGORY, "Capture",
		PW_KEY_NODE_NAME, "amelie.screen",
		PW_KEY_NODE_VIRTUAL, "true",
		PW_KEY_NODE_AUTOCONNECT, "false",
		NULL);
	if (!props)
		goto fail;
	s->stream = pw_stream_new_simple(s->loop, "Amélie", props, &events, s);
	if (!s->stream)
		goto fail;
	uint8_t buf[1024];
	struct spa_pod_builder builder = SPA_POD_BUILDER_INIT(buf, sizeof buf);
	struct spa_video_info_raw video = {
		.format = SPA_VIDEO_FORMAT_RGBA,
		.size = SPA_RECTANGLE(w, h),
		.framerate = SPA_FRACTION(15, 1),
	};
	const struct spa_pod *format = spa_format_video_raw_build(&builder, SPA_PARAM_EnumFormat, &video);
	if (pw_stream_connect(s->stream, PW_DIRECTION_OUTPUT, PW_ID_ANY,
			PW_STREAM_FLAG_MAP_BUFFERS | PW_STREAM_FLAG_DRIVER,
			&format, 1) < 0)
		goto fail;
	return s;
fail:
	amelie_cast_free(s);
	return NULL;
}

int amelie_cast_poll(struct cast *s, uint32_t *node)
{
	int r = pw_loop_iterate(s->loop, 12);
	if (s->failed || (r < 0 && r != -EINTR))
		return -1;
	*node = pw_stream_get_node_id(s->stream);
	return !s->streaming ? 0 : s->ready ? 2 : 1;
}

int amelie_cast_frame(struct cast *s, const uint8_t *pixels, size_t size)
{
	if (size != s->bytes || !s->streaming)
		return -1;
	memcpy(s->pixels, pixels, size);
	s->ready = true;
	return pw_stream_trigger_process(s->stream);
}
