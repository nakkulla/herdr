use std::collections::{BTreeMap, HashMap};
use std::ops::Deref;

use serde::{Deserialize, Deserializer, Serialize};

use super::SessionSnapshot;
use crate::app::{normalize_saved_token, App, MAX_SAVED_TOKENS};
use crate::terminal::TerminalState;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct PaneTokens {
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "read_tokens"
    )]
    pane_metadata_tokens: BTreeMap<u32, BTreeMap<String, String>>,
}

fn read_tokens<'de, D: Deserializer<'de>>(
    input: D,
) -> Result<BTreeMap<u32, BTreeMap<String, String>>, D::Error> {
    let data = serde_json::Value::deserialize(input)?;
    let mut result = BTreeMap::new();
    if let Some(panes) = data.as_object() {
        for (id, entries) in panes {
            let (Ok(id), Some(entries)) = (id.parse(), entries.as_object()) else {
                continue;
            };
            let values = entries
                .iter()
                .filter_map(|(key, value)| {
                    let value = value.as_str()?;
                    let normalized = normalize_saved_token(HashMap::from([(
                        key.clone(),
                        Some(value.to_owned()),
                    )]))
                    .ok()?;
                    (normalized.get(key)?.as_deref()? == value)
                        .then(|| (key.clone(), value.to_owned()))
                })
                .take(MAX_SAVED_TOKENS)
                .collect();
            result.insert(id, values);
        }
    }
    Ok(result)
}

impl PaneTokens {
    pub(crate) fn apply(&self, id: u32, terminal: &mut TerminalState) {
        if let Some(values) = self.pane_metadata_tokens.get(&id) {
            let patch = values
                .iter()
                .map(|(k, v)| (k.clone(), Some(v.clone())))
                .collect();
            terminal
                .metadata_tokens
                .patch(patch, None, std::time::Instant::now());
        }
    }
}

#[derive(Serialize)]
pub(crate) struct StoredSession {
    #[serde(flatten)]
    pub snapshot: SessionSnapshot,
    #[serde(flatten)]
    pub tokens: PaneTokens,
}

impl<'de> Deserialize<'de> for StoredSession {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let mut value = serde_json::Value::deserialize(input)?;
        let entries = value
            .as_object_mut()
            .and_then(|fields| fields.remove("pane_metadata_tokens"))
            .unwrap_or_default();
        Ok(Self {
            snapshot: serde_json::from_value(value).map_err(serde::de::Error::custom)?,
            tokens: PaneTokens {
                pane_metadata_tokens: read_tokens(entries).map_err(serde::de::Error::custom)?,
            },
        })
    }
}

impl Deref for StoredSession {
    type Target = SessionSnapshot;
    fn deref(&self) -> &Self::Target {
        &self.snapshot
    }
}

impl From<SessionSnapshot> for StoredSession {
    fn from(snapshot: SessionSnapshot) -> Self {
        Self {
            snapshot,
            tokens: PaneTokens::default(),
        }
    }
}

impl StoredSession {
    pub(crate) fn view(&self, enabled: bool) -> RestoreView<'_> {
        RestoreView {
            snapshot: self,
            tokens: enabled.then_some(&self.tokens),
        }
    }
}

pub(crate) struct RestoreView<'a> {
    pub snapshot: &'a SessionSnapshot,
    pub tokens: Option<&'a PaneTokens>,
}

impl<'a> From<&'a SessionSnapshot> for RestoreView<'a> {
    fn from(snapshot: &'a SessionSnapshot) -> Self {
        Self {
            snapshot,
            tokens: None,
        }
    }
}

impl App {
    pub(crate) fn capture_stored_session(&self) -> StoredSession {
        let snapshot = super::capture(
            &self.state.workspaces,
            &self.state.terminals,
            &self.terminal_runtimes,
            self.state.active,
            self.state.selected,
        );
        let mut stored = StoredSession::from(snapshot);
        if self.persist_pane_metadata_tokens {
            for tab in self.state.workspaces.iter().flat_map(|ws| &ws.tabs) {
                for (id, pane) in &tab.panes {
                    if let Some(terminal) = self.state.terminals.get(&pane.attached_terminal_id) {
                        let values = terminal.metadata_tokens.permanent_values();
                        if !values.is_empty() {
                            stored.tokens.pane_metadata_tokens.insert(id.raw(), values);
                        }
                    }
                }
            }
        }
        stored
    }
}
