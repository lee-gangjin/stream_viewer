//! Minimal runtime binding to libmpv (client API + OpenGL render API).
//! Loads `libmpv-2.dll` dynamically so no C import library is needed at build time.
#![allow(non_camel_case_types)]

use anyhow::{Context, Result, anyhow, bail};
use eframe::egui;
use eframe::glow::{self, HasContext};
use libloading::Library;
use parking_lot::Mutex;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use crate::platforms::chzzk::api::CHZZK_USER_AGENT;

type mpv_handle = c_void;
type mpv_render_context = c_void;
type GetProcAddressFn = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

const MPV_FORMAT_STRING: c_int = 1;
const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_INT64: c_int = 4;
const MPV_FORMAT_DOUBLE: c_int = 5;

const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_SHUTDOWN: c_int = 1;
const MPV_EVENT_FILE_LOADED: c_int = 8;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;

const MPV_RENDER_PARAM_INVALID: c_int = 0;
const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
const MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
const MPV_RENDER_PARAM_SKIP_RENDERING: c_int = 13;

const MPV_RENDER_UPDATE_FRAME: u64 = 1;

#[repr(C)]
struct mpv_event {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct mpv_event_end_file {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct mpv_render_param {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct mpv_opengl_init_params {
    get_proc_address:
        unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct mpv_opengl_fbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

struct MpvApi {
    _lib: Library,
    mpv_create: unsafe extern "C" fn() -> *mut mpv_handle,
    mpv_initialize: unsafe extern "C" fn(*mut mpv_handle) -> c_int,
    mpv_terminate_destroy: unsafe extern "C" fn(*mut mpv_handle),
    mpv_set_option_string:
        unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    mpv_set_property_string:
        unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int,
    mpv_get_property: unsafe extern "C" fn(
        *mut mpv_handle,
        *const c_char,
        c_int,
        *mut c_void,
    ) -> c_int,
    mpv_observe_property:
        unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int,
    mpv_command: unsafe extern "C" fn(*mut mpv_handle, *const *const c_char) -> c_int,
    mpv_wait_event: unsafe extern "C" fn(*mut mpv_handle, f64) -> *mut mpv_event,
    mpv_wakeup: unsafe extern "C" fn(*mut mpv_handle),
    mpv_free: unsafe extern "C" fn(*mut c_void),
    mpv_error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    mpv_render_context_create: unsafe extern "C" fn(
        *mut *mut mpv_render_context,
        *mut mpv_handle,
        *mut mpv_render_param,
    ) -> c_int,
    mpv_render_context_set_update_callback: unsafe extern "C" fn(
        *mut mpv_render_context,
        unsafe extern "C" fn(*mut c_void),
        *mut c_void,
    ),
    mpv_render_context_update: unsafe extern "C" fn(*mut mpv_render_context) -> u64,
    mpv_render_context_render:
        unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int,
    mpv_render_context_report_swap: unsafe extern "C" fn(*mut mpv_render_context),
    mpv_render_context_free: unsafe extern "C" fn(*mut mpv_render_context),
}

unsafe impl Send for MpvApi {}
unsafe impl Sync for MpvApi {}

impl MpvApi {
    fn load() -> Result<Self> {
        let lib = load_libmpv_library()?;
        unsafe {
            macro_rules! sym {
                ($name:ident, $ty:ty) => {
                    *lib.get::<$ty>(concat!(stringify!($name), "\0").as_bytes())
                        .with_context(|| concat!("Missing symbol in libmpv: ", stringify!($name)))?
                };
            }

            Ok(Self {
                mpv_create: sym!(mpv_create, unsafe extern "C" fn() -> *mut mpv_handle),
                mpv_initialize: sym!(mpv_initialize, unsafe extern "C" fn(*mut mpv_handle) -> c_int),
                mpv_terminate_destroy: sym!(
                    mpv_terminate_destroy,
                    unsafe extern "C" fn(*mut mpv_handle)
                ),
                mpv_set_option_string: sym!(
                    mpv_set_option_string,
                    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int
                ),
                mpv_set_property_string: sym!(
                    mpv_set_property_string,
                    unsafe extern "C" fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int
                ),
                mpv_get_property: sym!(
                    mpv_get_property,
                    unsafe extern "C" fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int
                ),
                mpv_observe_property: sym!(
                    mpv_observe_property,
                    unsafe extern "C" fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int
                ),
                mpv_command: sym!(
                    mpv_command,
                    unsafe extern "C" fn(*mut mpv_handle, *const *const c_char) -> c_int
                ),
                mpv_wait_event: sym!(
                    mpv_wait_event,
                    unsafe extern "C" fn(*mut mpv_handle, f64) -> *mut mpv_event
                ),
                mpv_wakeup: sym!(mpv_wakeup, unsafe extern "C" fn(*mut mpv_handle)),
                mpv_free: sym!(mpv_free, unsafe extern "C" fn(*mut c_void)),
                mpv_error_string: sym!(
                    mpv_error_string,
                    unsafe extern "C" fn(c_int) -> *const c_char
                ),
                mpv_render_context_create: sym!(
                    mpv_render_context_create,
                    unsafe extern "C" fn(
                        *mut *mut mpv_render_context,
                        *mut mpv_handle,
                        *mut mpv_render_param,
                    ) -> c_int
                ),
                mpv_render_context_set_update_callback: sym!(
                    mpv_render_context_set_update_callback,
                    unsafe extern "C" fn(
                        *mut mpv_render_context,
                        unsafe extern "C" fn(*mut c_void),
                        *mut c_void,
                    )
                ),
                mpv_render_context_update: sym!(
                    mpv_render_context_update,
                    unsafe extern "C" fn(*mut mpv_render_context) -> u64
                ),
                mpv_render_context_render: sym!(
                    mpv_render_context_render,
                    unsafe extern "C" fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int
                ),
                mpv_render_context_report_swap: sym!(
                    mpv_render_context_report_swap,
                    unsafe extern "C" fn(*mut mpv_render_context)
                ),
                mpv_render_context_free: sym!(
                    mpv_render_context_free,
                    unsafe extern "C" fn(*mut mpv_render_context)
                ),
                _lib: lib,
            })
        }
    }

    fn err_str(&self, code: c_int) -> String {
        unsafe {
            let ptr = (self.mpv_error_string)(code);
            if ptr.is_null() {
                format!("mpv error {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct VideoTrackInfo {
    pub id: i64,
    pub width: i64,
    pub height: i64,
    pub fps: f64,
    pub selected: bool,
}

impl VideoTrackInfo {
    pub fn label(&self) -> String {
        if self.height > 0 {
            if self.fps >= 55.0 {
                format!("{}p60", self.height)
            } else if self.fps > 1.0 {
                format!("{}p{}", self.height, self.fps.round() as i64)
            } else {
                format!("{}p", self.height)
            }
        } else {
            format!("Track {}", self.id)
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PlaybackState {
    pub paused: bool,
    pub buffering: bool,
    pub volume: f64,
    pub muted: bool,
    pub video_w: i64,
    pub video_h: i64,
    pub fps: f64,
    pub cache_duration: f64,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub speed: f64,
    pub is_vod: bool,
    pub audio_only: bool,
    pub tracks: Vec<VideoTrackInfo>,
    pub last_error: Option<String>,
    pub has_video: bool,
    pub catchup_active: bool,
}

struct VideoFbo {
    fbo: glow::Framebuffer,
    texture: glow::Texture,
    width: i32,
    height: i32,
}

impl VideoFbo {
    unsafe fn create(gl: &glow::Context, width: i32, height: i32) -> Result<Self> {
        unsafe {
            let texture = gl.create_texture().map_err(|e| anyhow!(e))?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::LINEAR as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                width,
                height,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.bind_texture(glow::TEXTURE_2D, None);

            let fbo = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);

            if status != glow::FRAMEBUFFER_COMPLETE {
                gl.delete_framebuffer(fbo);
                gl.delete_texture(texture);
                bail!("Incomplete FBO status: {status:#x}");
            }

            Ok(Self {
                fbo,
                texture,
                width,
                height,
            })
        }
    }

    unsafe fn destroy(self, gl: &glow::Context) {
        unsafe {
            gl.delete_framebuffer(self.fbo);
            gl.delete_texture(self.texture);
        }
    }
}

struct UpdateWakeup {
    needs_render: Arc<AtomicBool>,
    egui_ctx: egui::Context,
}

unsafe extern "C" fn gl_get_proc_address(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    if ctx.is_null() || name.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        let resolver = &*(ctx as *const GetProcAddressFn);
        let c_name = CStr::from_ptr(name);
        resolver(c_name) as *mut c_void
    }
}

unsafe extern "C" fn on_mpv_render_update(ctx: *mut c_void) {
    if ctx.is_null() {
        return;
    }
    unsafe {
        let wakeup = &*(ctx as *const UpdateWakeup);
        wakeup.needs_render.store(true, Ordering::Release);
        wakeup.egui_ctx.request_repaint();
    }
}

pub struct MpvRenderBridge {
    api: Arc<MpvApi>,
    render_ctx: *mut mpv_render_context,
    needs_render: Arc<AtomicBool>,
    fbo: Mutex<Option<VideoFbo>>,
}

unsafe impl Send for MpvRenderBridge {}
unsafe impl Sync for MpvRenderBridge {}

impl MpvRenderBridge {
    /// Draw the latest video frame into the given egui viewport rect using an offscreen FBO + blit.
    pub fn paint(
        &self,
        gl: &glow::Context,
        vp: egui::epaint::ViewportInPixels,
        clip: egui::epaint::ViewportInPixels,
    ) {
        if vp.width_px <= 0 || vp.height_px <= 0 {
            return;
        }

        // Cap internal render FBO size to avoid excessive VRAM/RAM on ultrawide/HiDPI scaling.
        let target_w = vp.width_px.min(3840);
        let target_h = vp.height_px.min(2160);

        let mut fbo_guard = self.fbo.lock();
        let recreate = match fbo_guard.as_ref() {
            Some(existing) => existing.width != target_w || existing.height != target_h,
            None => true,
        };
        if recreate {
            if let Some(old) = fbo_guard.take() {
                unsafe { old.destroy(gl) };
            }
            match unsafe { VideoFbo::create(gl, target_w, target_h) } {
                Ok(new_fbo) => *fbo_guard = Some(new_fbo),
                Err(_) => return,
            }
        }

        let Some(video_fbo) = fbo_guard.as_ref() else {
            return;
        };

        let should_update = self.needs_render.swap(false, Ordering::AcqRel);
        let update_flags = if should_update {
            unsafe { (self.api.mpv_render_context_update)(self.render_ctx) }
        } else {
            0
        };

        if (update_flags & MPV_RENDER_UPDATE_FRAME) != 0 || recreate {
            unsafe {
                // Render into the offscreen FBO (0..target_w, 0..target_h) with full viewport
                // and no screen-space scissor so mpv draws the complete unclipped frame.
                gl.viewport(0, 0, target_w, target_h);
                gl.disable(glow::SCISSOR_TEST);

                let fbo_raw = video_fbo.fbo.0.get() as c_int;
                let mut fbo_param = mpv_opengl_fbo {
                    fbo: fbo_raw,
                    w: target_w,
                    h: target_h,
                    internal_format: 0,
                };
                let mut flip_y: c_int = 1;
                let mut block_target: c_int = 0;
                let mut params = [
                    mpv_render_param {
                        kind: MPV_RENDER_PARAM_OPENGL_FBO,
                        data: (&raw mut fbo_param).cast(),
                    },
                    mpv_render_param {
                        kind: MPV_RENDER_PARAM_FLIP_Y,
                        data: (&raw mut flip_y).cast(),
                    },
                    mpv_render_param {
                        kind: MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                        data: (&raw mut block_target).cast(),
                    },
                    mpv_render_param {
                        kind: MPV_RENDER_PARAM_INVALID,
                        data: std::ptr::null_mut(),
                    },
                ];
                (self.api.mpv_render_context_render)(self.render_ctx, params.as_mut_ptr());
            }
        }

        unsafe {
            // Restore egui's exact clip scissor (mpv_render_context_render overwrites glScissor).
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(
                clip.left_px,
                clip.from_bottom_px,
                clip.width_px.max(0),
                clip.height_px.max(0),
            );

            let blit_filter = if target_w == vp.width_px && target_h == vp.height_px {
                glow::NEAREST
            } else {
                glow::LINEAR
            };

            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(video_fbo.fbo));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
            gl.blit_framebuffer(
                0,
                0,
                target_w,
                target_h,
                vp.left_px,
                vp.from_bottom_px,
                vp.left_px + vp.width_px,
                vp.from_bottom_px + vp.height_px,
                glow::COLOR_BUFFER_BIT,
                blit_filter,
            );
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
            (self.api.mpv_render_context_report_swap)(self.render_ctx);
        }
    }

    /// Drain pending render updates without drawing when video is hidden (other tab / radio mode),
    /// preventing libmpv's render queue from stalling audio playback.
    pub fn skip_frame(&self, gl: &glow::Context, clip: egui::epaint::ViewportInPixels) {
        if !self.needs_render.swap(false, Ordering::AcqRel) {
            return;
        }
        let update_flags = unsafe { (self.api.mpv_render_context_update)(self.render_ctx) };
        if (update_flags & MPV_RENDER_UPDATE_FRAME) == 0 {
            return;
        }
        unsafe {
            let mut skip: c_int = 1;
            let mut block_target: c_int = 0;
            let mut params = [
                mpv_render_param {
                    kind: MPV_RENDER_PARAM_SKIP_RENDERING,
                    data: (&raw mut skip).cast(),
                },
                mpv_render_param {
                    kind: MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                    data: (&raw mut block_target).cast(),
                },
                mpv_render_param {
                    kind: MPV_RENDER_PARAM_INVALID,
                    data: std::ptr::null_mut(),
                },
            ];
            (self.api.mpv_render_context_render)(self.render_ctx, params.as_mut_ptr());
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(
                clip.left_px,
                clip.from_bottom_px,
                clip.width_px.max(0),
                clip.height_px.max(0),
            );
            (self.api.mpv_render_context_report_swap)(self.render_ctx);
        }
    }

    pub fn release_gl(&self, gl: &glow::Context) {
        if let Some(old) = self.fbo.lock().take() {
            unsafe { old.destroy(gl) };
        }
    }
}

pub struct MpvPlayer {
    api: Arc<MpvApi>,
    handle: *mut mpv_handle,
    bridge: Arc<MpvRenderBridge>,
    state: Arc<Mutex<PlaybackState>>,
    stop_flag: Arc<AtomicBool>,
    event_thread: Option<JoinHandle<()>>,
    _get_proc_ctx: Box<GetProcAddressFn>,
    _wakeup_ctx: Box<UpdateWakeup>,
    gl_ctx: Arc<glow::Context>,
}

unsafe impl Send for MpvPlayer {}

impl MpvPlayer {
    pub fn new(
        gl_ctx: Arc<glow::Context>,
        get_proc_address: GetProcAddressFn,
        egui_ctx: egui::Context,
    ) -> Result<Self> {
        let api = Arc::new(MpvApi::load()?);
        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            bail!("mpv_create returned null");
        }

        // Low-latency + tight RAM bounds for live streaming.
        let options = [
            ("vo", "libmpv"),
            ("hwdec", "auto-safe"),
            ("profile", "low-latency"),
            ("framedrop", "vo"),
            ("video-sync", "audio"),
            ("audio-buffer", "0.2"),
            ("scale", "spline36"),
            ("dscale", "spline36"),
            ("cscale", "spline36"),
            ("cache", "yes"),
            ("demuxer-max-bytes", "4MiB"),
            ("demuxer-max-back-bytes", "1MiB"),
            ("cache-secs", "0.5"),
            ("demuxer-readahead-secs", "0.5"),
            ("demuxer-lavf-o", "fflags=+nobuffer,flags=+low_delay"),
            ("user-agent", CHZZK_USER_AGENT),
            ("http-header-fields", "Referer: https://chzzk.naver.com/"),
            ("keep-open", "no"),
            ("terminal", "no"),
            ("msg-level", "all=warn"),
            ("volume", "80"),
        ];

        for (k, v) in options {
            let ck = CString::new(k)?;
            let cv = CString::new(v)?;
            let rc = unsafe { (api.mpv_set_option_string)(handle, ck.as_ptr(), cv.as_ptr()) };
            if rc < 0 {
                // Non-fatal for optional tuning flags, but log only if severe.
            }
        }

        let init_rc = unsafe { (api.mpv_initialize)(handle) };
        if init_rc < 0 {
            unsafe { (api.mpv_terminate_destroy)(handle) };
            bail!("mpv_initialize failed: {}", api.err_str(init_rc));
        }

        // Observe key playback properties.
        for (id, prop, fmt) in [
            (1_u64, "pause", MPV_FORMAT_FLAG),
            (2, "paused-for-cache", MPV_FORMAT_FLAG),
            (3, "volume", MPV_FORMAT_DOUBLE),
            (4, "mute", MPV_FORMAT_FLAG),
            (5, "video-params/w", MPV_FORMAT_INT64),
            (6, "video-params/h", MPV_FORMAT_INT64),
            (7, "estimated-vf-fps", MPV_FORMAT_DOUBLE),
            (8, "demuxer-cache-duration", MPV_FORMAT_DOUBLE),
            (9, "track-list/count", MPV_FORMAT_INT64),
            (10, "vid", MPV_FORMAT_STRING),
            (11, "container-fps", MPV_FORMAT_DOUBLE),
            (12, "video-params/fps", MPV_FORMAT_DOUBLE),
            (13, "time-pos", MPV_FORMAT_DOUBLE),
            (14, "duration", MPV_FORMAT_DOUBLE),
            (15, "speed", MPV_FORMAT_DOUBLE),
        ] {
            let cprop = CString::new(prop)?;
            unsafe { (api.mpv_observe_property)(handle, id, cprop.as_ptr(), fmt) };
        }

        let mut get_proc_ctx = Box::new(get_proc_address);
        let api_type = CString::new("opengl")?;
        let mut init_params = mpv_opengl_init_params {
            get_proc_address: gl_get_proc_address,
            get_proc_address_ctx: (&raw mut *get_proc_ctx).cast(),
        };
        let mut params = [
            mpv_render_param {
                kind: MPV_RENDER_PARAM_API_TYPE,
                data: api_type.as_ptr() as *mut c_void,
            },
            mpv_render_param {
                kind: MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: (&raw mut init_params).cast(),
            },
            mpv_render_param {
                kind: MPV_RENDER_PARAM_INVALID,
                data: std::ptr::null_mut(),
            },
        ];

        let mut render_ctx: *mut mpv_render_context = std::ptr::null_mut();
        let rc = unsafe {
            (api.mpv_render_context_create)(&raw mut render_ctx, handle, params.as_mut_ptr())
        };
        if rc < 0 || render_ctx.is_null() {
            unsafe { (api.mpv_terminate_destroy)(handle) };
            bail!("mpv_render_context_create failed: {}", api.err_str(rc));
        }

        let needs_render = Arc::new(AtomicBool::new(false));
        let mut wakeup_ctx = Box::new(UpdateWakeup {
            needs_render: Arc::clone(&needs_render),
            egui_ctx: egui_ctx.clone(),
        });
        unsafe {
            (api.mpv_render_context_set_update_callback)(
                render_ctx,
                on_mpv_render_update,
                (&raw mut *wakeup_ctx).cast(),
            );
        }

        let state = Arc::new(Mutex::new(PlaybackState {
            volume: 80.0,
            speed: 1.0,
            ..Default::default()
        }));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let api_bg = Arc::clone(&api);
        let state_bg = Arc::clone(&state);
        let stop_bg = Arc::clone(&stop_flag);
        let ctx_bg = egui_ctx;
        let handle_addr = handle as usize;

        let event_thread = thread::Builder::new()
            .name("mpv-events".into())
            .spawn(move || {
                let h = handle_addr as *mut mpv_handle;
                while !stop_bg.load(Ordering::Acquire) {
                    let ev = unsafe { (api_bg.mpv_wait_event)(h, 0.25) };
                    if ev.is_null() {
                        continue;
                    }
                    let ev_ref = unsafe { &*ev };
                    match ev_ref.event_id {
                        MPV_EVENT_NONE => continue,
                        MPV_EVENT_SHUTDOWN => break,
                        MPV_EVENT_FILE_LOADED => {
                            let tracks = read_video_tracks(&api_bg, h);
                            let initial_fps = get_prop_f64(&api_bg, h, "video-params/fps")
                                .or_else(|| get_prop_f64(&api_bg, h, "container-fps"))
                                .filter(|v| *v > 0.5)
                                .unwrap_or(0.0);
                            let mut st = state_bg.lock();
                            st.has_video = true;
                            st.buffering = false;
                            st.last_error = None;
                            st.tracks = tracks;
                            if initial_fps > 0.0 {
                                st.fps = initial_fps;
                            }
                            ctx_bg.request_repaint();
                        }
                        MPV_EVENT_END_FILE => {
                            let mut st = state_bg.lock();
                            st.has_video = false;
                            st.buffering = false;
                            if !ev_ref.data.is_null() {
                                let end = unsafe { &*(ev_ref.data as *const mpv_event_end_file) };
                                if end.error < 0 {
                                    st.last_error = Some(api_bg.err_str(end.error));
                                }
                            }
                            ctx_bg.request_repaint();
                        }
                        MPV_EVENT_PROPERTY_CHANGE => {
                            refresh_observed_state(&api_bg, h, &state_bg, ev_ref.reply_userdata);
                            ctx_bg.request_repaint();
                        }
                        _ => {}
                    }
                }
            })
            .ok();

        let bridge = Arc::new(MpvRenderBridge {
            api: Arc::clone(&api),
            render_ctx,
            needs_render,
            fbo: Mutex::new(None),
        });

        Ok(Self {
            api,
            handle,
            bridge,
            state,
            stop_flag,
            event_thread,
            _get_proc_ctx: get_proc_ctx,
            _wakeup_ctx: wakeup_ctx,
            gl_ctx,
        })
    }

    pub fn bridge(&self) -> Arc<MpvRenderBridge> {
        Arc::clone(&self.bridge)
    }

    pub fn state(&self) -> PlaybackState {
        self.state.lock().clone()
    }

    #[allow(dead_code)]
    pub fn load_url(&self, url: &str) -> Result<()> {
        self.load_url_with_headers(url, Some("https://chzzk.naver.com/"), None, None)
    }

    #[allow(dead_code)]
    pub fn load_url_with_headers(
        &self,
        url: &str,
        referer: Option<&str>,
        origin: Option<&str>,
        cookie: Option<&str>,
    ) -> Result<()> {
        self.load_url_with_mode(url, referer, origin, cookie, false, None)
    }

    pub fn load_url_with_mode(
        &self,
        url: &str,
        referer: Option<&str>,
        origin: Option<&str>,
        cookie: Option<&str>,
        is_vod: bool,
        preferred_height: Option<i64>,
    ) -> Result<()> {
        let mut fields: Vec<String> = Vec::new();
        if let Some(r) = referer.filter(|s| !s.is_empty()) {
            fields.push(format!("Referer: {r}"));
        }
        if let Some(o) = origin.filter(|s| !s.is_empty()) {
            fields.push(format!("Origin: {o}"));
        }
        if let Some(c) = cookie.filter(|s| !s.is_empty()) {
            fields.push(format!("Cookie: {c}"));
        }
        self.set_property_str("http-header-fields", &fields.join(","));

        if is_vod {
            self.set_property_str("profile", "default");
            self.set_property_str("audio-buffer", "0.2");
            self.set_property_str("demuxer-max-bytes", "32MiB");
            self.set_property_str("demuxer-max-back-bytes", "8MiB");
            self.set_property_str("cache-secs", "10");
            self.set_property_str("demuxer-readahead-secs", "10");
            self.set_property_str("demuxer-lavf-o", "");
        } else {
            self.set_property_str("profile", "low-latency");
            // Re-apply after profile=low-latency, which resets audio-buffer to 0 and causes dropouts.
            self.set_property_str("audio-buffer", "0.2");
            self.set_property_str("demuxer-max-bytes", "4MiB");
            self.set_property_str("demuxer-max-back-bytes", "1MiB");
            self.set_property_str("cache-secs", "0.5");
            self.set_property_str("demuxer-readahead-secs", "0.5");
            self.set_property_str("demuxer-lavf-o", "fflags=+nobuffer,flags=+low_delay");
        }

        let audio_only = self.state.lock().audio_only;
        self.set_property_str("vid", if audio_only { "no" } else { "auto" });
        let _ = preferred_height;

        self.set_property_str("pause", "no");
        self.set_property_str("speed", "1.0");
        let cmd = CString::new("loadfile")?;
        let curl = CString::new(url)?;
        let args = [cmd.as_ptr(), curl.as_ptr(), std::ptr::null()];
        let rc = unsafe { (self.api.mpv_command)(self.handle, args.as_ptr()) };
        if rc < 0 {
            bail!("loadfile failed: {}", self.api.err_str(rc));
        }
        let mut st = self.state.lock();
        st.last_error = None;
        st.buffering = true;
        st.is_vod = is_vod;
        st.position_secs = 0.0;
        st.duration_secs = 0.0;
        st.speed = 1.0;
        st.catchup_active = false;
        Ok(())
    }

    pub fn seek_absolute(&self, secs: f64) {
        let clamped = secs.max(0.0);
        if let (Ok(cmd), Ok(pos), Ok(mode)) = (
            CString::new("seek"),
            CString::new(format!("{clamped:.2}")),
            CString::new("absolute"),
        ) {
            let args = [cmd.as_ptr(), pos.as_ptr(), mode.as_ptr(), std::ptr::null()];
            unsafe { (self.api.mpv_command)(self.handle, args.as_ptr()) };
        }
    }

    pub fn seek_relative(&self, delta_secs: f64) {
        if let (Ok(cmd), Ok(pos), Ok(mode)) = (
            CString::new("seek"),
            CString::new(format!("{delta_secs:.2}")),
            CString::new("relative"),
        ) {
            let args = [cmd.as_ptr(), pos.as_ptr(), mode.as_ptr(), std::ptr::null()];
            unsafe { (self.api.mpv_command)(self.handle, args.as_ptr()) };
        }
    }

    pub fn seek_live_edge(&self) {
        if let (Ok(cmd), Ok(pos), Ok(mode)) = (
            CString::new("seek"),
            CString::new("100"),
            CString::new("absolute-percent"),
        ) {
            let args = [cmd.as_ptr(), pos.as_ptr(), mode.as_ptr(), std::ptr::null()];
            unsafe { (self.api.mpv_command)(self.handle, args.as_ptr()) };
        }
        self.set_property_str("pause", "no");
    }

    pub fn set_speed(&self, speed: f64) {
        let clamped = speed.clamp(0.5, 2.0);
        self.set_property_str("speed", &format!("{clamped:.2}"));
        self.state.lock().speed = clamped;
    }

    pub fn set_audio_only(&self, enabled: bool) {
        self.state.lock().audio_only = enabled;
        self.set_property_str("vid", if enabled { "no" } else { "auto" });
    }

    pub fn apply_preferred_height(&self, preferred_height: Option<i64>) {
        if self.state.lock().audio_only {
            return;
        }
        let Some(target_h) = preferred_height else {
            return;
        };
        let tracks = self.state.lock().tracks.clone();
        if let Some(best) = tracks
            .iter()
            .filter(|t| t.height > 0 && t.height <= target_h)
            .max_by(|a, b| a.height.cmp(&b.height).then_with(|| a.fps.total_cmp(&b.fps)))
        {
            self.select_video_track(Some(best.id));
        }
    }

    pub fn stop(&self) {
        if let Ok(cmd) = CString::new("stop") {
            let args = [cmd.as_ptr(), std::ptr::null()];
            unsafe { (self.api.mpv_command)(self.handle, args.as_ptr()) };
        }
        self.state.lock().has_video = false;
    }

    pub fn toggle_pause(&self) {
        let paused = self.state.lock().paused;
        self.set_property_str("pause", if paused { "no" } else { "yes" });
    }

    pub fn toggle_mute(&self) {
        let muted = self.state.lock().muted;
        self.set_property_str("mute", if muted { "no" } else { "yes" });
    }

    pub fn set_volume(&self, volume: f64) {
        let clamped = volume.clamp(0.0, 100.0);
        self.set_property_str("volume", &format!("{clamped:.0}"));
    }

    pub fn select_video_track(&self, track_id: Option<i64>) {
        match track_id {
            Some(id) => self.set_property_str("vid", &id.to_string()),
            None => self.set_property_str("vid", "auto"),
        }
    }

    fn set_property_str(&self, name: &str, value: &str) {
        if let (Ok(cn), Ok(cv)) = (CString::new(name), CString::new(value)) {
            unsafe { (self.api.mpv_set_property_string)(self.handle, cn.as_ptr(), cv.as_ptr()) };
        }
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        unsafe {
            (self.api.mpv_render_context_set_update_callback)(
                self.bridge.render_ctx,
                noop_update,
                std::ptr::null_mut(),
            );
            (self.api.mpv_wakeup)(self.handle);
        }
        if let Some(th) = self.event_thread.take() {
            let _ = th.join();
        }
        self.bridge.release_gl(&self.gl_ctx);
        unsafe {
            (self.api.mpv_render_context_free)(self.bridge.render_ctx);
            (self.api.mpv_terminate_destroy)(self.handle);
        }
    }
}

unsafe extern "C" fn noop_update(_: *mut c_void) {}

fn get_prop_flag(api: &MpvApi, h: *mut mpv_handle, name: &str) -> Option<bool> {
    let cname = CString::new(name).ok()?;
    let mut val: c_int = 0;
    let rc = unsafe {
        (api.mpv_get_property)(h, cname.as_ptr(), MPV_FORMAT_FLAG, (&raw mut val).cast())
    };
    if rc >= 0 { Some(val != 0) } else { None }
}

fn get_prop_i64(api: &MpvApi, h: *mut mpv_handle, name: &str) -> Option<i64> {
    let cname = CString::new(name).ok()?;
    let mut val: i64 = 0;
    let rc = unsafe {
        (api.mpv_get_property)(h, cname.as_ptr(), MPV_FORMAT_INT64, (&raw mut val).cast())
    };
    if rc >= 0 { Some(val) } else { None }
}

fn get_prop_f64(api: &MpvApi, h: *mut mpv_handle, name: &str) -> Option<f64> {
    let cname = CString::new(name).ok()?;
    let mut val: f64 = 0.0;
    let rc = unsafe {
        (api.mpv_get_property)(h, cname.as_ptr(), MPV_FORMAT_DOUBLE, (&raw mut val).cast())
    };
    if rc >= 0 { Some(val) } else { None }
}

fn get_prop_string(api: &MpvApi, h: *mut mpv_handle, name: &str) -> Option<String> {
    let cname = CString::new(name).ok()?;
    let mut ptr: *mut c_char = std::ptr::null_mut();
    let rc = unsafe {
        (api.mpv_get_property)(h, cname.as_ptr(), MPV_FORMAT_STRING, (&raw mut ptr).cast())
    };
    if rc >= 0 && !ptr.is_null() {
        let s = unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
        unsafe { (api.mpv_free)(ptr.cast()) };
        Some(s)
    } else {
        None
    }
}

fn read_video_tracks(api: &MpvApi, h: *mut mpv_handle) -> Vec<VideoTrackInfo> {
    let count = get_prop_i64(api, h, "track-list/count").unwrap_or(0);
    let mut tracks = Vec::new();
    for i in 0..count {
        let ty = get_prop_string(api, h, &format!("track-list/{i}/type"));
        if ty.as_deref() != Some("video") {
            continue;
        }
        let id = get_prop_i64(api, h, &format!("track-list/{i}/id")).unwrap_or(i + 1);
        let width = get_prop_i64(api, h, &format!("track-list/{i}/demux-w")).unwrap_or(0);
        let height = get_prop_i64(api, h, &format!("track-list/{i}/demux-h")).unwrap_or(0);
        let fps = get_prop_f64(api, h, &format!("track-list/{i}/demux-fps")).unwrap_or(0.0);
        let selected = get_prop_flag(api, h, &format!("track-list/{i}/selected")).unwrap_or(false);
        tracks.push(VideoTrackInfo {
            id,
            width,
            height,
            fps,
            selected,
        });
    }
    tracks.sort_by(|a, b| b.height.cmp(&a.height).then_with(|| b.fps.total_cmp(&a.fps)));
    tracks
}

fn refresh_observed_state(
    api: &MpvApi,
    h: *mut mpv_handle,
    state: &Arc<Mutex<PlaybackState>>,
    prop_id: u64,
) {
    match prop_id {
        1 => {
            if let Some(v) = get_prop_flag(api, h, "pause") {
                state.lock().paused = v;
            }
        }
        2 => {
            if let Some(v) = get_prop_flag(api, h, "paused-for-cache") {
                state.lock().buffering = v;
            }
        }
        3 => {
            if let Some(v) = get_prop_f64(api, h, "volume") {
                state.lock().volume = v;
            }
        }
        4 => {
            if let Some(v) = get_prop_flag(api, h, "mute") {
                state.lock().muted = v;
            }
        }
        5 => {
            if let Some(v) = get_prop_i64(api, h, "video-params/w") {
                state.lock().video_w = v;
            }
        }
        6 => {
            if let Some(v) = get_prop_i64(api, h, "video-params/h") {
                state.lock().video_h = v;
            }
        }
        7 => {
            if let Some(v) = get_prop_f64(api, h, "estimated-vf-fps")
                && v > 0.5
            {
                state.lock().fps = v;
            }
        }
        8 => {
            if let Some(v) = get_prop_f64(api, h, "demuxer-cache-duration") {
                let speed_cmd: Option<&str> = {
                    let mut st = state.lock();
                    st.cache_duration = v;
                    if !st.is_vod && st.has_video && !st.paused {
                        if v > 1.2 && !st.catchup_active {
                            st.catchup_active = true;
                            Some("1.06")
                        } else if v <= 0.45 && st.catchup_active {
                            st.catchup_active = false;
                            Some("1.0")
                        } else {
                            None
                        }
                    } else if st.catchup_active {
                        st.catchup_active = false;
                        Some("1.0")
                    } else {
                        None
                    }
                };
                if let Some(spd) = speed_cmd
                    && let (Ok(cn), Ok(cv)) = (CString::new("speed"), CString::new(spd))
                {
                    unsafe { (api.mpv_set_property_string)(h, cn.as_ptr(), cv.as_ptr()) };
                }
            }
        }
        9 | 10 => {
            let tracks = read_video_tracks(api, h);
            state.lock().tracks = tracks;
        }
        11 => {
            if let Some(v) = get_prop_f64(api, h, "container-fps")
                && v > 0.5
            {
                let mut st = state.lock();
                if st.fps <= 0.5 {
                    st.fps = v;
                }
            }
        }
        12 => {
            if let Some(v) = get_prop_f64(api, h, "video-params/fps")
                && v > 0.5
            {
                state.lock().fps = v;
            }
        }
        13 => {
            if let Some(v) = get_prop_f64(api, h, "time-pos") {
                state.lock().position_secs = v.max(0.0);
            }
        }
        14 => {
            if let Some(v) = get_prop_f64(api, h, "duration") {
                state.lock().duration_secs = v.max(0.0);
            }
        }
        15 => {
            if let Some(v) = get_prop_f64(api, h, "speed") {
                state.lock().speed = v;
            }
        }
        _ => {}
    }
}

fn load_libmpv_library() -> Result<Library> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(env_path) = std::env::var("CHZZK_LIBMPV_PATH") {
        candidates.push(PathBuf::from(env_path));
    }

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("libmpv-2.dll"));
    }

    candidates.push(PathBuf::from("libmpv-2.dll"));

    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(&local_app_data)
                .join("Programs")
                .join("Stream Tube")
                .join("libmpv-2.dll"),
        );
    }

    candidates.push(PathBuf::from(r"C:\Program Files\mpv\libmpv-2.dll"));

    for path in &candidates {
        if path.exists() {
            if let Ok(lib) = unsafe { Library::new(path) } {
                return Ok(lib);
            }
        }
    }

    // Fallback to OS DLL search path (PATH).
    unsafe { Library::new("libmpv-2.dll") }.map_err(|_| {
        anyhow!(
            "libmpv-2.dll을 찾을 수 없습니다. 실행 파일 옆이나 PATH, 또는 CHZZK_LIBMPV_PATH에 배치해 주세요."
        )
    })
}
