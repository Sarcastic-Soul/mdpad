//! One running mdpad per user. A second `mdpad file.md` hands its files to
//! the running one through a Unix socket and exits, so files open as tabs in
//! the existing window instead of starting another process.

use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

use futures::channel::mpsc::{UnboundedReceiver, unbounded};

fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    // The runtime folder is per user; the temp folder is shared, so add the user.
    let user = std::env::var("USER").unwrap_or_default();
    dir.join(format!("mdpad-{user}.sock"))
}

/// Send the paths to a running mdpad. Returns false when none is running.
pub fn forward(paths: &[PathBuf]) -> bool {
    let Ok(mut stream) = UnixStream::connect(socket_path()) else {
        return false;
    };
    let mut message = Vec::new();
    for path in paths {
        message.extend_from_slice(path.as_os_str().as_bytes());
        message.push(0);
    }
    stream.write_all(&message).is_ok() && stream.shutdown(std::net::Shutdown::Write).is_ok()
}

/// Become the running mdpad: listen for paths sent by later launches. Each
/// message is a list of paths (empty for a plain `mdpad`).
pub fn listen() -> Option<UnboundedReceiver<Vec<PathBuf>>> {
    let path = socket_path();
    // Nobody answered `forward`, so a socket file left here is stale.
    _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("mdpad: single instance disabled: {err}");
            return None;
        }
    };
    let (sender, receiver) = unbounded();
    std::thread::Builder::new()
        .name("mdpad-instance".into())
        .spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut message = Vec::new();
                if stream.read_to_end(&mut message).is_err() {
                    continue;
                }
                let paths = message
                    .split(|byte| *byte == 0)
                    .filter(|part| !part.is_empty())
                    .map(|part| PathBuf::from(std::ffi::OsStr::from_bytes(part)))
                    .collect();
                if sender.unbounded_send(paths).is_err() {
                    break;
                }
            }
        })
        .ok()?;
    Some(receiver)
}

/// Remove the socket when the app exits.
pub fn cleanup() {
    _ = std::fs::remove_file(socket_path());
}
