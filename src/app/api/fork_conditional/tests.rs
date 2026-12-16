use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use super::*;
use crate::config::{Config, ShellModeConfig};
use crate::protocol::ClientPaneInputEvent;
use crate::workspace::Workspace;
use bytes::Bytes;

struct Session {
    app: App,
    windows: WindowActions,
    pane: String,
    terminal: TerminalId,
}

impl Session {
    fn new() -> Self {
        let (_, rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App::new(
            &Config::default(),
            crate::app::AppPolicy::TEST,
            None,
            rx,
            Default::default(),
        );
        app.state.default_shell = "/bin/sh".into();
        app.state.shell_mode = ShellModeConfig::NonLogin;
        let wi = app
            .create_workspace_with_launch_env(
                std::env::temp_dir(),
                true,
                vec![
                    ("ENV".into(), "/dev/null".into()),
                    ("PS1".into(), "starting> ".into()),
                ],
            )
            .unwrap();
        let root = app.state.workspaces[wi].tabs[0].root_pane;
        let terminal = app.state.terminal_id_for_pane(wi, root).unwrap();
        let pane = app.public_pane_id(wi, root).unwrap();
        let s = Self {
            app,
            windows: WindowActions::new("run-a"),
            pane,
            terminal,
        };
        Self::prepare_shell(s.runtime());
        s
    }

    fn with_direct_cat() -> Self {
        let (_, rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App::new(
            &Config::default(),
            crate::app::AppPolicy::TEST,
            None,
            rx,
            Default::default(),
        );
        app.state.workspaces.push(Workspace::test_new("direct"));
        app.state.active = Some(0);
        app.state.ensure_test_terminals();
        let response = app.handle_layout_apply(
            "req".into(),
            serde_json::from_value(json!({
                "root": {"type":"pane", "command":["/bin/cat", "-n"]}
            }))
            .unwrap(),
        );
        let response: Value = serde_json::from_str(&response).unwrap();
        let pane = response["result"]["layout"]["focused_pane_id"]
            .as_str()
            .unwrap_or_else(|| panic!("layout.apply failed: {response}"))
            .to_owned();
        let (wi, internal_pane) = app.parse_current_public_pane_id(&pane).unwrap();
        let terminal = app.state.terminal_id_for_pane(wi, internal_pane).unwrap();
        let s = Self {
            app,
            windows: WindowActions::new("run-a"),
            pane,
            terminal,
        };
        s.wait(|r| {
            r.fork_stamp()
                .foreground
                .is_some_and(|fg| Some(fg.0) == r.child_pid())
        });
        s
    }

    fn prepare_shell(runtime: &TerminalRuntime) {
        runtime
            .try_send_bytes(Bytes::from_static(
                b"if test -n \"$BASH_VERSION\"; then set +o emacs; set +o vi; fi; stty -echo; PS1='fork-ready> '; printf '\\033[2J\\033[H'\r",
            ))
            .unwrap();
        Self::wait_for_runtime(runtime, |r| {
            r.visible_text().trim() == "fork-ready>"
                && r.fork_stamp().foreground.map(|f| f.0) == r.child_pid()
        });
    }

    fn runtime(&self) -> &TerminalRuntime {
        self.runtime_for(&self.terminal)
    }

    fn runtime_for(&self, terminal: &TerminalId) -> &TerminalRuntime {
        self.app.terminal_runtimes.get(terminal).unwrap()
    }

    fn add_split(&mut self) -> TerminalId {
        let pane = self.app.state.workspaces[0].test_split(ratatui::layout::Direction::Horizontal);
        self.app.state.ensure_test_terminals();
        let terminal = self.app.state.terminal_id_for_pane(0, pane).unwrap();
        self.app.terminal_runtimes.insert(
            terminal.clone(),
            TerminalRuntime::test_with_screen_bytes(80, 24, b""),
        );
        terminal
    }

    fn wait(&self, f: impl Fn(&TerminalRuntime) -> bool) {
        Self::wait_for_runtime(self.runtime(), f);
    }

    fn wait_for_runtime(runtime: &TerminalRuntime, f: impl Fn(&TerminalRuntime) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !f(runtime) {
            assert!(
                Instant::now() < deadline,
                "PTY did not reach expected state: {:?}",
                runtime.visible_text()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn read(&mut self, action: Action) -> Value {
        self.windows
            .read(
                &self.app,
                Read {
                    action,
                    pane_id: self.pane.clone(),
                },
            )
            .unwrap()
    }

    fn execute(
        &mut self,
        read: &Value,
        mut args: Value,
        conn: Option<Arc<LeaseConnection>>,
    ) -> Outcome<Value> {
        args["ticket"] = read["ticket"].clone();
        args["pane_id"] = read["target"]["pane_id"].clone();
        self.windows
            .call(&mut self.app, read["action"].as_str().unwrap(), args, conn)
    }

    fn acquire(&mut self, ttl: Duration) -> (UnixStream, Value) {
        let read = self.read(Action::Lease);
        let (client, peer) = UnixStream::pair().unwrap();
        let conn = LeaseConnection::new(crate::ipc::LocalStream::UdSocket(peer.into()), ttl);
        let lease = self
            .execute(
                &read,
                json!({"ttl_ms":ttl.as_millis() as u64}),
                Some(Arc::new(conn)),
            )
            .unwrap();
        (client, lease["lease_id"].clone())
    }
}

#[tokio::test]
async fn local_input_and_restored_screen_invalidate_tickets_without_writing() {
    let mut s = Session::new();
    let (_peer, lease) = s.acquire(Duration::from_secs(5));
    let read = s.read(Action::SendText);
    let original = s.runtime().fork_stamp().generation;
    crate::server::pane_input::test_apply_client_pane_input_events(
        s.runtime(),
        &[ClientPaneInputEvent::TextCommit("x".into())],
    )
    .unwrap();
    let local = s.runtime().fork_stamp().generation;
    assert_eq!(local, original + 1);
    assert_eq!(
        s.execute(&read, json!({"text":"y","lease_id":lease}), None),
        Err("state_changed")
    );
    let new_read = s.read(Action::Submit);
    assert_eq!(
        s.execute(&new_read, json!({"lease_id":lease}), None),
        Err("lease_expired")
    );
    assert_eq!(s.runtime().fork_stamp().generation, local);
    let (_peer, lease) = s.acquire(Duration::from_secs(5));
    s.runtime().test_process_pty_bytes(b"\x1b[2J\x1b[Hquestion");
    let read = s.read(Action::SendText);
    s.runtime()
        .test_process_pty_bytes(b"\x1b[Hchanged!\x1b[Hquestion");
    assert_eq!(s.read(Action::SendText)["text"], read["text"]);
    assert_eq!(
        s.execute(&read, json!({"text":"x","lease_id":lease}), None),
        Err("state_changed")
    );
    assert_eq!(s.runtime().fork_stamp().generation, local);
}

#[tokio::test]
async fn close_pane_rejects_local_input_and_output_only_changes() {
    let mut s = Session::new();
    let read = s.read(Action::ClosePane);
    crate::server::pane_input::test_apply_client_pane_input_events(
        s.runtime(),
        &[ClientPaneInputEvent::TextCommit("x".into())],
    )
    .unwrap();
    assert_eq!(s.execute(&read, json!({}), None), Err("state_changed"));
    assert!(s.app.parse_current_public_pane_id(&s.pane).is_some());

    let read = s.read(Action::ClosePane);
    s.runtime().test_process_pty_bytes(b"updated output");
    assert_eq!(s.execute(&read, json!({}), None), Err("state_changed"));
    assert!(s.app.parse_current_public_pane_id(&s.pane).is_some());
}

#[tokio::test]
async fn close_tab_rejects_output_changes_in_another_pane() {
    let mut s = Session::new();
    let other = s.add_split();
    let read = s.read(Action::CloseTab);
    s.runtime_for(&other)
        .test_process_pty_bytes(b"updated output");
    assert_eq!(s.execute(&read, json!({}), None), Err("state_changed"));
    assert_eq!(s.app.state.workspaces[0].tabs[0].panes.len(), 2);
}

#[tokio::test]
async fn close_workspace_rejects_local_input_in_another_tab() {
    let mut s = Session::new();
    let workspace = s.app.public_workspace_id(0);
    let response = s.app.handle_tab_create(
        String::new(),
        serde_json::from_value(json!({
            "workspace_id": workspace,
            "env": {"ENV":"/dev/null", "PS1":"starting> "}
        }))
        .unwrap(),
    );
    let response: Value = serde_json::from_str(&response).unwrap();
    assert!(response.get("result").is_some(), "{response}");
    let other = s.app.state.workspaces[0].tabs[1].root_pane;
    let terminal = s.app.state.terminal_id_for_pane(0, other).unwrap();
    Session::prepare_shell(s.runtime_for(&terminal));

    let read = s.read(Action::CloseWorkspace);
    let runtime = s.runtime_for(&terminal);
    let content = runtime.content_seq();
    crate::server::pane_input::test_apply_client_pane_input_events(
        runtime,
        &[ClientPaneInputEvent::TextCommit("x".into())],
    )
    .unwrap();
    assert_eq!(runtime.content_seq(), content);
    assert_eq!(s.execute(&read, json!({}), None), Err("state_changed"));
    assert_eq!(s.app.state.workspaces[0].tabs.len(), 2);
}

#[tokio::test]
async fn delayed_enter_blocks_input_and_invalidates_observations_at_both_boundaries() {
    let mut s = Session::new();
    let before = s.runtime().fork_stamp().generation;
    let done = s
        .runtime()
        .queue_user_input_submission(
            Bytes::new(),
            Bytes::from_static(b"\r"),
            Duration::from_millis(250),
            None,
        )
        .unwrap();
    let read = s.read(Action::Submit);
    assert_eq!(read["pending"], true);
    assert_eq!(s.runtime().fork_stamp().generation, before + 1);
    assert_eq!(s.execute(&read, json!({}), None), Err("state_changed"));
    done.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    assert!(!s.runtime().fork_stamp().pending);
    assert_eq!(s.runtime().fork_stamp().generation, before + 2);
    assert_eq!(s.execute(&read, json!({}), None), Err("state_changed"));
}

#[tokio::test]
async fn input_binding_refuses_unfinished_submission() {
    let mut s = Session::new();
    let done = s
        .runtime()
        .queue_user_input_submission(
            Bytes::new(),
            Bytes::from_static(b"\r"),
            Duration::from_millis(250),
            None,
        )
        .unwrap();
    let read = s.read(Action::Submit);
    assert_eq!(read["pending"], true);
    assert_eq!(
        s.execute(&read, json!({"bind":"input"}), None),
        Err("state_changed")
    );
    done.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
}

#[tokio::test]
async fn lease_covers_one_write_per_ticket_and_expires_on_release_disconnect_or_timeout() {
    let mut s = Session::new();
    let (peer, id) = s.acquire(Duration::from_secs(5));
    let read = s.read(Action::Lease);
    let (_other, server) = UnixStream::pair().unwrap();
    let conn = LeaseConnection::new(
        crate::ipc::LocalStream::UdSocket(server.into()),
        Duration::from_secs(5),
    );
    assert_eq!(
        s.execute(&read, json!({}), Some(Arc::new(conn))),
        Err("lease_conflict")
    );
    let read = s.read(Action::SendText);
    let start = s.runtime().fork_stamp().generation;
    let args = json!({"text":"printf '%s' executed","lease_id":id});
    assert_eq!(
        s.execute(&read, args.clone(), None).unwrap()["code"],
        "applied"
    );
    assert_eq!(s.execute(&read, args, None), Err("state_changed"));
    let read = s.read(Action::Submit);
    assert_eq!(
        s.execute(&read, json!({"lease_id":id}), None).unwrap()["code"],
        "applied"
    );
    s.wait(|r| r.visible_text().contains("executed"));
    assert_eq!(s.runtime().fork_stamp().generation, start + 2);
    assert!(s.windows.release(id.as_str().unwrap()));
    assert!(!s.windows.release(id.as_str().unwrap()));
    drop(peer);
    let (peer, id) = s.acquire(Duration::from_secs(5));
    let read = s.read(Action::Submit);
    drop(peer);
    assert_eq!(
        s.execute(&read, json!({"lease_id":id}), None),
        Err("lease_expired")
    );
    let (_peer, id) = s.acquire(Duration::from_millis(150));
    let read = s.read(Action::Submit);
    std::thread::sleep(Duration::from_millis(175));
    assert_eq!(
        s.execute(&read, json!({"lease_id":id}), None),
        Err("lease_expired")
    );
    assert_eq!(s.runtime().fork_stamp().generation, start + 2);
}

#[tokio::test]
async fn foreground_change_protects_pane_and_answer_keys_are_one_write() {
    let mut s = Session::new();
    let read = s.read(Action::ClosePane);
    s.runtime()
        .try_send_bytes(Bytes::from_static(b"cat\r"))
        .unwrap();
    s.wait(|r| {
        r.fork_stamp()
            .foreground
            .is_some_and(|fg| Some(fg.0) != r.child_pid())
    });
    assert_eq!(s.execute(&read, json!({}), None), Err("state_changed"));
    let read = s.read(Action::AnswerKeys);
    let start = s.runtime().fork_stamp().generation;
    let keys = json!({"keys":["x","enter"]});
    assert_eq!(
        s.execute(&read, keys.clone(), None).unwrap()["code"],
        "applied"
    );
    s.wait(|r| r.visible_text().contains('x'));
    assert_eq!(s.execute(&read, keys, None), Err("state_changed"));
    assert_eq!(s.runtime().fork_stamp().generation, start + 1);
}

#[tokio::test]
async fn answer_keys_with_lease_reach_a_directly_launched_first_process_once() {
    let mut s = Session::with_direct_cat();
    let read = s.read(Action::AnswerKeys);
    let start = s.runtime().fork_stamp().generation;
    assert_eq!(
        s.execute(&read, json!({"keys":["x","enter"]}), None),
        Err("lease_expired")
    );
    assert_eq!(s.runtime().fork_stamp().generation, start);

    let (_peer, lease) = s.acquire(Duration::from_secs(30));
    let args = json!({"keys":["x","enter"],"lease_id":lease});
    assert_eq!(
        s.execute(&read, args.clone(), None),
        Ok(json!({"code":"applied"}))
    );
    assert_eq!(s.execute(&read, args, None), Err("state_changed"));
    assert_eq!(s.runtime().fork_stamp().generation, start + 1);
    s.wait(|r| {
        r.visible_text()
            .lines()
            .any(|line| line.split_whitespace().eq(["1", "x"]))
    });

    let read = s.read(Action::AnswerKeys);
    assert_eq!(
        s.execute(&read, json!({"keys":["y","enter"],"lease_id":lease}), None),
        Ok(json!({"code":"applied"}))
    );
    assert_eq!(s.runtime().fork_stamp().generation, start + 2);
    s.wait(|r| {
        r.visible_text()
            .lines()
            .any(|line| line.split_whitespace().eq(["2", "y"]))
    });
}

#[tokio::test]
async fn answer_keys_lease_mismatch_and_conflict_write_nothing() {
    let mut s = Session::with_direct_cat();
    let ttl = Duration::from_secs(2);
    let (_peer, lease) = s.acquire(ttl);
    let start = s.runtime().fork_stamp().generation;
    let read = s.read(Action::AnswerKeys);
    assert_eq!(
        s.execute(&read, json!({"keys":["x"],"lease_id":"wrong-id"}), None),
        Err("lease_expired")
    );
    assert_eq!(
        s.execute(&read, json!({"keys":["x"]}), None),
        Err("lease_conflict")
    );
    std::thread::sleep(ttl);
    assert_eq!(
        s.execute(&read, json!({"keys":["x"],"lease_id":lease}), None),
        Err("lease_expired")
    );
    assert_eq!(s.runtime().fork_stamp().generation, start);
}

#[tokio::test]
async fn shell_input_without_lease_is_still_rejected() {
    let mut s = Session::new();
    let start = s.runtime().fork_stamp().generation;
    let read = s.read(Action::SendText);
    assert_eq!(
        s.execute(&read, json!({"text":"x"}), None),
        Err("lease_expired")
    );
    let read = s.read(Action::AnswerKeys);
    assert_eq!(
        s.execute(&read, json!({"keys":["x"]}), None),
        Err("lease_expired")
    );
    assert_eq!(s.runtime().fork_stamp().generation, start);
}

#[tokio::test]
async fn capabilities_advertise_answer_keys_lease() {
    let (_, rx) = tokio::sync::mpsc::unbounded_channel();
    let mut app = App::new(
        &Config::default(),
        crate::app::AppPolicy::TEST,
        None,
        rx,
        Default::default(),
    );
    let mut windows = WindowActions::new("run-a");
    let response = windows
        .call(&mut app, "capabilities", json!({}), None)
        .unwrap();
    assert_eq!(response["code"], "applied");
    assert_eq!(response["run_id"], "run-a");
    assert_eq!(
        response["operations"],
        json!([
            "read",
            "inspect",
            "focus",
            "send_text",
            "submit",
            "answer_keys",
            "close_pane",
            "close_tab",
            "close_workspace",
            "lease",
            "lease_release"
        ])
    );
    assert_eq!(
        response["features"],
        json!(["answer_keys_lease", "input_binding"])
    );
}

#[tokio::test]
async fn focus_and_inspect_send_no_bytes_and_only_the_approved_group_closes() {
    let mut s = Session::new();
    s.app.keep_workspace_on_last_close = true;
    s.app.state.workspaces.push(Workspace::test_new("neighbor"));
    s.app.state.ensure_test_terminals();
    let neighbor = s.app.state.workspaces.last().unwrap().id.clone();
    let start = s.runtime().fork_stamp().generation;
    for op in [Action::Inspect, Action::Focus] {
        let read = s.read(op);
        assert_eq!(
            s.execute(&read, json!({}), None).unwrap()["code"],
            "applied"
        );
        assert_eq!(s.execute(&read, json!({}), None), Err("state_changed"));
    }
    assert_eq!(s.runtime().fork_stamp().generation, start);
    let read = s.read(Action::CloseTab);
    s.add_split();
    assert_eq!(s.execute(&read, json!({}), None), Err("state_changed"));
    let read = s.read(Action::CloseTab);
    assert_eq!(read["panes"].as_array().unwrap().len(), 2);
    assert_eq!(
        s.execute(&read, json!({}), None).unwrap()["code"],
        "applied"
    );
    assert_eq!(s.execute(&read, json!({}), None), Err("target_gone"));
    assert_eq!(s.app.state.workspaces.len(), 2);
    assert_eq!(s.app.state.workspaces[1].id, neighbor);
    assert_ne!(
        s.app
            .public_pane_id(0, s.app.state.workspaces[0].tabs[0].root_pane)
            .unwrap(),
        s.pane
    );
}

#[tokio::test]
async fn lost_receipt_and_same_name_recreation_do_not_repeat_a_close() {
    let mut s = Session::new();
    let old = s.read(Action::CloseWorkspace);
    let neighbor = s
        .app
        .create_workspace_with_options(std::env::temp_dir(), false)
        .unwrap();
    let neighbor_id = s.app.public_workspace_id(neighbor);
    let (reply, rx) = std::sync::mpsc::channel();
    drop(rx);
    let message = Message::Call {
        op: "close_workspace".into(),
        params: json!({"pane_id":s.pane,"ticket":old["ticket"]}),
        connection: None,
        reply,
    };
    assert!(s.windows.dispatch(&mut s.app, message, false));
    assert_eq!(s.app.state.workspaces.len(), 1);
    let replacement = s
        .app
        .create_workspace_with_options(std::env::temp_dir(), true)
        .unwrap();
    assert_eq!(s.execute(&old, json!({}), None), Err("target_gone"));
    let root = s.app.state.workspaces[replacement].tabs[0].root_pane;
    let replacement_id = s.app.public_pane_id(replacement, root).unwrap();
    assert_eq!(
        s.windows.call(
            &mut s.app,
            "close_workspace",
            json!({"pane_id":replacement_id,"ticket":old["ticket"]}),
            None
        ),
        Err("state_changed")
    );
    assert_eq!(s.app.state.workspaces.len(), 2);
    assert_eq!(s.app.public_workspace_id(0), neighbor_id);
    s.pane = replacement_id;
    s.terminal = s.app.state.terminal_id_for_pane(replacement, root).unwrap();
    Session::prepare_shell(s.runtime());
    let read = s.read(Action::ClosePane);
    assert_eq!(
        s.execute(&read, json!({}), None).unwrap()["code"],
        "applied"
    );
    assert_eq!(s.app.state.workspaces.len(), 1);
    assert_eq!(s.app.public_workspace_id(0), neighbor_id);
}

#[tokio::test]
async fn server_restart_and_moved_alias_cannot_focus_the_old_identity() {
    let mut s = Session::new();
    let read = s.read(Action::Focus);
    s.app.state.workspaces[0].test_split(ratatui::layout::Direction::Horizontal);
    s.app.state.ensure_test_terminals();
    let mut replacement = WindowActions::new("run-b");
    assert_eq!(
        replacement.call(
            &mut s.app,
            "focus",
            json!({"pane_id":s.pane,"ticket":read["ticket"]}),
            None
        ),
        Err("state_changed")
    );
    let response = s.app.handle_pane_move(
        String::new(),
        serde_json::from_value(
            json!({"pane_id":s.pane,"destination":{"type":"new_workspace","label":"same"}}),
        )
        .unwrap(),
    );
    let response: Value = serde_json::from_str(&response).unwrap();
    assert!(response.get("result").is_some(), "{response}");
    let new_id = &response["result"]["move_result"]["pane"]["pane_id"];
    assert!(new_id.is_string() && new_id != &s.pane);
    assert!(s.app.parse_pane_id(&s.pane).is_some());
    assert!(s.app.parse_current_public_pane_id(&s.pane).is_none());
    let after_move = s.app.state.active;
    assert_eq!(s.execute(&read, json!({}), None), Err("target_gone"));
    assert_eq!(s.app.state.active, after_move);
    assert_eq!(s.app.state.workspaces.len(), 2);
}
