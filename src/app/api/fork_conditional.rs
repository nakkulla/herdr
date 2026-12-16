//! State tickets are server-owned, single use, and local to one event loop.
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::api::fork_conditional::{LeaseConnection, Message};
use crate::api::schema::{PaneTarget, TabTarget, WorkspaceCloseParams};
use crate::app::{api_helpers, App};
use crate::layout::PaneId;
use crate::terminal::{InputStamp, TerminalId, TerminalRuntime};

type Outcome<T> = Result<T, &'static str>;
const MAX_TICKETS: usize = 1024;

#[derive(Debug, Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Action {
    Inspect,
    Focus,
    SendText,
    Submit,
    AnswerKeys,
    ClosePane,
    CloseTab,
    CloseWorkspace,
    Lease,
}

impl Action {
    fn closes(self) -> bool {
        matches!(
            self,
            Self::ClosePane | Self::CloseTab | Self::CloseWorkspace
        )
    }

    fn input(self) -> bool {
        matches!(
            self,
            Self::SendText | Self::Submit | Self::AnswerKeys | Self::Lease
        )
    }

    fn allows_input_binding(self) -> bool {
        matches!(self, Self::Lease | Self::SendText | Self::Submit)
    }

    fn supported(self) -> bool {
        cfg!(any(target_os = "macos", target_os = "linux"))
            || !(self.input() || self == Self::ClosePane)
    }
}

const ACTIONS: [Action; 9] = [
    Action::Inspect,
    Action::Focus,
    Action::SendText,
    Action::Submit,
    Action::AnswerKeys,
    Action::ClosePane,
    Action::CloseTab,
    Action::CloseWorkspace,
    Action::Lease,
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    pane_id: String,
    action: Action,
}

#[derive(Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Bind {
    #[default]
    #[serde(skip)]
    Standard,
    Input,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Execute {
    pane_id: String,
    ticket: String,
    #[serde(default)]
    bind: Bind,
    text: Option<String>,
    keys: Option<Vec<String>>,
    lease_id: Option<String>,
    ttl_ms: Option<u64>,
}

impl Execute {
    fn valid(&self, op: Action) -> bool {
        (self.bind != Bind::Input || op.allows_input_binding())
            && self.text.is_some() == (op == Action::SendText)
            && self.keys.is_some() == (op == Action::AnswerKeys)
            && (self.lease_id.is_none()
                || matches!(op, Action::SendText | Action::Submit | Action::AnswerKeys))
            && (self.ttl_ms.is_none() || op == Action::Lease)
    }
}

#[derive(Clone, PartialEq, Eq, Serialize)]
struct Target {
    workspace_id: String,
    tab_id: String,
    pane_id: String,
    terminal_id: TerminalId,
    internal_pane_id: u32,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
struct Member {
    tab_number: usize,
    internal_pane_id: u32,
    pane_id: String,
    terminal_id: TerminalId,
}

#[derive(Clone, PartialEq, Eq)]
struct Scope {
    target: Target,
    members: Vec<Member>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct MemberStamp {
    input: InputStamp,
    content: u64,
}

impl Scope {
    fn resolve(app: &App, id: &str, op: Action) -> Outcome<Self> {
        let (wi, pane) = app.parse_current_public_pane_id(id).ok_or("target_gone")?;
        let ws = &app.state.workspaces[wi];
        let ti = ws.find_tab_index_for_pane(pane).ok_or("target_gone")?;
        let tab = &ws.tabs[ti];
        let target = Target {
            workspace_id: ws.id.clone(),
            tab_id: app.public_tab_id(wi, ti).ok_or("target_gone")?,
            pane_id: id.into(),
            internal_pane_id: pane.raw(),
            terminal_id: tab.terminal_id(pane).ok_or("target_gone")?.clone(),
        };
        let mut members = Vec::new();
        for t in &ws.tabs {
            if t.number != tab.number && op != Action::CloseWorkspace {
                continue;
            }
            for (&p, state) in &t.panes {
                if p != pane && !matches!(op, Action::CloseWorkspace | Action::CloseTab) {
                    continue;
                }
                members.push(Member {
                    tab_number: t.number,
                    internal_pane_id: p.raw(),
                    pane_id: app.public_pane_id(wi, p).ok_or("target_gone")?,
                    terminal_id: state.attached_terminal_id.clone(),
                });
            }
        }
        members.sort_unstable_by_key(|m| m.internal_pane_id);
        Ok(Self { target, members })
    }

    fn runtime<'a>(&self, app: &'a App) -> Outcome<&'a TerminalRuntime> {
        app.terminal_runtimes
            .get(&self.target.terminal_id)
            .ok_or("target_gone")
    }

    fn other_member_stamps<'a>(
        &'a self,
        app: &'a App,
    ) -> impl Iterator<Item = Outcome<MemberStamp>> + 'a {
        self.members
            .iter()
            .filter(|member| member.internal_pane_id != self.target.internal_pane_id)
            .map(|member| {
                let runtime = app
                    .terminal_runtimes
                    .get(&member.terminal_id)
                    .ok_or("state_changed")?;
                let content = runtime.content_seq();
                let input = runtime.fork_stamp();
                if !content.is_multiple_of(2) || runtime.content_seq() != content {
                    return Err("state_changed");
                }
                Ok(MemberStamp { input, content })
            })
    }

    fn matches_member_stamps(&self, app: &App, stamps: &[MemberStamp]) -> bool {
        self.other_member_stamps(app)
            .eq(stamps.iter().copied().map(Ok))
    }
}

#[derive(Clone)]
struct Ticket {
    action: Action,
    scope: Scope,
    input: InputStamp,
    content: u64,
    other_member_stamps: Vec<MemberStamp>,
}

struct Lease {
    id: String,
    target: Target,
    input: InputStamp,
    connection: Arc<LeaseConnection>,
}

pub(crate) struct WindowActions {
    run_id: String,
    serial: u64,
    tickets: VecDeque<(String, Ticket)>,
    leases: HashMap<TerminalId, Lease>,
}

impl WindowActions {
    pub(crate) fn new(run_id: &str) -> Self {
        Self {
            run_id: run_id.into(),
            serial: 0,
            tickets: VecDeque::new(),
            leases: HashMap::new(),
        }
    }

    fn next_id(&mut self) -> Outcome<String> {
        self.serial = self.serial.checked_add(1).ok_or("unsupported")?;
        Ok(format!("{}-{}", self.run_id, self.serial))
    }

    pub(crate) fn dispatch(&mut self, app: &mut App, msg: Message, unavailable: bool) -> bool {
        match msg {
            Message::Release(id) => {
                self.release(&id);
                false
            }
            Message::Call {
                op,
                params,
                connection,
                reply,
            } => {
                let result = if unavailable {
                    Err("unsupported")
                } else {
                    self.call(app, &op, params, connection)
                };
                // A partial PTY write has an indeterminate outcome. Closing the connection
                // prevents a caller from interpreting it as a safe-to-retry rejection.
                if matches!(result, Err("unknown")) {
                    return false;
                }
                let result = result.unwrap_or_else(|code| json!({"code":code}));
                let changed = result["code"] == "applied"
                    && matches!(
                        op.as_str(),
                        "focus" | "close_pane" | "close_tab" | "close_workspace"
                    );
                if let Err(lost) = reply.send(result) {
                    if let Some(id) = lost.0["lease_id"].as_str() {
                        self.release(id);
                    }
                }
                changed
            }
        }
    }

    fn call(
        &mut self,
        app: &mut App,
        op: &str,
        params: Value,
        connection: Option<Arc<LeaseConnection>>,
    ) -> Outcome<Value> {
        match op {
            "capabilities" => {
                let mut ops = vec![json!("read")];
                ops.extend(ACTIONS.iter().filter(|a| a.supported()).map(|a| json!(a)));
                let mut capabilities = json!({"code":"applied","run_id":self.run_id});
                let mut features = Vec::new();
                if Action::Lease.supported() {
                    ops.push(json!("lease_release"));
                    features.push("answer_keys_lease");
                }
                if ACTIONS
                    .iter()
                    .any(|a| a.supported() && a.allows_input_binding())
                {
                    features.push("input_binding");
                }
                if !features.is_empty() {
                    capabilities["features"] = json!(features);
                }
                capabilities["operations"] = json!(ops);
                Ok(capabilities)
            }
            "read" => self.read(app, serde_json::from_value(params).map_err(|_| "invalid")?),
            "lease_release" => {
                if !Action::Lease.supported() {
                    return Err("unsupported");
                }
                let id = params
                    .get("lease_id")
                    .and_then(Value::as_str)
                    .ok_or("invalid")?;
                if !self.release(id) {
                    return Err("lease_expired");
                }
                Ok(json!({"code":"applied"}))
            }
            _ => {
                let op: Action = serde_json::from_value(json!(op)).map_err(|_| "unsupported")?;
                if !op.supported() {
                    return Err("unsupported");
                }
                let request: Execute = serde_json::from_value(params).map_err(|_| "invalid")?;
                if !request.valid(op) {
                    return Err("invalid");
                }
                self.execute(app, op, request, connection)
            }
        }
    }

    fn read(&mut self, app: &App, read: Read) -> Outcome<Value> {
        if !read.action.supported() {
            return Err("unsupported");
        }
        let scope = Scope::resolve(app, &read.pane_id, read.action)?;
        let runtime = scope.runtime(app)?;
        // Bind the other panes to the same observation as the target screen.
        let other_member_stamps = scope
            .other_member_stamps(app)
            .collect::<Outcome<Vec<_>>>()?;
        let before = runtime.fork_stamp();
        let (_, screen, content) = runtime
            .screen_text_snapshot_with_seq()
            .ok_or("state_changed")?;
        let input = runtime.fork_stamp();
        if before != input
            || runtime.content_seq() != content
            || !scope.matches_member_stamps(app, &other_member_stamps)
        {
            return Err("state_changed");
        }
        self.prune_target(&scope.target, input);
        let text =
            crate::terminal::snapshot_text(&screen.rows, screen.rows.len(), false, false).text;
        let token = self.next_id()?;
        let result = json!({"code":"applied","ticket":token,"run_id":self.run_id,"action":read.action,
            "text":text,"target":scope.target,"panes":scope.members,"pending":input.pending,"input_gen":input.generation,"content_seq":content,
            "foreground":input.foreground.map(|(pgid,start)|json!({"pgid":pgid,"start":start,"generation":input.foreground_generation}))});
        if self.tickets.len() >= MAX_TICKETS {
            self.tickets.pop_front();
        }
        self.tickets.push_back((
            token,
            Ticket {
                action: read.action,
                scope,
                input,
                content,
                other_member_stamps,
            },
        ));
        Ok(result)
    }

    fn release(&mut self, id: &str) -> bool {
        let mut live = false;
        self.leases.retain(|_, l| {
            if l.id == id {
                live = l.connection.live();
                l.connection.release();
                false
            } else {
                true
            }
        });
        live
    }

    fn prune_target(&mut self, target: &Target, input: InputStamp) {
        if let Some(lease) = self.leases.get(&target.terminal_id) {
            if lease.target != *target || lease.input != input || !lease.connection.live() {
                lease.connection.release();
                self.leases.remove(&target.terminal_id);
            }
        }
    }

    fn execute(
        &mut self,
        app: &mut App,
        op: Action,
        req: Execute,
        connection: Option<Arc<LeaseConnection>>,
    ) -> Outcome<Value> {
        let scope = Scope::resolve(app, &req.pane_id, op)?;
        let runtime = scope.runtime(app)?;
        let input = runtime.fork_stamp();
        self.prune_target(&scope.target, input);
        if op == Action::Lease && self.leases.contains_key(&scope.target.terminal_id) {
            return Err("lease_conflict");
        }
        let pos = self
            .tickets
            .iter()
            .position(|(id, _)| id == &req.ticket)
            .ok_or("state_changed")?;
        let ticket = &self.tickets[pos].1;
        if ticket.action != op || ticket.scope != scope {
            return Err("state_changed");
        }
        if (op.input() || op.closes()) && input != ticket.input {
            return Err("state_changed");
        }
        if op.input() || op == Action::ClosePane {
            if input.pending {
                return Err("state_changed");
            }
            if input.foreground.is_none() {
                return Err("unsupported");
            }
        }
        if op.closes() && !scope.matches_member_stamps(app, &ticket.other_member_stamps) {
            return Err("state_changed");
        }
        let content = (req.bind != Bind::Input).then_some(ticket.content);
        if (op.input() || op.closes()) && content.is_some_and(|seq| runtime.content_seq() != seq) {
            return Err("state_changed");
        }
        let target = &scope.target;
        let result = match op {
            Action::Lease => {
                let conn = connection.ok_or("invalid")?;
                if runtime.child_pid() != input.foreground.map(|fg| fg.0) {
                    return Err("unsupported");
                }
                if !conn.bind_shell(input.foreground.ok_or("unsupported")?) {
                    return Err("lease_expired");
                }
                let id = lease_id()?;
                self.leases.insert(
                    target.terminal_id.clone(),
                    Lease {
                        id: id.clone(),
                        target: target.clone(),
                        input,
                        connection: conn,
                    },
                );
                json!({"code":"applied","lease_id":id,"ttl_ms":req.ttl_ms.unwrap_or(30_000)})
            }
            Action::SendText | Action::Submit | Action::AnswerKeys => {
                let lease = self.leases.get_mut(&target.terminal_id);
                let shell = runtime.child_pid() == input.foreground.map(|fg| fg.0);
                let connection = match (&req.lease_id, lease.as_deref()) {
                    (Some(id), Some(l)) if l.id == *id => Some(l.connection.clone()),
                    (Some(_), _) => return Err("lease_expired"),
                    (None, Some(_)) => return Err("lease_conflict"),
                    (None, None) if shell => return Err("lease_expired"),
                    _ => None,
                };
                let bytes = encode_input(runtime, op, &req)?;
                // Once sent, even a lost receipt cannot make the ticket reusable.
                let write = runtime.fork_write(bytes, input, content, connection);
                if write.is_ok() || write == Err("unknown") {
                    self.tickets.remove(pos);
                }
                let generation = write?;
                if let Some(l) = lease {
                    l.input.generation = generation;
                }
                if req.bind == Bind::Input {
                    return Ok(json!({"code":"applied","input_gen":generation}));
                }
                return Ok(json!({"code":"applied"}));
            }
            Action::Inspect => json!({"code":"applied","target":target}),
            _ => apply_window(app, op, target)?,
        };
        if result["code"] == "applied" {
            self.tickets.remove(pos);
        }
        Ok(result)
    }
}

fn encode_input(runtime: &TerminalRuntime, op: Action, req: &Execute) -> Outcome<Vec<u8>> {
    if op == Action::SendText {
        let text = req.text.as_deref().ok_or("invalid")?;
        if text.is_empty() || text.chars().any(char::is_control) {
            return Err("invalid");
        }
        return Ok(api_helpers::encode_api_text(runtime, text));
    }
    let enter = [String::from("enter")];
    let keys = if op == Action::Submit {
        &enter[..]
    } else {
        req.keys.as_deref().ok_or("invalid")?
    };
    if keys.is_empty() {
        return Err("invalid");
    }
    let encoded = api_helpers::encode_api_keys(runtime, keys).map_err(|_| "invalid")?;
    if encoded.iter().any(Vec::is_empty) {
        return Err("invalid");
    }
    Ok(encoded.concat())
}

fn apply_window(app: &mut App, op: Action, target: &Target) -> Outcome<Value> {
    let pane = PaneTarget {
        pane_id: target.pane_id.clone(),
    };
    let wi = app
        .parse_workspace_id(&target.workspace_id)
        .ok_or("target_gone")?;
    let last = match op {
        Action::ClosePane => app
            .state
            .close_pane_would_close_workspace(wi, PaneId::from_raw(target.internal_pane_id)),
        Action::CloseTab => app.state.workspaces[wi].tabs.len() == 1,
        _ => false,
    };
    if last && app.state.workspace_close_indices(wi).len() > 1 {
        return Ok(json!({"code":"confirmation_required"}));
    }
    let response = match op {
        Action::Focus => {
            if !app.state.terminals.contains_key(&target.terminal_id) {
                return Err("target_gone");
            }
            app.handle_pane_focus(String::new(), pane)
        }
        Action::ClosePane => match app.close_pane(String::new(), &pane) {
            Ok(()) => return Ok(json!({"code":"applied"})),
            Err(error) => error,
        },
        Action::CloseTab => app.handle_tab_close(
            String::new(),
            TabTarget {
                tab_id: target.tab_id.clone(),
            },
        ),
        Action::CloseWorkspace => app.handle_workspace_close(
            String::new(),
            WorkspaceCloseParams {
                workspace_id: target.workspace_id.clone(),
                close_group: false,
            },
        ),
        _ => return Err("unsupported"),
    };
    let result: Value = serde_json::from_str(&response).map_err(|_| "unknown")?;
    if let Some(error) = result.get("error") {
        return Ok(error.clone());
    }
    Ok(json!({"code":"applied"}))
}

#[cfg(unix)]
fn lease_id() -> Outcome<String> {
    crate::platform::fork_lease_id().map_err(|_| "unsupported")
}

#[cfg(not(unix))]
fn lease_id() -> Outcome<String> {
    Err("unsupported")
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests;
