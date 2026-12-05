use super::*;
use crate::api::fork_conditional::Message;

impl HeadlessServer {
    pub(super) fn handle_window_action(
        &mut self,
        windows: &mut app::WindowActions,
        msg: Message,
    ) -> bool {
        let changed = self.drain_all_internal_events_with_forwarding();
        let focus = matches!(&msg, Message::Call { op, .. } if op == "focus");
        let unavailable = self.handoff_in_progress
            || self.shutting_down
            || self.host_shutdown_requested()
            || self.should_quit.load(Ordering::Acquire);
        if !windows.dispatch(&mut self.app, msg, unavailable) {
            return changed;
        }
        if focus {
            // Project navigation into each attached client without sending PTY focus bytes.
            if let Some(target) = self.default_shell_target() {
                let ws_id = self.app.public_workspace_id(target.workspace_index);
                if let Some(tab_id) = self
                    .app
                    .public_tab_id(target.workspace_index, target.tab_index)
                {
                    for location in self
                        .clients
                        .values_mut()
                        .filter_map(|c| c.shell_location.as_mut())
                    {
                        location.focus_tab(ws_id.clone(), tab_id.clone());
                    }
                }
            }
        }
        self.app.accept_current_focus_with_api_events();
        self.reconcile_client_shell_locations();
        self.reapply_controlled_shell_tab_geometry(false);
        true
    }
}
