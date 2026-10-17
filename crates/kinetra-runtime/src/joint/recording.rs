//! Fixed-capacity capture owned by a single joint execution.

use super::{
    JointAdmissionAttempt, JointCommandFlight, JointExecutionWatchdog, JointFlightPhase,
    JointFlightTimeout, JointPendingCompletion, JointPreparationEvidence, JointVerification,
    JointWatchdogCause, JointWatchdogError, JointWatchdogStatus,
};
use crate::{BoundedEventRecorder, EventBufferCapacity, RecordedEvents, RecorderError};
use kinetra_core::{
    ActionId, EpisodeId, EventId, EventSequence, ExecutionEvent, ExecutionEventPayload as Event,
    ExecutionId, JointCommandEvidence, JointDeviceCompletion, PolicyId, TimeError, Timestamp,
    VerificationEvidence,
};
use std::{error::Error, fmt};

/// First reason an automatically captured joint episode is incomplete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointRecordingError {
    /// A terminal event has not yet been retained for offline export.
    Incomplete,
    /// External bounded handoff failed or was closed before a later event.
    Sink(kinetra_core::ExecutionEventRecordingError),
    /// Fixed storage, sequence or event construction rejected an append.
    Recorder(RecorderError),
    /// Accepted transitions cannot be ordered on the same recording clock.
    Time(TimeError),
    /// Terminal receipt construction rejected its causal timestamps.
    Terminal(kinetra_core::ExecutionTerminalReceiptError),
    /// This fault/cancellation recovery shape is not yet completely encoded.
    FaultPath,
    /// A completion operation failed and its raw evidence is not encoded here.
    CompletionRejected,
    /// Evidence arrived after the explicit local reporting/closure boundary.
    LocalCaptureClosed,
}
impl fmt::Display for JointRecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "incomplete joint recording: {self:?}")
    }
}
impl Error for JointRecordingError {}

/// Latest accepted evidence for one submitted command, without an executable token.
/// A snapshot is not a transition history or a task-success receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointFlightSnapshot {
    command: JointCommandEvidence,
    submitted_at: Timestamp,
    deadline: Timestamp,
    phase: JointFlightPhase,
    completion: Option<JointDeviceCompletion>,
    completion_received_at: Option<Timestamp>,
    timeout: Option<JointFlightTimeout>,
    verification: Option<JointVerification>,
}
impl JointFlightSnapshot {
    fn capture(flight: &JointCommandFlight) -> Self {
        Self {
            command: flight.command_evidence(),
            submitted_at: flight.submitted_at(),
            deadline: flight.deadline(),
            phase: flight.phase(),
            completion: flight.completion(),
            completion_received_at: flight.completion_received_at(),
            timeout: flight.timeout(),
            verification: flight.verification(),
        }
    }
    /// Returns the permitted action and its exclusive physical dispatch cutoff.
    #[must_use]
    pub const fn command(self) -> JointCommandEvidence {
        self.command
    }
    /// Returns the actual accepted submission-entry time, not physical dispatch.
    #[must_use]
    pub const fn submitted_at(self) -> Timestamp {
        self.submitted_at
    }
    /// Returns the exclusive command completion deadline.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }
    /// Returns the latest flight phase, which remains timed out after late evidence.
    #[must_use]
    pub const fn phase(self) -> JointFlightPhase {
        self.phase
    }
    /// Returns an accepted owner result, never rejected raw evidence.
    #[must_use]
    pub const fn completion(self) -> Option<JointDeviceCompletion> {
        self.completion
    }
    /// Returns when the runtime accepted the owner completion, distinct from
    /// physical occurrence and later measurement. Absent until acceptance.
    #[must_use]
    pub const fn completion_received_at(self) -> Option<Timestamp> {
        self.completion_received_at
    }
    /// Returns the immutable first timeout, including its exact action identity.
    #[must_use]
    pub const fn timeout(self) -> Option<JointFlightTimeout> {
        self.timeout
    }
    /// Returns the latest accepted measured comparison, which may be a mismatch.
    #[must_use]
    pub const fn verification(self) -> Option<JointVerification> {
        self.verification
    }
}

/// Fixed-storage fault evidence that remains available after event recording fails.
/// The first watchdog cause is immutable; command snapshots advance as accepted
/// completions, timeouts and observations arrive. This is not a complete replayable
/// history. The first capture failure is retained separately from the physical
/// cause, including a failure while recording the same supervision transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointFaultSnapshot {
    cause: JointWatchdogCause,
    recording_failure: Option<JointRecordingError>,
    supervised_at: Timestamp,
    primary: JointFlightSnapshot,
    stop: Option<JointFlightSnapshot>,
    stop_admission_failure: Option<JointAdmissionAttempt>,
    stop_admission_observed_at: Option<Timestamp>,
}
impl JointFaultSnapshot {
    /// Returns the first capture failure known when this snapshot was retained.
    /// This is independent of the watchdog's higher-priority physical cause.
    /// `None` does not prove complete recording; later copied snapshots may
    /// carry a newly detected failure. It never qualifies a replayable history.
    #[must_use]
    pub const fn recording_failure(self) -> Option<JointRecordingError> {
        self.recording_failure
    }
    /// Returns the watchdog's immutable first reason for requiring Stop.
    #[must_use]
    pub const fn cause(self) -> JointWatchdogCause {
        self.cause
    }
    /// Returns the last accepted watchdog check time. Later routed evidence may
    /// be newer; this is not a fabricated timestamp for the whole snapshot.
    #[must_use]
    pub const fn supervised_at(self) -> Timestamp {
        self.supervised_at
    }
    /// Returns the primary command's latest accepted evidence.
    #[must_use]
    pub const fn primary(self) -> JointFlightSnapshot {
        self.primary
    }
    /// Returns the first exact rejected Stop owner-admission attempt.
    /// This remains separate from an accepted Stop snapshot and physical evidence.
    #[must_use]
    pub const fn stop_admission_failure(self) -> Option<JointAdmissionAttempt> {
        self.stop_admission_failure
    }
    /// Returns the first valid owner sample after actual Stop refusal returned.
    /// Missing evidence prevents complete rejected-admission history export.
    #[must_use]
    pub const fn stop_admission_observed_at(self) -> Option<Timestamp> {
        self.stop_admission_observed_at
    }
    /// Returns the independently submitted Stop's latest evidence. `None` means
    /// no locally accepted Stop flight exists, including after submission failure.
    #[must_use]
    pub const fn stop(self) -> Option<JointFlightSnapshot> {
        self.stop
    }
}

#[derive(Debug)]
enum EventStream {
    Detached,
    Open(Box<dyn kinetra_core::ExecutionEventSink>),
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum JointCaptureRetention {
    Freeze,
    AfterSinkFailure,
}

/// Complete local capture after external handoff failure, copied outside control.
/// Retain the typed failure with these events. This is not storage durability,
/// stream sealing, physical stopping or task success; qualify causality separately.
#[derive(Debug)]
pub struct JointDegradedCapture {
    events: Vec<ExecutionEvent>,
    handoff_failure: kinetra_core::ExecutionEventRecordingError,
}
impl JointDegradedCapture {
    /// Borrows the complete locally retained source events.
    #[must_use]
    pub fn events(&self) -> &[ExecutionEvent] {
        &self.events
    }
    /// Returns the original external handoff failure, never erased by recovery.
    #[must_use]
    pub const fn handoff_failure(&self) -> kinetra_core::ExecutionEventRecordingError {
        self.handoff_failure
    }
}

/// Bounded automatically captured evidence for one execution and one episode.
///
/// Normal preparation, ACKs, accepted observations, renewals, arrival Stop and
/// qualified primary-timeout, holding-expiry, cancellation, session-expiry and timely owner-failure
/// recovery transitions are recorded without allocation after construction. IDs equal
/// episode sequences plus one and are unique within this dedicated episode. No events
/// are overwritten. The first failure freezes default capture. Explicit local-retention
/// mode continues bounded capture after sink Full/Closed while preserving that failure;
/// any lost local transition freezes capture and prohibits complete degraded export.
/// A capture failure is never permission to stop supervising the device.
/// Unsupported fault shapes and refusal without post-return time latch `FaultPath`.
/// Verified holding recovery records a failed task with verified stopping.
/// A separate fixed slot preserves the first rejected-completion handoff even
/// after capture freezes; further handoffs are counted rather than overwriting it.
/// A separate fault snapshot retains accepted primary/Stop evidence after freeze.
#[derive(Debug)]
pub struct JointRecording {
    pub(super) retention: JointCaptureRetention,
    local_capture_failure: Option<JointRecordingError>,
    first_local_sequence: Option<EventSequence>,
    handoff_report: Option<kinetra_core::RecordingHandoffFailure>,
    stream: EventStream,
    fault: Option<JointFaultSnapshot>,
    recorder: BoundedEventRecorder,
    execution: ExecutionId,
    last_at: Option<Timestamp>,
    failure: Option<JointRecordingError>,
    first_rejected_completion: Option<JointPendingCompletion>,
    unretained_rejected_completions: u64,
    fault_recorded: bool,
    fault_stop: Option<ActionId>,
    stop_timeout_recorded: Option<JointFlightTimeout>,
    arrival_recorded: bool,
    terminal_recorded: bool,
    terminal_receipt: Option<kinetra_core::ExecutionTerminalReceipt>,
}
impl JointRecording {
    pub(super) fn new(
        episode: EpisodeId,
        capacity: EventBufferCapacity,
        execution: ExecutionId,
    ) -> Self {
        Self {
            retention: JointCaptureRetention::Freeze,
            local_capture_failure: None,
            first_local_sequence: None,
            handoff_report: None,
            stream: EventStream::Detached,
            fault: None,
            recorder: BoundedEventRecorder::new(episode, capacity),
            execution,
            last_at: None,
            failure: None,
            first_rejected_completion: None,
            unretained_rejected_completions: 0,
            fault_recorded: false,
            fault_stop: None,
            stop_timeout_recorded: None,
            arrival_recorded: false,
            terminal_recorded: false,
            terminal_receipt: None,
        }
    }
    /// Returns the latest fixed-storage fault snapshot after a watchdog cause
    /// latches. Copy it before releasing the execution; event export alone does
    /// not include it. Normal completion leaves this slot empty.
    #[must_use]
    pub const fn fault_snapshot(&self) -> Option<JointFaultSnapshot> {
        self.fault
    }

    pub(super) fn capture_fault(
        &mut self,
        watchdog: &JointExecutionWatchdog,
        primary: &JointCommandFlight,
    ) {
        self.capture_stop_timeout(watchdog);
        if let Some(cause) = watchdog.cause() {
            self.fault = Some(JointFaultSnapshot {
                cause,
                recording_failure: self.failure(),
                supervised_at: watchdog.checked_at(),
                primary: JointFlightSnapshot::capture(primary),
                stop: watchdog.stop().map(JointFlightSnapshot::capture),
                stop_admission_failure: watchdog.stop_admission_failure(),
                stop_admission_observed_at: watchdog.stop_admission_observed_at(),
            });
        }
    }
    /// Copies a terminal event history for offline archival, outside control.
    ///
    /// The snapshot includes accepted owner results after a failed task terminal.
    /// Its length is the complete captured source count at this instant. This
    /// allocates and does not seal the live owner or prove physical stopping.
    ///
    /// # Errors
    /// Rejects any capture failure or a history without retained terminal evidence.
    /// Auxiliary fault snapshots and rejected raw handoffs require separate export.
    pub fn export_events(&self) -> Result<Vec<ExecutionEvent>, JointRecordingError> {
        if let Some(error) = self.failure() {
            return Err(error);
        }
        if !self.terminal_recorded {
            return Err(JointRecordingError::Incomplete);
        }
        Ok(self.recorder.events().copied().collect())
    }
    /// Copies a complete non-success task history despite failed external handoff.
    /// Only the explicit local-retention start mode permits this allocating API.
    /// The original stream remains failed and cannot be sealed or claim persistence.
    ///
    /// # Errors
    /// Rejects any missing local transition, unsupported fault, rejected raw
    /// completion, unfinished history, or failure other than sink Full/Closed.
    pub fn export_degraded_capture(&self) -> Result<JointDegradedCapture, JointRecordingError> {
        if let Some(error) = self.local_capture_failure {
            return Err(error);
        }
        let Some(JointRecordingError::Sink(handoff_failure)) = self.failure() else {
            return Err(JointRecordingError::Incomplete);
        };
        if !self.can_retain_locally() || !self.terminal_recorded || self.terminal_receipt.is_none()
        {
            return Err(JointRecordingError::Incomplete);
        }
        Ok(JointDegradedCapture {
            events: self.recorder.events().copied().collect(),
            handoff_failure,
        })
    }
    fn can_retain_locally(&self) -> bool {
        self.retention == JointCaptureRetention::AfterSinkFailure
            && self.local_capture_failure.is_none()
            && matches!(
                self.failure(),
                Some(JointRecordingError::Sink(
                    kinetra_core::ExecutionEventRecordingError::Full
                        | kinetra_core::ExecutionEventRecordingError::Closed
                ))
            )
    }
    /// Closes local event admission and copies complete events with their handoff report.
    /// Supply an actual trusted clock sample outside control, after capture.
    /// This report survives archive encoding but does not seal the failed stream
    /// or infer the error's physical occurrence time.
    /// # Errors
    /// Rejects incomplete/lost capture, reports predating retained history and
    /// foreign clock domains. Later accepted evidence latches `LocalCaptureClosed`;
    /// repeated exports retain the original report. This allocates outside control only.
    pub fn export_degraded_capture_at(
        &mut self,
        reported_at: Timestamp,
    ) -> Result<JointDegradedCapture, JointRecordingError> {
        let capture = self.export_degraded_capture()?;
        reported_at
            .checked_duration_since(self.last_at.ok_or(JointRecordingError::Incomplete)?)
            .map_err(JointRecordingError::Time)?;
        if self.handoff_report.is_some() {
            return Ok(capture);
        }
        let sequence = self
            .recorder
            .next_sequence()
            .ok_or(JointRecordingError::Incomplete)?;
        let failure = kinetra_core::RecordingHandoffFailure::new(
            capture.handoff_failure,
            self.first_local_sequence.unwrap_or(sequence),
            reported_at,
        )
        .map_err(|e| JointRecordingError::Recorder(RecorderError::InvalidEvent(e)))?;
        self.append(
            reported_at,
            &Event::JointRecordingHandoffFailed { failure },
            None,
        );
        if let Some(error) = self.local_capture_failure {
            return Err(error);
        }
        self.handoff_report = Some(failure);
        self.export_degraded_capture()
    }
    /// Returns the recorded non-success task receipt, if retained successfully.
    /// This does not prove physical stopping; consult verification and fault evidence.
    /// Late owner results may follow this immutable task terminal in the journal.
    #[must_use]
    pub const fn terminal_receipt(&self) -> Option<kinetra_core::ExecutionTerminalReceipt> {
        self.terminal_receipt
    }
    /// Returns the first capture failure; later operations never erase it.
    /// `None` does not imply a terminal history or a verified physical outcome.
    #[must_use]
    pub fn failure(&self) -> Option<JointRecordingError> {
        self.failure.or_else(|| match &self.stream {
            EventStream::Open(sink) if sink.is_failed() => Some(JointRecordingError::Sink(
                kinetra_core::ExecutionEventRecordingError::Closed,
            )),
            _ => None,
        })
    }

    pub(super) fn attach_sink(&mut self, sink: Box<dyn kinetra_core::ExecutionEventSink>) {
        if sink.episode_id() != self.episode_id() || sink.execution_id() != self.execution {
            self.fail(JointRecordingError::Sink(
                kinetra_core::ExecutionEventRecordingError::Identity,
            ));
        }
        self.stream = EventStream::Open(sink);
    }
    pub(super) fn finish_stream(&mut self) -> Result<(), JointRecordingError> {
        if let Some(error) = self.failure() {
            return Err(error);
        }
        if !self.terminal_recorded {
            return Err(JointRecordingError::Incomplete);
        }
        if !matches!(self.stream, EventStream::Open(_)) {
            return Err(JointRecordingError::Sink(
                kinetra_core::ExecutionEventRecordingError::Closed,
            ));
        }
        let EventStream::Open(sink) = std::mem::replace(&mut self.stream, EventStream::Closed)
        else {
            return Err(JointRecordingError::Sink(
                kinetra_core::ExecutionEventRecordingError::Closed,
            ));
        };
        let count = self
            .recorder
            .next_sequence()
            .ok_or(JointRecordingError::Recorder(
                RecorderError::SequenceExhausted,
            ))?
            .get();
        if let Err(error) = sink.finish(count) {
            let error = JointRecordingError::Sink(error);
            self.fail(error);
            return Err(error);
        }
        Ok(())
    }
    /// Returns the first rejected raw completion transferred out of the router.
    /// The preserved poll timestamp is a lower bound, not successful routing time.
    /// This untrusted evidence may have an unknown action or invalid timestamps;
    /// retaining it neither validates it nor authorizes a command. Before handoff,
    /// the execution's pending-completion cache remains its authoritative owner.
    #[must_use]
    pub const fn first_rejected_completion(&self) -> Option<JointPendingCompletion> {
        self.first_rejected_completion
    }
    /// Returns additional rejected handoffs not retained in this journal.
    /// The count saturates at `u64::MAX`; the first record is never overwritten.
    /// These records were still returned to the caller for external fault handling.
    #[must_use]
    pub const fn unretained_rejected_completions(&self) -> u64 {
        self.unretained_rejected_completions
    }
    pub(super) fn rejected_handoff(&mut self, evidence: JointPendingCompletion) {
        if self.first_rejected_completion.is_none() {
            self.first_rejected_completion = Some(evidence);
        } else {
            self.unretained_rejected_completions =
                self.unretained_rejected_completions.saturating_add(1);
        }
    }
    /// Borrows retained events in order. A failure must accompany exported events.
    #[must_use]
    pub fn events(&self) -> RecordedEvents<'_> {
        self.recorder.events()
    }
    /// Returns the dedicated episode identity.
    #[must_use]
    pub const fn episode_id(&self) -> EpisodeId {
        self.recorder.episode_id()
    }
    /// Returns preallocated event capacity.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.recorder.capacity()
    }

    pub(super) fn fail(&mut self, error: JointRecordingError) {
        if !matches!(
            error,
            JointRecordingError::Sink(
                kinetra_core::ExecutionEventRecordingError::Full
                    | kinetra_core::ExecutionEventRecordingError::Closed
            )
        ) && self.local_capture_failure.is_none()
        {
            self.local_capture_failure = Some(error);
        }
        if self.failure.is_none() {
            if self.first_local_sequence.is_none()
                && matches!(
                    error,
                    JointRecordingError::Sink(
                        kinetra_core::ExecutionEventRecordingError::Full
                            | kinetra_core::ExecutionEventRecordingError::Closed
                    )
                )
            {
                self.first_local_sequence = self.recorder.next_sequence();
            }
            self.failure = Some(error);
            if let Some(fault) = self.fault.as_mut() {
                fault.recording_failure = Some(error);
            }
        }
    }
    pub(super) fn prepare(&mut self, evidence: &JointPreparationEvidence, policy: PolicyId) {
        let required_capacity = if evidence.primary().action() == kinetra_core::JointAction::Stop {
            17
        } else {
            21
        };
        if self.recorder.capacity() < required_capacity {
            self.fail(JointRecordingError::Recorder(
                RecorderError::InsufficientCapacity,
            ));
            return;
        }
        for event in evidence.events(policy) {
            self.append(evidence.prepared_at(), &event, None);
        }
    }
    pub(super) fn completion(&mut self, completion: JointDeviceCompletion, at: Timestamp) {
        self.append(
            at,
            &Event::JointCompletionReceived {
                completion,
                received_at: at,
            },
            None,
        );
    }

    fn timeout_cause(
        &mut self,
        timeout: JointFlightTimeout,
        supervised_at: Timestamp,
    ) -> Option<(Event, kinetra_core::ExecutionTermination)> {
        let stage = match timeout.phase() {
            JointFlightPhase::AwaitingCompletion => kinetra_core::ExecutionStage::Acknowledgement,
            JointFlightPhase::AwaitingObservation => kinetra_core::ExecutionStage::Observation,
            _ => {
                self.fail(JointRecordingError::FaultPath);
                return None;
            }
        };
        Some((
            Event::JointCompletionDeadlineReached {
                action_id: timeout.action_id(),
                stage,
                deadline: timeout.deadline(),
                detected_at: timeout.detected_at(),
                supervised_at,
            },
            kinetra_core::ExecutionTermination::Failed {
                stage,
                reason: kinetra_core::ExecutionFailureReason::DeadlineExceeded,
                occurred_at: timeout.detected_at(),
            },
        ))
    }

    fn fault_cause(
        &mut self,
        watchdog: &JointExecutionWatchdog,
        primary: &JointCommandFlight,
    ) -> Option<(Event, kinetra_core::ExecutionTermination)> {
        match watchdog.cause() {
            Some(JointWatchdogCause::RecordingDegraded { detected_at }) => {
                Some(Self::recording_degradation_cause(detected_at))
            }
            Some(JointWatchdogCause::CompletionDeadline(timeout))
                if timeout.action_id() == primary.evidence().action_id()
                    || watchdog
                        .stop()
                        .is_some_and(|stop| timeout.action_id() == stop.evidence().action_id()) =>
            {
                self.timeout_cause(timeout, watchdog.cause_selected_at()?)
            }
            Some(JointWatchdogCause::HoldingDeadline {
                deadline,
                detected_at,
            }) => Some((
                Event::JointHoldingDeadlineReached {
                    action_id: primary.evidence().action_id(),
                    deadline,
                    detected_at,
                },
                kinetra_core::ExecutionTermination::Failed {
                    stage: kinetra_core::ExecutionStage::Supervisor,
                    reason: kinetra_core::ExecutionFailureReason::DeadlineExceeded,
                    occurred_at: detected_at,
                },
            )),
            Some(JointWatchdogCause::Cancelled {
                reason,
                requested_at,
                ..
            }) => Some((
                Event::CancellationRequested {
                    reason,
                    requested_at,
                    disposition: match watchdog.arrival_stop_submission() {
                        Some(
                            Event::JointArrivalStopSubmitted { stop_action_id, .. }
                            | Event::JointArrivalStopAdmitted { stop_action_id, .. },
                        ) => kinetra_core::CancellationDisposition::AdoptedStop {
                            action_id: stop_action_id,
                        },
                        _ => kinetra_core::CancellationDisposition::ControlledStop,
                    },
                },
                kinetra_core::ExecutionTermination::Cancelled {
                    reason,
                    occurred_at: requested_at,
                },
            )),
            Some(JointWatchdogCause::OwnerCompletion {
                completion,
                detected_at,
            }) => {
                let received_at = if primary.completion() == Some(completion) {
                    primary.completion_received_at()
                } else {
                    watchdog
                        .stop()
                        .filter(|stop| stop.completion() == Some(completion))
                        .and_then(JointCommandFlight::completion_received_at)
                };
                let Some(received_at) = received_at else {
                    self.fail(JointRecordingError::FaultPath);
                    return None;
                };
                Some((
                    Event::JointOwnerFailureDetected {
                        completion,
                        received_at,
                        detected_at,
                    },
                    kinetra_core::ExecutionTermination::Failed {
                        stage: kinetra_core::ExecutionStage::Acknowledgement,
                        reason: kinetra_core::ExecutionFailureReason::DeviceFailed,
                        occurred_at: detected_at,
                    },
                ))
            }
            Some(JointWatchdogCause::SessionExpired {
                session_id,
                expired_at,
                detected_at,
            }) => Some((
                Event::WatchdogExpired {
                    session_id,
                    valid_until: expired_at,
                    detected_at,
                    handled_at: detected_at,
                },
                kinetra_core::ExecutionTermination::Cancelled {
                    reason: kinetra_core::CancellationReason::SessionEnded,
                    occurred_at: detected_at,
                },
            )),
            _ => None,
        }
    }
    fn recording_degradation_cause(
        detected_at: Timestamp,
    ) -> (Event, kinetra_core::ExecutionTermination) {
        (
            Event::RecordingDegraded { detected_at },
            kinetra_core::ExecutionTermination::Failed {
                stage: kinetra_core::ExecutionStage::Recording,
                reason: kinetra_core::ExecutionFailureReason::RecordingDegraded,
                occurred_at: detected_at,
            },
        )
    }

    pub(super) fn supervised(
        &mut self,
        watchdog: &JointExecutionWatchdog,
        primary: &JointCommandFlight,
        status: JointWatchdogStatus,
    ) {
        self.capture_fault(watchdog, primary);
        if let Some(JointWatchdogCause::ArrivalStopAdmissionRejected { selected_at, .. }) =
            watchdog.cause()
        {
            self.record_arrival_refusal(watchdog, primary, selected_at);
            return;
        }
        let fault = self.fault_cause(watchdog, primary);
        if let Some((event, termination)) = fault {
            self.fault_supervised(watchdog, primary, status, &event, termination);
            return;
        }
        if watchdog.cause().is_some() {
            self.fail(JointRecordingError::FaultPath);
            return;
        }
        if !self.arrival_recorded {
            if let Some(event) = watchdog.arrival_stop_submission() {
                self.append(watchdog.checked_at(), &event, None);
                self.arrival_recorded = true;
            }
        }
        if status == JointWatchdogStatus::Completed && !self.terminal_recorded {
            if let Some(proof) = watchdog.stop().unwrap_or(primary).verification() {
                self.append(
                    watchdog.checked_at(),
                    &Event::VerificationCompleted {
                        conclusion: proof.conclusion(),
                        verified_at: proof.verified_at(),
                    },
                    None,
                );
                self.terminal_recorded = true;
            }
        }
    }
    fn fault_supervised(
        &mut self,
        watchdog: &JointExecutionWatchdog,
        primary: &JointCommandFlight,
        status: JointWatchdogStatus,
        cause: &Event,
        termination: kinetra_core::ExecutionTermination,
    ) {
        let at = watchdog.checked_at();
        if !self.fault_recorded {
            self.append(at, cause, None);
            self.fault_recorded = true;
        }
        let Some(stop) = watchdog.stop() else {
            self.record_rejected_stop(watchdog, primary);
            return;
        };
        if self.fault_stop.is_none() {
            self.append(
                at,
                &Event::JointFaultStopBound {
                    primary_action_id: primary.evidence().action_id(),
                    stop_action_id: stop.evidence().action_id(),
                    submitted_at: stop.submitted_at(),
                    complete_before: stop.deadline(),
                    bound_at: at,
                },
                None,
            );
            self.fault_stop = Some(stop.evidence().action_id());
        }
        self.capture_stop_timeout(watchdog);
        if matches!(status, JointWatchdogStatus::UnverifiedStop(_)) {
            self.record_unverified_terminal(primary, stop, at);
            return;
        }
        if status != JointWatchdogStatus::Stopped
            || self.terminal_recorded
            || primary.completion().is_none()
        {
            return;
        }
        let Some(proof) = stop.verification() else {
            return;
        };
        let receipt = match kinetra_core::ExecutionTerminalReceipt::new(
            self.execution,
            primary.evidence().subject().intent_id(),
            termination,
            at,
        ) {
            Ok(receipt) => receipt,
            Err(error) => {
                self.fail(JointRecordingError::Terminal(error));
                return;
            }
        };
        self.append(
            at,
            &Event::FallbackVerified {
                action_id: stop.evidence().action_id(),
                conclusion: proof.conclusion(),
                verified_at: proof.verified_at(),
            },
            Some(&Event::Terminal { receipt }),
        );
        self.terminal_recorded = true;
        if self.failure.is_none() || self.can_retain_locally() {
            self.terminal_receipt = Some(receipt);
        }
    }
    fn record_rejected_stop(
        &mut self,
        watchdog: &JointExecutionWatchdog,
        primary: &JointCommandFlight,
    ) {
        if watchdog.stop_admission_was_for_arrival() {
            self.fail(JointRecordingError::FaultPath);
            return;
        }
        if self.terminal_recorded {
            return;
        }
        let (Some(attempt), Some(observed_at)) = (
            watchdog.stop_admission_failure(),
            watchdog.stop_admission_observed_at(),
        ) else {
            self.fail(JointRecordingError::FaultPath);
            return;
        };
        self.record_stop_refusal_terminal(
            primary,
            observed_at,
            &Event::JointStopAdmissionRejected {
                primary_action_id: primary.evidence().action_id(),
                stop_action_id: attempt.action_id(),
                attempted_at: attempt.attempted_at(),
                complete_before: attempt.completion_deadline(),
                observed_at,
            },
        );
    }

    fn record_arrival_refusal(
        &mut self,
        watchdog: &JointExecutionWatchdog,
        primary: &JointCommandFlight,
        selected_at: Timestamp,
    ) {
        if self.terminal_recorded {
            return;
        }
        let (Some(attempt), Some(observed_at)) = (
            watchdog.stop_admission_failure(),
            watchdog.stop_admission_observed_at(),
        ) else {
            self.fail(JointRecordingError::FaultPath);
            return;
        };
        self.record_stop_refusal_terminal(
            primary,
            observed_at,
            &Event::JointArrivalStopAdmissionRejected {
                primary_action_id: primary.evidence().action_id(),
                stop_action_id: attempt.action_id(),
                selected_at,
                attempted_at: attempt.attempted_at(),
                complete_before: attempt.completion_deadline(),
                observed_at,
            },
        );
    }

    fn record_stop_refusal_terminal(
        &mut self,
        primary: &JointCommandFlight,
        observed_at: Timestamp,
        event: &Event,
    ) {
        let receipt = match kinetra_core::ExecutionTerminalReceipt::new(
            self.execution,
            primary.evidence().subject().intent_id(),
            kinetra_core::ExecutionTermination::Failed {
                stage: kinetra_core::ExecutionStage::Supervisor,
                reason: kinetra_core::ExecutionFailureReason::FallbackFailed,
                occurred_at: observed_at,
            },
            observed_at,
        ) {
            Ok(receipt) => receipt,
            Err(error) => {
                self.fail(JointRecordingError::Terminal(error));
                return;
            }
        };
        self.append(observed_at, event, Some(&Event::Terminal { receipt }));
        self.terminal_recorded = true;
        if self.failure.is_none() || self.can_retain_locally() {
            self.terminal_receipt = Some(receipt);
        }
    }

    fn record_unverified_terminal(
        &mut self,
        primary: &JointCommandFlight,
        stop: &JointCommandFlight,
        at: Timestamp,
    ) {
        if self.terminal_recorded {
            return;
        }
        let (stage, occurred_at) = if let Some(timeout) = stop.timeout() {
            let stage = match timeout.phase() {
                JointFlightPhase::AwaitingCompletion => {
                    kinetra_core::ExecutionStage::Acknowledgement
                }
                JointFlightPhase::AwaitingObservation => kinetra_core::ExecutionStage::Observation,
                _ => {
                    self.fail(JointRecordingError::FaultPath);
                    return;
                }
            };
            (stage, timeout.detected_at())
        } else if matches!(
            stop.completion(),
            Some(JointDeviceCompletion::Failed { .. } | JointDeviceCompletion::Superseded { .. })
        ) {
            let Some(received_at) = stop.completion_received_at() else {
                self.fail(JointRecordingError::FaultPath);
                return;
            };
            (kinetra_core::ExecutionStage::Acknowledgement, received_at)
        } else {
            self.fail(JointRecordingError::FaultPath);
            return;
        };
        let receipt = match kinetra_core::ExecutionTerminalReceipt::new(
            self.execution,
            primary.evidence().subject().intent_id(),
            kinetra_core::ExecutionTermination::Failed {
                stage,
                reason: kinetra_core::ExecutionFailureReason::FallbackFailed,
                occurred_at,
            },
            at,
        ) {
            Ok(receipt) => receipt,
            Err(error) => {
                self.fail(JointRecordingError::Terminal(error));
                return;
            }
        };
        self.append(at, &Event::Terminal { receipt }, None);
        self.terminal_recorded = true;
        if self.failure.is_none() || self.can_retain_locally() {
            self.terminal_receipt = Some(receipt);
        }
    }
    pub(super) fn capture_stop_timeout(&mut self, watchdog: &JointExecutionWatchdog) {
        if self.fault_stop.is_none() || self.stop_timeout_recorded.is_some() {
            return;
        }
        let Some(timeout) = watchdog.stop().and_then(JointCommandFlight::timeout) else {
            return;
        };
        let stage = match timeout.phase() {
            JointFlightPhase::AwaitingCompletion => kinetra_core::ExecutionStage::Acknowledgement,
            JointFlightPhase::AwaitingObservation => kinetra_core::ExecutionStage::Observation,
            _ => {
                self.fail(JointRecordingError::FaultPath);
                return;
            }
        };
        let recorded_at = self
            .last_at
            .filter(|at| at.as_nanos() > timeout.detected_at().as_nanos())
            .unwrap_or(timeout.detected_at());
        self.append(
            recorded_at,
            &Event::DeadlineExceeded {
                stage,
                deadline_at: timeout.deadline(),
                detected_at: timeout.detected_at(),
            },
            None,
        );
        self.stop_timeout_recorded = Some(timeout);
    }
    pub(super) fn append(&mut self, at: Timestamp, first: &Event, second: Option<&Event>) {
        if self.handoff_report.is_some() {
            self.fail(JointRecordingError::LocalCaptureClosed);
            return;
        }
        if let Some(error) = self.failure() {
            self.fail(error);
            if !self.can_retain_locally() {
                return;
            }
        }
        if matches!(self.stream, EventStream::Closed) {
            self.local_capture_failure = Some(JointRecordingError::Sink(
                kinetra_core::ExecutionEventRecordingError::Closed,
            ));
            self.fail(JointRecordingError::Sink(
                kinetra_core::ExecutionEventRecordingError::Closed,
            ));
            return;
        }
        if let Err(error) = self.append_checked(at, first, second) {
            self.fail(error);
        }
    }
    fn append_checked(
        &mut self,
        at: Timestamp,
        first: &Event,
        second: Option<&Event>,
    ) -> Result<(), JointRecordingError> {
        if let Some(previous) = self.last_at {
            at.checked_duration_since(previous)
                .map_err(JointRecordingError::Time)?;
        }
        let sequence = self
            .recorder
            .next_sequence()
            .ok_or(JointRecordingError::Recorder(
                RecorderError::SequenceExhausted,
            ))?;
        let first = self.event(sequence, at, first)?;
        let second = second
            .map(|payload| {
                let next = sequence
                    .checked_next()
                    .map_err(|_| JointRecordingError::Recorder(RecorderError::SequenceExhausted))?;
                self.event(next, at, payload)
            })
            .transpose()?;
        if let Some(second) = second {
            self.recorder.record_batch(&[first, second])
        } else {
            self.recorder.record_batch(&[first])
        }
        .map_err(JointRecordingError::Recorder)?;
        self.last_at = Some(at);
        if let EventStream::Open(sink) = &mut self.stream
            && self.failure.is_none()
        {
            if let Err(error) = sink.try_record(&first, first.sequence().get() + 1) {
                self.first_local_sequence.get_or_insert(first.sequence());
                return Err(JointRecordingError::Sink(error));
            }
            if let Some(second) = second {
                if let Err(error) = sink.try_record(&second, second.sequence().get() + 1) {
                    self.first_local_sequence.get_or_insert(second.sequence());
                    return Err(JointRecordingError::Sink(error));
                }
            }
        }
        Ok(())
    }
    fn event(
        &self,
        sequence: EventSequence,
        at: Timestamp,
        payload: &Event,
    ) -> Result<ExecutionEvent, JointRecordingError> {
        ExecutionEvent::new(
            EventId::from_u128(u128::from(sequence.get()) + 1),
            self.recorder.episode_id(),
            self.execution,
            sequence,
            at,
            *payload,
        )
        .map_err(|error| JointRecordingError::Recorder(RecorderError::InvalidEvent(error)))
    }
}

/// Admission failure retaining all evidence captured before any accepted flight.
#[derive(Debug)]
pub enum JointRecordedStartError<E> {
    /// Recording could not be prepared; the device was not submitted a command.
    Recording {
        /// Exact first capture error.
        error: JointRecordingError,
        /// Retained preparation prefix and failure marker.
        recording: JointRecording,
    },
    /// Trusted primary admission failed under the device no-accept-on-error contract.
    Admission {
        /// Exact trusted admission error.
        error: JointWatchdogError<E>,
        /// Preparation evidence, not a physical dispatch claim.
        recording: JointRecording,
    },
}
impl<E: Error> fmt::Display for JointRecordedStartError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Recording { error, .. } => write!(f, "joint recording admission: {error}"),
            Self::Admission { error, .. } => write!(f, "joint recorded admission: {error}"),
        }
    }
}
impl<E: Error + 'static> Error for JointRecordedStartError<E> {}
