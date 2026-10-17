use std::{error::Error, fmt};

use kinetra_core::{
    DeviceDispatchAck, ExecutionEvent, ExecutionEventPayload, ExecutionId, IntentId,
    IntentProposal, MotionObservation, Timestamp, VerificationConclusion, WorldMotionIntent,
};

use crate::{
    CalibrationHistoryReplayError, CalibrationSourceHistory, CausalReplay, EventLoss, ReplayError,
    ReplayPhase, ReplaySummary, WorldHistoryReplayError, WorldReplayConfig, WorldSourceHistory,
};

pub use kinetra_core::SkillChildSettlementKind as ChildSettlementKind;

/// Non-forgeable child settlement emitted by the trusted motion adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChildSettlement {
    execution_id: ExecutionId,
    intent_id: IntentId,
    kind: ChildSettlementKind,
    settled_at: Timestamp,
}

impl ChildSettlement {
    // Only semantic activation may use this after the original pure bridge refused.
    // That API consumes Bound -> Executing once and has never submitted a request.
    pub(in crate::semantic) fn bridge_refused(
        proposal: &IntentProposal<WorldMotionIntent>,
        at: Timestamp,
    ) -> Self {
        Self {
            execution_id: proposal.execution_id(),
            intent_id: proposal.intent_id(),
            kind: ChildSettlementKind::FailedBeforePhysicalEffect,
            settled_at: at,
        }
    }

    /// Returns the child execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns the child intent identity.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent_id
    }
    /// Returns the trusted physical classification.
    #[must_use]
    pub const fn kind(self) -> ChildSettlementKind {
        self.kind
    }
    /// Returns when settlement evidence became authoritative.
    #[must_use]
    pub const fn settled_at(self) -> Timestamp {
        self.settled_at
    }

    #[cfg(test)]
    pub(crate) const fn test_only(
        execution_id: ExecutionId,
        intent_id: IntentId,
        kind: ChildSettlementKind,
        settled_at: Timestamp,
    ) -> Self {
        Self {
            execution_id,
            intent_id,
            kind,
            settled_at,
        }
    }
}

/// Converts replay-validated motion evidence into a child settlement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct MotionChildSettlementAdapter;

impl MotionChildSettlementAdapter {
    /// Replays a complete episode and classifies one terminal motion child.
    ///
    /// # Errors
    ///
    /// Returns [`ChildSettlementError`] for causal corruption, retained event
    /// loss, missing intent identity, or a nonterminal child.
    pub fn from_events(
        execution_id: ExecutionId,
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
    ) -> Result<ChildSettlement, ChildSettlementError> {
        let summary = CausalReplay::replay(execution_id, events, loss)
            .map_err(ChildSettlementError::Replay)?;
        classify(execution_id, events, &summary)
    }
}

/// Converts complete source-linked World execution into trusted child settlement.
///
/// Replay runs outside the control path and proves consistency, not publisher
/// authenticity, missing records, native inference or certified physical safety.
/// Runtime/generation and authenticated source ownership must be joined by the
/// composition owner. Configuration must come from independent trusted limits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct WorldChildSettlementAdapter;
impl WorldChildSettlementAdapter {
    /// Joins nonvisual World decisions to complete original accepted source frames.
    ///
    /// # Errors
    /// Rejects visual configuration without independent calibration history,
    /// corrupt/lossy sources, invalid motion causality or nonterminal execution.
    pub fn from_world_sources<const CAPACITY: usize>(
        execution_id: ExecutionId,
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
        world: WorldSourceHistory<'_>,
        config: WorldReplayConfig,
    ) -> Result<ChildSettlement, ChildSettlementError> {
        Self::world_outcome::<CAPACITY>(execution_id, events, loss, world, config)
            .map(WorldChildOutcome::settlement)
    }
    /// Derives original typed intent, acknowledgement and feedback after full World replay.
    /// # Errors
    /// Rejects the same source/lifetime/terminal violations as `from_world_sources`.
    pub fn world_outcome<const CAPACITY: usize>(
        execution_id: ExecutionId,
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
        world: WorldSourceHistory<'_>,
        config: WorldReplayConfig,
    ) -> Result<WorldChildOutcome, ChildSettlementError> {
        if config.requires_visual_calibration() {
            return Err(ChildSettlementError::CalibrationRequired);
        }
        let summary = CausalReplay::replay_world_with_source::<CAPACITY>(
            execution_id,
            events,
            loss,
            world,
            config,
        )
        .map_err(|e| ChildSettlementError::WorldReplay(Box::new(e)))?;
        derive_world_outcome(execution_id, events, &summary)
    }
    /// Joins visual World execution with original World and calibration histories.
    ///
    /// # Errors
    /// Rejects missing independent visual limits, incomplete/substituted source
    /// histories, invalid physical causality or nonterminal child execution.
    pub fn from_visual_sources<const CAPACITY: usize>(
        execution_id: ExecutionId,
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
        world: WorldSourceHistory<'_>,
        calibration: &CalibrationSourceHistory<'_>,
        config: WorldReplayConfig,
    ) -> Result<ChildSettlement, ChildSettlementError> {
        Self::visual_outcome::<CAPACITY>(execution_id, events, loss, world, calibration, config)
            .map(WorldChildOutcome::settlement)
    }
    /// Derives original typed intent and measured feedback after independent three-stream replay.
    /// # Errors
    /// Rejects the same calibration/source/terminal violations as `from_visual_sources`.
    pub fn visual_outcome<const CAPACITY: usize>(
        execution_id: ExecutionId,
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
        world: WorldSourceHistory<'_>,
        calibration: &CalibrationSourceHistory<'_>,
        config: WorldReplayConfig,
    ) -> Result<WorldChildOutcome, ChildSettlementError> {
        let summary = CausalReplay::replay_world_with_visual_sources::<CAPACITY>(
            execution_id,
            events,
            loss,
            world,
            calibration,
            config,
        )
        .map_err(|e| ChildSettlementError::VisualReplay(Box::new(e)))?;
        derive_world_outcome(execution_id, events, &summary)
    }
}
/// Immutable original World outcome; production fields cannot be caller-authored.
/// Copying evidence grants no permission; task consumers must reject duplicate use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldChildOutcome {
    settlement: ChildSettlement,
    proposal: IntentProposal<WorldMotionIntent>,
    acknowledgement: Option<DeviceDispatchAck>,
    observation: Option<MotionObservation>,
}
impl WorldChildOutcome {
    #[cfg(test)]
    pub(crate) const fn test_only(
        settlement: ChildSettlement,
        proposal: &IntentProposal<WorldMotionIntent>,
        acknowledgement: Option<DeviceDispatchAck>,
        observation: Option<MotionObservation>,
    ) -> Self {
        Self {
            settlement,
            proposal: *proposal,
            acknowledgement,
            observation,
        }
    }
    /// Returns the original trusted child classification and identity.
    #[must_use]
    pub const fn settlement(self) -> ChildSettlement {
        self.settlement
    }
    /// Returns the complete original proposal, including immutable task scope and admission.
    #[must_use]
    pub const fn proposal(&self) -> &IntentProposal<WorldMotionIntent> {
        &self.proposal
    }
    /// Returns the complete original World intent, never a refreshed selection.
    #[must_use]
    pub const fn intent(self) -> WorldMotionIntent {
        *self.proposal.intent()
    }
    /// Returns the last original device acknowledgement, if retained.
    #[must_use]
    pub const fn acknowledgement(self) -> Option<DeviceDispatchAck> {
        self.acknowledgement
    }
    /// Returns last actual recorded child feedback, if retained.
    #[must_use]
    pub const fn observation(self) -> Option<MotionObservation> {
        self.observation
    }
}
fn derive_world_outcome(
    execution_id: ExecutionId,
    events: &[ExecutionEvent],
    summary: &ReplaySummary,
) -> Result<WorldChildOutcome, ChildSettlementError> {
    let settlement = classify(execution_id, events, summary)?;
    let mut original_proposal = None;
    let mut acknowledgement = None;
    let mut observation = None;
    for event in events.iter().filter(|e| e.execution_id() == execution_id) {
        match event.payload() {
            ExecutionEventPayload::WorldIntentProposed { proposal } => {
                original_proposal = Some(proposal);
            }
            ExecutionEventPayload::Acknowledged {
                acknowledgement: ack,
            } => acknowledgement = Some(ack),
            ExecutionEventPayload::Observed {
                observation: observed,
            } => observation = Some(observed),
            _ => {}
        }
    }
    Ok(WorldChildOutcome {
        settlement,
        proposal: original_proposal.ok_or(ChildSettlementError::MissingWorldIntent)?,
        acknowledgement,
        observation,
    })
}

fn classify(
    execution_id: ExecutionId,
    events: &[ExecutionEvent],
    summary: &ReplaySummary,
) -> Result<ChildSettlement, ChildSettlementError> {
    let mut intent_id = None;
    let mut permit_used = false;
    let mut dispatched = false;
    let mut stationary_observation = false;
    let mut fallback_verified = false;
    let mut settled_at = None;
    for event in events
        .iter()
        .filter(|event| event.execution_id() == execution_id)
    {
        settled_at = Some(event.evidence_at());
        match event.payload() {
            ExecutionEventPayload::IntentProposed { proposal } => {
                intent_id = Some(proposal.intent_id());
            }
            ExecutionEventPayload::WorldIntentProposed { proposal } => {
                intent_id = Some(proposal.intent_id());
            }
            ExecutionEventPayload::Requested {
                intent_id: child_intent,
                ..
            } => intent_id = Some(child_intent),
            ExecutionEventPayload::PermitUsed { evidence, .. } => {
                permit_used = true;
                intent_id = Some(evidence.subject().intent_id());
            }
            ExecutionEventPayload::Dispatched { .. } => dispatched = true,
            ExecutionEventPayload::Observed { observation } => {
                stationary_observation = observation.velocity().is_stationary();
            }
            ExecutionEventPayload::FallbackVerified { conclusion, .. } => {
                fallback_verified = conclusion == VerificationConclusion::Verified;
            }
            ExecutionEventPayload::Terminal { receipt } => {
                intent_id = Some(receipt.intent_id());
            }
            _ => {}
        }
    }
    let intent_id = intent_id.ok_or(ChildSettlementError::MissingIntentIdentity)?;
    let settled_at = settled_at.ok_or(ChildSettlementError::MissingTerminalTime)?;
    let kind = match summary.phase() {
        ReplayPhase::Completed => match summary.conclusion() {
            Some(VerificationConclusion::Verified) => ChildSettlementKind::VerifiedSuccess,
            Some(VerificationConclusion::OutcomeMismatch) if stationary_observation => {
                ChildSettlementKind::VerifiedSafeFailure
            }
            Some(VerificationConclusion::OutcomeMismatch) | None => {
                ChildSettlementKind::PhysicalStateUncertain
            }
        },
        ReplayPhase::Terminal if !permit_used && !dispatched => {
            ChildSettlementKind::FailedBeforePhysicalEffect
        }
        ReplayPhase::Terminal if fallback_verified => ChildSettlementKind::VerifiedFallback,
        ReplayPhase::Terminal => ChildSettlementKind::PhysicalStateUncertain,
        phase => return Err(ChildSettlementError::NotTerminal(phase)),
    };
    Ok(ChildSettlement {
        execution_id,
        intent_id,
        kind,
        settled_at,
    })
}

/// Failure to derive trusted child settlement.
#[derive(Debug)]
pub enum ChildSettlementError {
    /// Child causal replay rejected the event stream.
    Replay(ReplayError),
    /// Visual execution needs independent accepted calibration history.
    CalibrationRequired,
    /// World execution and original source history did not join.
    WorldReplay(Box<WorldHistoryReplayError>),
    /// Visual execution, World source and calibration history did not join.
    VisualReplay(Box<CalibrationHistoryReplayError>),
    /// No retained child event exposed its intent identity.
    MissingIntentIdentity,
    /// No original World proposal was retained.
    MissingWorldIntent,
    /// No retained child event exposed a settlement time.
    MissingTerminalTime,
    /// Child stream has not reached a terminal physical phase.
    NotTerminal(ReplayPhase),
}

impl fmt::Display for ChildSettlementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "cannot derive child settlement: {self:?}")
    }
}
impl Error for ChildSettlementError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Replay(e) => Some(e),
            Self::WorldReplay(e) => Some(e.as_ref()),
            Self::VisualReplay(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}
