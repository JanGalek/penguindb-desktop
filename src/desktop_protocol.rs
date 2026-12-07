//! Strict deep links and per-user single-instance delivery.
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MAX_LINK: usize = 512;

pub fn parse_link(link: &str) -> Result<String, String> {
    if link.len() > MAX_LINK {
        return Err("Desktop link is too long".into());
    }
    let encoded = link
        .strip_prefix("penguindb://game/")
        .ok_or("Invalid desktop link")?;
    let bytes = encoded.as_bytes();
    let mut decoded = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Invalid percent encoding".into());
            }
            let hex = |b: u8| (b as char).to_digit(16).map(|x| x as u8);
            decoded.push(
                hex(bytes[i + 1])
                    .zip(hex(bytes[i + 2]))
                    .map(|(a, b)| a * 16 + b)
                    .ok_or("Invalid percent encoding")?,
            );
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    if decoded.is_empty()
        || decoded.len() > 200
        || !decoded
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
    {
        return Err("Invalid game slug".into());
    }
    String::from_utf8(decoded).map_err(|_| "Invalid game slug".into())
}

pub struct DesktopLinkSession {
    pub receiver: mpsc::Receiver<String>,
    repaint: Arc<Mutex<Option<eframe::egui::Context>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    socket: PathBuf,
    _lock: fs::File,
}
impl DesktopLinkSession {
    pub fn attach_repaint(&self, context: &eframe::egui::Context) {
        *self.repaint.lock().unwrap() = Some(context.clone());
        context.request_repaint();
    }
}
impl Drop for DesktopLinkSession {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = fs::remove_file(&self.socket);
    }
}

fn private_dir() -> Result<PathBuf, String> {
    let base = match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(path) => PathBuf::from(path),
        None => {
            let path = crate::launchers::config_home();
            fs::create_dir_all(&path)
                .map_err(|e| format!("Cannot create config directory: {e}"))?;
            path
        }
    };
    let dir = base.join("penguindb-desktop-ipc");
    match fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => {
            return Err(format!(
                "Cannot create IPC directory {}: {e}",
                dir.display()
            ))
        }
    }
    let meta = fs::symlink_metadata(&dir).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
        return Err("Unsafe IPC directory ownership or permissions".into());
    }
    Ok(dir)
}

pub fn start<I, S>(args: I) -> Result<Option<DesktopLinkSession>, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut args = args.into_iter().map(Into::into);
    let _program = args.next();
    let link = args.next();
    if args.next().is_some() {
        return Err("Expected at most one desktop link".into());
    }
    let slug = link.as_deref().map(parse_link).transpose()?;
    let dir = private_dir()?;
    start_in(dir, link, slug)
}

fn start_in(
    dir: PathBuf,
    link: Option<String>,
    slug: Option<String>,
) -> Result<Option<DesktopLinkSession>, String> {
    let socket = dir.join("instance.sock");
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(dir.join("instance.lock"))
        .map_err(|e| format!("Cannot open IPC lock: {e}"))?;
    let meta = lock.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
        return Err("Unsafe IPC lock".into());
    }
    use std::os::fd::AsRawFd;
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::WouldBlock {
            return Err(format!("Cannot lock IPC directory: {error}"));
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut stream = loop {
            match UnixStream::connect(&socket) {
                Ok(stream) => break stream,
                Err(error) if Instant::now() < deadline => {
                    let _ = error;
                    thread::sleep(Duration::from_millis(25));
                }
                Err(error) => return Err(format!("Cannot contact running PenguinDB: {error}")),
            }
        };
        stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .map_err(|e| e.to_string())?;
        let message = link.unwrap_or_default();
        stream
            .write_all(message.as_bytes())
            .and_then(|_| stream.shutdown(std::net::Shutdown::Write))
            .map_err(|e| e.to_string())?;
        let mut response = [0; 1];
        stream
            .read_exact(&mut response)
            .map_err(|e| format!("Cannot confirm desktop link delivery: {e}"))?;
        return if response[0] == 1 {
            Ok(None)
        } else {
            Err("Desktop link rejected".into())
        };
    }
    if socket.exists() {
        fs::remove_file(&socket).map_err(|e| format!("Cannot remove stale IPC socket: {e}"))?;
    }
    let listener =
        UnixListener::bind(&socket).map_err(|e| format!("Cannot listen for desktop links: {e}"))?;
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let (sender, receiver) = mpsc::channel();
    if let Some(slug) = slug {
        sender.send(slug).map_err(|e| e.to_string())?;
    }
    let repaint = Arc::new(Mutex::new(None::<eframe::egui::Context>));
    let stop = Arc::new(AtomicBool::new(false));
    let (repaint_thread, stop_thread) = (repaint.clone(), stop.clone());
    let thread = thread::spawn(move || {
        while !stop_thread.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                    let mut data = Vec::new();
                    let read = (&mut stream)
                        .take((MAX_LINK + 1) as u64)
                        .read_to_end(&mut data);
                    let valid = read.is_ok()
                        && data.len() <= MAX_LINK
                        && (data.is_empty()
                            || std::str::from_utf8(&data)
                                .ok()
                                .and_then(|s| parse_link(s).ok())
                                .is_some_and(|s| sender.send(s).is_ok()));
                    if valid {
                        if let Ok(context) = repaint_thread.lock() {
                            if let Some(context) = context.as_ref() {
                                context.request_repaint();
                            }
                        }
                    }
                    let _ = stream.write_all(&[u8::from(valid)]);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50))
                }
                Err(_) => break,
            }
        }
    });
    Ok(Some(DesktopLinkSession {
        receiver,
        repaint,
        stop,
        thread: Some(thread),
        socket,
        _lock: lock,
    }))
}

#[cfg(test)]
#[path = "../tests/unit/desktop_protocol.rs"]
mod tests;
