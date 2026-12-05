//! Fork (nakkulla/herdr): double-click a sidebar workspace row to open its menu.
//!
//! Some host terminals (iTerm2 3.7.9 measured) keep right clicks for their own menu
//! even while mouse reporting is on, so the right-click workspace menu never reaches
//! Herdr there. Left clicks are reported, so a double click on a workspace row of the
//! active endpoint opens the same menu. A single click and drag reordering keep their
//! upstream behavior; the press that completes a double click still focuses the
//! workspace as upstream does.

use super::*;

const DOUBLE_CLICK_WINDOW: std::time::Duration = std::time::Duration::from_millis(350);

pub(super) struct ForkWorkspaceClick {
    endpoint_id: ClientEndpointId,
    workspace_id: String,
    at: std::time::Instant,
}

pub(super) fn sidebar_width_items() -> [ClientContextMenuItem; 2] {
    [
        ClientContextMenuItem {
            label: "Narrower sidebar",
            action: ClientContextMenuAction::ResizeSidebar(-4),
        },
        ClientContextMenuItem {
            label: "Wider sidebar",
            action: ClientContextMenuAction::ResizeSidebar(4),
        },
    ]
}

impl ClientShellState {
    pub(super) fn fork_step_sidebar_width(&mut self, delta: i16, outcome: &mut ClientShellInput) {
        let before = self.sidebar_width;
        self.set_sidebar_width(before.saturating_add_signed(delta), outcome);
        if self.sidebar_width != before {
            self.persist_chrome_preferences(outcome);
        }
    }

    /// Called when a workspace row press ends as a click (no drag), before upstream
    /// focuses that workspace.
    pub(super) fn fork_workspace_row_clicked(
        &mut self,
        press: &ClientWorkspacePress,
        column: u16,
        row: u16,
    ) {
        let now = std::time::Instant::now();
        let double_click = self.fork_last_workspace_click.take().is_some_and(|last| {
            last.endpoint_id == press.endpoint_id
                && last.workspace_id == press.workspace_id
                && now.duration_since(last.at) <= DOUBLE_CLICK_WINDOW
        });
        if !double_click {
            self.fork_last_workspace_click = Some(ForkWorkspaceClick {
                endpoint_id: press.endpoint_id.clone(),
                workspace_id: press.workspace_id.clone(),
                at: now,
            });
            return;
        }
        if press.endpoint_id == self.active_endpoint_id {
            self.open_workspace_context_menu(press.workspace_id.clone(), column, row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::snapshot;
    use super::*;
    use crossterm::event::MouseEvent;

    /// Shell with two workspaces (`ws_1` focused, `ws_2`) rendered in the sidebar.
    fn shell() -> ClientShellState {
        let mut projected = snapshot();
        let mut other_workspace = projected.workspaces[0].clone();
        other_workspace.workspace_id = "ws_2".into();
        other_workspace.active_tab_id = "other_tab".into();
        other_workspace.number = 2;
        other_workspace.label = "other".into();
        other_workspace.focused = false;
        projected.workspaces.push(other_workspace);
        let mut other_tab = projected.tabs[0].clone();
        other_tab.workspace_id = "ws_2".into();
        other_tab.tab_id = "other_tab".into();
        other_tab.focused = false;
        projected.tabs.push(other_tab);
        let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
        state.set_snapshot(Box::new(projected));
        state.compose(106, 20).expect("composed frame");
        assert!(state.hits.workspaces.len() >= 2, "two workspace rows");
        state
    }

    fn mouse(state: &mut ClientShellState, kind: MouseEventKind, column: u16, row: u16) {
        state.handle_raw_events(vec![RawInputEvent::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::empty(),
        })]);
    }

    fn click(state: &mut ClientShellState, column: u16, row: u16) {
        mouse(state, MouseEventKind::Down(MouseButton::Left), column, row);
        mouse(state, MouseEventKind::Up(MouseButton::Left), column, row);
    }

    fn workspace_menu_target(state: &ClientShellState) -> Option<&str> {
        match state.overlay.as_ref() {
            Some(ClientShellOverlay::ContextMenu(ClientContextMenuOverlay {
                target: ClientContextMenuTarget::Workspace { workspace_id, .. },
                ..
            })) => Some(workspace_id.as_str()),
            _ => None,
        }
    }

    #[test]
    fn touch_menu_can_resize_sidebar_and_save_the_width() {
        let mut state = shell();
        state.config.sidebar_toggle_rows = 2;
        state.compose(81, 20).expect("composed frame");
        let row = state.hits.workspaces[0].rect;
        click(&mut state, row.x + 2, row.y);
        click(&mut state, row.x + 2, row.y);
        let Some(ClientShellOverlay::ContextMenu(menu)) = &state.overlay else {
            panic!("workspace menu");
        };
        let index = menu
            .items()
            .iter()
            .position(|item| item.action == ClientContextMenuAction::ResizeSidebar(-4))
            .expect("narrower sidebar");
        let before = state.sidebar_width;
        let path = std::env::temp_dir().join(format!(
            "herdr-touch-sidebar-preferences-{}.json",
            std::process::id()
        ));
        state.config.preferences_path = Some(path.clone());
        let mut outcome = ClientShellInput::default();
        state.activate_context_menu_item(index, &mut outcome);
        assert!(outcome.resize);
        assert_eq!(state.sidebar_width, before - 4);
        assert_eq!(
            preferences::load(&path).and_then(|p| p.sidebar_width),
            Some(before - 4)
        );
        std::fs::remove_file(path).expect("remove test preferences");
    }

    #[test]
    fn double_click_on_workspace_row_opens_its_menu() {
        let mut state = shell();
        let row = state.hits.workspaces[0].rect;
        click(&mut state, row.x + 2, row.y);
        click(&mut state, row.x + 2, row.y);
        assert_eq!(workspace_menu_target(&state), Some("ws_1"));
    }

    #[test]
    fn single_click_on_workspace_row_opens_no_menu() {
        let mut state = shell();
        let row = state.hits.workspaces[0].rect;
        click(&mut state, row.x + 2, row.y);
        assert!(state.overlay.is_none());
    }

    #[test]
    fn clicks_on_two_different_workspace_rows_open_no_menu() {
        let mut state = shell();
        let first = state.hits.workspaces[0].rect;
        let second = state.hits.workspaces[1].rect;
        click(&mut state, first.x + 2, first.y);
        click(&mut state, second.x + 2, second.y);
        assert!(state.overlay.is_none());
    }

    #[test]
    fn slow_second_click_opens_no_menu() {
        let mut state = shell();
        let row = state.hits.workspaces[0].rect;
        click(&mut state, row.x + 2, row.y);
        if let Some(last) = state.fork_last_workspace_click.as_mut() {
            last.at -= DOUBLE_CLICK_WINDOW + std::time::Duration::from_millis(1);
        }
        click(&mut state, row.x + 2, row.y);
        assert!(state.overlay.is_none());
    }

    #[test]
    fn drag_then_click_opens_no_menu() {
        let mut state = shell();
        let first = state.hits.workspaces[0].rect;
        let second = state.hits.workspaces[1].rect;
        mouse(
            &mut state,
            MouseEventKind::Down(MouseButton::Left),
            first.x + 2,
            first.y,
        );
        mouse(
            &mut state,
            MouseEventKind::Drag(MouseButton::Left),
            second.x + 2,
            second.y,
        );
        mouse(
            &mut state,
            MouseEventKind::Up(MouseButton::Left),
            second.x + 2,
            second.y,
        );
        click(&mut state, first.x + 2, first.y);
        assert!(state.overlay.is_none());
    }
}
