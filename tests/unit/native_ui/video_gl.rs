use super::*;

#[test]
#[ignore = "Requires libmpv, EGL/OpenGL and ffmpeg"]
fn embedded_video_renders_oriented_pixels_and_obeys_playback_controls() {
    unsafe {
        let egl = libloading::Library::new("libEGL.so.1").unwrap();
        let display = egl
            .get::<unsafe extern "C" fn(*mut c_void) -> *mut c_void>(b"eglGetDisplay\0")
            .unwrap()(ptr::null_mut());
        let initialize = egl
            .get::<unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int) -> c_int>(
                b"eglInitialize\0",
            )
            .unwrap();
        assert_ne!(initialize(display, ptr::null_mut(), ptr::null_mut()), 0);
        let choose = egl
            .get::<unsafe extern "C" fn(
                *mut c_void,
                *const c_int,
                *mut *mut c_void,
                c_int,
                *mut c_int,
            ) -> c_int>(b"eglChooseConfig\0")
            .unwrap();
        let mut config = ptr::null_mut();
        let mut count = 0;
        let attrs = [
            0x3033, 1, 0x3040, 8, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3038,
        ];
        assert_ne!(
            choose(display, attrs.as_ptr(), &mut config, 1, &mut count),
            0
        );
        assert_eq!(count, 1);
        let bind_api = egl
            .get::<unsafe extern "C" fn(c_int) -> c_int>(b"eglBindAPI\0")
            .unwrap();
        assert_ne!(bind_api(0x30A2), 0);
        let create_context =
            egl.get::<unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *const c_int,
            ) -> *mut c_void>(b"eglCreateContext\0")
                .unwrap();
        let gl_context = create_context(
            display,
            config,
            ptr::null_mut(),
            [0x3098, 3, 0x30FB, 3, 0x30FD, 1, 0x3038].as_ptr(),
        );
        assert!(!gl_context.is_null());
        let create_surface = egl
            .get::<unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_int) -> *mut c_void>(
                b"eglCreatePbufferSurface\0",
            )
            .unwrap();
        let surface = create_surface(display, config, [0x3057, 320, 0x3056, 180, 0x3038].as_ptr());
        assert!(!surface.is_null());
        let make_current = egl.get::<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> c_int>(b"eglMakeCurrent\0").unwrap();
        assert_ne!(make_current(display, surface, surface, gl_context), 0);
        let lookup = *egl
            .get::<unsafe extern "C" fn(*const c_char) -> *const c_void>(b"eglGetProcAddress\0")
            .unwrap();
        let get_proc: ProcAddress = Arc::new(move |name| lookup(name.as_ptr()));
        let gl = Arc::new(glow::Context::from_loader_function_cstr(|name| {
            get_proc(name)
        }));
        let core = Arc::new(Core::new().unwrap());
        let shared = Arc::new(Shared {
            state: Mutex::new(Snapshot::default()),
            context: egui::Context::default(),
        });
        let mut renderer = Renderer::new(core.clone(), get_proc, shared.clone()).unwrap();
        renderer.gl = Some(gl.clone());
        let directory = std::env::temp_dir().join(format!(
            "penguindb-video-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let path = directory.join("sample.mp4");
        let generated = std::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=blue:s=320x180:r=24,drawbox=x=0:y=0:w=320:h=90:color=red:t=fill",
                "-t",
                "4",
                "-c:v",
                "mpeg4",
                "-y",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(generated.success());
        let (sender, receiver) = mpsc::channel();
        let worker_shared = shared.clone();
        let worker = thread::spawn(move || control_loop(core, receiver, worker_shared));
        let live_url = std::env::var("PENGUINDB_TEST_VIDEO_URL")
            .ok()
            .map(|url| youtube_url(&url).unwrap());
        sender.send(Control::Volume(0.0)).unwrap();
        sender
            .send(Control::Load(
                live_url
                    .clone()
                    .unwrap_or_else(|| path.to_string_lossy().into_owned()),
            ))
            .unwrap();
        let viewport = egui::epaint::ViewportInPixels {
            left_px: 0,
            top_px: 0,
            from_bottom_px: 0,
            width_px: 320,
            height_px: 180,
        };
        gl.scissor(0, 0, 320, 180);
        let mut top = [0; 4];
        let mut bottom = [0; 4];
        let mut render_error = None;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < deadline {
            if let Err(error) = renderer.render(&gl, [320, 180], viewport, None) {
                render_error = Some(error);
                break;
            }
            gl.read_pixels(
                160,
                135,
                1,
                1,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut top)),
            );
            gl.read_pixels(
                160,
                45,
                1,
                1,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut bottom)),
            );
            if shared.state.lock().unwrap().position > 0.2
                && if live_url.is_some() {
                    top[..3].iter().chain(&bottom[..3]).any(|value| *value > 20)
                } else {
                    top[0] > 200 && bottom[2] > 200
                }
            {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(20));
        }
        sender.send(Control::Pause).unwrap();
        thread::sleep(std::time::Duration::from_millis(250));
        let paused = shared.state.lock().unwrap().paused;
        sender.send(Control::Seek(1.5)).unwrap();
        if live_url.is_none() {
            sender.send(Control::Volume(22.0)).unwrap();
        }
        for _ in 0..100 {
            renderer.render(&gl, [320, 180], viewport, None).unwrap();
            let state = shared.state.lock().unwrap();
            if state.position >= 1.4 && state.volume == if live_url.is_some() { 0.0 } else { 22.0 }
            {
                break;
            }
            drop(state);
            thread::sleep(std::time::Duration::from_millis(20));
        }
        let snapshot = shared.state.lock().unwrap().clone();
        gl.disable(glow::SCISSOR_TEST);
        gl.clear_color(0.0, 1.0, 0.0, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        gl.scissor(0, 0, 320, 180);
        renderer
            .render(
                &gl,
                [160, 90],
                egui::epaint::ViewportInPixels {
                    left_px: 40,
                    top_px: 70,
                    from_bottom_px: 20,
                    width_px: 160,
                    height_px: 90,
                },
                None,
            )
            .unwrap();
        let mut inside_top = [0; 4];
        let mut inside_bottom = [0; 4];
        for (y, pixel) in [(88, &mut inside_top), (42, &mut inside_bottom)] {
            gl.read_pixels(
                120,
                y,
                1,
                1,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(pixel)),
            );
        }
        let mut outside = [0; 4];
        gl.read_pixels(
            2,
            2,
            1,
            1,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut outside)),
        );
        sender
            .send(Control::Load(path.to_string_lossy().into_owned()))
            .unwrap();
        let mut resumed_after_switch = false;
        for _ in 0..150 {
            renderer.render(&gl, [320, 180], viewport, None).unwrap();
            let state = shared.state.lock().unwrap();
            if !state.paused
                && (3.9..4.1).contains(&state.duration)
                && (0.05..1.0).contains(&state.position)
            {
                resumed_after_switch = true;
                break;
            }
            drop(state);
            thread::sleep(std::time::Duration::from_millis(20));
        }
        drop(renderer);
        sender.send(Control::Shutdown).unwrap();
        worker.join().unwrap();
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
        make_current(display, ptr::null_mut(), ptr::null_mut(), ptr::null_mut());
        egl.get::<unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int>(b"eglDestroySurface\0")
            .unwrap()(display, surface);
        egl.get::<unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_int>(b"eglDestroyContext\0")
            .unwrap()(display, gl_context);
        egl.get::<unsafe extern "C" fn(*mut c_void) -> c_int>(b"eglTerminate\0")
            .unwrap()(display);
        assert!(render_error.is_none(), "{render_error:?}");
        assert!(snapshot.error.is_none(), "{:?}", snapshot.error);
        if live_url.is_none() {
            assert!(top[0] > 200 && top[2] < 30, "Top pixels: {top:?}");
            assert!(
                bottom[2] > 200 && bottom[0] < 30,
                "Bottom pixels: {bottom:?}"
            );
            assert!(
                inside_top[0] > 200 && inside_top[2] < 30,
                "Resized top pixels: {inside_top:?}"
            );
            assert!(
                inside_bottom[2] > 200 && inside_bottom[0] < 30,
                "Resized bottom pixels: {inside_bottom:?}"
            );
        } else {
            assert!(
                top[..3].iter().chain(&bottom[..3]).any(|value| *value > 20),
                "No decoded video pixels: {top:?}, {bottom:?}"
            );
        }
        assert!(
            outside[1] > 200 && outside[0] < 30 && outside[2] < 30,
            "Video painted outside its viewport: {outside:?}"
        );
        assert!(paused);
        assert!(
            resumed_after_switch,
            "A new video retained the old paused state"
        );
        assert!(snapshot.position >= 1.4, "Position: {}", snapshot.position);
        assert_eq!(snapshot.volume, if live_url.is_some() { 0.0 } else { 22.0 });
    }
}
