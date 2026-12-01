//! Fork-only (see FORK.md): reattach after a live server handoff.
//!
//! During `server.live_handoff` the old server tells every attached client to
//! go away with [`HANDOFF_SHUTDOWN_REASON`] and a replacement server takes over
//! the same socket paths. Upstream's client treats that as an error and exits,
//! so the user has to run `herdr` again. Here the client instead waits until a
//! different server owns its client socket and re-executes the same command,
//! which also moves the client onto the newly installed binary.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use super::ClientError;
use crate::ipc::{connect_local_stream, socket_file_identity, SocketFileIdentity};

/// The reason string the server sends in `disconnect_all_clients_for_handoff`.
pub(super) const HANDOFF_SHUTDOWN_REASON: &str =
    "live update in progress; reconnect after handoff completes";

const WAIT_LIMIT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// The socket the client connected to at startup, so a reattach can tell the
/// replacement server's socket from the old one.
pub(super) struct ReattachOrigin {
    identity: Option<SocketFileIdentity>,
}

pub(super) fn origin(socket_path: &Path) -> ReattachOrigin {
    ReattachOrigin {
        identity: socket_file_identity(socket_path).ok(),
    }
}

/// True only for the shutdown a live handoff sends to a local client.
pub(super) fn is_handoff_shutdown(err: &ClientError) -> bool {
    matches!(
        err,
        ClientError::ServerShutdown { reason: Some(reason) } if reason == HANDOFF_SHUTDOWN_REASON
    )
}

/// After a handoff shutdown, wait for the replacement server and re-execute
/// this command. Returns only when that is not possible; the caller then exits
/// as upstream does.
pub(super) fn reattach_after_handoff(
    err: &ClientError,
    socket_path: &Path,
    origin: &ReattachOrigin,
) {
    if !is_handoff_shutdown(err) {
        return;
    }
    eprintln!("herdr: waiting for the replacement server to reattach...");
    if let Err(error) = wait_for_replacement(socket_path, origin) {
        eprintln!("herdr: cannot reattach after the server handoff: {error}");
        return;
    }
    let error = exec_same_command();
    eprintln!("herdr: cannot restart the client after the server handoff: {error}");
}

fn wait_for_replacement(socket_path: &Path, origin: &ReattachOrigin) -> io::Result<()> {
    let deadline = Instant::now() + WAIT_LIMIT;
    loop {
        if replacement_ready(socket_path, origin) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "no server took over {} within {}s",
                    socket_path.display(),
                    WAIT_LIMIT.as_secs()
                ),
            ));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn replacement_ready(socket_path: &Path, origin: &ReattachOrigin) -> bool {
    let Ok(identity) = socket_file_identity(socket_path) else {
        return false;
    };
    // The old server removes its socket files before the replacement binds new
    // ones; a rolled-back handoff rebinds them too. Either way a new file means
    // a server is ready to take this client again.
    if origin.identity.as_ref() == Some(&identity) {
        return false;
    }
    connect_local_stream(socket_path).is_ok()
}

#[cfg(unix)]
fn exec_same_command() -> io::Error {
    use std::os::unix::process::CommandExt;

    let mut args = std::env::args_os();
    let Some(program) = args.next() else {
        return io::Error::other("the client has no argv[0]");
    };
    // `exec` resolves a bare program name through PATH, so the reattached
    // client runs the newly installed binary.
    std::process::Command::new(program).args(args).exec()
}

#[cfg(not(unix))]
fn exec_same_command() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "reattach after a live handoff is supported on Unix only",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_handoff_reason_reattaches() {
        assert!(is_handoff_shutdown(&ClientError::ServerShutdown {
            reason: Some(HANDOFF_SHUTDOWN_REASON.to_owned()),
        }));
        for reason in [
            Some("detached".to_owned()),
            Some("server stopped".to_owned()),
            None,
        ] {
            assert!(!is_handoff_shutdown(&ClientError::ServerShutdown {
                reason
            }));
        }
        assert!(!is_handoff_shutdown(&ClientError::ConnectionLost(
            io::Error::other("gone")
        )));
    }

    #[test]
    fn the_server_still_sends_this_reason() {
        // Catches an upstream rewording when a release is merged into the fork.
        let server = include_str!("../server/headless.rs");
        assert!(
            server.contains(HANDOFF_SHUTDOWN_REASON),
            "src/server/headless.rs no longer sends the handoff reason this module matches"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_or_unchanged_socket_is_not_a_replacement() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        // Short name: macOS caps a socket path at 104 bytes and TMPDIR is long.
        let dir = std::env::temp_dir().join(format!("hfr-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hc.sock");
        let missing = origin(&path);
        assert!(!replacement_ready(&path, &missing));

        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let same = origin(&path);
        assert!(!replacement_ready(&path, &same));
        assert!(replacement_ready(&path, &missing));

        drop(listener);
        std::fs::remove_file(&path).unwrap();
        let replacement = std::os::unix::net::UnixListener::bind(&path).unwrap();
        assert!(replacement_ready(&path, &same));

        drop(replacement);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
