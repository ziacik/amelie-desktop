use crate::Result;
use glow::HasContext;
use khronos_egl as egl;
use libmpv2_sys as mpv;
use std::{
	cell::Cell,
	ffi::{CStr, c_char, c_void},
	os::fd::{AsRawFd, OwnedFd},
	ptr::{self, null_mut},
	rc::Rc,
	time::{Duration, Instant},
};
use wayland_client::{Connection, Proxy, protocol::wl_surface::WlSurface};
use wayland_egl::WlEglSurface;

pub struct Display {
	conn: Connection,
	display: egl::Display,
	config: egl::Config,
	pub wake: OwnedFd,
	palette: Option<std::path::PathBuf>,
	sampled: Cell<Option<Instant>>,
	require_gpu: bool,
}

impl Display {
	pub fn new(conn: Connection, wake: OwnedFd) -> Result<Rc<Self>> {
		// The connection owns the native display for every EGL and mpv user.
		const EGL_PLATFORM_WAYLAND_KHR: u32 = 0x31d8;
		let display = unsafe {
			egl::API.get_platform_display(
				EGL_PLATFORM_WAYLAND_KHR,
				conn.backend().display_ptr().cast(),
				&[egl::ATTRIB_NONE],
			)
		}?;
		egl::API.initialize(display)?;
		egl::API.bind_api(egl::OPENGL_API)?;
		let attrs = [
			egl::SURFACE_TYPE,
			egl::WINDOW_BIT,
			egl::RENDERABLE_TYPE,
			egl::OPENGL_BIT,
			egl::RED_SIZE,
			8,
			egl::GREEN_SIZE,
			8,
			egl::BLUE_SIZE,
			8,
			egl::ALPHA_SIZE,
			0,
			egl::NONE,
		];
		let config = egl::API
			.choose_first_config(display, &attrs)?
			.ok_or("no EGL window config")?;
		Ok(Rc::new(Self {
			conn,
			display,
			config,
			wake,
			palette: std::env::var_os("AMELIE_PALETTE").map(Into::into),
			sampled: Cell::new(None),
			require_gpu: std::env::var_os("AMELIE_REQUIRE_GPU").is_some(),
		}))
	}
}

impl Drop for Display {
	fn drop(&mut self) {
		let _ = egl::API.terminate(self.display);
	}
}

pub struct Player {
	mpv: *mut mpv::mpv_handle,
	render: *mut mpv::mpv_render_context,
	window: WlEglSurface,
	gl: glow::Context,
	fbo: glow::NativeFramebuffer,
	color: glow::NativeTexture,
	surface: egl::Surface,
	context: egl::Context,
	gpu: Rc<Display>,
	size: (i32, i32),
	index: u32,
	playing: bool,
	paused: bool,
}

fn check(code: i32) -> Result<()> {
	if code < 0 {
		return Err(unsafe { CStr::from_ptr(mpv::mpv_error_string(code)) }
			.to_string_lossy()
			.into_owned()
			.into());
	}
	Ok(())
}

// Both libmpv callbacks may run on worker threads. Only signal the shared
// nonblocking eventfd. It outlives all handles, and no Rust object is borrowed.
unsafe extern "C" fn wake(data: *mut c_void) {
	let value = 1u64;
	unsafe {
		libc::write(data as i32, ptr::from_ref(&value).cast(), 8);
	}
}

unsafe extern "C" fn resolve(_: *mut c_void, name: *const c_char) -> *mut c_void {
	let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
		return null_mut();
	};
	egl::API
		.get_proc_address(name)
		.map_or(null_mut(), |p| p as *mut c_void)
}

fn param(type_: mpv::mpv_render_param_type, data: *mut c_void) -> mpv::mpv_render_param {
	mpv::mpv_render_param { type_, data }
}

pub fn version() -> libc::c_ulong {
	unsafe { mpv::mpv_client_api_version() }
}

impl Player {
	pub fn new(
		gpu: Rc<Display>,
		wl: &WlSurface,
		size: (i32, i32),
		path: &CStr,
		index: u32,
	) -> Result<Self> {
		let window = WlEglSurface::new(wl.id(), size.0, size.1)?;
		let context = egl::API
			.create_context(
				gpu.display,
				gpu.config,
				None,
				&[
					egl::CONTEXT_MAJOR_VERSION,
					3,
					egl::CONTEXT_MINOR_VERSION,
					3,
					egl::CONTEXT_OPENGL_PROFILE_MASK,
					egl::CONTEXT_OPENGL_CORE_PROFILE_BIT,
					egl::NONE,
				],
			)
			.or_else(|_| egl::API.create_context(gpu.display, gpu.config, None, &[egl::NONE]))?;
		// The native window is kept until after destroy_surface in Drop.
		let surface = unsafe {
			egl::API.create_window_surface(gpu.display, gpu.config, window.ptr().cast_mut(), None)
		}?;
		egl::API.make_current(gpu.display, Some(surface), Some(surface), Some(context))?;
		let gl = unsafe {
			glow::Context::from_loader_function(|name| {
				egl::API
					.get_proc_address(name)
					.map_or(ptr::null(), |p| p as *const c_void)
			})
		};
		// Render to a known opaque attachment regardless of the native EGL format.
		// Its storage is allocated on the first frame and reused until resize.
		let (fbo, color) = unsafe { (gl.create_framebuffer()?, gl.create_texture()?) };
		let mut p = Self {
			fbo,
			color,
			gl,
			mpv: null_mut(),
			render: null_mut(),
			window,
			surface,
			context,
			gpu,
			size: (0, 0),
			index,
			playing: false,
			paused: false,
		};
		// Visibility and throttling are driven by wl_surface.frame. A hidden
		// monitor must never block the other outputs in eglSwapBuffers.
		egl::API.swap_interval(p.gpu.display, 0)?;
		p.start(path)?;
		Ok(p)
	}

	fn current(&self) -> Result<()> {
		egl::API.make_current(
			self.gpu.display,
			Some(self.surface),
			Some(self.surface),
			Some(self.context),
		)?;
		Ok(())
	}

	fn start(&mut self, path: &CStr) -> Result<()> {
		// All strings and parameter lists stay valid through their synchronous
		// FFI calls. mpv_command_async copies the argv before returning.
		unsafe {
			self.mpv = mpv::mpv_create();
			if self.mpv.is_null() {
				return Err("mpv_create failed".into());
			}
			for (key, value) in [
				(c"config", c"no"),
				// Play only the selected local file, without scripts or linked media.
				(c"load-scripts", c"no"),
				(c"access-references", c"no"),
				(c"demuxer-lavf-o", c"protocol_whitelist=file"),
				(c"vo", c"libmpv"),
				(c"hwdec", c"auto"),
				(c"aid", c"no"),
				(c"sid", c"no"),
				(c"loop-file", c"inf"),
				(c"panscan", c"1.0"),
			] {
				check(mpv::mpv_set_option_string(
					self.mpv,
					key.as_ptr(),
					value.as_ptr(),
				))?;
			}
			// Mesa's software drivers cannot share a hardware decoder surface.
			// Use a single-pass shader and skip direct decoder uploads there.
			let renderer = self.gl.get_parameter_string(glow::RENDERER);
			eprintln!("GL renderer: {renderer}");
			if [
				"llvmpipe",
				"softpipe",
				"swrast",
				"Software Rasterizer",
				"SwiftShader",
			]
			.iter()
			.any(|name| renderer.contains(name))
			{
				if self.gpu.require_gpu {
					return Err("Softvérové vykresľovanie videa je vypnuté.".into());
				}
				for (k, v) in [
					(c"vd-lavc-dr", c"no"),
					(c"gpu-dumb-mode", c"yes"),
					(c"hwdec", c"no"),
				] {
					check(mpv::mpv_set_option_string(self.mpv, k.as_ptr(), v.as_ptr()))?;
				}
			}
			check(mpv::mpv_initialize(self.mpv))?;
			let level = if std::env::var_os("AMELIE_VIDEO_VERBOSE").is_some() {
				c"v"
			} else {
				c"warn"
			};
			check(mpv::mpv_request_log_messages(self.mpv, level.as_ptr()))?;
			check(mpv::mpv_observe_property(
				self.mpv,
				1,
				c"hwdec-current".as_ptr(),
				mpv::mpv_format_MPV_FORMAT_STRING,
			))?;
			let mut advanced = 1i32;
			let mut gl = mpv::mpv_opengl_init_params {
				get_proc_address: Some(resolve),
				get_proc_address_ctx: null_mut(),
			};
			let mut params = [
				param(
					mpv::mpv_render_param_type_MPV_RENDER_PARAM_API_TYPE,
					c"opengl".as_ptr().cast_mut().cast(),
				),
				param(
					mpv::mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
					ptr::from_mut(&mut gl).cast(),
				),
				param(
					mpv::mpv_render_param_type_MPV_RENDER_PARAM_WL_DISPLAY,
					self.gpu.conn.backend().display_ptr().cast(),
				),
				param(
					mpv::mpv_render_param_type_MPV_RENDER_PARAM_ADVANCED_CONTROL,
					ptr::from_mut(&mut advanced).cast(),
				),
				param(0, null_mut()),
			];
			check(mpv::mpv_render_context_create(
				&mut self.render,
				self.mpv,
				params.as_mut_ptr(),
			))?;
			let fd = self.gpu.wake.as_raw_fd() as *mut c_void;
			mpv::mpv_set_wakeup_callback(self.mpv, Some(wake), fd);
			mpv::mpv_render_context_set_update_callback(self.render, Some(wake), fd);
			let mut args = [c"loadfile".as_ptr(), path.as_ptr(), ptr::null()];
			check(mpv::mpv_command_async(self.mpv, 0, args.as_mut_ptr()))?;
		}
		Ok(())
	}

	pub fn pause(&mut self, hidden: bool) -> Result<()> {
		if self.playing && hidden != self.paused {
			let mut value = i32::from(hidden);
			unsafe {
				check(mpv::mpv_set_property_async(
					self.mpv,
					0,
					c"pause".as_ptr(),
					mpv::mpv_format_MPV_FORMAT_FLAG,
					ptr::from_mut(&mut value).cast(),
				))?;
			}
			self.paused = hidden;
		}
		Ok(())
	}

	pub fn update(&mut self) -> Result<bool> {
		self.current()?;
		// Event storage belongs to mpv until the next wait_event.
		unsafe {
			loop {
				let event = &*mpv::mpv_wait_event(self.mpv, 0.);
				check(event.error)?;
				match event.event_id {
					mpv::mpv_event_id_MPV_EVENT_NONE => break,
					mpv::mpv_event_id_MPV_EVENT_LOG_MESSAGE => {
						let msg = &*event.data.cast::<mpv::mpv_event_log_message>();
						eprint!(
							"[{}] {}",
							CStr::from_ptr(msg.prefix).to_string_lossy(),
							CStr::from_ptr(msg.text).to_string_lossy()
						);
					}
					mpv::mpv_event_id_MPV_EVENT_END_FILE | mpv::mpv_event_id_MPV_EVENT_SHUTDOWN => {
						return Err("video playback stopped".into());
					}
					mpv::mpv_event_id_MPV_EVENT_PLAYBACK_RESTART if !self.playing => {
						self.playing = true;
					}
					mpv::mpv_event_id_MPV_EVENT_PROPERTY_CHANGE if event.reply_userdata == 1 => {
						// Never make a synchronous property request on the render thread.
						let property = &*event.data.cast::<mpv::mpv_event_property>();
						if property.format != mpv::mpv_format_MPV_FORMAT_STRING
							|| property.data.is_null()
						{
							continue;
						}
						let value = *property.data.cast::<*const c_char>();
						if value.is_null() {
							continue;
						}
						let decoder = CStr::from_ptr(value).to_string_lossy();
						if self.gpu.require_gpu && decoder == "no" {
							return Err("Video nemá hardvérové dekódovanie.".into());
						}
						let _ = std::io::Write::write_fmt(
							&mut std::io::stdout(),
							format_args!(
								"output={} hwdec-current={decoder} renderer=OpenGL\n",
								self.index
							),
						);
					}
					_ => {}
				}
			}
			Ok(mpv::mpv_render_context_update(self.render) & 1 != 0)
		}
	}

	pub fn needs_resize(&self, size: (i32, i32)) -> bool {
		self.size != size
	}

	pub fn render(&mut self, size: (i32, i32)) -> Result<()> {
		self.current()?;
		if self.size != size {
			self.window.resize(size.0, size.1, 0, 0);
			unsafe {
				self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
				self.gl.bind_texture(glow::TEXTURE_2D, Some(self.color));
				self.gl.tex_parameter_i32(
					glow::TEXTURE_2D,
					glow::TEXTURE_MIN_FILTER,
					glow::LINEAR as i32,
				);
				self.gl.tex_image_2d(
					glow::TEXTURE_2D,
					0,
					glow::RGBA8 as i32,
					size.0,
					size.1,
					0,
					glow::RGBA,
					glow::UNSIGNED_BYTE,
					glow::PixelUnpackData::Slice(None),
				);
				self.gl.framebuffer_texture_2d(
					glow::FRAMEBUFFER,
					glow::COLOR_ATTACHMENT0,
					glow::TEXTURE_2D,
					Some(self.color),
					0,
				);
				if self.gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE
				{
					return Err("incomplete video framebuffer".into());
				}
				self.gl.bind_texture(glow::TEXTURE_2D, None);
				self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
			}
			self.size = size;
		}
		let mut fbo = mpv::mpv_opengl_fbo {
			fbo: self.fbo.0.get() as i32,
			w: size.0,
			h: size.1,
			internal_format: 0,
		};
		let mut flip = 1i32;

		let mut params = [
			param(
				mpv::mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_FBO,
				ptr::from_mut(&mut fbo).cast(),
			),
			param(
				mpv::mpv_render_param_type_MPV_RENDER_PARAM_FLIP_Y,
				ptr::from_mut(&mut flip).cast(),
			),
			param(0, null_mut()),
		];
		// Copy entirely on the GPU. No CPU readback or per-frame allocation.
		unsafe {
			self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
			self.gl.draw_buffer(glow::COLOR_ATTACHMENT0);
			self.gl.viewport(0, 0, size.0, size.1);
			check(mpv::mpv_render_context_render(
				self.render,
				params.as_mut_ptr(),
			))?;
			self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
		}
		Ok(())
	}

	// Use a corner of the back buffer as scratch before the full-size blit.
	// All outputs share one sampling clock. Lock players have no palette path.
	fn sample(&self) {
		let Some(path) = &self.gpu.palette else {
			return;
		};
		let (w, h) = self.size;
		if w < 16 || h < 16 {
			return;
		}
		if let Some(last) = self.gpu.sampled.get()
			&& last.elapsed() < Duration::from_millis(1250)
		{
			return;
		}
		self.gpu.sampled.set(Some(Instant::now()));
		let gl = &self.gl;
		let mut pixels = [0; 1024];
		unsafe {
			gl.blit_framebuffer(
				0,
				0,
				w,
				h,
				0,
				0,
				16,
				16,
				glow::COLOR_BUFFER_BIT,
				glow::LINEAR,
			);
			gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
			gl.read_buffer(glow::BACK);
			gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
			gl.pixel_store_i32(glow::PACK_ROW_LENGTH, 0);
			gl.pixel_store_i32(glow::PACK_SKIP_ROWS, 0);
			gl.pixel_store_i32(glow::PACK_SKIP_PIXELS, 0);
			gl.read_pixels(
				0,
				0,
				16,
				16,
				glow::RGBA,
				glow::UNSIGNED_BYTE,
				glow::PixelPackData::Slice(Some(&mut pixels)),
			);
			gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.fbo));
		}
		let temp = path.with_extension("amelie-palette.tmp");
		if std::fs::write(&temp, pixels).is_ok() {
			let _ = std::fs::rename(temp, path);
		}
	}

	pub fn present(&self) -> Result<()> {
		let size = self.size;
		self.current()?;
		unsafe {
			self.gl.disable(glow::SCISSOR_TEST);
			self.gl
				.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.fbo));
			self.gl.read_buffer(glow::COLOR_ATTACHMENT0);
			self.gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
			self.gl.draw_buffer(glow::BACK);
			self.sample();
			self.gl.blit_framebuffer(
				0,
				0,
				size.0,
				size.1,
				0,
				0,
				size.0,
				size.1,
				glow::COLOR_BUFFER_BIT,
				glow::NEAREST,
			);
			self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
			self.gl.flush();
		}
		egl::API.swap_buffers(self.gpu.display, self.surface)?;
		Ok(())
	}
}

impl Drop for Player {
	fn drop(&mut self) {
		let _ = self.current();
		unsafe {
			if !self.render.is_null() {
				mpv::mpv_render_context_free(self.render);
			}
			self.gl.delete_framebuffer(self.fbo);
			self.gl.delete_texture(self.color);
			if !self.mpv.is_null() {
				mpv::mpv_terminate_destroy(self.mpv);
			}
		}
		let _ = egl::API.make_current(self.gpu.display, None, None, None);
		let _ = egl::API.destroy_surface(self.gpu.display, self.surface);
		let _ = egl::API.destroy_context(self.gpu.display, self.context);
	}
}
