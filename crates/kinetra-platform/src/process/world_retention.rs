//! Atomic batch retention for the finite visual World profile, outside control.
use super::{
    EVENT_BOUND, RetainedExecutionEvent, WorldEvidenceExpectation, WorldEvidenceRejection,
    WorldReceiptRejection as R, WorldSessionEvidenceExpectation, validate_verified_world_evidence,
    validate_verified_world_session_evidence,
};
use kinetra_core::{ClockId, ClockKind, EpisodeId, ExecutionEventKind, ExecutionId};
use kinetra_protocol::{
    VerifiedMotionReceipt, decode_execution_event, decode_verified_motion_receipt, wire,
};

const BATCH_BOUND: usize = 13;

/// Retained World session batch; its contiguous sequence is safe to acknowledge.
/// A successful receipt is exposed only after the complete independent profile
/// was validated atomically with the final batch, never from a wire flag alone.
#[derive(Debug)]
pub struct WorldSessionBatchRetention {
    /// Final original contiguous sequence committed by this batch.
    pub contiguous_sequence: u64,
    /// Fully checked success receipt, present only on the final batch.
    pub receipt: Option<VerifiedMotionReceipt>,
}

/// Atomically retained batch for independently expected non-success Stop.
#[derive(Debug)]
pub struct WorldSessionTerminalBatchRetention {
    /// Final contiguous original event sequence, safe for a later ACK.
    pub contiguous_sequence: u64,
    /// Complete independently verified terminal receipt, only on the final batch.
    pub receipt: Option<kinetra_core::ExecutionTerminalReceipt>,
}

/// Independently authorized terminal possibilities, frozen before evidence.
/// Every policy permits only a fully proven expiry of the original lease plus
/// valid recorded renewals, or expiry of the exact original task deadline with
/// a live session and independently checked physical Stop. Cancellation/shutdown require trusted parent actions;
/// never select this policy from peer receipts or event payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldSessionStopPolicy {
    /// No caller cancellation or shutdown was sent; proven lease/task expiry is allowed.
    WatchdogOnly,
    /// Original scoped caller cancellation was sent; completion may win the race.
    CallerCancellation,
    /// Trusted session shutdown was sent; completion may win the race.
    Shutdown,
    /// Both original caller cancellation and session shutdown were sent.
    CallerCancellationAndShutdown,
}
impl WorldSessionStopPolicy {
    fn permits_terminal(
        self,
        events: &[RetainedExecutionEvent],
        expected: &WorldSessionEvidenceExpectation,
        receipt: kinetra_core::ExecutionTerminalReceipt,
    ) -> bool {
        use super::{
            WorldSessionStopCause as Cause, validate_terminal_world_session_evidence as validate,
        };
        use kinetra_core::CancellationReason;
        validate(events, expected, Cause::WatchdogExpired, receipt).is_ok()
            || validate(events, expected, Cause::TaskDeadlineExceeded, receipt).is_ok()
            || matches!(
                self,
                Self::CallerCancellation | Self::CallerCancellationAndShutdown
            ) && validate(
                events,
                expected,
                Cause::Cancellation(CancellationReason::CallerRequested),
                receipt,
            )
            .is_ok()
            || matches!(self, Self::Shutdown | Self::CallerCancellationAndShutdown)
                && validate(
                    events,
                    expected,
                    Cause::Cancellation(CancellationReason::Shutdown),
                    receipt,
                )
                .is_ok()
    }
}

/// Complete physical result validated against independent original expectations.
#[derive(Debug)]
pub enum WorldSessionOutcomeReceipt {
    /// Successful completion, even if an independently queued cancellation lost.
    Verified(Box<VerifiedMotionReceipt>),
    /// Non-success controlled Stop, proven against an independently allowed cause.
    Terminated(kinetra_core::ExecutionTerminalReceipt),
}
/// Atomically retained batch; final outcome is absent until full validation.
#[derive(Debug)]
pub struct WorldSessionOutcomeBatchRetention {
    /// Last original contiguous event sequence retained, safe for a later ACK.
    pub contiguous_sequence: kinetra_core::EventSequence,
    /// Fully validated final success or permitted terminal outcome.
    pub receipt: Option<WorldSessionOutcomeReceipt>,
}

/// Preallocated, non-control parent retention for one visual World invocation.
/// At most 4096 events, 13 per batch. No event is acknowledged before its complete
/// batch is retained. A malformed batch latches rejection; it cannot be retried
/// as another invocation. Transport header/session/generation checks are separate.
pub struct WorldEvidenceAccumulator {
    retained: Vec<RetainedExecutionEvent>,
    episode: Option<EpisodeId>,
    execution: Option<ExecutionId>,
    clock: Option<ClockId>,
    poisoned: bool,
    session_completed: bool,
}
impl Default for WorldEvidenceAccumulator {
    fn default() -> Self {
        Self::new()
    }
}
impl WorldEvidenceAccumulator {
    /// Allocates the full finite horizon before any batch arrives; not a control API.
    #[must_use]
    pub fn new() -> Self {
        Self {
            retained: Vec::with_capacity(EVENT_BOUND),
            episode: None,
            execution: None,
            clock: None,
            poisoned: false,
            session_completed: false,
        }
    }
    /// Borrows original typed events, including every World/visual witness.
    /// A retained prefix alone does not establish successful physical completion.
    #[must_use]
    pub fn retained(&self) -> &[RetainedExecutionEvent] {
        &self.retained
    }

    /// Atomically decodes and retains a batch in the original Monotonic clock.
    /// Returns its final contiguous sequence, available for a subsequent ACK.
    /// Receipt flags are only syntax-checked here; they are never accepted outcomes.
    /// Call outside control, after independent header/session/generation validation.
    /// # Errors
    /// Rejects bounds, duplicates, missing identities, changed execution/clock,
    /// mixed Episodes, clock rewriting, time regression and malformed receipts.
    /// An error permanently suppresses this accumulator and retains no batch prefix.
    pub fn retain(
        &mut self,
        batch: wire::ExecutionEventBatch,
        execution: ExecutionId,
        clock: ClockId,
    ) -> Result<u64, WorldEvidenceRejection> {
        if self.poisoned {
            return Err(WorldEvidenceRejection::Poisoned);
        }
        let result = if self.session_completed {
            Err(WorldEvidenceRejection::Stream)
        } else {
            self.decode_batch(batch, execution, clock)
        };
        match result {
            Err(error) => {
                self.poisoned = true;
                Err(error)
            }
            Ok(decoded) => {
                self.episode = Some(decoded[0].event.episode_id());
                self.execution = Some(execution);
                self.clock = Some(clock);
                self.retained.extend(decoded);
                Ok(self.retained.len() as u64 - 1)
            }
        }
    }
    /// Atomically retains one batch for a trusted finite World session. The final
    /// `VerificationCompleted` event requires exactly one success receipt; no receipt
    /// is accepted before full original history and the independent scope match.
    /// Only the returned contiguous sequence may be acknowledged. Header, generation,
    /// correlation and session checks must precede this call. This is outside control.
    /// # Errors
    /// Any invalid receipt, incomplete/future success, mixed outcome, missing final
    /// receipt or post-completion batch poisons the store without committing any
    /// events from that batch. Earlier retained prefixes remain available.
    pub fn retain_verified_session_batch(
        &mut self,
        mut batch: wire::ExecutionEventBatch,
        expected: &WorldSessionEvidenceExpectation,
    ) -> Result<WorldSessionBatchRetention, WorldEvidenceRejection> {
        if self.poisoned {
            return Err(WorldEvidenceRejection::Poisoned);
        }
        let checked = (|| {
            receipt_mode(&batch, self.session_completed)?;
            if batch.non_success_receipt.is_some() {
                return Err(WorldEvidenceRejection::Receipt(R::UnexpectedKind));
            }
            let receipt = batch
                .terminal_receipt
                .take()
                .map(decode_verified_motion_receipt)
                .transpose()
                .map_err(|error| WorldEvidenceRejection::Receipt(R::Decode(error)))?;
            let decoded = self.decode_batch(
                batch,
                expected.world.proposal.execution_id(),
                expected.world.clock,
            )?;
            let contains_final = decoded
                .iter()
                .any(|e| e.event.kind() == ExecutionEventKind::VerificationCompleted);
            if contains_final != receipt.is_some() {
                return Err(WorldEvidenceRejection::Receipt(R::Presence));
            }
            if let Some(receipt) = &receipt {
                // Trial history is bounded and created on the non-control parent.
                // A failed final join cannot mutate retention or permit an ACK.
                let mut trial = Vec::with_capacity(self.retained.len() + decoded.len());
                trial.extend_from_slice(&self.retained);
                trial.extend_from_slice(&decoded);
                validate_verified_world_session_evidence(&trial, expected, receipt)?;
            }
            Ok((decoded, receipt))
        })();
        match checked {
            Err(error) => {
                self.poisoned = true;
                Err(error)
            }
            Ok((decoded, receipt)) => {
                self.episode = Some(decoded[0].event.episode_id());
                self.execution = Some(expected.world.proposal.execution_id());
                self.clock = Some(expected.world.clock);
                self.session_completed = receipt.is_some();
                self.retained.extend(decoded);
                Ok(WorldSessionBatchRetention {
                    contiguous_sequence: self.retained.len() as u64 - 1,
                    receipt,
                })
            }
        }
    }
    /// Retains original terminal history atomically. The final Terminal event
    /// requires its exact non-success receipt and complete independent Stop
    /// profile before returning an ACK sequence. Invoke outside control, after
    /// separately freezing call/header/source/session scope and expected cause.
    /// # Errors
    /// Any missing, early, malformed, mixed or mismatched final receipt poisons
    /// retention without committing a batch prefix. Completed history is sealed.
    pub fn retain_terminal_session_batch(
        &mut self,
        mut batch: wire::ExecutionEventBatch,
        expected: &WorldSessionEvidenceExpectation,
        cause: super::WorldSessionStopCause,
    ) -> Result<WorldSessionTerminalBatchRetention, WorldEvidenceRejection> {
        if self.poisoned {
            return Err(WorldEvidenceRejection::Poisoned);
        }
        let checked = (|| {
            receipt_mode(&batch, self.session_completed)?;
            if batch.terminal_receipt.is_some() {
                return Err(WorldEvidenceRejection::Receipt(R::UnexpectedKind));
            }
            let receipt = batch
                .non_success_receipt
                .take()
                .map(kinetra_protocol::decode_terminal_receipt)
                .transpose()
                .map_err(|error| WorldEvidenceRejection::Receipt(R::Decode(error)))?;
            let decoded = self.decode_batch(
                batch,
                expected.world.proposal.execution_id(),
                expected.world.clock,
            )?;
            let contains_final = decoded
                .iter()
                .any(|e| e.event.kind() == ExecutionEventKind::Terminal);
            if decoded
                .iter()
                .any(|e| e.event.kind() == ExecutionEventKind::VerificationCompleted)
            {
                return Err(WorldEvidenceRejection::Receipt(R::UnexpectedKind));
            }
            if contains_final != receipt.is_some() {
                return Err(WorldEvidenceRejection::Receipt(R::Presence));
            }
            if let Some(receipt) = receipt {
                let mut trial = Vec::with_capacity(self.retained.len() + decoded.len());
                trial.extend_from_slice(&self.retained);
                trial.extend_from_slice(&decoded);
                super::validate_terminal_world_session_evidence(&trial, expected, cause, receipt)?;
            }
            Ok((decoded, receipt))
        })();
        match checked {
            Err(error) => {
                self.poisoned = true;
                Err(error)
            }
            Ok((decoded, receipt)) => {
                self.episode = Some(decoded[0].event.episode_id());
                self.execution = Some(expected.world.proposal.execution_id());
                self.clock = Some(expected.world.clock);
                self.session_completed = receipt.is_some();
                self.retained.extend(decoded);
                Ok(WorldSessionTerminalBatchRetention {
                    contiguous_sequence: self.retained.len() as u64 - 1,
                    receipt,
                })
            }
        }
    }
    /// Retains a batch for the actual success/cancellation/expiry race. The
    /// trusted policy is established before consuming evidence; peer fields never
    /// authorize a cause. Final history commits only after the full corresponding
    /// original profile, without discarding prior motion or heartbeat events.
    /// At most three finite terminal profiles are evaluated outside control.
    /// Header/correlation binding must precede this API; ACK follows its result.
    /// # Errors
    /// Missing, mixed, malformed, premature or disallowed outcomes poison this
    /// store and preserve the earlier original prefix. Completion seals all modes.
    pub fn retain_outcome_session_batch(
        &mut self,
        mut batch: wire::ExecutionEventBatch,
        expected: &WorldSessionEvidenceExpectation,
        policy: WorldSessionStopPolicy,
    ) -> Result<WorldSessionOutcomeBatchRetention, WorldEvidenceRejection> {
        if self.poisoned {
            return Err(WorldEvidenceRejection::Poisoned);
        }
        let checked = (|| {
            receipt_mode(&batch, self.session_completed)?;
            let verified = batch
                .terminal_receipt
                .take()
                .map(decode_verified_motion_receipt)
                .transpose()
                .map_err(|error| WorldEvidenceRejection::Receipt(R::Decode(error)))?;
            let terminal = batch
                .non_success_receipt
                .take()
                .map(kinetra_protocol::decode_terminal_receipt)
                .transpose()
                .map_err(|error| WorldEvidenceRejection::Receipt(R::Decode(error)))?;
            let decoded = self.decode_batch(
                batch,
                expected.world.proposal.execution_id(),
                expected.world.clock,
            )?;
            let has_verified = decoded
                .iter()
                .any(|e| e.event.kind() == ExecutionEventKind::VerificationCompleted);
            let has_terminal = decoded
                .iter()
                .any(|e| e.event.kind() == ExecutionEventKind::Terminal);
            if has_verified && has_terminal {
                return Err(WorldEvidenceRejection::Receipt(R::MixedOutcomes));
            }
            if has_verified != verified.is_some() || has_terminal != terminal.is_some() {
                return Err(WorldEvidenceRejection::Receipt(R::Presence));
            }
            let receipt = if verified.is_some() || terminal.is_some() {
                let mut trial = Vec::with_capacity(self.retained.len() + decoded.len());
                trial.extend_from_slice(&self.retained);
                trial.extend_from_slice(&decoded);
                if let Some(receipt) = verified {
                    validate_verified_world_session_evidence(&trial, expected, &receipt)?;
                    Some(WorldSessionOutcomeReceipt::Verified(Box::new(receipt)))
                } else if let Some(receipt) = terminal {
                    if !policy.permits_terminal(&trial, expected, receipt) {
                        return Err(WorldEvidenceRejection::Receipt(R::UnprovenTermination));
                    }
                    Some(WorldSessionOutcomeReceipt::Terminated(receipt))
                } else {
                    None
                }
            } else {
                None
            };
            Ok((decoded, receipt))
        })();
        match checked {
            Err(error) => {
                self.poisoned = true;
                Err(error)
            }
            Ok((decoded, receipt)) => {
                self.episode = Some(decoded[0].event.episode_id());
                self.execution = Some(expected.world.proposal.execution_id());
                self.clock = Some(expected.world.clock);
                self.session_completed = receipt.is_some();
                self.retained.extend(decoded);
                Ok(WorldSessionOutcomeBatchRetention {
                    contiguous_sequence: kinetra_core::EventSequence::new(
                        self.retained.len() as u64 - 1,
                    ),
                    receipt,
                })
            }
        }
    }
    fn decode_batch(
        &self,
        batch: wire::ExecutionEventBatch,
        execution: ExecutionId,
        clock: ClockId,
    ) -> Result<Vec<RetainedExecutionEvent>, WorldEvidenceRejection> {
        let invalid = WorldEvidenceRejection::Stream;
        if batch.events.is_empty()
            || batch.events.len() > BATCH_BOUND
            || self.retained.len() + batch.events.len() > EVENT_BOUND
            || batch.first_sequence != self.retained.len() as u64
            || execution.as_u128() == 0
            || self.execution.is_some_and(|owned| owned != execution)
            || self.clock.is_some_and(|owned| owned != clock)
            || batch.gripper_receipt.is_some()
            || (batch.terminal_receipt.is_some() && batch.non_success_receipt.is_some())
        {
            return Err(invalid);
        }
        let mut decoded: Vec<RetainedExecutionEvent> = Vec::with_capacity(BATCH_BOUND);
        let mut episode = self.episode;
        let mut previous = self.retained.last().map(|e| e.event.recorded_at());
        for (i, wire_event) in batch.events.into_iter().enumerate() {
            let event = decode_execution_event(wire_event).map_err(|_| invalid)?;
            if event.sequence().get() != (self.retained.len() + i) as u64
                || event.execution_id() != execution
                || event.event_id_ref().as_u128() == 0
                || event.episode_id().as_u128() == 0
                || episode.is_some_and(|owned| owned != event.episode_id())
                || self
                    .retained
                    .iter()
                    .chain(&decoded)
                    .any(|old| old.event.event_id_ref() == event.event_id_ref())
                || [event.recorded_at(), event.evidence_at()]
                    .into_iter()
                    .any(|at| {
                        at.domain().kind() != ClockKind::Monotonic || at.domain().id() != clock
                    })
                || event
                    .recorded_at()
                    .checked_duration_since(event.evidence_at())
                    .is_err()
                || previous
                    .is_some_and(|at| event.recorded_at().checked_duration_since(at).is_err())
            {
                return Err(invalid);
            }
            episode = Some(event.episode_id());
            previous = Some(event.recorded_at());
            decoded.push(RetainedExecutionEvent { event });
        }
        Ok(decoded)
    }
    /// Assesses a complete claimed success against independent trusted expectations.
    /// Full source/physical replay, source authentication and live safety remain
    /// separate. No partial successful result escapes a poisoned or incomplete store.
    /// # Errors
    /// Returns a named rejected join, never a physical failure/success receipt.
    pub fn validate_verified(
        &self,
        expected: &WorldEvidenceExpectation,
        receipt: &VerifiedMotionReceipt,
    ) -> Result<(), WorldEvidenceRejection> {
        if self.poisoned {
            return Err(WorldEvidenceRejection::Poisoned);
        }
        validate_verified_world_evidence(&self.retained, expected, receipt)
    }
    /// Checks the independent initial lease/renewal policy and every original
    /// heartbeat as well as the full finite World success profile, outside control.
    /// # Errors
    /// Rejects poisoned storage or any inconsistent session/physical evidence.
    pub fn validate_verified_session(
        &self,
        expected: &WorldSessionEvidenceExpectation,
        receipt: &VerifiedMotionReceipt,
    ) -> Result<(), WorldEvidenceRejection> {
        if self.poisoned {
            return Err(WorldEvidenceRejection::Poisoned);
        }
        validate_verified_world_session_evidence(&self.retained, expected, receipt)
    }
}

// Pure syntax gates only; callers still require the complete original profile.
fn receipt_mode(
    batch: &wire::ExecutionEventBatch,
    sealed: bool,
) -> Result<(), WorldEvidenceRejection> {
    if sealed {
        return Err(WorldEvidenceRejection::Receipt(R::Sealed));
    }
    if batch.terminal_receipt.is_some() && batch.non_success_receipt.is_some() {
        return Err(WorldEvidenceRejection::Receipt(R::MixedOutcomes));
    }
    if batch.gripper_receipt.is_some() {
        return Err(WorldEvidenceRejection::Receipt(R::UnexpectedKind));
    }
    Ok(())
}
