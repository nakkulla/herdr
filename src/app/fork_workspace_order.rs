//! Fork (nakkulla/herdr): keep pinned workspaces on top and the rest in name order.
//!
//! `[session] pinned_workspaces` lists workspace names that sit at the top in list
//! order; `workspace_order = "name"` sorts the remaining workspaces case-insensitively.
//! The server calls `fork_enforce_workspace_order` twice per loop turn, so moves that
//! break the policy (including sidebar drags) snap back; the constructors sort restored
//! workspaces quietly before any client or plugin hook can observe them. With both keys
//! at their defaults every call returns before doing any work.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::api::schema::{EventData, EventEnvelope, EventKind};
use crate::app::App;
use crate::workspace::Workspace;

/// Sort key: pin rank (the pin list length for unpinned workspaces), then display name.
type SortKey = (usize, String);

fn name_cmp(a: &str, b: &str) -> Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

fn key_cmp(a: &SortKey, b: &SortKey, unpinned_rank: usize, by_name: bool) -> Ordering {
    a.0.cmp(&b.0).then_with(|| {
        if by_name && a.0 == unpinned_rank {
            name_cmp(&a.1, &b.1)
        } else {
            Ordering::Equal
        }
    })
}

impl App {
    /// Returns true when the order changed and clients need a new render.
    pub(crate) fn fork_enforce_workspace_order(&mut self) -> bool {
        if !self.fork_reorder_workspaces() {
            return false;
        }
        let workspace_ids = self
            .state
            .workspaces
            .iter()
            .map(|ws| ws.id.clone())
            .collect();
        let workspaces = (0..self.state.workspaces.len())
            .map(|idx| self.workspace_info(idx))
            .collect();
        self.emit_event(EventEnvelope {
            event: EventKind::WorkspaceReordered,
            data: EventData::WorkspaceReordered {
                workspace_ids,
                before_workspace_id: None,
                workspaces,
            },
        });
        true
    }

    /// Constructor variant: sorts restored workspaces without emitting an event, so
    /// plugin hooks never run for a replacement server whose handoff may still fail.
    pub(crate) fn fork_order_restored_workspaces(&mut self) {
        self.fork_reorder_workspaces();
    }

    fn fork_reorder_workspaces(&mut self) -> bool {
        if self.pinned_workspaces.is_empty() && !self.workspace_order_by_name {
            return false;
        }
        let by_name = self.workspace_order_by_name;
        let unpinned_rank = self.pinned_workspaces.len();
        let mut pin_ranks: HashMap<&str, usize> = HashMap::new();
        for (rank, pinned) in self.pinned_workspaces.iter().enumerate() {
            pin_ranks.entry(pinned.as_str()).or_insert(rank);
        }

        // Cached names only: no terminal-cwd locks, process lookups, or file I/O.
        let keys: Vec<SortKey> = self
            .state
            .workspaces
            .iter()
            .map(|ws| {
                let name = ws.display_name_from_terminals(&self.state.terminals);
                let rank = pin_ranks
                    .get(name.as_str())
                    .copied()
                    .unwrap_or(unpinned_rank);
                (rank, name)
            })
            .collect();
        if keys
            .windows(2)
            .all(|pair| key_cmp(&pair[0], &pair[1], unpinned_rank, by_name) != Ordering::Greater)
        {
            return false;
        }

        let mut order: Vec<usize> = (0..keys.len()).collect();
        order.sort_by(|&a, &b| key_cmp(&keys[a], &keys[b], unpinned_rank, by_name));
        let mut new_index = vec![0; order.len()];
        for (new, &old) in order.iter().enumerate() {
            new_index[old] = new;
        }
        let remap = |idx: usize| new_index.get(idx).copied().unwrap_or(idx);

        let mut slots: Vec<Option<Workspace>> = std::mem::take(&mut self.state.workspaces)
            .into_iter()
            .map(Some)
            .collect();
        self.state.workspaces = order.iter().filter_map(|&old| slots[old].take()).collect();
        self.state.active = self.state.active.map(remap);
        self.state.selected = remap(self.state.selected);
        // Upstream workspace moves leave these indices where they were, so follow the
        // pane to the workspace that holds it now instead of trusting the old index.
        let workspaces = &self.state.workspaces;
        let holder = |pane_id: crate::layout::PaneId, idx: usize| {
            workspaces
                .iter()
                .position(|ws| ws.pane_state(pane_id).is_some())
                .unwrap_or_else(|| remap(idx))
        };
        self.last_focus = self
            .last_focus
            .map(|(idx, pane_id)| (holder(pane_id, idx), pane_id));
        for (pane_id, overlay) in self.overlay_panes.iter_mut() {
            overlay.ws_idx = holder(*pane_id, overlay.ws_idx);
        }

        self.state.mark_session_dirty();
        self.sync_session_save_schedule();
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::api::schema::{EventData, EventKind, Request, ResponseResult, SuccessResponse};
    use crate::app::{App, AppEvent, AppPolicy, OverlayPaneState};
    use crate::config::Config;
    use crate::workspace::Workspace;

    fn config_with(pins: &[&str], by_name: bool) -> Config {
        let order = if by_name { "name" } else { "manual" };
        toml::from_str(&format!(
            "[session]\npinned_workspaces = {pins:?}\nworkspace_order = \"{order}\"\n"
        ))
        .unwrap()
    }

    fn app_with(names: &[&str], pins: &[&str], by_name: bool) -> App {
        let config = config_with(pins, by_name);
        let (_api_tx, api_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app = App::new(
            &config,
            AppPolicy::TEST,
            None,
            api_rx,
            crate::api::EventHub::default(),
        );
        app.state.workspaces = names.iter().map(|name| Workspace::test_new(name)).collect();
        app.state.active = Some(0);
        app.state.selected = 0;
        app.state.ensure_test_terminals();
        app
    }

    fn names(app: &App) -> Vec<String> {
        app.state
            .workspaces
            .iter()
            .map(|ws| ws.custom_name.clone().unwrap_or_default())
            .collect()
    }

    fn ids(app: &App) -> Vec<String> {
        app.state
            .workspaces
            .iter()
            .map(|ws| ws.id.clone())
            .collect()
    }

    fn event_kinds_after(app: &App, sequence: u64) -> Vec<EventKind> {
        app.event_hub
            .events_after(sequence)
            .into_iter()
            .map(|(_, event)| event.event)
            .collect()
    }

    fn last_sequence(app: &App) -> u64 {
        app.event_hub
            .events_after(0)
            .last()
            .map_or(0, |(sequence, _)| *sequence)
    }

    fn move_to_end(app: &mut App, name: &str) {
        let id = app
            .state
            .workspaces
            .iter()
            .find(|ws| ws.custom_name.as_deref() == Some(name))
            .map(|ws| ws.id.clone())
            .unwrap();
        assert!(app.state.move_workspace_block(&[id], None));
    }

    fn unique_dir(test_name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "herdr-fork-order-{test_name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn default_config_keeps_order() {
        let mut app = app_with(&["b", "a", "c"], &[], false);
        let before = ids(&app);
        let baseline = last_sequence(&app);

        assert!(!app.fork_enforce_workspace_order());

        assert_eq!(ids(&app), before);
        assert!(event_kinds_after(&app, baseline).is_empty());
    }

    #[test]
    fn pins_come_first_then_name_order_ignoring_case() {
        let mut app = app_with(
            &["Zeta", "beta", "hub", "Alpha", "alpha", "gamma"],
            &["hub", "Zeta"],
            true,
        );
        let alpha_upper = app.state.workspaces[3].id.clone();
        let alpha_lower = app.state.workspaces[4].id.clone();

        assert!(app.fork_enforce_workspace_order());

        assert_eq!(
            names(&app),
            ["hub", "Zeta", "Alpha", "alpha", "beta", "gamma"]
        );
        assert_eq!(app.state.workspaces[2].id, alpha_upper);
        assert_eq!(app.state.workspaces[3].id, alpha_lower);
    }

    #[test]
    fn pins_with_manual_order_leave_the_rest_alone() {
        let mut app = app_with(&["c", "b", "a", "d"], &["a", "d"], false);

        assert!(app.fork_enforce_workspace_order());

        assert_eq!(names(&app), ["a", "d", "c", "b"]);
    }

    #[test]
    fn missing_pin_names_are_ignored_and_duplicates_keep_current_order() {
        let mut app = app_with(&["x", "dup", "y", "dup"], &["absent", "dup"], false);
        let first_dup = app.state.workspaces[1].id.clone();
        let second_dup = app.state.workspaces[3].id.clone();

        assert!(app.fork_enforce_workspace_order());

        assert_eq!(names(&app), ["dup", "dup", "x", "y"]);
        assert_eq!(app.state.workspaces[0].id, first_dup);
        assert_eq!(app.state.workspaces[1].id, second_dup);
    }

    #[test]
    fn policy_violating_moves_revert_but_free_moves_stay() {
        let mut app = app_with(&["a", "B", "b", "c"], &[], true);
        assert!(!app.fork_enforce_workspace_order());

        move_to_end(&mut app, "a");
        assert_eq!(names(&app), ["B", "b", "c", "a"]);
        assert!(app.fork_enforce_workspace_order());
        assert_eq!(names(&app), ["a", "B", "b", "c"]);

        // "B" and "b" tie, so swapping them is not a violation.
        move_to_end(&mut app, "B");
        move_to_end(&mut app, "c");
        let swapped = vec![
            "a".to_string(),
            "b".to_string(),
            "B".to_string(),
            "c".to_string(),
        ];
        assert_eq!(names(&app), swapped);
        assert!(!app.fork_enforce_workspace_order());
        assert_eq!(names(&app), swapped);

        let mut app = app_with(&["p", "x", "y"], &["p"], false);
        assert!(!app.fork_enforce_workspace_order());
        move_to_end(&mut app, "x");
        assert!(!app.fork_enforce_workspace_order());
        assert_eq!(names(&app), ["p", "y", "x"]);
        move_to_end(&mut app, "p");
        assert!(app.fork_enforce_workspace_order());
        assert_eq!(names(&app), ["p", "y", "x"]);
    }

    #[test]
    fn already_sorted_state_emits_nothing() {
        let mut app = app_with(&["b", "a"], &[], true);
        assert!(app.fork_enforce_workspace_order());
        let baseline = last_sequence(&app);
        let before = ids(&app);

        assert!(!app.fork_enforce_workspace_order());

        assert_eq!(ids(&app), before);
        assert!(event_kinds_after(&app, baseline).is_empty());
        assert!(!app.state.session_dirty);
    }

    #[test]
    fn reorder_emits_one_event_with_full_order_and_keeps_active_and_selected() {
        let mut app = app_with(&["c", "a", "b"], &[], true);
        app.state.active = Some(0);
        app.state.selected = 2;
        let active_id = app.state.workspaces[0].id.clone();
        let selected_id = app.state.workspaces[2].id.clone();
        app.sync_focus_events();
        let baseline = last_sequence(&app);

        assert!(app.fork_enforce_workspace_order());
        app.sync_focus_events();

        assert_eq!(names(&app), ["a", "b", "c"]);
        assert_eq!(
            app.state.workspaces[app.state.active.unwrap()].id,
            active_id
        );
        assert_eq!(app.state.workspaces[app.state.selected].id, selected_id);
        let events = app.event_hub.events_after(baseline);
        assert_eq!(
            events.len(),
            1,
            "reorder alone must not report focus changes"
        );
        let EventData::WorkspaceReordered {
            workspace_ids,
            before_workspace_id,
            workspaces,
        } = &events[0].1.data
        else {
            panic!("expected workspace reordered event");
        };
        assert_eq!(workspace_ids, &ids(&app));
        assert_eq!(*before_workspace_id, None);
        assert_eq!(
            workspaces
                .iter()
                .map(|info| info.workspace_id.clone())
                .collect::<Vec<_>>(),
            ids(&app)
        );
    }

    #[test]
    fn real_focus_change_in_the_same_iteration_is_still_reported() {
        let mut app = app_with(&["c", "a", "b"], &[], true);
        app.sync_focus_events();
        let baseline = last_sequence(&app);
        let target_id = app.state.workspaces[1].id.clone();

        app.state.active = Some(1);
        assert!(app.fork_enforce_workspace_order());
        app.sync_focus_events();

        let events = app.event_hub.events_after(baseline);
        assert!(events.iter().any(|(_, event)| matches!(
            &event.data,
            EventData::WorkspaceFocused { workspace_id } if *workspace_id == target_id
        )));
        assert_eq!(
            events
                .iter()
                .filter(|(_, event)| event.event == EventKind::WorkspaceReordered)
                .count(),
            1
        );
    }

    #[test]
    fn overlay_close_after_reorder_restores_the_original_workspace_tab() {
        let mut app = app_with(&["zeta", "alpha"], &[], true);
        let previous_focus = app.state.workspaces[0].tabs[0].root_pane;
        let overlay_pane =
            app.state.workspaces[0].test_split(ratatui::layout::Direction::Horizontal);
        app.state.ensure_test_terminals();
        app.state.mode = crate::app::state::Mode::Terminal;
        app.overlay_panes.insert(
            overlay_pane,
            OverlayPaneState {
                ws_idx: 0,
                tab_idx: 0,
                previous_focus,
                previous_zoomed: false,
                temp_files: Vec::new(),
            },
        );
        assert_eq!(
            app.state.workspaces[0].tabs[0].layout.focused(),
            overlay_pane
        );

        assert!(app.fork_enforce_workspace_order());
        assert_eq!(names(&app), ["alpha", "zeta"]);
        assert_eq!(app.overlay_panes[&overlay_pane].ws_idx, 1);

        app.handle_internal_event(AppEvent::PaneDied {
            pane_id: overlay_pane,
            exit_reason: crate::platform::ChildExitReason::Exited,
        });

        let zeta = &app.state.workspaces[1];
        assert_eq!(zeta.tabs[0].layout.focused(), previous_focus);
        assert!(app.overlay_panes.is_empty());
    }

    #[test]
    fn reverting_an_upstream_move_follows_focus_and_overlay_panes() {
        let mut app = app_with(&["alpha", "zeta"], &[], true);
        let previous_focus = app.state.workspaces[1].tabs[0].root_pane;
        let overlay_pane =
            app.state.workspaces[1].test_split(ratatui::layout::Direction::Horizontal);
        app.state.ensure_test_terminals();
        app.state.mode = crate::app::state::Mode::Terminal;
        app.overlay_panes.insert(
            overlay_pane,
            OverlayPaneState {
                ws_idx: 1,
                tab_idx: 0,
                previous_focus,
                previous_zoomed: false,
                temp_files: Vec::new(),
            },
        );
        app.state.active = Some(1);
        app.state.selected = 1;
        app.sync_focus_events();
        let baseline = last_sequence(&app);

        // Upstream moves remap only `active` and `selected`.
        move_to_end(&mut app, "alpha");
        assert_eq!(names(&app), ["zeta", "alpha"]);
        assert!(app.fork_enforce_workspace_order());
        assert_eq!(names(&app), ["alpha", "zeta"]);
        assert_eq!(app.state.active, Some(1));
        assert_eq!(app.last_focus.map(|(idx, _)| idx), Some(1));
        assert_eq!(app.overlay_panes[&overlay_pane].ws_idx, 1);

        app.sync_focus_events();
        assert_eq!(
            event_kinds_after(&app, baseline),
            [EventKind::WorkspaceReordered]
        );

        app.handle_internal_event(AppEvent::PaneDied {
            pane_id: overlay_pane,
            exit_reason: crate::platform::ChildExitReason::Exited,
        });
        let zeta = &app.state.workspaces[1];
        assert_eq!(zeta.custom_name.as_deref(), Some("zeta"));
        assert_eq!(zeta.tabs[0].layout.focused(), previous_focus);
        assert!(app.overlay_panes.is_empty());
    }

    #[test]
    fn reorder_schedules_a_save_only_when_the_order_changed() {
        let mut app = app_with(&["b", "a"], &[], true);
        app.policy.persist_session = true;
        assert!(app.session_save_deadline.is_none());

        assert!(app.fork_enforce_workspace_order());
        assert!(app.session_save_deadline.is_some());
        assert!(!app.state.session_dirty);

        app.session_save_deadline = None;
        assert!(!app.fork_enforce_workspace_order());
        assert!(app.session_save_deadline.is_none());
    }

    #[test]
    fn workspace_list_after_enforcement_is_sorted() {
        let mut app = app_with(&["beta", "hub", "alpha"], &["hub"], true);
        app.fork_enforce_workspace_order();

        let response = app.handle_api_request(Request {
            id: "req".into(),
            method: crate::api::schema::Method::WorkspaceList(
                crate::api::schema::EmptyParams::default(),
            ),
        });

        let success: SuccessResponse = serde_json::from_str(&response).unwrap();
        let ResponseResult::WorkspaceList { workspaces } = success.result else {
            panic!("expected workspace list");
        };
        assert_eq!(
            workspaces
                .iter()
                .map(|ws| ws.label.as_str())
                .collect::<Vec<_>>(),
            ["hub", "alpha", "beta"]
        );
        assert_eq!(
            workspaces.iter().map(|ws| ws.number).collect::<Vec<_>>(),
            [1, 2, 3]
        );
    }

    #[test]
    fn new_workspace_and_rename_move_into_place_on_the_next_call() {
        let mut app = app_with(&["b", "d"], &[], true);
        assert!(!app.fork_enforce_workspace_order());

        app.state.workspaces.push(Workspace::test_new("c"));
        app.state.ensure_test_terminals();
        assert!(app.fork_enforce_workspace_order());
        assert_eq!(names(&app), ["b", "c", "d"]);

        app.state.workspaces[0].set_custom_name("z".into());
        assert!(app.fork_enforce_workspace_order());
        assert_eq!(names(&app), ["c", "d", "z"]);
    }

    #[test]
    fn auto_named_workspace_follows_osc7_cwd_reports_without_git_refresh() {
        let parent = unique_dir("osc7");
        let late = parent.join("zz-late");
        let early = parent.join("aa-early");
        std::fs::create_dir_all(&late).unwrap();
        std::fs::create_dir_all(&early).unwrap();
        let mut app = app_with(&["mid", "auto"], &[], true);
        app.state.workspaces[1].custom_name = None;
        let pane_id = app.state.workspaces[1].tabs[0].root_pane;
        let auto_id = app.state.workspaces[1].id.clone();

        for (dir, expected_index) in [(&late, 1), (&early, 0)] {
            app.state.handle_app_event(AppEvent::TerminalCwdReported {
                pane_id,
                cwd: dir.clone(),
            });
            app.fork_enforce_workspace_order();
            let index = app
                .state
                .workspaces
                .iter()
                .position(|ws| ws.id == auto_id)
                .unwrap();
            assert_eq!(index, expected_index);
        }
        let _ = std::fs::remove_dir_all(parent);
    }

    #[test]
    fn live_config_reload_toggles_enforcement() {
        let mut app = app_with(&["b", "a"], &[], false);
        assert!(!app.fork_enforce_workspace_order());

        app.apply_live_config(&config_with(&[], true), &[], &[], false);
        assert!(app.fork_enforce_workspace_order());
        assert_eq!(names(&app), ["a", "b"]);

        move_to_end(&mut app, "a");
        app.apply_live_config(&Config::default(), &[], &[], false);
        assert!(!app.fork_enforce_workspace_order());
        assert_eq!(names(&app), ["b", "a"]);
    }

    #[test]
    fn session_keys_default_and_parse() {
        let defaults = Config::default();
        assert!(defaults.session.pinned_workspaces.is_empty());
        assert!(!defaults.session.fork_workspace_order_by_name());

        let config: Config = toml::from_str(
            "[session]\npinned_workspaces = [\"hub\", \"ops\"]\nworkspace_order = \"name\"\n",
        )
        .unwrap();
        assert_eq!(config.session.pinned_workspaces, ["hub", "ops"]);
        assert!(config.session.fork_workspace_order_by_name());

        let config: Config = toml::from_str("[session]\nworkspace_order = \"manual\"\n").unwrap();
        assert!(!config.session.fork_workspace_order_by_name());
        assert!(config.session.pinned_workspaces.is_empty());
    }
}
