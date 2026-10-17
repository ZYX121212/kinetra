//! Focused causal replay for bounded motion skill plans.

use std::{error::Error, fmt};

use kinetra_core::{
    EventSequence, ExecutionEvent, ExecutionEventKind, ExecutionEventPayload, ExecutionId,
    InvocationId, PlanStepCount, SkillRunOutcome, SkillRunPhase, TimeError,
};

use crate::EventLoss;

use super::plan::ChildSettlementError;

mod machine;

use machine::SkillReplayMachine;

/// Causal field contradicted by parent or child evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillReplayField {
    /// Episode stream identity.
    Episode,
    /// Parent execution identity.
    RootExecution,
    /// External invocation identity.
    Invocation,
    /// Skill identity.
    Skill,
    /// Skill revision.
    SkillRevision,
    /// Owner principal.
    Principal,
    /// Owner session.
    Session,
    /// Immutable deadline.
    Deadline,
    /// Plan step count or order.
    PlanCount,
    /// Child role or primary index.
    ChildPosition,
    /// Child execution identity.
    ChildExecution,
    /// Child intent identity.
    ChildIntent,
    /// Exact typed motion intent.
    TypedIntent,
    /// Exact child capability.
    Capability,
    /// Parent lease validity.
    Lease,
    /// Trusted physical settlement.
    Settlement,
    /// Versioned parent progress.
    Progress,
    /// Terminal parent outcome.
    TerminalOutcome,
}

/// Reconstructed summary of a bounded parent run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillReplaySummary {
    completed_primary_steps: PlanStepCount,
    events_replayed: usize,
    invocation_id: InvocationId,
    outcome: Option<SkillRunOutcome>,
    phase: SkillRunPhase,
    root_execution_id: ExecutionId,
}

impl SkillReplaySummary {
    /// Returns the reconstructed root execution.
    #[must_use]
    pub const fn root_execution_id(self) -> ExecutionId {
        self.root_execution_id
    }
    /// Returns the reconstructed external invocation.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the exact latest parent phase.
    #[must_use]
    pub const fn phase(self) -> SkillRunPhase {
        self.phase
    }
    /// Returns the terminal outcome when present.
    #[must_use]
    pub const fn outcome(self) -> Option<SkillRunOutcome> {
        self.outcome
    }
    /// Returns only verified successful primary completions.
    #[must_use]
    pub const fn completed_primary_steps(self) -> PlanStepCount {
        self.completed_primary_steps
    }
    /// Returns the number of parent events applied.
    #[must_use]
    pub const fn events_replayed(self) -> usize {
        self.events_replayed
    }
}

/// Bounded parent/child causal validator for motion skill plans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkillCausalReplay;

impl SkillCausalReplay {
    /// Reconstructs one root from a complete episode stream.
    ///
    /// # Errors
    ///
    /// Rejects retained event loss, stream corruption, plan or typed-intent
    /// substitution, illegal parent transitions, fake settlement, and terminal
    /// summaries that disagree with reconstructed evidence.
    pub fn replay(
        root_execution_id: ExecutionId,
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
    ) -> Result<SkillReplaySummary, SkillReplayError> {
        if let Some(loss) = loss {
            return Err(SkillReplayError::IncompleteHistory(loss));
        }
        validate_stream(events)?;
        let mut machine = SkillReplayMachine::new(root_execution_id);
        for event in events {
            if event.execution_id() == root_execution_id {
                machine.apply_parent(event, events)?;
            } else if let ExecutionEventPayload::IntentProposed { proposal } = event.payload_ref() {
                machine.apply_child_proposal(proposal)?;
            }
        }
        machine.finish()
    }
}

fn validate_stream(events: &[ExecutionEvent]) -> Result<(), SkillReplayError> {
    let first = events.first().ok_or(SkillReplayError::EmptyStream)?;
    let episode = first.episode_id();
    let mut expected = EventSequence::FIRST;
    let mut last_recorded = None;
    for (position, event) in events.iter().enumerate() {
        if event.episode_id() != episode {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Episode,
            ));
        }
        if event.sequence() != expected {
            return Err(SkillReplayError::SequenceGap {
                expected,
                actual: event.sequence(),
            });
        }
        expected = expected
            .checked_next()
            .map_err(|_| SkillReplayError::SequenceOverflow)?;
        if events[..position]
            .iter()
            .any(|previous| previous.event_id_ref() == event.event_id_ref())
        {
            return Err(SkillReplayError::DuplicateEventId);
        }
        if let Some(previous) = last_recorded {
            event
                .recorded_at()
                .checked_duration_since(previous)
                .map_err(SkillReplayError::InvalidStreamTime)?;
        }
        last_recorded = Some(event.recorded_at());
    }
    Ok(())
}

/// Failure to reconstruct a bounded skill plan causally.
#[derive(Debug)]
pub enum SkillReplayError {
    /// No retained event was supplied.
    EmptyStream,
    /// Recorder overwrote required history.
    IncompleteHistory(EventLoss),
    /// Episode sequence is not contiguous.
    SequenceGap {
        /// Expected contiguous sequence.
        expected: EventSequence,
        /// Actual retained sequence.
        actual: EventSequence,
    },
    /// Sequence counter cannot advance.
    SequenceOverflow,
    /// One event identity appears more than once.
    DuplicateEventId,
    /// Stream recording time regressed or changed clock.
    InvalidStreamTime(TimeError),
    /// Parent evidence time regressed or changed clock.
    InvalidEvidenceTime(TimeError),
    /// A typed causal field contradicted earlier evidence.
    EvidenceMismatch(SkillReplayField),
    /// Parent event is illegal in the reconstructed state.
    InvalidTransition(ExecutionEventKind),
    /// Root plan proposal is absent.
    MissingPlan,
    /// Root plan never sealed all declared steps.
    UnsealedPlan,
    /// A transition was not followed by exact progress evidence.
    MissingProgress,
    /// A terminal phase lacks its terminal summary.
    MissingTerminal,
    /// Progress version reached its numeric limit.
    ProgressVersionOverflow,
    /// Physical child replay could not prove the declared settlement.
    ChildSettlement(ChildSettlementError),
}

impl fmt::Display for SkillReplayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "skill causal replay failed: {self:?}")
    }
}

impl Error for SkillReplayError {}

#[cfg(test)]
mod tests;
