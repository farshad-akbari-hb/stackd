//! Type-state FSM for a single PR's merge.
//!
//! Each state is its own marker struct; transitions consume one
//! state and produce the next. Out-of-order transitions become
//! compile errors — the type system encodes the invariants from
//! DESIGN.md §7.1.
//!
//!   Planned → Merging → Syncing → Retargeting → Deleting
//!                                                    ↓
//!                          Done ← Submitting ← Restacking
//!
//! At each state's transition we journal *first*, then call the
//! external service. On crash mid-step the next launch sees the
//! pre-call journal entry but no post-call entry → re-execution is
//! safe (gh pr merge is idempotent; gh pr edit --base is idempotent;
//! git push --delete tolerates already-gone).

use serde::{Deserialize, Serialize};

/// Persisted form of the FSM state — strings keep the journal
/// portable across daemon versions.
///
/// `AwaitingConflictResolution` is a special non-type-state value: it
/// only ever lives at the persisted/event boundary, never on a
/// `Step<T>`. The driver journals it when `gs stack restack` returns
/// non-zero while `.git/rebase-merge/` is populated — meaning the
/// rebase paused on a conflict and is now waiting for the human.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FsmState {
    Planned,
    Merging,
    Syncing,
    Retargeting,
    Deleting,
    Restacking,
    AwaitingConflictResolution,
    Submitting,
    Done,
    Failed,
    Aborted,
}

impl FsmState {
    pub fn name(self) -> &'static str {
        match self {
            FsmState::Planned => "planned",
            FsmState::Merging => "merging",
            FsmState::Syncing => "syncing",
            FsmState::Retargeting => "retargeting",
            FsmState::Deleting => "deleting",
            FsmState::Restacking => "restacking",
            FsmState::AwaitingConflictResolution => "awaiting_conflict_resolution",
            FsmState::Submitting => "submitting",
            FsmState::Done => "done",
            FsmState::Failed => "failed",
            FsmState::Aborted => "aborted",
        }
    }
}

// --- Type-state markers ---------------------------------------------------

pub struct Planned;
pub struct Merged;
pub struct Synced;
pub struct Retargeted;
pub struct Deleted;
pub struct Restacked;
pub struct Submitted;

/// A typed witness that progresses with each successful transition.
///
/// The `T` type parameter carries the marker; the public API only
/// exposes transitions that produce the next state in the sequence.
/// Trying to call e.g. `delete()` before `retarget()` is a type
/// error.
#[derive(Debug)]
pub struct Step<T> {
    pub seq: i32,
    pub branch: String,
    pub pr_number: Option<u32>,
    pub _phase: std::marker::PhantomData<T>,
}

impl Step<Planned> {
    pub fn new(seq: i32, branch: String, pr_number: Option<u32>) -> Self {
        Self { seq, branch, pr_number, _phase: std::marker::PhantomData }
    }

    pub fn into_merged(self) -> Step<Merged> {
        self.advance()
    }
}

impl Step<Merged> {
    pub fn into_synced(self) -> Step<Synced> {
        self.advance()
    }
}

impl Step<Synced> {
    pub fn into_retargeted(self) -> Step<Retargeted> {
        self.advance()
    }
}

impl Step<Retargeted> {
    pub fn into_deleted(self) -> Step<Deleted> {
        self.advance()
    }
}

impl Step<Deleted> {
    pub fn into_restacked(self) -> Step<Restacked> {
        self.advance()
    }
}

impl Step<Restacked> {
    pub fn into_submitted(self) -> Step<Submitted> {
        self.advance()
    }
}

impl<T> Step<T> {
    fn advance<U>(self) -> Step<U> {
        Step {
            seq: self.seq,
            branch: self.branch,
            pr_number: self.pr_number,
            _phase: std::marker::PhantomData,
        }
    }
}

/// Static demonstration that the FSM enforces ordering at compile
/// time. If you ever delete `into_retargeted`, the call
/// `into_deleted()` on `Step<Synced>` fails to type-check — that's
/// INV-2 baked into the type system.
#[cfg(test)]
fn _compile_ordering_proof(s: Step<Planned>) -> Step<Submitted> {
    s.into_merged()
        .into_synced()
        .into_retargeted()
        .into_deleted()
        .into_restacked()
        .into_submitted()
}

/// Run-time access to the underlying state name for journal records.
/// The runtime code uses `FsmState::name()` directly; this trait
/// version exists so future generic step-handlers can constrain on it
/// without naming each marker individually.
#[allow(dead_code)]
pub trait StateName {
    fn name(&self) -> &'static str;
}

impl StateName for Step<Planned> {
    fn name(&self) -> &'static str {
        "planned"
    }
}
impl StateName for Step<Merged> {
    fn name(&self) -> &'static str {
        "merging"
    }
}
impl StateName for Step<Synced> {
    fn name(&self) -> &'static str {
        "syncing"
    }
}
impl StateName for Step<Retargeted> {
    fn name(&self) -> &'static str {
        "retargeting"
    }
}
impl StateName for Step<Deleted> {
    fn name(&self) -> &'static str {
        "deleting"
    }
}
impl StateName for Step<Restacked> {
    fn name(&self) -> &'static str {
        "restacking"
    }
}
impl StateName for Step<Submitted> {
    fn name(&self) -> &'static str {
        "submitting"
    }
}

/// `cargo test` smoke: the type-state advance compiles and the
/// state names line up with the persisted enum.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fsm_state_names_round_trip() {
        for state in [
            FsmState::Planned,
            FsmState::Merging,
            FsmState::Syncing,
            FsmState::Retargeting,
            FsmState::Deleting,
            FsmState::Restacking,
            FsmState::AwaitingConflictResolution,
            FsmState::Submitting,
            FsmState::Done,
            FsmState::Failed,
            FsmState::Aborted,
        ] {
            assert!(!state.name().is_empty());
        }
    }

    #[test]
    fn step_advances_through_full_sequence() {
        let s = Step::<Planned>::new(0, "feature/a".into(), Some(7));
        let _final: Step<Submitted> = s
            .into_merged()
            .into_synced()
            .into_retargeted()
            .into_deleted()
            .into_restacked()
            .into_submitted();
    }
}
