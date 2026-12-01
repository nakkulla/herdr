//! Fork (nakkulla/herdr): keep a workspace when its last pane or tab closes.
//!
//! With `[session] keep_workspace_on_last_close = true`, a close that would empty a
//! workspace — closing its last pane or tab, or that pane's process exiting — first
//! opens a shell tab at the workspace directory. The upstream close path then removes
//! only the old tab, so the workspace keeps its place and the non-empty-tabs invariant
//! holds. Explicit workspace close, worktree removal, and moving the last pane to
//! another workspace are left to upstream behavior.

use crate::app::{App, AppEvent};
use crate::layout::PaneId;

impl App {
    /// Before closing tab `tab_idx` of workspace `ws_idx`.
    pub(super) fn fork_keep_workspace_before_tab_close(&mut self, ws_idx: usize) {
        let last_tab = self
            .state
            .workspaces
            .get(ws_idx)
            .is_some_and(|ws| ws.tabs.len() <= 1);
        if last_tab {
            self.fork_open_replacement_tab(ws_idx);
        }
    }

    /// Before closing pane `pane_id` of workspace `ws_idx`.
    pub(super) fn fork_keep_workspace_before_pane_close(&mut self, ws_idx: usize, pane_id: PaneId) {
        if self.state.close_pane_would_close_workspace(ws_idx, pane_id) {
            self.fork_open_replacement_tab(ws_idx);
        }
    }

    /// Before the state layer removes a pane whose process exited. Exits that
    /// upstream checkpoints (signal interruption, live handoff) are skipped: the
    /// checkpointed session already restores the workspace, and an old server
    /// handing off its panes must not spawn shells.
    pub(super) fn fork_keep_workspace_before_pane_exit(&mut self, ev: &AppEvent) {
        let AppEvent::PaneDied {
            pane_id,
            exit_reason,
        } = ev
        else {
            return;
        };
        if exit_reason.requires_session_checkpoint() || self.overlay_panes.contains_key(pane_id) {
            return;
        }
        if let Some((ws_idx, _)) = self.find_pane(*pane_id) {
            self.fork_keep_workspace_before_pane_close(ws_idx, *pane_id);
        }
    }

    fn fork_open_replacement_tab(&mut self, ws_idx: usize) {
        if !self.keep_workspace_on_last_close {
            return;
        }
        // Open where the workspace label currently points (the first tab's root pane),
        // not its creation cwd, so the kept workspace keeps the name the user saw.
        let Some(label_cwd) = self.state.workspaces.get(ws_idx).and_then(|ws| {
            ws.resolved_identity_cwd_from(&self.state.terminals, &self.terminal_runtimes)
        }) else {
            return;
        };
        let cwd = self.resolve_new_terminal_cwd(Some(label_cwd));
        let (rows, cols) = self.state.new_pane_size(crate::ui::NewPanePlacement::Alone);
        let default_shell = self.state.default_shell.clone();
        let shell_mode = self.state.shell_mode;
        let scrollback_limit_bytes = self.state.pane_scrollback_limit_bytes;
        let host_terminal_theme = self.state.host_terminal_theme;
        let host_terminal_appearance = self.state.host_terminal_appearance;
        let Some(ws) = self.state.workspaces.get_mut(ws_idx) else {
            return;
        };
        match ws.create_tab(
            rows,
            cols,
            cwd,
            scrollback_limit_bytes,
            host_terminal_theme,
            host_terminal_appearance,
            crate::pane::PaneShellConfig::new(&default_shell, shell_mode),
            Vec::new(),
        ) {
            Ok((tab_idx, terminal, runtime)) => {
                self.terminal_runtimes.insert(terminal.id.clone(), runtime);
                self.state.terminals.insert(terminal.id.clone(), terminal);
                self.state.remove_alias_shadowed_by_new_pane(
                    self.state.workspaces[ws_idx].tabs[tab_idx].root_pane,
                );
                self.schedule_session_save();
                self.emit_tab_created_events(ws_idx, tab_idx);
            }
            Err(err) => {
                tracing::warn!(
                    workspace = %self.state.workspaces[ws_idx].id,
                    err = %err,
                    "failed to open replacement shell tab; workspace closes as upstream"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{exiting_test_command, shutdown_test_runtimes};
    use crate::api::schema::{
        EventData, EventKind, PaneTarget, ResponseResult, SuccessResponse, TabTarget,
    };
    use crate::app::{App, AppEvent};
    use crate::config::{Config, ShellModeConfig};
    use crate::workspace::Workspace;

    fn test_app(keep: bool) -> (App, crate::api::EventHub, std::path::PathBuf) {
        let event_hub = crate::api::EventHub::default();
        let (_api_tx, api_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut config = Config::default();
        config.session.keep_workspace_on_last_close = keep;
        let mut app = App::new(
            &config,
            crate::app::AppPolicy::TEST,
            None,
            api_rx,
            event_hub.clone(),
        );
        app.state.default_shell = exiting_test_command().into();
        app.state.shell_mode = ShellModeConfig::NonLogin;
        let mut workspace = Workspace::test_new("repo");
        let repo_dir = std::env::temp_dir();
        workspace.identity_cwd = repo_dir.clone();
        app.state.workspaces = vec![workspace, Workspace::test_new("other")];
        app.state.active = Some(0);
        app.state.selected = 0;
        app.state.ensure_test_terminals();
        (app, event_hub, repo_dir)
    }

    fn assert_kept_with_one_shell_tab(app: &App, repo_dir: &std::path::Path) {
        assert_eq!(app.state.workspaces.len(), 2);
        let ws = &app.state.workspaces[0];
        ws.assert_invariants_for_test();
        assert_eq!(ws.tabs.len(), 1);
        let tab = &ws.tabs[0];
        let terminal_id = tab.terminal_id(tab.root_pane).unwrap();
        let cwd = &app.state.terminals.get(terminal_id).unwrap().cwd;
        assert_eq!(
            crate::worktree::canonical_or_original(cwd),
            crate::worktree::canonical_or_original(repo_dir)
        );
    }

    fn workspace_closed_emitted(event_hub: &crate::api::EventHub) -> bool {
        event_hub
            .events_after(0)
            .iter()
            .any(|(_, event)| event.event == EventKind::WorkspaceClosed)
    }

    fn close_last_tab(app: &mut App) -> String {
        let tab_id = app.public_tab_id(0, 0).unwrap();
        app.handle_tab_close("req".into(), TabTarget { tab_id })
    }

    fn close_last_pane(app: &mut App) -> Result<(), String> {
        let pane = app.state.workspaces[0].tabs[0].root_pane;
        let pane_id = app.public_pane_id(0, pane).unwrap();
        app.close_pane("req".into(), &PaneTarget { pane_id })
    }

    #[tokio::test]
    async fn off_last_tab_close_closes_workspace() {
        let (mut app, event_hub, _) = test_app(false);
        let response = close_last_tab(&mut app);
        let success: SuccessResponse = serde_json::from_str(&response).unwrap();
        assert_eq!(success.result, ResponseResult::Ok {});
        assert_eq!(app.state.workspaces.len(), 1);
        assert!(workspace_closed_emitted(&event_hub));
        shutdown_test_runtimes(&mut app);
    }

    #[tokio::test]
    async fn off_last_pane_close_closes_workspace() {
        let (mut app, event_hub, _) = test_app(false);
        close_last_pane(&mut app).unwrap();
        assert_eq!(app.state.workspaces.len(), 1);
        assert!(workspace_closed_emitted(&event_hub));
        shutdown_test_runtimes(&mut app);
    }

    #[tokio::test]
    async fn on_last_tab_close_keeps_workspace_with_shell_tab() {
        let (mut app, event_hub, repo_dir) = test_app(true);
        let old_tab_id = app.public_tab_id(0, 0).unwrap();
        let response = close_last_tab(&mut app);
        let success: SuccessResponse = serde_json::from_str(&response).unwrap();
        assert_eq!(success.result, ResponseResult::Ok {});
        assert_kept_with_one_shell_tab(&app, &repo_dir);
        assert!(!workspace_closed_emitted(&event_hub));
        let events = event_hub.events_after(0);
        assert!(events.iter().any(|(_, event)| matches!(
            &event.data,
            EventData::TabClosed { tab_id, .. } if tab_id == &old_tab_id
        )));
        assert!(events
            .iter()
            .any(|(_, event)| event.event == EventKind::TabCreated));
        shutdown_test_runtimes(&mut app);
    }

    #[tokio::test]
    async fn on_last_pane_close_keeps_workspace_with_shell_tab() {
        let (mut app, event_hub, repo_dir) = test_app(true);
        close_last_pane(&mut app).unwrap();
        assert_kept_with_one_shell_tab(&app, &repo_dir);
        assert!(!workspace_closed_emitted(&event_hub));
        shutdown_test_runtimes(&mut app);
    }

    #[tokio::test]
    async fn on_last_pane_exit_keeps_workspace_with_shell_tab() {
        let (mut app, event_hub, repo_dir) = test_app(true);
        let pane_id = app.state.workspaces[0].tabs[0].root_pane;
        app.handle_internal_event(AppEvent::PaneDied {
            pane_id,
            exit_reason: crate::platform::ChildExitReason::Exited,
        });
        assert_kept_with_one_shell_tab(&app, &repo_dir);
        assert!(app.state.workspaces[0]
            .find_tab_index_for_pane(pane_id)
            .is_none());
        assert!(!workspace_closed_emitted(&event_hub));
        shutdown_test_runtimes(&mut app);
    }

    /// Points the workspace's only pane at a directory other than its creation cwd,
    /// as after `cd` into another repository, and returns that directory.
    fn move_root_pane_cwd(app: &mut App, test_name: &str) -> std::path::PathBuf {
        let moved = std::env::temp_dir().join(format!(
            "herdr-fork-keep-ws-{test_name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&moved).unwrap();
        let tab = &app.state.workspaces[0].tabs[0];
        let terminal_id = tab.terminal_id(tab.root_pane).unwrap().clone();
        app.state.terminals.get_mut(&terminal_id).unwrap().cwd = moved.clone();
        moved
    }

    fn replacement_shell_cwd(app: &App) -> std::path::PathBuf {
        let tab = &app.state.workspaces[0].tabs[0];
        let terminal_id = tab.terminal_id(tab.root_pane).unwrap();
        crate::worktree::canonical_or_original(&app.state.terminals.get(terminal_id).unwrap().cwd)
    }

    #[tokio::test]
    async fn on_last_tab_close_opens_shell_where_the_label_points() {
        let (mut app, _, _) = test_app(true);
        let moved = move_root_pane_cwd(&mut app, "tab");
        close_last_tab(&mut app);
        assert_eq!(app.state.workspaces[0].tabs.len(), 1);
        assert_eq!(
            replacement_shell_cwd(&app),
            crate::worktree::canonical_or_original(&moved)
        );
        shutdown_test_runtimes(&mut app);
        let _ = std::fs::remove_dir_all(&moved);
    }

    #[tokio::test]
    async fn on_last_pane_exit_opens_shell_where_the_label_points() {
        let (mut app, _, _) = test_app(true);
        let moved = move_root_pane_cwd(&mut app, "exit");
        let pane_id = app.state.workspaces[0].tabs[0].root_pane;
        app.handle_internal_event(AppEvent::PaneDied {
            pane_id,
            exit_reason: crate::platform::ChildExitReason::Exited,
        });
        assert_eq!(app.state.workspaces[0].tabs.len(), 1);
        assert_eq!(
            replacement_shell_cwd(&app),
            crate::worktree::canonical_or_original(&moved)
        );
        shutdown_test_runtimes(&mut app);
        let _ = std::fs::remove_dir_all(&moved);
    }

    #[tokio::test]
    async fn on_interrupted_last_pane_exit_follows_upstream() {
        let (mut app, _, _) = test_app(true);
        let pane_id = app.state.workspaces[0].tabs[0].root_pane;
        app.handle_internal_event(AppEvent::PaneDied {
            pane_id,
            exit_reason: crate::platform::ChildExitReason::Interrupted,
        });
        assert_eq!(app.state.workspaces.len(), 1);
        shutdown_test_runtimes(&mut app);
    }

    #[tokio::test]
    async fn on_workspace_close_still_closes() {
        let (mut app, _, _) = test_app(true);
        let workspace_id = app.public_workspace_id(0);
        app.handle_workspace_close(
            "req".into(),
            crate::api::schema::WorkspaceCloseParams {
                workspace_id,
                close_group: false,
            },
        );
        assert_eq!(app.state.workspaces.len(), 1);
        shutdown_test_runtimes(&mut app);
    }

    #[tokio::test]
    async fn live_config_reload_toggles_the_setting() {
        let (mut app, _, _) = test_app(false);
        let mut config = Config::default();
        config.session.keep_workspace_on_last_close = true;
        let report = app.apply_live_config(&config, &[], &[], false);
        assert_eq!(report.status, crate::config::ConfigReloadStatus::Applied);
        assert!(app.keep_workspace_on_last_close);
        config.session.keep_workspace_on_last_close = false;
        app.apply_live_config(&config, &[], &[], false);
        assert!(!app.keep_workspace_on_last_close);
        shutdown_test_runtimes(&mut app);
    }

    #[test]
    fn session_key_defaults_off_and_parses() {
        assert!(!Config::default().session.keep_workspace_on_last_close);
        let config: Config =
            toml::from_str("[session]\nkeep_workspace_on_last_close = true\n").unwrap();
        assert!(config.session.keep_workspace_on_last_close);
    }
}
