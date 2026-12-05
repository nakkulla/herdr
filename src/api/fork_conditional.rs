//! The private window protocol never enters the published request schema.
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use interprocess::TryClone;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::ipc::{local_stream_peer_closed, LocalStream};

pub(crate) type Sender = tokio::sync::mpsc::UnboundedSender<Message>;
pub(crate) type Receiver = tokio::sync::mpsc::UnboundedReceiver<Message>;

pub(crate) enum Message {
    Call {
        op: String,
        params: Value,
        connection: Option<Arc<LeaseConnection>>,
        reply: mpsc::Sender<Value>,
    },
    Release(String),
}

pub(crate) struct LeaseConnection {
    peer: Mutex<LocalStream>,
    shell: OnceLock<(u32, u64)>,
    deadline: Instant,
    released: AtomicBool,
}

impl LeaseConnection {
    pub(crate) fn new(peer: LocalStream, ttl: Duration) -> Self {
        Self {
            peer: Mutex::new(peer),
            shell: OnceLock::new(),
            deadline: Instant::now() + ttl,
            released: AtomicBool::new(false),
        }
    }

    pub(crate) fn bind_shell(&self, shell: (u32, u64)) -> bool {
        self.shell.set(shell).is_ok() && self.live()
    }

    pub(crate) fn live(&self) -> bool {
        let live = !self.released.load(Ordering::Acquire)
            && Instant::now() < self.deadline
            && self.shell.get().is_none_or(|&(pid, start)| {
                crate::platform::foreground_process_group_id(pid) == Some(pid)
                    && crate::platform::process_start_token(pid) == Some(start)
            })
            && self.peer.lock().ok().is_some_and(|mut peer| {
                local_stream_peer_closed(&mut peer).is_ok_and(|closed| !closed)
            });
        if !live {
            self.release();
        }
        live
    }

    pub(crate) fn release(&self) {
        self.released.store(true, Ordering::Release);
    }
}

pub(crate) async fn receive(server: &mut Option<super::ServerHandle>) -> Message {
    if let Some(rx) = server.as_mut().and_then(|s| s.fork_rx.as_mut()) {
        if let Some(msg) = rx.recv().await {
            return msg;
        }
    }
    std::future::pending().await
}

#[derive(Deserialize)]
struct Envelope {
    id: String,
    method: String,
    #[serde(default)]
    params: Value,
}

pub(super) fn handle(
    line: &str,
    stream: &mut LocalStream,
    tx: &Sender,
    running: &AtomicBool,
) -> io::Result<bool> {
    let Ok(request) = serde_json::from_str::<Envelope>(line) else {
        return Ok(false);
    };
    let Some(op) = request.method.strip_prefix("fork.window.") else {
        return Ok(false);
    };
    let connection = if op == "lease" {
        let ttl = request
            .params
            .get("ttl_ms")
            .map_or(Some(30_000), Value::as_u64);
        let Some(ttl) = ttl.filter(|n| (1..=60_000).contains(n)) else {
            writeln!(
                stream,
                "{}",
                json!({"id":request.id,"result":{"code":"invalid"}})
            )?;
            return Ok(true);
        };
        Some(Arc::new(LeaseConnection::new(
            stream.try_clone()?,
            Duration::from_millis(ttl),
        )))
    } else {
        None
    };
    let (reply, rx) = mpsc::channel();
    tx.send(Message::Call {
        op: op.into(),
        params: request.params,
        connection: connection.clone(),
        reply,
    })
    .map_err(|_| io::Error::other("window service stopped"))?;
    let result = rx
        .recv_timeout(super::server::APP_RESPONSE_TIMEOUT)
        .map_err(|_| io::Error::other("window outcome unknown"))?;
    let lease = result.get("lease_id").and_then(Value::as_str);
    let written = writeln!(stream, "{}", json!({"id":request.id,"result":result}));
    if let (Some(connection), Some(id)) = (connection, lease) {
        while written.is_ok() && running.load(Ordering::Acquire) && connection.live() {
            std::thread::sleep(Duration::from_millis(25));
        }
        connection.release();
        let _ = tx.send(Message::Release(id.into()));
    }
    written.map(|()| true)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixStream;

    fn request(
        method: &str,
        params: Value,
        fork: Option<Sender>,
    ) -> std::thread::JoinHandle<Value> {
        let method = method.to_owned();
        std::thread::spawn(move || {
            let (mut client, server) = UnixStream::pair().unwrap();
            writeln!(
                client,
                "{}",
                json!({"method":method,"id":"rpc","params":params})
            )
            .unwrap();
            let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
            crate::api::server::handle_connection_with_stop(
                LocalStream::UdSocket(server.into()),
                &tx,
                &Default::default(),
                &Arc::new(AtomicBool::new(true)),
                None,
                Some((&Default::default(), fork.as_ref())),
                None,
            )
            .unwrap();
            let mut line = String::new();
            BufReader::new(client).read_line(&mut line).unwrap();
            serde_json::from_str(&line).unwrap()
        })
    }

    #[tokio::test]
    async fn default_socket_and_concurrent_ticket_consumption() {
        use crate::app::{App, AppPolicy, WindowActions};
        use crate::terminal::TerminalRuntime;

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(
            request("fork.window.capabilities", json!({}), None)
                .join()
                .unwrap()["error"]["code"],
            "invalid_request"
        );
        assert_eq!(
            request("ping", json!({}), None).join().unwrap(),
            request("ping", json!({}), Some(tx.clone())).join().unwrap()
        );
        let (_, api_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App::new(
            &Default::default(),
            AppPolicy::TEST,
            None,
            api_rx,
            Default::default(),
        );
        let ws = crate::workspace::Workspace::test_new("target");
        let pane = ws.tabs[0].root_pane;
        let terminal = ws.terminal_id(pane).unwrap().clone();
        app.state.workspaces = vec![ws];
        app.state.ensure_test_terminals();
        let (runtime, mut bytes) = TerminalRuntime::test_with_channel(24, 10);
        app.terminal_runtimes.insert(terminal, runtime);
        let pane_id = app.public_pane_id(0, pane).unwrap();
        let mut windows = WindowActions::new("socket-test");
        let caps = request("fork.window.capabilities", json!({}), Some(tx.clone()));
        windows.dispatch(&mut app, rx.recv().await.unwrap(), false);
        assert!(caps.join().unwrap()["result"]["operations"]
            .as_array()
            .unwrap()
            .contains(&json!("focus")));
        let read = request(
            "fork.window.read",
            json!({"action":"focus","pane_id":pane_id}),
            Some(tx.clone()),
        );
        windows.dispatch(&mut app, rx.recv().await.unwrap(), false);
        let ticket = read.join().unwrap()["result"]["ticket"].clone();
        let args = json!({"ticket":ticket,"pane_id":pane_id});
        let first = request("fork.window.focus", args.clone(), Some(tx.clone()));
        let second = request("fork.window.focus", args, Some(tx));
        for _ in 0..2 {
            windows.dispatch(&mut app, rx.recv().await.unwrap(), false);
        }
        let mut codes = [first, second].map(|w| {
            w.join().unwrap()["result"]["code"]
                .as_str()
                .unwrap()
                .to_owned()
        });
        codes.sort();
        assert_eq!(codes, ["applied", "state_changed"]);
        assert!(matches!(
            bytes.try_recv(),
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
        ));
    }
}
