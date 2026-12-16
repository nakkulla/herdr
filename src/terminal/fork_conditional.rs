use super::TerminalRuntime;
use crate::api::fork_conditional::LeaseConnection;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct InputStamp {
    pub generation: u64,
    pub pending: bool,
    pub foreground: Option<(u32, u64)>,
    pub foreground_generation: u64,
}

impl TerminalRuntime {
    pub(crate) fn fork_stamp(&self) -> InputStamp {
        #[cfg(unix)]
        if let Some((actor, _)) = self.fork_pty() {
            return actor.fork_input_stamp();
        }
        InputStamp {
            generation: 0,
            pending: false,
            foreground: None,
            foreground_generation: 0,
        }
    }

    pub(crate) fn fork_write(
        &self,
        bytes: Vec<u8>,
        stamp: InputStamp,
        seq: Option<u64>,
        lease: Option<Arc<LeaseConnection>>,
    ) -> Result<u64, &'static str> {
        #[cfg(unix)]
        if let Some((actor, content)) = self.fork_pty() {
            return actor.fork_write(
                bytes.into(),
                stamp,
                seq.map(|n| (content.clone(), n)),
                lease,
            );
        }
        #[cfg(not(unix))]
        let _ = (bytes, stamp, seq, lease);
        Err("unsupported")
    }
}
