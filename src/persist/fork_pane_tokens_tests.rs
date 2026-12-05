use super::*;
use crate::app::{App, AppPolicy};
use crate::config::Config;
use crate::terminal::TerminalState;
use serde_json::{json, Value};
use std::collections::HashMap;

fn app() -> App {
    App::new(
        &Config::default(),
        AppPolicy::TEST,
        None,
        tokio::sync::mpsc::unbounded_channel().1,
        Default::default(),
    )
}

fn add_pane(app: &mut App, name: &str) -> String {
    let ws = crate::workspace::Workspace::test_new(name);
    let pane = ws.tabs[0].root_pane;
    let terminal = ws.tabs[0].terminal_id(pane).unwrap().clone();
    app.state.terminals.insert(
        terminal.clone(),
        TerminalState::new(terminal, std::env::current_dir().unwrap()),
    );
    let index = app.state.workspaces.len();
    app.state.workspaces.push(ws);
    app.public_pane_id(index, pane).unwrap()
}

fn patch(app: &mut App, pane: &str, tokens: Value, ttl: Option<u64>, dirty: bool) {
    app.state.session_dirty = false;
    let request = serde_json::from_value(
        json!({"id":"patch","method":"pane.report_metadata","params":{
            "source":"user:test","pane_id":pane,"tokens":tokens,"ttl_ms":ttl
        }}),
    )
    .unwrap();
    let result = app.handle_api_request(request);
    assert!(
        serde_json::from_str::<crate::api::schema::SuccessResponse>(&result).is_ok(),
        "{result}"
    );
    assert_eq!(app.state.session_dirty, dirty);
}

fn stored(app: &App) -> Value {
    serde_json::to_value(app.capture_stored_session()).unwrap()
}

fn restore_app(stored: &StoredSession, enabled: bool) -> App {
    let mut app = app();
    let (ws, terminals, runtimes) = restore(
        stored.view(enabled),
        None,
        24,
        80,
        4096,
        if cfg!(windows) {
            "C:\\Windows\\System32\\whoami.exe"
        } else {
            "/bin/sh"
        },
        crate::config::ShellModeConfig::NonLogin,
        true,
        app.event_tx.clone(),
        app.render_notify.clone(),
        app.render_dirty.clone(),
    );
    app.state.workspaces = ws;
    app.state.terminals = terminals;
    app.terminal_runtimes = runtimes.into();
    app.state.active = Some(0);
    app.persist_pane_metadata_tokens = enabled;
    app
}

#[tokio::test]
async fn scope_replacements_and_closed_panes() {
    let mut app = app();
    let first = add_pane(&mut app, "one");
    let second = add_pane(&mut app, "two");
    patch(&mut app, &first, json!({"hub_relay":"closed"}), None, false);
    patch(
        &mut app,
        &second,
        json!({"hub_relay":"old","bdui_session_lane_bead":"bead","custom":"role"}),
        None,
        false,
    );
    assert!(stored(&app).get("pane_metadata_tokens").is_none());
    app.persist_pane_metadata_tokens = true;
    patch(&mut app, &second, json!({"short":"ttl"}), Some(5000), false);
    app.state.workspaces.remove(0);
    let saved = stored(&app);
    let values = saved["pane_metadata_tokens"].as_object().unwrap();
    assert_eq!(values.len(), 1);
    assert_eq!(
        values.values().next().unwrap(),
        &json!({"hub_relay":"old","bdui_session_lane_bead":"bead","custom":"role"})
    );
    let decoded: StoredSession = serde_json::from_value(saved.clone()).unwrap();
    assert!(restore_app(&decoded, false)
        .state
        .terminals
        .values()
        .all(|t| t.metadata_tokens.values().is_empty()));
    let mut restored = restore_app(&decoded, true);
    let terminal = restored.state.terminals.values().next().unwrap();
    assert!(restored.terminal_runtimes.get(&terminal.id).is_some());
    assert_eq!(
        serde_json::to_value(terminal.metadata_tokens.values()).unwrap(),
        *values.values().next().unwrap()
    );
    patch(
        &mut restored,
        &second,
        json!({"hub_relay":"new","custom":null}),
        None,
        true,
    );
    patch(
        &mut restored,
        &second,
        json!({"bdui_session_lane_bead":"temporary"}),
        Some(5000),
        true,
    );
    let decoded = serde_json::from_value(stored(&restored)).unwrap();
    let mut restored = restore_app(&decoded, true);
    assert_eq!(
        restored
            .state
            .terminals
            .values()
            .next()
            .unwrap()
            .metadata_tokens
            .values(),
        HashMap::from([("hub_relay".into(), "new".into())])
    );
    patch(
        &mut restored,
        &second,
        json!({"hub_relay":null}),
        None,
        true,
    );
    assert!(stored(&restored).get("pane_metadata_tokens").is_none());
}

#[test]
fn reload_schedules_next_save() {
    let _guard = crate::config::test_config_env_lock().lock().unwrap();
    let dir = std::env::temp_dir().join(format!("fork-pane-token-config-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("config.toml");
    let previous_home = std::env::var_os("XDG_CONFIG_HOME");
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    let mut app = app();
    app.policy.persist_session = true;
    let pane = add_pane(&mut app, "reload");
    patch(&mut app, &pane, json!({"role":"worker"}), None, false);
    let key = crate::config::CONFIG_PATH_ENV_VAR;
    let previous = std::env::var_os(key);
    std::env::set_var(key, &path);
    for enabled in [true, false] {
        app.state.session_dirty = false;
        std::fs::write(
            &path,
            format!("[session]\npersist_pane_metadata_tokens = {enabled}\n"),
        )
        .unwrap();
        app.reload_config();
        assert!(app.state.session_dirty);
        app.sync_session_save_schedule();
        assert!(app.session_save_deadline.is_some());
        app.save_session_on_shutdown();
        let saved = super::load_with_tokens(true).unwrap();
        assert_eq!(
            serde_json::to_value(saved)
                .unwrap()
                .get("pane_metadata_tokens")
                .is_some(),
            enabled
        );
    }
    if let Some(previous) = previous {
        std::env::set_var(key, previous);
    } else {
        std::env::remove_var(key);
    }
    if let Some(home) = previous_home {
        std::env::set_var("XDG_CONFIG_HOME", home);
    } else {
        std::env::remove_var("XDG_CONFIG_HOME");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn imported_runtime_keeps_its_tokens() {
    let mut source = app();
    source.persist_pane_metadata_tokens = true;
    let pane = add_pane(&mut source, "handoff");
    patch(&mut source, &pane, json!({"role":"relay"}), None, true);
    let source = restore_app(&source.capture_stored_session(), true);
    let pane = source.state.workspaces[0].tabs[0].root_pane.raw();
    let runtime = source.terminal_runtimes.values().next().unwrap();
    runtime
        .pause_handoff_reader(std::time::Duration::from_secs(2))
        .unwrap();
    let state = runtime.handoff_runtime_state(pane);
    let manifest = crate::server::handoff::manifest_for(
        source.capture_stored_session(),
        vec![state],
        None,
        None,
        None,
        None,
    );
    let manifest: crate::server::handoff::HandoffManifest =
        serde_json::from_slice(&serde_json::to_vec(&manifest).unwrap()).unwrap();
    let mut imports = HashMap::from([(
        pane,
        crate::handoff_runtime::ImportedHandoffRuntime {
            master_fd: runtime.duplicate_handoff_fd().unwrap(),
            state: manifest.panes.into_iter().next().unwrap(),
        },
    )]);
    let (_, terminals, runtimes) = restore_handoff(
        manifest.snapshot.view(true),
        4096,
        "/bin/sh",
        crate::config::ShellModeConfig::NonLogin,
        &mut imports,
        source.event_tx.clone(),
        source.render_notify.clone(),
        source.render_dirty.clone(),
    )
    .unwrap();
    assert!(imports.is_empty());
    let terminal = terminals.values().next().unwrap();
    assert!(runtimes.contains_key(&terminal.id));
    assert_eq!(terminal.metadata_tokens.values()["role"], "relay");
}

#[tokio::test]
async fn invalid_entries_and_unavailable_or_missing_panes() {
    let mut source = app();
    add_pane(&mut source, "error");
    add_pane(&mut source, "missing");
    add_pane(&mut source, "valid");
    let mut saved = stored(&source);
    let mut roles = serde_json::Map::new();
    for (index, ws) in saved["workspaces"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        let panes = ws["tabs"][0]["panes"].as_object_mut().unwrap();
        let id = panes.keys().next().unwrap().clone();
        let mut tokens = json!({"bad.key":"ignored","a":"   ","b":15});
        for i in 0..40 {
            tokens[format!("role{i}")] = json!("worker");
        }
        roles.insert(id.clone(), tokens);
        match index {
            0 => panes[&id]["cwd"] = json!("/__missing_herdr_test_directory"),
            1 => panes.clear(),
            _ => {}
        }
    }
    saved["pane_metadata_tokens"] = Value::Object(roles);
    let restored = restore_app(&serde_json::from_value(saved).unwrap(), true);
    for (index, ws) in restored.state.workspaces.iter().enumerate() {
        let tab = &ws.tabs[0];
        let terminal = &restored.state.terminals[tab.terminal_id(tab.root_pane).unwrap()];
        let values = terminal.metadata_tokens.values();
        assert_eq!(terminal.restore_error.is_some(), index == 0);
        assert_eq!(values.len(), if index == 2 { 32 } else { 0 });
        assert!(values.keys().all(|k| k.starts_with("role")));
    }
}
