//! Parent frame/session binding followed by atomic World outcome retention.
use super::{
    WorldEvidenceAccumulator, WorldEvidenceRejection, WorldSessionEvidenceExpectation,
    WorldSessionStopCause,
};
use kinetra_core::{
    CancellationReason, CorrelationId, EpisodeId, EventSequence, ExecutionTerminalReceipt,
};
use kinetra_protocol::{MessageKind, ProtocolSequence, ReceivedFrame, VerifiedMotionReceipt, wire};

/// First rejected parent receive boundary; never a physical outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldSessionReceiverRejection {
    /// Independent startup expectations are invalid.
    Configuration,
    /// Frame kind, runtime, generation or call correlation differs from startup.
    FrameScope,
    /// Evidence frame sequence duplicated or regressed, including a reader reset.
    FrameOrder,
    /// Original event/receipt retention or full independent outcome check failed.
    Evidence(WorldEvidenceRejection),
    /// Another batch arrived after a validated final receipt.
    Completed,
    /// An earlier rejected frame permanently suppressed this receiver.
    Poisoned,
}
impl std::fmt::Display for WorldSessionReceiverRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "World session receive rejected: {self:?}")
    }
}
impl std::error::Error for WorldSessionReceiverRejection {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Evidence(error) => Some(error),
            _ => None,
        }
    }
}

/// One fully retained, scope-bound batch; only this result may be acknowledged.
/// A final receipt appears only after complete independent success validation.
#[derive(Debug)]
pub struct WorldSessionReceivedBatch {
    /// Original Episode whose complete batch was retained.
    pub episode_id: EpisodeId,
    /// Original last contiguous event sequence, never a frame sequence.
    pub contiguous_sequence: EventSequence,
    /// Validated physical success, present only on the successful final batch.
    pub receipt: Option<VerifiedMotionReceipt>,
}
#[derive(Clone, Copy)]
enum Phase {
    Receiving,
    Completed,
    Failed,
}

/// Bounded parent state machine for one independently configured World call.
/// Startup expectations are frozen before any consuming frame. Header binding is
/// checked again against that startup, not merely the supplied reader's context.
/// Use a `FrameReader` before this API to validate framing/version/sequence and
/// body bounds. This receiver additionally rejects repeated/regressing evidence
/// frames across reader resets; interleaved non-evidence frames remain the reader
/// owner’s responsibility. Authentication and full runtime/source replay remain separate.
/// No actuator, model, socket, runtime or mutable global state is owned here.
pub struct WorldSessionEvidenceReceiver {
    expected: WorldSessionEvidenceExpectation,
    correlation: CorrelationId,
    retained: WorldEvidenceAccumulator,
    phase: Phase,
    last_frame_sequence: Option<ProtocolSequence>,
}
impl WorldSessionEvidenceReceiver {
    /// Freezes independent proposal/source/calibration/grant/lease policy before
    /// consuming frames and allocates the finite 4096-event retention horizon.
    /// # Errors
    /// Rejects inconsistent startup scope. Never derive this input from unchecked
    /// physical events or accept wire-provided policy as authority.
    pub fn new(
        expected: WorldSessionEvidenceExpectation,
        correlation: CorrelationId,
    ) -> Result<Self, WorldSessionReceiverRejection> {
        if !expected.configured() {
            return Err(WorldSessionReceiverRejection::Configuration);
        }
        Ok(Self {
            expected,
            correlation,
            retained: WorldEvidenceAccumulator::new(),
            phase: Phase::Receiving,
            last_frame_sequence: None,
        })
    }
    /// Borrows the unchanged retained prefix for diagnosis or later joint replay.
    #[must_use]
    pub fn retained(&self) -> &[super::RetainedExecutionEvent] {
        self.retained.retained()
    }
    /// Retains a frame only after independent identity/call binding. The final
    /// batch and receipt commit atomically after the full configured profile.
    /// Caller sends ACK only after this returns; no ACK token escapes rejection.
    /// # Errors
    /// Rejects foreign/changed scope, invalid evidence and post-completion batches.
    /// Any rejection latches failure, preserving earlier original retained events.
    pub fn retain_frame(
        &mut self,
        frame: ReceivedFrame<wire::ExecutionEventBatch>,
    ) -> Result<WorldSessionReceivedBatch, WorldSessionReceiverRejection> {
        let (episode_id, contiguous_sequence, receipt) =
            self.retain_with(frame, |retained, batch, expected| {
                let result = retained.retain_verified_session_batch(batch, expected)?;
                Ok((result.contiguous_sequence, result.receipt))
            })?;
        Ok(WorldSessionReceivedBatch {
            episode_id,
            contiguous_sequence,
            receipt,
        })
    }
    fn retain_with<T>(
        &mut self,
        frame: ReceivedFrame<wire::ExecutionEventBatch>,
        retain: impl FnOnce(
            &mut WorldEvidenceAccumulator,
            wire::ExecutionEventBatch,
            &WorldSessionEvidenceExpectation,
        ) -> Result<(u64, Option<T>), WorldEvidenceRejection>,
    ) -> Result<(EpisodeId, EventSequence, Option<T>), WorldSessionReceiverRejection> {
        use WorldSessionReceiverRejection as E;
        match self.phase {
            Phase::Failed => return Err(E::Poisoned),
            Phase::Completed => {
                self.phase = Phase::Failed;
                return Err(E::Completed);
            }
            Phase::Receiving => {}
        }
        if frame.header.kind() != MessageKind::ExecutionEventBatch
            || frame.header.runtime_id() != self.expected.world.trust.runtime
            || frame.header.generation_id() != self.expected.world.trust.generation
            || frame.header.correlation_id() != self.correlation
        {
            self.phase = Phase::Failed;
            return Err(E::FrameScope);
        }
        if self
            .last_frame_sequence
            .is_some_and(|last| frame.header.sequence().get() <= last.get())
        {
            self.phase = Phase::Failed;
            return Err(E::FrameOrder);
        }
        let sequence = frame.header.sequence();
        let result = match retain(&mut self.retained, frame.body, &self.expected) {
            Ok(value) => value,
            Err(error) => {
                self.phase = Phase::Failed;
                return Err(E::Evidence(error));
            }
        };
        let Some(first) = self.retained.retained().first() else {
            self.phase = Phase::Failed;
            return Err(E::Evidence(WorldEvidenceRejection::Stream));
        };
        let episode_id = first.event.episode_id();
        self.last_frame_sequence = Some(sequence);
        if result.1.is_some() {
            self.phase = Phase::Completed;
        }
        Ok((episode_id, EventSequence::new(result.0), result.1))
    }
}

/// One retained batch from an independently configured controlled-Stop profile.
/// The terminal receipt is exposed only after every original motion, lease,
/// cause and stationary Stop witness passes the complete final validation.
#[derive(Debug)]
pub struct WorldSessionReceivedTerminalBatch {
    /// Original Episode whose entire batch was retained.
    pub episode_id: EpisodeId,
    /// Original last contiguous event sequence, never a frame sequence.
    pub contiguous_sequence: EventSequence,
    /// Validated non-success physical outcome, only on the final batch.
    pub receipt: Option<ExecutionTerminalReceipt>,
}

/// Bounded receive state for one independently configured terminal World call.
/// Freezes the original scope, correlation and trusted expected stop cause.
/// It shares success reception's header, sequence, poison and sealing guards,
/// but accepts only the strict controlled-Stop evidence profile. A queued cancel
/// is not proof of application. Authentication and source replay remain separate.
/// Use a `FrameReader` to check framing/version/body bounds before this receiver.
/// No socket, model, runtime or actuator is owned or accessed here.
pub struct WorldSessionTerminalEvidenceReceiver {
    state: WorldSessionEvidenceReceiver,
    cause: WorldSessionStopCause,
}
impl WorldSessionTerminalEvidenceReceiver {
    /// Freezes independently established scope and cause before consuming frames.
    /// Allocates the finite 4096-event horizon outside the control path.
    /// # Errors
    /// Rejects inconsistent scope and the unsupported superseded cancellation.
    /// Never derive the expected cause from a peer-provided terminal receipt.
    pub fn new(
        expected: WorldSessionEvidenceExpectation,
        correlation: CorrelationId,
        cause: WorldSessionStopCause,
    ) -> Result<Self, WorldSessionReceiverRejection> {
        if matches!(
            cause,
            WorldSessionStopCause::Cancellation(CancellationReason::Superseded)
        ) {
            return Err(WorldSessionReceiverRejection::Configuration);
        }
        Ok(Self {
            state: WorldSessionEvidenceReceiver::new(expected, correlation)?,
            cause,
        })
    }
    /// Borrows the original retained prefix, including after a latched rejection.
    #[must_use]
    pub fn retained(&self) -> &[super::RetainedExecutionEvent] {
        self.state.retained()
    }
    /// Retains one independently scope-bound batch. The final batch commits only
    /// after full original-history validation against the frozen expected cause.
    /// Send ACK only after this returns; errors never expose a retention token.
    /// # Errors
    /// Rejects substituted headers, replayed frames, incomplete/mixed/foreign
    /// evidence and batches after completion. Every rejection poisons the receiver
    /// without changing the previously retained original prefix.
    pub fn retain_frame(
        &mut self,
        frame: ReceivedFrame<wire::ExecutionEventBatch>,
    ) -> Result<WorldSessionReceivedTerminalBatch, WorldSessionReceiverRejection> {
        let cause = self.cause;
        let (episode_id, contiguous_sequence, receipt) =
            self.state.retain_with(frame, |retained, batch, expected| {
                let result = retained.retain_terminal_session_batch(batch, expected, cause)?;
                Ok((result.contiguous_sequence, result.receipt))
            })?;
        Ok(WorldSessionReceivedTerminalBatch {
            episode_id,
            contiguous_sequence,
            receipt,
        })
    }
}

/// One scope-bound batch whose optional final result survived the complete race
/// profile. Only this returned Episode/event sequence may be acknowledged.
#[derive(Debug)]
pub struct WorldSessionReceivedOutcomeBatch {
    /// Original consuming Episode.
    pub episode_id: EpisodeId,
    /// Last original retained contiguous event sequence.
    pub contiguous_sequence: EventSequence,
    /// Independently validated complete success or permitted controlled Stop.
    pub receipt: Option<super::WorldSessionOutcomeReceipt>,
}
/// Finite parent reception of the actual World completion/stop race. Original
/// scope and trusted cause policy are immutable after construction, before any
/// consuming evidence. Success remains eligible even after a sent cancellation;
/// a peer receipt never grants cancellation/shutdown authority. Uses the same
/// header/order/poison/sealing guards as both strict single-profile receivers.
/// `FrameReader` checks framing/version/bounds first. This is not authentication,
/// source replay or a control API; no actuator/model/runtime/socket is owned.
pub struct WorldSessionOutcomeEvidenceReceiver {
    state: WorldSessionEvidenceReceiver,
    policy: super::WorldSessionStopPolicy,
}
impl WorldSessionOutcomeEvidenceReceiver {
    /// Freezes independent source/call/lease and already authorized stop policy.
    /// # Errors
    /// Rejects inconsistent startup scope. Never derive policy from peer evidence.
    pub fn new(
        expected: WorldSessionEvidenceExpectation,
        correlation: CorrelationId,
        policy: super::WorldSessionStopPolicy,
    ) -> Result<Self, WorldSessionReceiverRejection> {
        Ok(Self {
            state: WorldSessionEvidenceReceiver::new(expected, correlation)?,
            policy,
        })
    }
    /// Borrows the original retained prefix, including after a latched failure.
    #[must_use]
    pub fn retained(&self) -> &[super::RetainedExecutionEvent] {
        self.state.retained()
    }
    /// Atomically retains a scope-bound batch; final full success or independently
    /// permitted Stop validation precedes any returned ACK token.
    /// # Errors
    /// All scope/order/profile/receipt errors poison reception and preserve the
    /// prior original prefix; no token or outcome escapes a rejected final batch.
    pub fn retain_frame(
        &mut self,
        frame: ReceivedFrame<wire::ExecutionEventBatch>,
    ) -> Result<WorldSessionReceivedOutcomeBatch, WorldSessionReceiverRejection> {
        let policy = self.policy;
        let (episode_id, contiguous_sequence, receipt) =
            self.state.retain_with(frame, |retained, batch, expected| {
                let result = retained.retain_outcome_session_batch(batch, expected, policy)?;
                Ok((result.contiguous_sequence.get(), result.receipt))
            })?;
        Ok(WorldSessionReceivedOutcomeBatch {
            episode_id,
            contiguous_sequence,
            receipt,
        })
    }
}
