//! A prepared joint request owns its fixed goal, flights and completion evidence.

use super::recording::JointCaptureRetention;
use super::{
    JointCommandFlight, JointCompletionError, JointCompletionProgress, JointCompletionRouter,
    JointExecutionWatchdog, JointFlightError, JointPendingCompletion, JointRecordedStartError,
    JointRecording, JointRecordingError, JointSkillRequest, JointVerification,
    JointVerificationGoal, JointWatchdogCause, JointWatchdogError, JointWatchdogStatus,
    PreparedJointExecution,
};
use kinetra_core::{
    CancellationReason, EpisodeId, ExecutionEventPayload, ExecutionReceipt, JointDevice,
    JointIntent, JointObservation, JointState, PolicyId, SessionId, Timestamp,
};
use std::{convert::Infallible, error::Error, fmt};

/// Trusted owner facade for one prepared Skill execution; never stores a device handle.
///
/// Target, deadline, primary and reserved Stop are fixed from preparation. The owner
/// independently calls supervision on cadence, routes at most one completion per
/// call and supplies acquired state. No method waits for I/O, AI or another thread.
/// Errors retain underlying evidence; they never authorize retries or imply stopping.
#[derive(Debug)]
pub struct JointExecution {
    preparation: super::JointPreparationEvidence,
    primary: JointCommandFlight,
    watchdog: JointExecutionWatchdog,
    router: JointCompletionRouter,
    status: JointWatchdogStatus,
    recording: Option<JointRecording>,
}
impl JointExecution {
    /// Consumes prepared authorization and admits the primary for its original goal.
    ///
    /// # Errors
    /// Returns the guarded admission failure. No replacement token is generated;
    /// device refusal must not accept or write the primary under its contract.
    pub fn start<D: JointDevice>(
        prepared: PreparedJointExecution,
        device: &mut D,
    ) -> Result<Self, JointWatchdogError<D::Error>> {
        let preparation = prepared.evidence();
        let request = prepared.request();
        let JointIntent::MoveTo(target) = *request.proposal().intent();
        let (token, mut watchdog) = prepared.into_parts();
        let primary = watchdog.submit_primary(
            device,
            token,
            JointVerificationGoal::Arrive(target),
            request.proposal().deadline(),
        )?;
        Ok(Self {
            preparation,
            primary,
            watchdog,
            router: JointCompletionRouter::new(request.device_id()),
            status: JointWatchdogStatus::Armed,
            recording: None,
        })
    }
    /// Starts with a dedicated, preallocated episode and automatic bounded capture.
    ///
    /// Recorder allocation and preparation capture precede primary submission.
    /// This setup API may also allocate an error box after refused admission.
    /// Capacity must cover the shortest complete path (17 or 21 events); extra
    /// observations and renewals need additional slots.
    /// Later capture failures freeze the journal and reject successful receipts,
    /// but never prevent completion routing, supervision or explicit cancellation.
    /// The owner must continue supervision and inspect `recording().failure()`.
    /// Holding-expiry recovery can retain a failed-task terminal with verified Stop.
    /// Cancellation, session expiry and timely owner failure retain their reason
    /// and independent Stop outcome. Verified recovery is not task success.
    /// Other fault shapes report an explicit incomplete journal.
    ///
    /// # Errors
    /// Returns the retained journal with configuration or primary admission failure.
    pub fn start_recorded<D: JointDevice>(
        prepared: PreparedJointExecution,
        device: &mut D,
        episode: EpisodeId,
        capacity: crate::EventBufferCapacity,
        policy: PolicyId,
    ) -> Result<Self, Box<JointRecordedStartError<D::Error>>> {
        Self::start_recorded_inner(
            prepared,
            device,
            episode,
            capacity,
            policy,
            None,
            JointCaptureRetention::Freeze,
        )
    }
    /// Starts automatic capture with a preallocated nonblocking event handoff.
    ///
    /// The sink identity and preparation handoffs are checked before primary
    /// admission. Worker failure is observed on supervision even without new
    /// events. Queue admission never proves persistence. Setup may allocate;
    /// later appends hand off at most two fixed-size events per capture operation.
    /// # Errors
    /// Returns retained preparation evidence on capture or admission failure.
    pub fn start_streamed<D: JointDevice>(
        prepared: PreparedJointExecution,
        device: &mut D,
        episode: EpisodeId,
        capacity: crate::EventBufferCapacity,
        policy: PolicyId,
        sink: Box<dyn kinetra_core::ExecutionEventSink>,
    ) -> Result<Self, Box<JointRecordedStartError<D::Error>>> {
        Self::start_recorded_inner(
            prepared,
            device,
            episode,
            capacity,
            policy,
            Some(sink),
            JointCaptureRetention::Freeze,
        )
    }
    /// Starts streaming while retaining bounded local capture after sink Full/Closed.
    /// Preparation failure still blocks device admission. After admission, handoff
    /// failure triggers the reserved Stop and prohibits success and stream sealing.
    /// Local capture continues in the same preallocated buffer without retrying the
    /// failed sink. Only a complete non-success task history can be copied with
    /// `JointRecording::export_degraded_capture`, outside control. Local capacity
    /// exhaustion or any missing transition makes that export unavailable.
    ///
    /// # Errors
    /// Returns retained preparation evidence on capture or primary admission failure.
    pub fn start_streamed_retaining_local<D: JointDevice>(
        prepared: PreparedJointExecution,
        device: &mut D,
        episode: EpisodeId,
        capacity: crate::EventBufferCapacity,
        policy: PolicyId,
        sink: Box<dyn kinetra_core::ExecutionEventSink>,
    ) -> Result<Self, Box<JointRecordedStartError<D::Error>>> {
        Self::start_recorded_inner(
            prepared,
            device,
            episode,
            capacity,
            policy,
            Some(sink),
            JointCaptureRetention::AfterSinkFailure,
        )
    }
    fn start_recorded_inner<D: JointDevice>(
        prepared: PreparedJointExecution,
        device: &mut D,
        episode: EpisodeId,
        capacity: crate::EventBufferCapacity,
        policy: PolicyId,
        sink: Option<Box<dyn kinetra_core::ExecutionEventSink>>,
        retention: JointCaptureRetention,
    ) -> Result<Self, Box<JointRecordedStartError<D::Error>>> {
        let mut recording = JointRecording::new(
            episode,
            capacity,
            prepared.request().proposal().execution_id(),
        );
        recording.retention = retention;
        if let Some(sink) = sink {
            recording.attach_sink(sink);
        }
        recording.prepare(&prepared.evidence(), policy);
        if let Some(error) = recording.failure() {
            return Err(Box::new(JointRecordedStartError::Recording {
                error,
                recording,
            }));
        }
        match Self::start(prepared, device) {
            Ok(mut execution) => {
                execution.recording = Some(recording);
                Ok(execution)
            }
            Err(error) => Err(Box::new(JointRecordedStartError::Admission {
                error,
                recording,
            })),
        }
    }
    /// Borrows automatically retained evidence and its first failure marker.
    /// `None` means this execution was started without automatic recording.
    #[must_use]
    pub const fn recording(&self) -> Option<&JointRecording> {
        self.recording.as_ref()
    }
    /// Closes complete degraded local capture and copies its preserved handoff report.
    /// Call outside control with an actual trusted clock sample. This allocates,
    /// does not seal the failed external stream, and does not stop supervision.
    /// Repeated exports retain the original report; later evidence is an explicit
    /// capture error. Route intended late results before this boundary.
    /// # Errors
    /// Rejects missing/incomplete capture, local loss and invalid report time.
    pub fn export_degraded_capture_at(
        &mut self,
        reported_at: Timestamp,
    ) -> Result<super::JointDegradedCapture, JointRecordingError> {
        self.recording
            .as_mut()
            .ok_or(JointRecordingError::Incomplete)?
            .export_degraded_capture_at(reported_at)
    }

    /// Closes streaming admission after a retained task terminal.
    ///
    /// Call outside control after routing all intended late evidence. This does
    /// not wait for storage: retain the separate task and collect its result.
    /// A later event is a recording failure, never silently omitted. Ordinary
    /// in-memory recording has no stream to finish. This does not stop supervision.
    /// An unverified or refused Stop may close its evidence stream without claiming physical
    /// stopping or task success. Late owner results should be routed before this
    /// explicit boundary if they are to be included in this stream.
    /// # Errors
    /// Rejects a pending execution, missing terminal evidence, prior recording
    /// loss, absent/already closed sink, or a rejected final count.
    pub fn finish_recording(&mut self) -> Result<(), JointRecordingError> {
        if !matches!(
            self.status,
            JointWatchdogStatus::Completed
                | JointWatchdogStatus::Stopped
                | JointWatchdogStatus::UnverifiedStop(_)
                | JointWatchdogStatus::StopRejected
        ) {
            return Err(JointRecordingError::Incomplete);
        }
        self.recording
            .as_mut()
            .ok_or(JointRecordingError::Incomplete)?
            .finish_stream()
    }

    /// Returns immutable original preparation evidence, including the reserved Stop.
    /// Renewal, submission, completion and failure never rewrite this record.
    #[must_use]
    pub const fn preparation(&self) -> super::JointPreparationEvidence {
        self.preparation
    }
    /// Returns the historical normal-arrival Stop submission, when one was accepted.
    /// Reservation alone, primary Stop and fault/cancellation Stop return `None`.
    /// A later failure does not erase an earlier accepted arrival submission.
    #[must_use]
    pub fn arrival_stop_submission(&self) -> Option<kinetra_core::ExecutionEventPayload> {
        self.watchdog.arrival_stop_submission()
    }
    /// Returns the original semantic request revalidated during preparation.
    #[must_use]
    pub const fn request(&self) -> JointSkillRequest {
        self.preparation.request()
    }
    /// Returns retained supervision progress, including actual Stop refusal.
    /// This does not sample fresh device state or prove physical stopping.
    #[must_use]
    pub const fn status(&self) -> JointWatchdogStatus {
        self.status
    }
    /// Returns the immutable first supervision failure/cancellation cause.
    #[must_use]
    pub const fn cause(&self) -> Option<JointWatchdogCause> {
        self.watchdog.cause()
    }
    /// Borrows primary physical evidence without exposing mutable flight transitions.
    #[must_use]
    pub const fn primary(&self) -> &JointCommandFlight {
        &self.primary
    }
    /// Borrows independent Stop evidence; a physical Stop receipt is not task success.
    #[must_use]
    pub const fn stop(&self) -> Option<&JointCommandFlight> {
        self.watchdog.stop()
    }
    /// Returns any completion retained after a routing/clock error.
    #[must_use]
    pub const fn pending_completion(&self) -> Option<JointPendingCompletion> {
        self.router.pending()
    }
    /// Transfers a rejected raw completion to the owner's fault recorder.
    /// This does not approve the evidence or reset the execution's supervision.
    /// Recorded executions preserve the first transferred raw completion before
    /// releasing the router cache, even after event capture has failed. Additional
    /// handoffs are counted in the journal and still returned to the caller.
    #[must_use]
    pub fn take_pending_completion(&mut self) -> Option<JointPendingCompletion> {
        let pending = self.router.pending()?;
        if let Some(recording) = self.recording.as_mut() {
            recording.rejected_handoff(pending);
        }
        self.router.take_pending()
    }

    /// Runs bounded supervision independently of completion or observation traffic.
    /// A capture failure before settlement requests the reserved Stop on this
    /// cadence, without waiting for an external cancellation. Earlier watchdog
    /// causes and simultaneously detected expiry/deadline/owner faults prevail.
    /// Already settled physical completion is never reopened.
    ///
    /// # Errors
    /// Propagates owner-clock, identity or unique Stop submission failures.
    pub fn supervise<D: JointDevice>(
        &mut self,
        device: &mut D,
    ) -> Result<JointWatchdogStatus, JointWatchdogError<D::Error>> {
        if let Some(recording) = self.recording.as_mut() {
            if let Some(error) = recording.failure() {
                recording.fail(error);
            }
        }
        let result = if self
            .recording
            .as_ref()
            .and_then(JointRecording::failure)
            .is_some()
        {
            self.watchdog
                .supervise_recording_degraded(device, &mut self.primary)
        } else {
            self.watchdog.supervise(device, &mut self.primary)
        };
        if let Ok(status) = result {
            self.status = status;
        }
        self.capture_supervision();
        result
    }
    /// Routes at most one completion into the internally bound primary/Stop flight.
    ///
    /// # Errors
    /// Returns routing faults while preserving any consumed completion in the cache.
    pub fn route_one<D: JointDevice>(
        &mut self,
        device: &mut D,
    ) -> Result<JointCompletionProgress, JointCompletionError<D::Error>> {
        let result = self
            .router
            .route_one(device, &mut self.primary, self.watchdog.stop_mut());
        if let Some(recording) = self.recording.as_mut() {
            recording.capture_stop_timeout(&self.watchdog);
            match &result {
                Ok(JointCompletionProgress::Routed {
                    evidence,
                    received_at,
                    phase: _,
                }) => recording.completion(evidence.completion(), *received_at),
                Err(_) => recording.fail(JointRecordingError::CompletionRejected),
                _ => {}
            }
        }
        self.capture_fault();
        result
    }
    /// Samples owner time and verifies acquired state against the active flight.
    /// Stop feedback cannot be mistaken for the primary's moving-arrival evidence.
    ///
    /// # Errors
    /// Rejects another device, clock failure or incoherent/incorrect-phase feedback.
    /// Successful comparison alone is not task completion; run supervision next.
    pub fn observe<D: JointDevice>(
        &mut self,
        device: &D,
        state: JointState,
    ) -> Result<JointVerification, JointExecutionError<D::Error>> {
        if device.id() != self.preparation.request().device_id() {
            return Err(JointExecutionError::DeviceMismatch);
        }
        let at = device
            .execution_timestamp()
            .map_err(JointExecutionError::Device)?;
        let result = self
            .watchdog
            .stop_mut()
            .unwrap_or(&mut self.primary)
            .observe(state, at)
            .map_err(JointExecutionError::Flight);
        self.capture_fault();
        let proof = result?;
        if let Some(recording) = self.recording.as_mut() {
            recording.append(
                at,
                &ExecutionEventPayload::JointObservationChecked {
                    state: proof.state(),
                    checked_at: at,
                },
                None,
            );
        }
        Ok(proof)
    }
    /// Accepts an already authenticated cancellation for this execution's session.
    ///
    /// # Errors
    /// Rejects foreign sessions or propagates bounded supervision/Stop failures.
    pub fn cancel<D: JointDevice>(
        &mut self,
        device: &mut D,
        session: SessionId,
        reason: CancellationReason,
    ) -> Result<JointWatchdogStatus, JointWatchdogError<D::Error>> {
        let result = self
            .watchdog
            .cancel(device, &mut self.primary, session, reason);
        if let Ok(status) = result {
            self.status = status;
        }
        self.capture_supervision();
        result
    }
    /// Renews the bound session without extending existing action dispatch deadlines.
    ///
    /// # Errors
    /// Rejects late, foreign, nonextending, faulted, completed or unreserved renewal.
    pub fn renew(
        &mut self,
        session: SessionId,
        at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<(), JointWatchdogError<Infallible>> {
        self.watchdog.renew(session, at, valid_until)?;
        if let Some(recording) = self.recording.as_mut() {
            recording.append(
                at,
                &ExecutionEventPayload::WatchdogHeartbeat {
                    session_id: session,
                    valid_until,
                    received_at: at,
                    applied_at: at,
                },
                None,
            );
        }
        Ok(())
    }
    fn capture_fault(&mut self) {
        if let Some(recording) = self.recording.as_mut() {
            recording.capture_fault(&self.watchdog, &self.primary);
        }
    }
    fn capture_supervision(&mut self) {
        if self.watchdog.stop_admission_failure().is_some() {
            self.status = JointWatchdogStatus::StopRejected;
        }
        if let Some(recording) = self.recording.as_mut() {
            recording.supervised(&self.watchdog, &self.primary, self.status);
        }
    }
    /// Returns a successful task receipt only after fault-free settled supervision.
    ///
    /// # Errors
    /// Rejects pending, cancelled, failed and merely safely stopped executions even
    /// when the underlying physical Stop has a verified receipt.
    pub fn successful_receipt(
        &self,
        recorded_at: Timestamp,
    ) -> Result<
        ExecutionReceipt<JointObservation, JointVerification>,
        JointExecutionError<Infallible>,
    > {
        if let Some(error) = self.recording.as_ref().and_then(JointRecording::failure) {
            return Err(JointExecutionError::Recording(error));
        }
        if self.status != JointWatchdogStatus::Completed || self.watchdog.cause().is_some() {
            return Err(JointExecutionError::NotCompleted(self.status));
        }
        self.watchdog
            .stop()
            .unwrap_or(&self.primary)
            .receipt(recorded_at)
            .map_err(JointExecutionError::Flight)
    }
}

/// Owner observation or successful-task receipt request failure.
#[derive(Debug)]
pub enum JointExecutionError<E> {
    /// Required automatic evidence is incomplete; physical supervision remains usable.
    Recording(JointRecordingError),
    /// Observation owner is not the request's registered device.
    DeviceMismatch,
    /// Actual owner-clock sampling failed.
    Device(E),
    /// Physical evidence was rejected by its bound flight.
    Flight(JointFlightError),
    /// Supervision has not settled a fault-free successful task.
    NotCompleted(JointWatchdogStatus),
}
impl<E: Error> fmt::Display for JointExecutionError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint execution: {self:?}")
    }
}
impl<E: Error + 'static> Error for JointExecutionError<E> {}
