use super::*;
#[test]
fn strict_links() {
    assert_eq!(
        parse_link("penguindb://game/doom%2Deternal").unwrap(),
        "doom-eternal"
    );
    for link in [
        "penguindb://game/",
        "penguindb://game/foo/bar",
        "penguindb://game/foo?x=y",
        "penguindb://game/foo#x",
        "penguindb://game/%2fetc",
        "penguindb://game/%252f",
        "penguindb://user@game/foo",
        "penguindb://game/..",
        "penguindb://game/a%00",
        "penguindb://game/%zz",
    ] {
        assert!(parse_link(link).is_err(), "{link}");
    }
}

#[test]
fn forwards_to_one_instance_and_cleans_up_socket() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("desktop-ipc-test-{}", std::process::id()));
    fs::create_dir_all(&path).unwrap();
    let session = start_in(
        path.clone(),
        Some("penguindb://game/first".into()),
        Some("first".into()),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        session
            .receiver
            .recv_timeout(Duration::from_secs(2))
            .unwrap(),
        "first"
    );
    let link = "penguindb://game/second".to_string();
    assert!(start_in(
        path.clone(),
        Some(link.clone()),
        Some(parse_link(&link).unwrap())
    )
    .unwrap()
    .is_none());
    assert_eq!(
        session
            .receiver
            .recv_timeout(Duration::from_secs(2))
            .unwrap(),
        "second"
    );
    let mut stream = UnixStream::connect(path.join("instance.sock")).unwrap();
    stream.write_all(b"penguindb://game/%2fetc").unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut response = [1];
    stream.read_exact(&mut response).unwrap();
    assert_eq!(response, [0]);
    drop(session);
    assert!(!path.join("instance.sock").exists());
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn ipc_subprocess_helper() {
    let Ok(role) = std::env::var("PENGUINDB_TEST_IPC_ROLE") else {
        return;
    };
    let runtime = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
    if role == "listener" {
        let session = start(["penguindb", "penguindb://game/initial"])
            .unwrap()
            .unwrap();
        assert_eq!(
            session
                .receiver
                .recv_timeout(Duration::from_secs(2))
                .unwrap(),
            "initial"
        );
        fs::write(runtime.join("ready"), "ready").unwrap();
        assert_eq!(
            session
                .receiver
                .recv_timeout(Duration::from_secs(8))
                .unwrap(),
            "forwarded"
        );
        drop(session);
        assert!(!runtime.join("penguindb-desktop-ipc/instance.sock").exists());
    } else {
        assert!(start(["penguindb", "penguindb://game/forwarded"])
            .unwrap()
            .is_none());
    }
}

#[test]
fn real_start_forwards_between_processes_and_removes_socket() {
    use std::process::{Child, Command, Stdio};
    use std::time::Instant;
    struct Guard(Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            if self.0.try_wait().ok().flatten().is_none() {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
    }
    fn wait(child: &mut Child, timeout: Duration) -> std::process::ExitStatus {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "IPC child timed out");
            thread::sleep(Duration::from_millis(20));
        }
    }
    let runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("ipc-{}", std::process::id()));
    fs::create_dir_all(&runtime).unwrap();
    let spawn = |role: &str| {
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "desktop_protocol::tests::ipc_subprocess_helper",
                "--nocapture",
            ])
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("PENGUINDB_TEST_IPC_ROLE", role)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap()
    };
    let mut listener = Guard(spawn("listener"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !runtime.join("ready").exists() {
        assert!(
            listener.0.try_wait().unwrap().is_none(),
            "IPC listener exited early"
        );
        assert!(
            Instant::now() < deadline,
            "IPC listener did not become ready"
        );
        thread::sleep(Duration::from_millis(20));
    }
    let mut forwarder = Guard(spawn("forwarder"));
    assert!(wait(&mut forwarder.0, Duration::from_secs(5)).success());
    assert!(wait(&mut listener.0, Duration::from_secs(5)).success());
    assert!(!runtime.join("penguindb-desktop-ipc/instance.sock").exists());
    fs::remove_dir_all(runtime).unwrap();
}
