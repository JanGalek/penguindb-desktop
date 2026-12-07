use eframe::{egui, glow};
use glow::HasContext;
use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

type ProcAddress = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

#[derive(Clone)]
pub(super) struct Snapshot {
    pub loading: bool,
    pub paused: bool,
    pub ended: bool,
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    pub error: Option<String>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            loading: false,
            paused: false,
            ended: false,
            position: 0.0,
            duration: 0.0,
            volume: 100.0,
            error: None,
        }
    }
}

struct Shared {
    state: Mutex<Snapshot>,
    context: egui::Context,
}

impl Shared {
    fn change(&self, change: impl FnOnce(&mut Snapshot)) {
        change(&mut self.state.lock().expect("Video state lock poisoned"));
        self.context.request_repaint();
    }
}

enum Control {
    Load(String),
    Stop,
    Pause,
    Replay,
    Seek(f64),
    Volume(f64),
    Shutdown,
}

pub(super) struct Player {
    shared: Arc<Shared>,
    commands: Option<mpsc::Sender<Control>>,
    worker: Option<thread::JoinHandle<()>>,
    active: bool,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(Snapshot {
                    error: Some("Embedded playback requires an OpenGL app window.".into()),
                    ..Default::default()
                }),
                context: egui::Context::default(),
            }),
            commands: None,
            worker: None,
            active: false,
        }
    }
}

impl Player {
    pub(super) fn new(context: &eframe::CreationContext<'_>) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(Snapshot::default()),
            context: context.egui_ctx.clone(),
        });
        let initialized = context
            .get_proc_address
            .as_ref()
            .ok_or_else(|| "Embedded playback requires OpenGL.".to_string())
            .and_then(|get_proc| {
                let core = Arc::new(Core::new()?);
                let renderer = Renderer::new(core.clone(), get_proc.clone(), shared.clone())?;
                RENDERER.with(|slot| *slot.borrow_mut() = Some(renderer));
                Ok(core)
            });
        match initialized {
            Ok(core) => {
                let (commands, receiver) = mpsc::channel();
                let worker_shared = shared.clone();
                let worker = thread::spawn(move || control_loop(core, receiver, worker_shared));
                Self {
                    shared,
                    commands: Some(commands),
                    worker: Some(worker),
                    active: false,
                }
            }
            Err(error) => {
                shared.change(|state| state.error = Some(error));
                Self {
                    shared,
                    commands: None,
                    worker: None,
                    active: false,
                }
            }
        }
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        self.shared
            .state
            .lock()
            .expect("Video state lock poisoned")
            .clone()
    }

    pub(super) fn play(&mut self, url: &str) {
        match youtube_url(url) {
            Ok(url) => {
                if self.commands.is_some() {
                    self.active = true;
                    self.shared.change(|state| {
                        let volume = state.volume;
                        *state = Snapshot {
                            loading: true,
                            volume,
                            ..Default::default()
                        };
                    });
                    self.send(Control::Load(url));
                }
            }
            Err(error) => {
                self.stop();
                self.shared.change(|state| state.error = Some(error));
            }
        }
    }

    pub(super) fn stop(&mut self) {
        if self.active {
            self.send(Control::Stop);
            self.active = false;
        }
    }

    pub(super) fn pause(&mut self) {
        self.send(Control::Pause);
    }

    pub(super) fn replay(&mut self) {
        self.send(Control::Replay);
    }

    pub(super) fn seek(&mut self, seconds: f64) {
        if seconds.is_finite() && seconds >= 0.0 {
            self.send(Control::Seek(seconds));
        } else {
            self.shared
                .change(|state| state.error = Some("Invalid video seek position.".into()));
        }
    }

    pub(super) fn volume(&mut self, volume: f64) {
        if volume.is_finite() {
            self.send(Control::Volume(volume.clamp(0.0, 100.0)));
        } else {
            self.shared
                .change(|state| state.error = Some("Invalid video volume.".into()));
        }
    }

    fn send(&self, command: Control) {
        if self
            .commands
            .as_ref()
            .is_some_and(|sender| sender.send(command).is_err())
        {
            self.shared.change(|state| {
                state.loading = false;
                state.error = Some("The video playback worker stopped unexpectedly.".into());
            });
        }
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, bounds: egui::Vec2) {
        if self.snapshot().error.is_some() {
            self.stop();
        }
        let (rect, _) = ui.allocate_exact_size(bounds, egui::Sense::hover());
        ui.painter().rect_filled(rect, 0, egui::Color32::BLACK);
        if self.commands.is_some() && self.snapshot().error.is_none() {
            ui.painter().add(egui::PaintCallback {
                rect,
                callback: Arc::new(eframe::egui_glow::CallbackFn::new(|info, painter| {
                    RENDERER.with(|slot| {
                        if let Some(renderer) = slot.borrow_mut().as_mut() {
                            renderer.paint(info, painter);
                        }
                    });
                })),
            });
        }
    }

    pub(super) fn shutdown(&mut self) {
        // Free the renderer on its GL thread before the worker destroys the mpv core.
        RENDERER.with(|slot| slot.borrow_mut().take());
        if let Some(sender) = self.commands.take() {
            if sender.send(Control::Shutdown).is_err() {
                self.shared
                    .change(|state| state.error = Some("Video worker already stopped.".into()));
            }
        }
        if let Some(worker) = self.worker.take() {
            if worker.join().is_err() {
                self.shared
                    .change(|state| state.error = Some("Video worker panicked.".into()));
            }
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if self.worker.is_some() {
            self.shutdown();
        }
    }
}

pub(super) fn youtube_url(input: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(input).map_err(|error| format!("Invalid video URL: {error}"))?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some_and(|port| port != 443)
    {
        return Err("Only HTTPS YouTube videos can play in the gallery.".into());
    }
    let id = match url.host_str() {
        Some("youtube.com" | "www.youtube.com") if url.path() == "/watch" => url
            .query_pairs()
            .find(|(key, _)| key == "v")
            .map(|(_, value)| value.into_owned()),
        Some("youtu.be") => Some(url.path().trim_start_matches('/').to_string()),
        Some("youtube.com" | "www.youtube.com" | "www.youtube-nocookie.com") => {
            url.path().strip_prefix("/embed/").map(str::to_string)
        }
        _ => None,
    }
    .filter(|id| {
        id.len() == 11
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    })
    .ok_or_else(|| "This video is not a supported YouTube link.".to_string())?;
    Ok(format!("https://www.youtube.com/watch?v={id}"))
}

#[repr(C)]
struct Event {
    kind: c_int,
    error: c_int,
    userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct Property {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct Param {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct GlInit {
    get_proc: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    context: *mut c_void,
    extra_extensions: *const c_char,
}

#[repr(C)]
struct GlFbo {
    fbo: c_int,
    width: c_int,
    height: c_int,
    format: c_int,
}

struct Api {
    _library: libloading::Library,
    create: unsafe extern "C" fn() -> *mut c_void,
    initialize: unsafe extern "C" fn(*mut c_void) -> c_int,
    destroy: unsafe extern "C" fn(*mut c_void),
    option: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int,
    command: unsafe extern "C" fn(*mut c_void, *const *const c_char) -> c_int,
    observe: unsafe extern "C" fn(*mut c_void, u64, *const c_char, c_int) -> c_int,
    wait: unsafe extern "C" fn(*mut c_void, f64) -> *const Event,
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    render_create: unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut Param) -> c_int,
    render: unsafe extern "C" fn(*mut c_void, *mut Param) -> c_int,
    render_free: unsafe extern "C" fn(*mut c_void),
    render_callback:
        unsafe extern "C" fn(*mut c_void, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void),
}

impl Api {
    fn load() -> Result<Self, String> {
        // The library outlives every copied function pointer and every mpv resource.
        unsafe {
            let library = libloading::Library::new("libmpv.so.2")
                .or_else(|_| libloading::Library::new("libmpv.so.1"))
                .map_err(|error| format!("Cannot load libmpv: {error}. Install mpv-libs (Fedora) or libmpv2 (Debian/Ubuntu), plus yt-dlp, then restart the app."))?;
            macro_rules! symbol {
                ($name:literal) => {
                    *library
                        .get(concat!($name, "\0").as_bytes())
                        .map_err(|error| format!("Missing libmpv function {}: {error}", $name))?
                };
            }
            Ok(Self {
                create: symbol!("mpv_create"),
                initialize: symbol!("mpv_initialize"),
                destroy: symbol!("mpv_terminate_destroy"),
                option: symbol!("mpv_set_option_string"),
                command: symbol!("mpv_command"),
                observe: symbol!("mpv_observe_property"),
                wait: symbol!("mpv_wait_event"),
                error_string: symbol!("mpv_error_string"),
                render_create: symbol!("mpv_render_context_create"),
                render: symbol!("mpv_render_context_render"),
                render_free: symbol!("mpv_render_context_free"),
                render_callback: symbol!("mpv_render_context_set_update_callback"),
                _library: library,
            })
        }
    }

    fn check(&self, status: c_int) -> Result<(), String> {
        if status < 0 {
            Err(unsafe { CStr::from_ptr((self.error_string)(status)) }
                .to_string_lossy()
                .into_owned())
        } else {
            Ok(())
        }
    }
}

struct Core {
    api: Api,
    handle: *mut c_void,
}

// libmpv explicitly supports concurrent client API calls; GL resources are kept thread-local.
unsafe impl Send for Core {}
unsafe impl Sync for Core {}

impl Core {
    fn new() -> Result<Self, String> {
        let api = Api::load()?;
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("Cannot create the video player.".into());
        }
        let core = Self { api, handle };
        for (name, value) in [
            ("config", "no"),
            ("load-scripts", "no"),
            ("vo", "libmpv"),
            ("terminal", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("idle", "yes"),
            ("keep-open", "yes"),
            ("ytdl", "yes"),
            ("script-opts", "ytdl_hook-ytdl_path=yt-dlp"),
            (
                "ytdl-format",
                "bestvideo[height<=1080]+bestaudio/best[height<=1080]",
            ),
            ("video-timing-offset", "0"),
            ("hwdec", "vaapi-copy"),
            // Copy decoding needs no GL interop; libmpv otherwise probes CUDA at renderer creation.
            ("gpu-hwdec-interop", "no"),
        ] {
            let name = CString::new(name).expect("Static option name");
            let value = CString::new(value).expect("Static option value");
            core.api
                .check(unsafe { (core.api.option)(handle, name.as_ptr(), value.as_ptr()) })?;
        }
        core.api.check(unsafe { (core.api.initialize)(handle) })?;
        for (id, name, format) in [
            (1, "time-pos", 5),
            (2, "duration", 5),
            (3, "pause", 3),
            (4, "volume", 5),
            (5, "eof-reached", 3),
        ] {
            let name = CString::new(name).expect("Static property name");
            core.api
                .check(unsafe { (core.api.observe)(handle, id, name.as_ptr(), format) })?;
        }
        Ok(core)
    }

    fn command(&self, args: &[&str]) -> Result<(), String> {
        let strings = args
            .iter()
            .map(|arg| CString::new(*arg))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        let mut pointers: Vec<_> = strings.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(ptr::null());
        self.api
            .check(unsafe { (self.api.command)(self.handle, pointers.as_ptr()) })
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        unsafe { (self.api.destroy)(self.handle) };
    }
}

fn control_loop(core: Arc<Core>, receiver: mpsc::Receiver<Control>, shared: Arc<Shared>) {
    loop {
        loop {
            let command = match receiver.try_recv() {
                Ok(command) => command,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            };
            let result = match command {
                Control::Load(url) => core
                    .command(&["loadfile", &url, "replace"])
                    .and_then(|()| core.command(&["set", "pause", "no"])),
                Control::Stop => core.command(&["stop"]),
                Control::Pause => core.command(&["cycle", "pause"]),
                Control::Replay => core
                    .command(&["seek", "0", "absolute+exact"])
                    .and_then(|()| core.command(&["set", "pause", "no"])),
                Control::Seek(seconds) => {
                    core.command(&["seek", &seconds.to_string(), "absolute+exact"])
                }
                Control::Volume(value) => core.command(&["set", "volume", &value.to_string()]),
                Control::Shutdown => return,
            };
            if let Err(error) = result {
                shared.change(|state| {
                    state.loading = false;
                    state.error = Some(error);
                });
            }
        }
        // Event data remains valid until the next mpv_wait_event call on this handle.
        let event = unsafe { &*(core.api.wait)(core.handle, 0.1) };
        match event.kind {
            6 => shared.change(|state| {
                state.loading = true;
                state.ended = false;
                state.error = None;
            }),
            8 => shared.change(|state| state.loading = false),
            7 if !event.data.is_null() => {
                let end = unsafe { &*event.data.cast::<EndFile>() };
                if end.reason == 4 {
                    let error = core
                        .api
                        .check(end.error)
                        .err()
                        .unwrap_or_else(|| "Video playback failed.".into());
                    shared.change(|state| {
                        state.loading = false;
                        state.error = Some(error);
                    });
                }
            }
            22 if !event.data.is_null() => {
                let property = unsafe { &*event.data.cast::<Property>() };
                if property.data.is_null() {
                    continue;
                }
                shared.change(|state| match (event.userdata, property.format) {
                    (1, 5) => state.position = unsafe { *property.data.cast::<f64>() },
                    (2, 5) => state.duration = unsafe { *property.data.cast::<f64>() },
                    (3, 3) => state.paused = unsafe { *property.data.cast::<c_int>() } != 0,
                    (4, 5) => state.volume = unsafe { *property.data.cast::<f64>() },
                    (5, 3) => state.ended = unsafe { *property.data.cast::<c_int>() } != 0,
                    _ => {}
                });
            }
            _ => {}
        }
    }
}

thread_local! {
    static RENDERER: RefCell<Option<Renderer>> = const { RefCell::new(None) };
}

struct Renderer {
    core: Arc<Core>,
    handle: *mut c_void,
    shared: Arc<Shared>,
    _lookup: Box<ProcAddress>,
    framebuffer: Option<glow::NativeFramebuffer>,
    texture: Option<glow::NativeTexture>,
    size: [i32; 2],
    gl: Option<Arc<glow::Context>>,
}

unsafe extern "C" fn get_proc(context: *mut c_void, name: *const c_char) -> *mut c_void {
    let lookup = unsafe { &*context.cast::<ProcAddress>() };
    lookup(unsafe { CStr::from_ptr(name) }).cast_mut()
}

unsafe extern "C" fn repaint(context: *mut c_void) {
    let shared = unsafe { &*context.cast::<Shared>() };
    shared.context.request_repaint();
}

impl Renderer {
    fn new(core: Arc<Core>, lookup: ProcAddress, shared: Arc<Shared>) -> Result<Self, String> {
        let lookup = Box::new(lookup);
        let mut init = GlInit {
            get_proc,
            context: (&*lookup as *const ProcAddress).cast_mut().cast(),
            extra_extensions: ptr::null(),
        };
        let mut params = [
            Param {
                kind: 1,
                data: c"opengl".as_ptr().cast_mut().cast(),
            },
            Param {
                kind: 2,
                data: (&mut init as *mut GlInit).cast(),
            },
            Param {
                kind: 0,
                data: ptr::null_mut(),
            },
        ];
        let mut handle = ptr::null_mut();
        core.api.check(unsafe {
            (core.api.render_create)(&mut handle, core.handle, params.as_mut_ptr())
        })?;
        unsafe {
            (core.api.render_callback)(
                handle,
                Some(repaint),
                Arc::as_ptr(&shared).cast_mut().cast(),
            )
        };
        Ok(Self {
            core,
            handle,
            shared,
            _lookup: lookup,
            framebuffer: None,
            texture: None,
            size: [0, 0],
            gl: None,
        })
    }

    fn paint(&mut self, info: egui::PaintCallbackInfo, painter: &eframe::egui_glow::Painter) {
        let viewport = info.viewport_in_pixels();
        let size = [viewport.width_px, viewport.height_px];
        if size[0] <= 0 || size[1] <= 0 {
            return;
        }
        let gl = painter.gl();
        self.gl = Some(gl.clone());
        let result = unsafe { self.render(gl, size, viewport, painter.intermediate_fbo()) };
        if let Err(error) = result {
            self.shared.change(|state| {
                state.loading = false;
                state.error = Some(error);
            });
        }
    }

    unsafe fn render(
        &mut self,
        gl: &glow::Context,
        size: [i32; 2],
        viewport: egui::epaint::ViewportInPixels,
        target: Option<glow::NativeFramebuffer>,
    ) -> Result<(), String> {
        let mut scissor = [0; 4];
        gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor);
        gl.disable(glow::SCISSOR_TEST);
        let result = (|| {
            if self.size != size {
                if let Some(texture) = self.texture.take() {
                    gl.delete_texture(texture);
                }
                if let Some(framebuffer) = self.framebuffer.take() {
                    gl.delete_framebuffer(framebuffer);
                }
                self.texture = Some(gl.create_texture()?);
                self.framebuffer = Some(gl.create_framebuffer()?);
                gl.bind_texture(glow::TEXTURE_2D, self.texture);
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    size[0],
                    size[1],
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                gl.bind_framebuffer(glow::FRAMEBUFFER, self.framebuffer);
                gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    self.texture,
                    0,
                );
                if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                    return Err("Cannot create the embedded video framebuffer.".into());
                }
                self.size = size;
            }
            let mut fbo = GlFbo {
                fbo: self
                    .framebuffer
                    .expect("Allocated video framebuffer")
                    .0
                    .get() as i32,
                width: size[0],
                height: size[1],
                format: glow::RGBA8 as i32,
            };
            let mut flip: c_int = 1;
            let mut block: c_int = 0;
            let mut params = [
                Param {
                    kind: 3,
                    data: (&mut fbo as *mut GlFbo).cast(),
                },
                Param {
                    kind: 4,
                    data: (&mut flip as *mut c_int).cast(),
                },
                Param {
                    kind: 12,
                    data: (&mut block as *mut c_int).cast(),
                },
                Param {
                    kind: 0,
                    data: ptr::null_mut(),
                },
            ];
            self.core
                .api
                .check((self.core.api.render)(self.handle, params.as_mut_ptr()))?;
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, self.framebuffer);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, target);
            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(scissor[0], scissor[1], scissor[2], scissor[3]);
            gl.blit_framebuffer(
                0,
                0,
                size[0],
                size[1],
                viewport.left_px,
                viewport.from_bottom_px,
                viewport.left_px + size[0],
                viewport.from_bottom_px + size[1],
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            Ok(())
        })();
        gl.bind_framebuffer(glow::FRAMEBUFFER, target);
        gl.enable(glow::SCISSOR_TEST);
        gl.scissor(scissor[0], scissor[1], scissor[2], scissor[3]);
        result
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            (self.core.api.render_callback)(self.handle, None, ptr::null_mut());
            (self.core.api.render_free)(self.handle);
            if let Some(gl) = &self.gl {
                if let Some(texture) = self.texture.take() {
                    gl.delete_texture(texture);
                }
                if let Some(framebuffer) = self.framebuffer.take() {
                    gl.delete_framebuffer(framebuffer);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/native_ui/video.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/unit/native_ui/video_gl.rs"]
mod gl_tests;
