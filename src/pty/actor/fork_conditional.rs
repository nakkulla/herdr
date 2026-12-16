//! Recheck output and foreground identity on the thread that writes the PTY.
use super::*;
use crate::api::fork_conditional::LeaseConnection;
use std::io::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub(super) struct InputClock {
    generation: AtomicU64,
    pending: usize,
    foreground: Option<(u32, u64)>,
    foreground_generation: u64,
}

impl InputClock {
    fn observe(&mut self, foreground: Option<(u32, u64)>) -> InputStamp {
        if foreground != self.foreground {
            self.foreground = foreground;
            self.foreground_generation += 1;
        }
        InputStamp {
            generation: self.generation.load(Ordering::Relaxed),
            pending: self.pending != 0,
            foreground,
            foreground_generation: self.foreground_generation,
        }
    }

    pub(super) fn record(&mut self, submission: bool) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.pending += usize::from(submission);
    }
}

use crate::terminal::InputStamp;

impl PtyIoActorHandle {
    pub(super) fn fork_record_enqueue(&self, submission: bool) {
        self.controls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .fork_input
            .record(submission);
    }

    pub(crate) fn fork_input_stamp(&self) -> InputStamp {
        let foreground = self
            .foreground_process_group_id()
            .and_then(|pid| Some((pid, crate::platform::process_start_token(pid)?)));
        self.controls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .fork_input
            .observe(foreground)
    }

    pub(crate) fn fork_write(
        &self,
        bytes: Bytes,
        stamp: InputStamp,
        content: Option<(Arc<AtomicU64>, u64)>,
        lease: Option<Arc<LeaseConnection>>,
    ) -> Result<u64, &'static str> {
        self.validate_input_submission(&bytes)
            .map_err(|_| "invalid")?;
        let (reply, rx) = std_mpsc::channel();
        let gate = self
            .user_writes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !gate.accepting {
            return Err("target_gone");
        }
        self.data_tx
            .try_send(PtyIoDataCommand::Conditional(Box::new(Write {
                bytes,
                stamp,
                content,
                lease,
                reply,
            })))
            .map_err(|e| match e {
                mpsc::error::TrySendError::Closed(_) => "target_gone",
                mpsc::error::TrySendError::Full(_) => "state_changed",
            })?;
        self.wake_actor();
        drop(gate);
        // The app serializes subsequent local inputs until the actor reports the write.
        rx.recv_timeout(Duration::from_secs(2))
            .map_err(|_| "unknown")?
    }
}

impl PtyIoActorRunner {
    pub(super) fn fork_finish_submission(&self) {
        let mut controls = self
            .controls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        controls.fork_input.pending -= 1;
        controls
            .fork_input
            .generation
            .fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) struct Write {
    bytes: Bytes,
    stamp: InputStamp,
    content: Option<(Arc<AtomicU64>, u64)>,
    lease: Option<Arc<LeaseConnection>>,
    reply: std_mpsc::Sender<Result<u64, &'static str>>,
}

impl Write {
    pub(super) fn apply(self, actor: &mut PtyIoActorRunner) {
        // Output and input share this actor. Process already-readable output before
        // comparing its revision, even if poll woke for the command first.
        let result = if actor.state == ActorState::Running && actor.read_once() {
            self.write_once(actor)
        } else {
            Err("target_gone")
        };
        let _ = self.reply.send(result);
    }

    fn write_once(&self, actor: &PtyIoActorRunner) -> Result<u64, &'static str> {
        if actor.state != ActorState::Running {
            return Err("target_gone");
        }
        let mut controls = actor
            .controls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let input = &mut controls.fork_input;
        if !actor.pending_writes.is_empty()
            || input.pending != 0
            || self.stamp.generation != input.generation.load(Ordering::Relaxed)
        {
            return Err("state_changed");
        }
        if self.lease.as_ref().is_some_and(|lease| !lease.live()) {
            return Err("lease_expired");
        }
        let foreground =
            crate::platform::foreground_process_group_id_for_tty_fd(actor.file.as_raw_fd())
                .and_then(|pid| Some((pid, crate::platform::process_start_token(pid)?)));
        if foreground.is_none()
            || input.observe(foreground) != self.stamp
            || self
                .content
                .as_ref()
                .is_some_and(|(seq, expected)| seq.load(Ordering::Acquire) != *expected)
        {
            return Err("state_changed");
        }
        let written = actor
            .file
            .as_ref()
            .write(&self.bytes)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted => "state_changed",
                _ => "target_gone",
            })?;
        if written == 0 {
            return Err("target_gone");
        }
        let next = input.generation.fetch_add(1, Ordering::Relaxed) + 1;
        if written != self.bytes.len() {
            return Err("unknown");
        }
        Ok(next)
    }
}
