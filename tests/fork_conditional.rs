#![cfg(unix)]

use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

struct Server {
    dir: PathBuf,
    child: Child,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Ok(mut sock) = UnixStream::connect(self.dir.join("api.sock")) {
            let _ = writeln!(
                sock,
                "{}",
                json!({"id":"stop","method":"server.stop","params":{}})
            );
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline && matches!(self.child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Server {
    fn start(enabled: bool) -> Self {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = PathBuf::from(format!("/tmp/hfc-{}-{nonce:x}", std::process::id()));
        fs::create_dir_all(dir.join("herdr")).unwrap();
        fs::write(dir.join("herdr/config.toml"), format!("onboarding = false\n[terminal]\ndefault_shell = '/bin/sh'\nshell_mode = 'non_login'\n[session]\nconditional_window_actions = {enabled}\nkeep_workspace_on_last_close = true\n")).unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_herdr"));
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("HERDR_") {
                cmd.env_remove(key);
            }
        }
        let child = cmd
            .arg("server")
            .env("HOME", &dir)
            .env("XDG_STATE_HOME", dir.join("state"))
            .env("XDG_DATA_HOME", dir.join("data"))
            .env("XDG_CONFIG_HOME", &dir)
            .env("XDG_RUNTIME_DIR", &dir)
            .env("HERDR_CONFIG_PATH", dir.join("herdr/config.toml"))
            .env("HERDR_SOCKET_PATH", dir.join("api.sock"))
            .env("HERDR_STARTUP_CWD", &dir)
            .env("SHELL", "/bin/sh")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut server = Self { dir, child };
        let deadline = Instant::now() + Duration::from_secs(15);
        while UnixStream::connect(server.dir.join("api.sock")).is_err() {
            assert!(
                Instant::now() < deadline && server.child.try_wait().unwrap().is_none(),
                "isolated server did not start"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        server
    }

    fn open(&self, method: &str, params: Value) -> (UnixStream, Value) {
        let mut sock = UnixStream::connect(self.dir.join("api.sock")).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        writeln!(
            sock,
            "{}",
            json!({"id":"test","method":method,"params":params})
        )
        .unwrap();
        let mut line = String::new();
        BufReader::new(&sock).read_line(&mut line).unwrap();
        (sock, serde_json::from_str(&line).unwrap())
    }

    fn call(&self, method: &str, params: Value) -> Value {
        self.open(method, params).1
    }
}

#[test]
fn fork_conditional_capabilities_are_fixed_at_startup() {
    for enabled in [true, false] {
        let server = Server::start(enabled);
        let before = server.call("fork.window.capabilities", json!({}));
        if enabled {
            assert!(before["result"]["operations"]
                .as_array()
                .unwrap()
                .contains(&json!("lease")));
        } else {
            assert_eq!(before["error"]["code"], "invalid_request");
        }
        fs::write(
            server.dir.join("herdr/config.toml"),
            format!("[session]\nconditional_window_actions = {}\n", !enabled),
        )
        .unwrap();
        assert!(server
            .call("server.reload_config", json!({}))
            .get("result")
            .is_some());
        assert_eq!(before, server.call("fork.window.capabilities", json!({})));
        assert!(server.call("ping", json!({})).get("result").is_some());
    }
}

pub mod support;

impl Server {
    fn panes(&self) -> Vec<Value> {
        self.call("pane.list", json!({}))["result"]["panes"]
            .as_array()
            .unwrap()
            .clone()
    }

    fn read(&self, pane: &Value, op: &str) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let result = self.call(
                "fork.window.read",
                json!({"pane_id":pane["pane_id"],"action":op}),
            )["result"]
                .clone();
            if result["code"] != "state_changed" || Instant::now() >= deadline {
                assert_eq!(result["code"], "applied", "{result}");
                return result;
            }
        }
    }

    fn effect(&self, read: &Value, mut params: Value) -> Value {
        params["pane_id"] = read["target"]["pane_id"].clone();
        params["ticket"] = read["ticket"].clone();
        self.call(
            &format!("fork.window.{}", read["action"].as_str().unwrap()),
            params,
        )["result"]
            .clone()
    }

    fn lease(&self, pane: &Value, ttl: u64) -> (UnixStream, Value) {
        let read = self.read(pane, "lease");
        let (sock, response) = self.open(
            "fork.window.lease",
            json!({"pane_id":pane["pane_id"],"ticket":read["ticket"],"ttl_ms":ttl}),
        );
        (sock, response["result"].clone())
    }
}

#[test]
fn fork_conditional_moves_groups_restarts_and_replacement_tabs() {
    let server = Server::start(true);
    let root = server.panes()[0].clone();
    let close = server.read(&root, "close_workspace");
    let split = server.call(
        "pane.split",
        json!({"target_pane_id":root["pane_id"],"direction":"right"}),
    );
    assert!(split.get("result").is_some(), "{split}");
    assert_eq!(server.effect(&close, json!({}))["code"], "state_changed");
    let before = server.panes();
    assert_eq!(before.len(), 2);
    let close = server.read(&root, "close_pane");
    let moved = server.call(
        "pane.move",
        json!({"pane_id":root["pane_id"],"destination":{"type":"new_workspace","label":"same"}}),
    );
    let new_pane = &moved["result"]["move_result"]["pane"];
    assert_ne!(new_pane["pane_id"], root["pane_id"]);
    assert_eq!(server.effect(&close, json!({}))["code"], "target_gone");
    let tab = server.read(new_pane, "close_tab");
    assert_eq!(server.effect(&tab, json!({}))["code"], "applied");
    assert_eq!(server.effect(&tab, json!({}))["code"], "target_gone");
    let after = server.panes();
    assert_eq!(after.len(), 2);
    assert!(after
        .iter()
        .any(|p| p["workspace_id"] == new_pane["workspace_id"]
            && p["terminal_id"] != root["terminal_id"]));
    let neighbor = after
        .iter()
        .find(|p| p["workspace_id"] == root["workspace_id"])
        .unwrap();
    assert!(before
        .iter()
        .any(|p| p["terminal_id"] == neighbor["terminal_id"]));
    let old = server.read(neighbor, "focus");
    drop(server);
    let fresh = Server::start(true);
    let replacement = fresh.panes()[0].clone();
    let mut old = old;
    old["target"]["pane_id"] = replacement["pane_id"].clone();
    assert_ne!(fresh.read(&replacement, "focus")["run_id"], old["run_id"]);
    assert_eq!(fresh.effect(&old, json!({}))["code"], "state_changed");
}

#[test]
fn fork_conditional_parallel_writers_and_connection_bound_lease() {
    let server = Server::start(true);
    let pane = server.panes()[0].clone();
    let mut client = UnixStream::connect(server.dir.join("api-client.sock")).unwrap();
    let (generation, error) = support::client_shell_handshake(
        &mut client,
        support::CURRENT_ENDPOINT_PROTOCOL_GENERATION,
        80,
        24,
    )
    .unwrap();
    assert!(error.is_none());
    assert_eq!(generation, support::CURRENT_ENDPOINT_PROTOCOL_GENERATION);
    support::wait_for_client_shell_bootstrap(&mut client, Duration::from_secs(5)).unwrap();

    let (holder, lease) = server.lease(&pane, 30_000);
    assert_eq!(lease["code"], "applied");
    assert_eq!(server.lease(&pane, 1000).1["code"], "lease_conflict");
    let read = server.read(&pane, "send_text");
    let args = json!({"lease_id":lease["lease_id"],"text":"printf x >> fork-marker"});
    let mut codes = std::thread::scope(|scope| {
        let send = || {
            server.effect(&read, args.clone())["code"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let other = scope.spawn(send);
        [send(), other.join().unwrap()]
    });
    codes.sort();
    assert_eq!(codes, ["applied", "state_changed"]);
    let read = server.read(&pane, "submit");
    let result = server.effect(&read, json!({"lease_id":lease["lease_id"]}));
    assert_eq!(result["code"], "applied", "{result}");
    assert!(support::wait_until(
        Duration::from_secs(5),
        Duration::from_millis(10),
        || fs::read(server.dir.join("fork-marker")).is_ok_and(|data| data == b"x")
    ));
    let read = server.read(&pane, "submit");
    drop(holder);
    assert_eq!(
        server.effect(&read, json!({"lease_id":lease["lease_id"]}))["code"],
        "lease_expired"
    );

    let (_holder, lease) = server.lease(&pane, 30_000);
    assert_eq!(lease["code"], "applied");
    let read = server.read(&pane, "submit");
    support::send_client_shell_shift_enter(&mut client, pane["pane_id"].as_str().unwrap()).unwrap();
    // Wait for the independent client connection to reach the application loop.
    assert!(support::wait_until(
        Duration::from_secs(5),
        Duration::from_millis(10),
        || server.read(&pane, "inspect")["input_gen"] != read["input_gen"]
    ));
    assert_eq!(
        server.effect(&read, json!({"lease_id":lease["lease_id"]}))["code"],
        "state_changed"
    );
    let (_holder, lease) = server.lease(&pane, 30_000);
    assert_eq!(
        server.call(
            "fork.window.lease_release",
            json!({"lease_id":lease["lease_id"]})
        )["result"]["code"],
        "applied"
    );
    let (_holder, lease) = server.lease(&pane, 150);
    std::thread::sleep(Duration::from_millis(170));
    let read = server.read(&pane, "send_text");
    assert_eq!(
        server.effect(&read, json!({"text":"x","lease_id":lease["lease_id"]}))["code"],
        "lease_expired"
    );
    assert_eq!(fs::read(server.dir.join("fork-marker")).unwrap(), b"x");
}
