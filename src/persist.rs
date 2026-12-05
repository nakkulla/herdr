//! Session persistence — save/restore workspaces, layouts, and working directories.
//!
//! Stored at `~/.config/herdr/session.json`.
//! Optional pane screen history is stored separately at `session-history.json`.
//! Installed plugins are persisted separately at `plugins.json`.

mod fork_pane_tokens;
pub(crate) use fork_pane_tokens::{RestoreView, StoredSession};
mod io;
pub mod plugin_registry;
mod restore;
mod snapshot;
mod writer;

#[cfg(test)]
pub use self::io::load;
pub(crate) use self::io::load_with_tokens;
pub use self::io::{clear_history, load_history};
#[cfg(test)]
mod fork_pane_tokens_tests;
pub use self::restore::restore;
pub(crate) use self::restore::restored_worktree_space_membership;
#[cfg(unix)]
pub use self::restore::{handoff_pane_aliases, restore_handoff};
pub use self::snapshot::{
    capture, capture_history, DirectionSnapshot, LayoutSnapshot, SessionHistorySnapshot,
    SessionSnapshot, TabSnapshot, WorkspaceSnapshot,
};
pub(crate) use self::writer::SessionWriter;
