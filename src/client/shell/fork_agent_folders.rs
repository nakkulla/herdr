use std::cmp::Reverse;

use super::agent_sidebar::{
    agent_row, render_agent_list, render_agent_panel_header, render_agent_row, AgentRow,
};
use super::render::{put_text, ShellRenderState};
use super::*;
use crate::api::schema::AgentStatus;
use crate::config::AgentPanelSortConfig;
use crate::protocol::ClientShellAgent;
use crate::ui::ResolvedTokenKind;

pub(super) struct AgentFolder {
    label: String,
    tokens: Vec<String>,
    exclude_tokens: Vec<String>,
    always_show: bool,
}

impl AgentFolder {
    pub(super) fn from_config(config: &Config) -> Vec<Self> {
        config
            .ui
            .agent_folders
            .iter()
            .filter(|folder| !folder.label.is_empty() && !folder.tokens.is_empty())
            .map(|folder| Self {
                label: folder.label.clone(),
                tokens: folder.tokens.clone(),
                exclude_tokens: folder.exclude_tokens.clone(),
                always_show: folder.always_show,
            })
            .collect()
    }

    fn contains(&self, agent: &ClientShellAgent) -> bool {
        let has_token = |name: &String| agent.tokens.iter().any(|(token, _)| token == name);
        self.tokens.iter().any(has_token) && !self.exclude_tokens.iter().any(has_token)
    }
}

struct GroupedAgents<'a> {
    members: Vec<Vec<&'a ClientShellAgent>>,
    outside: Vec<&'a ClientShellAgent>,
}

impl<'a> GroupedAgents<'a> {
    fn new(snapshot: &'a ClientShellSnapshot, config: &ClientShellConfig) -> Option<Self> {
        if config.agent_folders.is_empty() || snapshot.agent_view_label.is_some() {
            return None;
        }
        let mut members = vec![Vec::new(); config.agent_folders.len()];
        let mut outside = Vec::new();
        for agent in &snapshot.agents {
            if let Some(index) = config
                .agent_folders
                .iter()
                .position(|folder| folder.contains(agent))
            {
                members[index].push(agent);
            } else {
                outside.push(agent);
            }
        }
        if outside.len() == snapshot.agents.len()
            && !config.agent_folders.iter().any(|folder| folder.always_show)
        {
            return None;
        }
        if config.agent_panel_sort == AgentPanelSortConfig::Priority {
            for agents in members.iter_mut().chain(std::iter::once(&mut outside)) {
                // Match ordered_agent_pane_ids within each partition.
                agents.sort_by_key(|agent| {
                    (
                        Reverse(status_priority(agent.agent_status)),
                        Reverse(agent.state_change_seq),
                    )
                });
            }
        }
        Some(Self { members, outside })
    }
}

const PANEL_HEADER_ROWS: u16 = 3;
const FOLDER_ROWS: u16 = 2;
const FOLDER_INDENT: u16 = 2;

fn take_folder_rows(body: &mut Rect) -> Rect {
    let height = body.height.min(FOLDER_ROWS);
    let head = Rect::new(body.x, body.y, body.width, height);
    body.y = head.bottom();
    body.height -= height;
    head
}

fn status_style(status: AgentStatus, config: &ClientShellConfig) -> Style {
    let style = Style::default().fg(status_color(status, &config.palette));
    if status == AgentStatus::Blocked {
        style.add_modifier(Modifier::BOLD)
    } else {
        style
    }
}

fn render_symbols(
    buffer: &mut Buffer,
    area: Rect,
    members: &[&ClientShellAgent],
    config: &ClientShellConfig,
) {
    if area.is_empty() {
        return;
    }
    let width = usize::from(area.width);
    let capacity = width * usize::from(area.height);
    let overflow = members.len() > capacity;
    // Priority passes preserve agent order within each status without sorting or copying members.
    let ordered = (0..=status_priority(AgentStatus::Blocked))
        .rev()
        .flat_map(|priority| {
            members
                .iter()
                .map(|agent| agent.agent_status)
                .filter(move |status| status_priority(*status) == priority)
        });
    let symbols = ordered
        .take(capacity - usize::from(overflow))
        .map(|status| {
            (
                status_icon(status, config.status_indicators),
                status_style(status, config),
            )
        })
        .chain(overflow.then_some(("+", Style::default().fg(config.palette.overlay0))));
    for (index, (symbol, style)) in symbols.enumerate() {
        put_text(
            buffer,
            area.x + (index % width) as u16,
            area.y + (index / width) as u16,
            1,
            symbol,
            style,
        );
    }
}

pub(super) fn render_compact<'a>(
    buffer: &mut Buffer,
    mut body: Rect,
    snapshot: &'a ClientShellSnapshot,
    config: &ClientShellConfig,
    hits: &mut ShellHitMap,
) -> (Rect, HashSet<&'a str>) {
    if body.is_empty() {
        return (body, HashSet::new());
    }
    let Some(agents) = GroupedAgents::new(snapshot, config) else {
        return (body, HashSet::new());
    };
    let mut folder_members = HashSet::new();
    for (folder, members) in config.agent_folders.iter().zip(&agents.members) {
        let empty = members.is_empty();
        if empty && !folder.always_show {
            continue;
        }
        folder_members.extend(members.iter().map(|agent| agent.pane_id.as_str()));
        if body.is_empty() {
            continue;
        }
        let head = take_folder_rows(&mut body);
        if members.iter().any(|agent| agent.focused) {
            buffer.set_style(head, Style::default().bg(config.palette.active_row_bg));
        }
        if empty {
            put_text(
                buffer,
                head.x + head.width / 2,
                head.y,
                1,
                "·",
                Style::default().fg(config.palette.overlay0),
            );
        } else {
            render_symbols(buffer, head, members, config);
        }
        hits.agent_folders.push((head, folder.label.clone()));
    }
    (body, folder_members)
}

enum ExpandedRow<'a> {
    Folder {
        folder: &'a AgentFolder,
        members: &'a [&'a ClientShellAgent],
        open: bool,
    },
    Agent {
        row: AgentRow,
        indent: u16,
    },
}

fn expanded_rows<'a>(
    agents: &'a GroupedAgents<'a>,
    snapshot: &'a ClientShellSnapshot,
    config: &'a ClientShellConfig,
    open_folders: &'a HashSet<String>,
) -> impl Iterator<Item = ExpandedRow<'a>> {
    let folders = config
        .agent_folders
        .iter()
        .zip(&agents.members)
        .filter(|(folder, members)| folder.always_show || !members.is_empty())
        .flat_map(move |(folder, members)| {
            let open = open_folders.contains(&folder.label);
            let header = ExpandedRow::Folder {
                folder,
                members,
                open,
            };
            let visible_members = if open { members.as_slice() } else { &[] };
            let member_rows = visible_members.iter().filter_map(move |agent| {
                let mut row = agent_row(snapshot, &agent.pane_id, config, None)?;
                for token in row.rows.iter_mut().flatten() {
                    if let ResolvedTokenKind::Workspace(label) = &mut token.kind {
                        label.clone_from(&folder.label);
                    }
                }
                Some(ExpandedRow::Agent {
                    row,
                    indent: FOLDER_INDENT,
                })
            });
            std::iter::once(header).chain(member_rows)
        });
    folders.chain(agents.outside.iter().filter_map(move |agent| {
        agent_row(snapshot, &agent.pane_id, config, None)
            .map(|row| ExpandedRow::Agent { row, indent: 0 })
    }))
}

pub(super) fn render_expanded(
    buffer: &mut Buffer,
    area: Rect,
    snapshot: &ClientShellSnapshot,
    config: &ClientShellConfig,
    state: &mut ShellRenderState<'_>,
    hits: &mut ShellHitMap,
) -> Rect {
    if area.width == 0 || area.height <= PANEL_HEADER_ROWS {
        return area;
    }
    let Some(agents) = GroupedAgents::new(snapshot, config) else {
        return area;
    };
    render_agent_panel_header(buffer, area, None, config, hits);
    let rows: Vec<_> = expanded_rows(&agents, snapshot, config, state.open_agent_folders).collect();
    render_agent_list(
        buffer,
        area,
        &rows,
        None,
        config,
        state.agent_scroll,
        hits,
        |row| match row {
            ExpandedRow::Folder { .. } => usize::from(FOLDER_ROWS),
            ExpandedRow::Agent { row, .. } => row.rows.len(),
        },
        |buffer, rect, row, hits| match row {
            ExpandedRow::Folder {
                folder,
                members,
                open,
            } => {
                render_header(buffer, rect, folder, members, *open, config);
                hits.agent_folders.push((rect, folder.label.clone()));
            }
            ExpandedRow::Agent { row, indent } => {
                hits.agents.push((rect, row.pane_id.clone()));
                if *indent > 0 && row.focused {
                    buffer.set_style(rect, Style::default().bg(config.palette.active_row_bg));
                }
                render_agent_row(
                    buffer,
                    Rect::new(
                        rect.x + (*indent).min(rect.width),
                        rect.y,
                        rect.width.saturating_sub(*indent),
                        rect.height,
                    ),
                    row,
                    config,
                );
            }
        },
    );

    // The original panel call below this hook is only needed when no folders are drawn.
    Rect { height: 0, ..area }
}

fn render_header(
    buffer: &mut Buffer,
    head: Rect,
    folder: &AgentFolder,
    members: &[&ClientShellAgent],
    open: bool,
    config: &ClientShellConfig,
) {
    if !open && members.iter().any(|agent| agent.focused) {
        buffer.set_style(head, Style::default().bg(config.palette.active_row_bg));
    }
    let style = if members
        .iter()
        .any(|agent| agent.agent_status == AgentStatus::Blocked)
    {
        status_style(AgentStatus::Blocked, config)
    } else {
        Style::default().fg(config.palette.subtext0)
    };
    let arrow = if open { '▾' } else { '▸' };
    put_text(
        buffer,
        head.x,
        head.y,
        head.width,
        &format!(" {arrow} {}", folder.label),
        style,
    );
    if head.height == FOLDER_ROWS && head.width > FOLDER_INDENT {
        render_symbols(
            buffer,
            Rect::new(
                head.x + FOLDER_INDENT,
                head.y + 1,
                head.width - FOLDER_INDENT,
                1,
            ),
            members,
            config,
        );
    }
}

pub(super) enum FolderClick {
    Miss,
    Toggled,
    ExpandSidebar,
}

impl ClientShellState {
    pub(super) fn click_agent_folder(
        &mut self,
        point: (u16, u16),
        outcome: &mut ClientShellInput,
    ) -> FolderClick {
        if contains(self.hits.sidebar_toggle, point) {
            return FolderClick::Miss;
        }
        let Some((folder_index, (_, label))) = self
            .hits
            .agent_folders
            .iter()
            .enumerate()
            .find(|(_, (rect, _))| contains(*rect, point))
        else {
            return FolderClick::Miss;
        };
        outcome.repaint = true;
        if self.sidebar_collapsed {
            self.open_agent_folders.insert(label.clone());
            self.agent_scroll = self
                .snapshot
                .as_deref()
                .and_then(|snapshot| {
                    let agents = GroupedAgents::new(snapshot, &self.config)?;
                    let mut headers =
                        expanded_rows(&agents, snapshot, &self.config, &self.open_agent_folders)
                            .enumerate()
                            .filter(|(_, row)| matches!(row, ExpandedRow::Folder { .. }));
                    headers.nth(folder_index).map(|(index, _)| index)
                })
                .unwrap_or_default();
            return FolderClick::ExpandSidebar;
        }
        if !self.open_agent_folders.remove(label) {
            self.open_agent_folders.insert(label.clone());
        }
        self.persist_chrome_preferences(outcome);
        FolderClick::Toggled
    }
}

#[cfg(test)]
mod fork_pane_tokens_tests {
    use super::*;
    use crate::app::{App, AppPolicy};
    use serde_json::json;

    #[tokio::test]
    async fn pending_worker_returns_to_its_folder() {
        let config: Config = toml::from_str(
            "[[ui.agent_folders]]\nlabel='Worker'\ntokens=['bdui_session_lane_bead']",
        )
        .unwrap();
        let mut app = App::new(
            &config,
            AppPolicy::TEST,
            None,
            tokio::sync::mpsc::unbounded_channel().1,
            Default::default(),
        );
        let mut saved: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/session/current-herdr-session.json"
        ))
        .unwrap();
        saved["workspaces"].as_array_mut().unwrap().truncate(1);
        saved["workspaces"][0]["tabs"]
            .as_array_mut()
            .unwrap()
            .truncate(1);
        let pane = &mut saved["workspaces"][0]["tabs"][0]["panes"]["1"];
        pane["cwd"] = json!(std::env::current_dir().unwrap());
        pane["agent_session"] =
            json!({"source":"herdr:codex","agent":"codex","kind":"id","value":"restored-worker"});
        let legacy: crate::persist::StoredSession = serde_json::from_value(saved.clone()).unwrap();
        saved["pane_metadata_tokens"] = json!({"1":{"bdui_session_lane_bead":"unit-01"}});
        let tagged: crate::persist::StoredSession = serde_json::from_value(saved).unwrap();
        for (stored, member) in [(&legacy, false), (&tagged, true)] {
            let (ws, terminals, runtimes) = crate::persist::restore(
                stored.view(true),
                None,
                24,
                80,
                4096,
                "/bin/sh",
                crate::config::ShellModeConfig::NonLogin,
                true,
                app.event_tx.clone(),
                app.render_notify.clone(),
                app.render_dirty.clone(),
            );
            assert!(runtimes.is_empty());
            assert!(terminals
                .values()
                .next()
                .unwrap()
                .pending_agent_resume_plan
                .is_some());
            app.state.workspaces = ws;
            app.state.terminals = terminals;
            app.state.active = Some(0);
            let projected = crate::server::client_shell::snapshot(&app, "test", 1, None, None);
            assert_eq!(projected.agents.len(), 1);
            let groups = GroupedAgents::new(&projected, &ClientShellConfig::from_config(&config));
            assert_eq!(
                groups.map(|g| g.members[0].len()).unwrap_or_default(),
                usize::from(member)
            );
        }
    }
}
