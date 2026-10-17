use std::{error::Error, fmt};

use kinetra_core::{
    ActionId, CancellationReason, CapabilityId, DeviceDispatchAck, DeviceId, ExecutionId,
    ExecutionReceipt, ExecutionReceiptError, ExecutionStage, ExecutionTerminalReceipt,
    ExecutionTerminalReceiptError, IntentId, MotionIntent, MotionObservation, OrphanBehavior,
    PermitValidity, PrincipalId, ResourceLease, SessionId, TimeError, Timestamp,
};

use crate::{MotionVerification, RecorderError};

/// Complete verified or coherently mismatched V0.1 motion receipt.
pub type MotionExecutionReceipt = ExecutionReceipt<MotionObservation, MotionVerification>;

/// Runtime-owned stage of one motion execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionExecutionPhase {
    /// No request has been admitted.
    Ready,
    /// Authority, intent safety, and permit issuance succeeded.
    Active,
    /// One action was dispatched and awaits physical observation.
    AwaitingObservation,
    /// A terminal stop observation awaits outcome verification.
    AwaitingVerification,
    /// Outcome verification and a success/mismatch receipt completed.
    Completed,
    /// Failure, interruption, or cancellation produced a terminal receipt.
    Terminal,
    /// Critical local evidence could no longer be recorded; dispatch is halted.
    RecordingFailed,
}

/// Request identity and high-level motion outcome proposed to the runtime.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionExecutionRequest {
    capability_id: CapabilityId,
    device_id: DeviceId,
    execution_id: ExecutionId,
    intent: MotionIntent,
    intent_id: IntentId,
    principal_id: PrincipalId,
    requested_at: Timestamp,
}

impl MotionExecutionRequest {
    /// Creates one causally identified motion request.
    #[must_use]
    pub const fn new(
        execution_id: ExecutionId,
        intent_id: IntentId,
        principal_id: PrincipalId,
        capability_id: CapabilityId,
        device_id: DeviceId,
        requested_at: Timestamp,
        intent: MotionIntent,
    ) -> Self {
        Self {
            capability_id,
            device_id,
            execution_id,
            intent,
            intent_id,
            principal_id,
            requested_at,
        }
    }

    /// Returns the end-to-end execution identifier.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }

    /// Returns the proposed intent identifier.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent_id
    }

    /// Returns the requesting principal.
    #[must_use]
    pub const fn principal_id(self) -> PrincipalId {
        self.principal_id
    }

    /// Returns the requested capability.
    #[must_use]
    pub const fn capability_id(self) -> CapabilityId {
        self.capability_id
    }

    /// Returns the requested device scope.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }

    /// Returns when the runtime received the proposal.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }

    /// Returns the proposed high-level motion intent.
    #[must_use]
    pub const fn intent(self) -> MotionIntent {
        self.intent
    }
}

/// Admission inputs evaluated after an authority decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionAdmissionConfig {
    intent_evaluated_at: Timestamp,
    lease: SessionLease,
    lease_checked_at: Timestamp,
    orphan_behavior: OrphanBehavior,
    permit_validity: PermitValidity,
    resource_lease: Option<ResourceLease>,
}

impl MotionAdmissionConfig {
    /// Creates admission timing, permit validity, and fallback configuration.
    #[must_use]
    pub const fn new(
        intent_evaluated_at: Timestamp,
        permit_validity: PermitValidity,
        orphan_behavior: OrphanBehavior,
        lease: SessionLease,
    ) -> Self {
        Self::new_with_lease_check(
            intent_evaluated_at,
            permit_validity,
            orphan_behavior,
            lease,
            permit_validity.issued_at(),
        )
    }

    /// Creates admission with an explicit source-clock lease check instant.
    ///
    /// This constructor preserves clock separation when the execution timeline
    /// is simulated but the owning-session watchdog uses a local monotonic
    /// receipt clock.
    #[must_use]
    pub const fn new_with_lease_check(
        intent_evaluated_at: Timestamp,
        permit_validity: PermitValidity,
        orphan_behavior: OrphanBehavior,
        lease: SessionLease,
        lease_checked_at: Timestamp,
    ) -> Self {
        Self {
            intent_evaluated_at,
            lease,
            lease_checked_at,
            orphan_behavior,
            permit_validity,
            resource_lease: None,
        }
    }

    /// Returns when intent safety must evaluate the proposal.
    #[must_use]
    pub const fn intent_evaluated_at(self) -> Timestamp {
        self.intent_evaluated_at
    }

    /// Returns the finite permit validity requested for this execution.
    #[must_use]
    pub const fn permit_validity(self) -> PermitValidity {
        self.permit_validity
    }

    /// Returns the bounded fallback for loss of the execution owner.
    #[must_use]
    pub const fn orphan_behavior(self) -> OrphanBehavior {
        self.orphan_behavior
    }

    /// Returns the owning session's initial watchdog lease.
    #[must_use]
    pub const fn lease(self) -> SessionLease {
        self.lease
    }

    /// Returns the source-clock instant used to reject an already-expired lease.
    #[must_use]
    pub const fn lease_checked_at(self) -> Timestamp {
        self.lease_checked_at
    }

    /// Returns the optional finite resource lease required by this admission.
    #[must_use]
    pub const fn resource_lease(self) -> Option<ResourceLease> {
        self.resource_lease
    }

    /// Adds a finite resource lease requirement to this admission config.
    #[must_use]
    pub const fn with_resource_lease(mut self, resource_lease: ResourceLease) -> Self {
        self.resource_lease = Some(resource_lease);
        self
    }
}

/// Half-open session lease monitored by the local execution watchdog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionLease {
    heartbeat_at: Timestamp,
    session_id: SessionId,
    valid_until: Timestamp,
}

impl SessionLease {
    /// Arms a session lease over `[heartbeat_at, valid_until)`.
    ///
    /// # Errors
    ///
    /// Returns [`SessionLeaseError`] when timestamps use different clocks,
    /// move backwards, or form an empty interval.
    pub fn new(
        session_id: SessionId,
        heartbeat_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, SessionLeaseError> {
        let duration = valid_until
            .checked_duration_since(heartbeat_at)
            .map_err(SessionLeaseError::InvalidValidity)?;
        if duration.is_zero() {
            return Err(SessionLeaseError::EmptyValidity);
        }
        Ok(Self {
            heartbeat_at,
            session_id,
            valid_until,
        })
    }

    /// Returns the session that owns this execution lease.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }

    /// Returns when the latest accepted heartbeat became authoritative.
    #[must_use]
    pub const fn heartbeat_at(self) -> Timestamp {
        self.heartbeat_at
    }

    /// Returns the exclusive heartbeat deadline.
    #[must_use]
    pub const fn valid_until(self) -> Timestamp {
        self.valid_until
    }

    /// Returns whether the half-open lease is expired at `checked_at`.
    ///
    /// # Errors
    ///
    /// Returns [`SessionLeaseError::InvalidCheckTime`] when time moves
    /// backwards or uses another clock.
    pub fn is_expired_at(self, checked_at: Timestamp) -> Result<bool, SessionLeaseError> {
        checked_at
            .checked_duration_since(self.heartbeat_at)
            .map_err(SessionLeaseError::InvalidCheckTime)?;
        Ok(checked_at.as_nanos() >= self.valid_until.as_nanos())
    }

    /// Returns an extended lease after a coherent heartbeat.
    ///
    /// Late heartbeats cannot revive an expired lease, and the new exclusive
    /// deadline must strictly extend the current one.
    ///
    /// # Errors
    ///
    /// Returns [`SessionLeaseError`] for another session, invalid time,
    /// heartbeat after expiry, or a deadline that does not extend the lease.
    pub fn renewed(
        self,
        session_id: SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<Self, SessionLeaseError> {
        if session_id != self.session_id {
            return Err(SessionLeaseError::SessionMismatch {
                expected: self.session_id,
                actual: session_id,
            });
        }
        received_at
            .checked_duration_since(self.heartbeat_at)
            .map_err(SessionLeaseError::InvalidHeartbeatTime)?;
        if received_at.as_nanos() >= self.valid_until.as_nanos() {
            return Err(SessionLeaseError::AlreadyExpired {
                valid_until: self.valid_until,
                received_at,
            });
        }
        valid_until
            .checked_duration_since(received_at)
            .map_err(SessionLeaseError::InvalidValidity)?;
        if valid_until.as_nanos() <= self.valid_until.as_nanos() {
            return Err(SessionLeaseError::DeadlineNotExtended {
                current: self.valid_until,
                proposed: valid_until,
            });
        }
        Ok(Self {
            heartbeat_at: received_at,
            session_id,
            valid_until,
        })
    }
}

/// Failure to construct, check, or renew a session watchdog lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionLeaseError {
    /// Initial or renewed validity uses incoherent time.
    InvalidValidity(TimeError),
    /// Lease validity has no usable instant.
    EmptyValidity,
    /// Expiry was checked before the last heartbeat or on another clock.
    InvalidCheckTime(TimeError),
    /// A heartbeat moved backwards or crossed clock domains.
    InvalidHeartbeatTime(TimeError),
    /// An admission lease or heartbeat belonged to another session.
    SessionMismatch {
        /// Session currently owning the execution.
        expected: SessionId,
        /// Session that supplied the admission lease or heartbeat.
        actual: SessionId,
    },
    /// The heartbeat arrived at or after the exclusive deadline.
    AlreadyExpired {
        /// Exclusive deadline that was missed.
        valid_until: Timestamp,
        /// Time at which the heartbeat arrived.
        received_at: Timestamp,
    },
    /// The proposed deadline did not strictly extend the lease.
    DeadlineNotExtended {
        /// Current exclusive deadline.
        current: Timestamp,
        /// Proposed replacement deadline.
        proposed: Timestamp,
    },
}

impl fmt::Display for SessionLeaseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValidity(error) => write!(formatter, "invalid lease validity: {error}"),
            Self::EmptyValidity => formatter.write_str("session lease validity is empty"),
            Self::InvalidCheckTime(error) => write!(formatter, "invalid lease check time: {error}"),
            Self::InvalidHeartbeatTime(error) => {
                write!(formatter, "invalid heartbeat time: {error}")
            }
            Self::SessionMismatch { expected, actual } => {
                write!(
                    formatter,
                    "heartbeat session {actual} differs from owner {expected}"
                )
            }
            Self::AlreadyExpired {
                valid_until,
                received_at,
            } => write!(
                formatter,
                "heartbeat at {}ns cannot revive lease expired at {}ns",
                received_at.as_nanos(),
                valid_until.as_nanos()
            ),
            Self::DeadlineNotExtended { current, proposed } => write!(
                formatter,
                "heartbeat deadline {}ns does not extend current deadline {}ns",
                proposed.as_nanos(),
                current.as_nanos()
            ),
        }
    }
}

impl Error for SessionLeaseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidValidity(error)
            | Self::InvalidCheckTime(error)
            | Self::InvalidHeartbeatTime(error) => Some(error),
            Self::EmptyValidity
            | Self::SessionMismatch { .. }
            | Self::AlreadyExpired { .. }
            | Self::DeadlineNotExtended { .. } => None,
        }
    }
}

/// Exclusive soft deadline after which policy output must enter fallback.
///
/// The deadline is validated against the active permit before each cycle. It
/// must leave a non-empty interval in which the reserved fallback use remains
/// valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionPolicyDeadline {
    deadline_at: Timestamp,
}

impl MotionPolicyDeadline {
    /// Declares an exclusive policy fallback deadline.
    #[must_use]
    pub const fn new(deadline_at: Timestamp) -> Self {
        Self { deadline_at }
    }

    /// Returns the exclusive deadline for normal policy output.
    #[must_use]
    pub const fn deadline_at(self) -> Timestamp {
        self.deadline_at
    }

    pub(super) fn validate_for(
        self,
        validity: PermitValidity,
    ) -> Result<(), MotionPolicyDeadlineError> {
        if self.deadline_at.domain() != validity.issued_at().domain() {
            return Err(MotionPolicyDeadlineError::ClockMismatch {
                expected: validity.issued_at(),
                actual: self.deadline_at,
            });
        }
        if self.deadline_at.as_nanos() < validity.issued_at().as_nanos()
            || self.deadline_at.as_nanos() >= validity.expires_at().as_nanos()
        {
            return Err(MotionPolicyDeadlineError::OutsidePermit {
                issued_at: validity.issued_at(),
                expires_at: validity.expires_at(),
                deadline_at: self.deadline_at,
            });
        }
        Ok(())
    }

    pub(super) fn is_missed_at(
        self,
        produced_at: Timestamp,
    ) -> Result<bool, MotionPolicyDeadlineError> {
        if produced_at.domain() != self.deadline_at.domain() {
            return Err(MotionPolicyDeadlineError::ClockMismatch {
                expected: self.deadline_at,
                actual: produced_at,
            });
        }
        Ok(produced_at.as_nanos() >= self.deadline_at.as_nanos())
    }
}

/// Invalid policy fallback deadline or comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionPolicyDeadlineError {
    /// Deadline evidence used an unrelated clock.
    ClockMismatch {
        /// Timestamp establishing the required clock domain.
        expected: Timestamp,
        /// Deadline or production timestamp using another clock.
        actual: Timestamp,
    },
    /// The soft deadline did not leave a valid reserved-fallback window.
    OutsidePermit {
        /// Permit issuance time.
        issued_at: Timestamp,
        /// Exclusive hard permit expiry.
        expires_at: Timestamp,
        /// Proposed exclusive policy deadline.
        deadline_at: Timestamp,
    },
}

impl fmt::Display for MotionPolicyDeadlineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ClockMismatch { expected, actual } => write!(
                formatter,
                "policy deadline clock {:?} differs from required clock {:?}",
                actual.domain(),
                expected.domain()
            ),
            Self::OutsidePermit {
                issued_at,
                expires_at,
                deadline_at,
            } => write!(
                formatter,
                "policy deadline {}ns must be inside permit interval [{}ns, {}ns)",
                deadline_at.as_nanos(),
                issued_at.as_nanos(),
                expires_at.as_nanos()
            ),
        }
    }
}

impl Error for MotionPolicyDeadlineError {}

/// Ordered timestamps for one policy-to-dispatch control cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionCycleTiming {
    command_evaluated: Timestamp,
    dispatched: Timestamp,
    permit_used: Timestamp,
    policy_produced: Timestamp,
}

impl MotionCycleTiming {
    /// Creates a causally ordered cycle schedule.
    ///
    /// # Errors
    ///
    /// Returns [`MotionTimingError`] when any adjacent stage moves backwards or
    /// crosses clock domains.
    pub fn new(
        policy_produced_at: Timestamp,
        command_evaluated_at: Timestamp,
        permit_used_at: Timestamp,
        dispatched_at: Timestamp,
    ) -> Result<Self, MotionTimingError> {
        check_time(
            command_evaluated_at,
            policy_produced_at,
            MotionTimingRelation::CommandAfterPolicy,
        )?;
        check_time(
            permit_used_at,
            command_evaluated_at,
            MotionTimingRelation::PermitUseAfterCommand,
        )?;
        check_time(
            dispatched_at,
            permit_used_at,
            MotionTimingRelation::DispatchAfterPermitUse,
        )?;
        Ok(Self {
            command_evaluated: command_evaluated_at,
            dispatched: dispatched_at,
            permit_used: permit_used_at,
            policy_produced: policy_produced_at,
        })
    }

    /// Returns when the policy must produce its candidate.
    #[must_use]
    pub const fn policy_produced_at(self) -> Timestamp {
        self.policy_produced
    }

    /// Returns when command safety must evaluate the candidate.
    #[must_use]
    pub const fn command_evaluated_at(self) -> Timestamp {
        self.command_evaluated
    }

    /// Returns when a finite permit use must be consumed.
    #[must_use]
    pub const fn permit_used_at(self) -> Timestamp {
        self.permit_used
    }

    /// Returns the lower bound for the adapter's dispatch-boundary clock sample.
    #[must_use]
    pub const fn dispatched_at(self) -> Timestamp {
        self.dispatched
    }
}

/// Ordered timestamps for a runtime-generated bounded fallback action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionFallbackTiming {
    command_evaluated: Timestamp,
    dispatched: Timestamp,
    permit_used: Timestamp,
    started: Timestamp,
}

/// Runtime-internal evidence for one stage deadline fallback trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct MotionDeadlineTrigger {
    pub(super) stage: ExecutionStage,
    pub(super) deadline_at: Timestamp,
    pub(super) detected_at: Timestamp,
}

impl MotionDeadlineTrigger {
    pub(super) const fn new(
        stage: ExecutionStage,
        deadline_at: Timestamp,
        detected_at: Timestamp,
    ) -> Self {
        Self {
            stage,
            deadline_at,
            detected_at,
        }
    }
}

impl MotionFallbackTiming {
    /// Creates a causally ordered fallback schedule.
    ///
    /// # Errors
    ///
    /// Returns [`MotionTimingError`] when any adjacent fallback stage moves
    /// backwards or crosses clock domains.
    pub fn new(
        started_at: Timestamp,
        command_evaluated_at: Timestamp,
        permit_used_at: Timestamp,
        dispatched_at: Timestamp,
    ) -> Result<Self, MotionTimingError> {
        check_time(
            command_evaluated_at,
            started_at,
            MotionTimingRelation::FallbackSafetyAfterStart,
        )?;
        check_time(
            permit_used_at,
            command_evaluated_at,
            MotionTimingRelation::FallbackPermitUseAfterSafety,
        )?;
        check_time(
            dispatched_at,
            permit_used_at,
            MotionTimingRelation::FallbackDispatchAfterPermitUse,
        )?;
        Ok(Self {
            command_evaluated: command_evaluated_at,
            dispatched: dispatched_at,
            permit_used: permit_used_at,
            started: started_at,
        })
    }

    /// Returns when fallback execution begins.
    #[must_use]
    pub const fn started_at(self) -> Timestamp {
        self.started
    }

    /// Returns when command safety evaluates the bounded fallback.
    #[must_use]
    pub const fn command_evaluated_at(self) -> Timestamp {
        self.command_evaluated
    }

    /// Returns when the reserved permit use is consumed.
    #[must_use]
    pub const fn permit_used_at(self) -> Timestamp {
        self.permit_used
    }

    /// Returns the lower bound for the fallback dispatch-boundary clock sample.
    #[must_use]
    pub const fn dispatched_at(self) -> Timestamp {
        self.dispatched
    }
}

/// Ordered timestamps for final physical verification and receipt formation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionVerificationTiming {
    receipt_recorded_at: Timestamp,
    verified_at: Timestamp,
}

impl MotionVerificationTiming {
    /// Creates final verification timing.
    ///
    /// # Errors
    ///
    /// Returns [`MotionTimingError`] when receipt recording precedes
    /// verification or uses another clock.
    pub fn new(
        verified_at: Timestamp,
        receipt_recorded_at: Timestamp,
    ) -> Result<Self, MotionTimingError> {
        check_time(
            receipt_recorded_at,
            verified_at,
            MotionTimingRelation::ReceiptAfterVerification,
        )?;
        Ok(Self {
            receipt_recorded_at,
            verified_at,
        })
    }

    /// Returns when outcome verification must run.
    #[must_use]
    pub const fn verified_at(self) -> Timestamp {
        self.verified_at
    }

    /// Returns when the completed receipt must be recorded.
    #[must_use]
    pub const fn receipt_recorded_at(self) -> Timestamp {
        self.receipt_recorded_at
    }
}

/// Successful advancement or a recorded non-success terminal outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // Keep control-loop outcomes allocation-free and `Copy`.
pub enum MotionStepOutcome<T> {
    /// The requested stage advanced and returned its evidence.
    Advanced(T),
    /// The execution terminated without granting further physical authority.
    Terminated(ExecutionTerminalReceipt),
}

/// Result of acquiring physical state after one dispatched action.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MotionObservationProgress {
    /// A non-terminal action was observed and another control cycle may run.
    Continue(MotionObservation),
    /// A bounded stop was observed and must now be verified.
    ReadyToVerify(MotionObservation),
}

/// Result of a local watchdog check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WatchdogStatus {
    /// The owning session lease remains inside its half-open validity interval.
    Healthy {
        /// Current exclusive heartbeat deadline.
        valid_until: Timestamp,
    },
    /// Lease expiry caused a bounded fallback dispatch.
    FallbackDispatched(DeviceDispatchAck),
}

/// Complete caller input for one lifecycle cancellation decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MotionCancellationRequest {
    fallback_action_id: ActionId,
    fallback_timing: MotionFallbackTiming,
    occurred_at: Timestamp,
    reason: CancellationReason,
}

impl MotionCancellationRequest {
    /// Creates a cancellation request with preallocated fallback identity and timing.
    #[must_use]
    pub const fn new(
        reason: CancellationReason,
        occurred_at: Timestamp,
        fallback_action_id: ActionId,
        fallback_timing: MotionFallbackTiming,
    ) -> Self {
        Self {
            fallback_action_id,
            fallback_timing,
            occurred_at,
            reason,
        }
    }

    /// Returns the stable lifecycle reason for cancellation.
    #[must_use]
    pub const fn reason(self) -> CancellationReason {
        self.reason
    }

    /// Returns when cancellation became authoritative.
    #[must_use]
    pub const fn occurred_at(self) -> Timestamp {
        self.occurred_at
    }

    /// Returns the action identity reserved if controlled stop is required.
    #[must_use]
    pub const fn fallback_action_id(self) -> ActionId {
        self.fallback_action_id
    }

    /// Returns ordered timing used only if a new fallback must be dispatched.
    #[must_use]
    pub const fn fallback_timing(self) -> MotionFallbackTiming {
        self.fallback_timing
    }
}

/// Non-terminal progress after a cancellation request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionCancellationStatus {
    /// Cancellation dispatched a new controlled-stop fallback.
    FallbackDispatched(DeviceDispatchAck),
    /// An existing ordinary stop was adopted for cancellation verification.
    ExistingStopAdopted {
        /// Existing stop action that will now complete as cancellation.
        action_id: ActionId,
    },
    /// A previously selected fallback remains authoritative and in recovery.
    AlreadyStopping,
}

/// Identity field whose authority evidence contradicted the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionExecutionField {
    /// Requesting principal.
    Principal,
    /// Requested capability.
    Capability,
    /// Target device.
    Device,
}

/// Causal timestamp relation used by motion orchestration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MotionTimingRelation {
    /// Authority evaluation cannot predate the request.
    AuthorityAfterRequest,
    /// Intent safety cannot predate authority evaluation.
    IntentSafetyAfterAuthority,
    /// Policy output cannot predate permit issuance.
    PolicyAfterPermit,
    /// Policy selection must not precede the completed model receipt.
    PolicyAfterModelReceipt,
    /// Command safety cannot predate policy output.
    CommandAfterPolicy,
    /// Permit use cannot predate command safety.
    PermitUseAfterCommand,
    /// Device dispatch cannot predate permit use.
    DispatchAfterPermitUse,
    /// Adapter dispatch-boundary time must not predate the requested lower bound.
    DispatchAfterRequestedBoundary,
    /// Local observation recording cannot predate acknowledgement.
    ObservationRecordAfterAcknowledgement,
    /// Actual observation acquisition cannot precede the latest local boundary.
    ObservationStartAfterLocalBoundary,
    /// Actual recording cannot precede the observation acquisition attempt.
    ObservationRecordAfterStart,
    /// Verification cannot predate local observation recording.
    VerificationAfterObservationRecord,
    /// Receipt recording cannot predate verification.
    ReceiptAfterVerification,
    /// Fallback command safety cannot predate fallback start.
    FallbackSafetyAfterStart,
    /// Reserved permit use cannot predate fallback command safety.
    FallbackPermitUseAfterSafety,
    /// Fallback dispatch cannot predate reserved permit use.
    FallbackDispatchAfterPermitUse,
    /// Runtime emergency-stop detection cannot predate the physical latch.
    EmergencyStopDetectionAfterLatch,
    /// Runtime deadline detection cannot predate the exclusive deadline.
    DeadlineDetectionAfterDeadline,
    /// A fallback cannot begin before its runtime trigger became authoritative.
    FallbackStartAfterTrigger,
    /// Every episode event must follow the previously recorded event.
    EventAfterPrevious,
    /// New local events cannot predate an acquired observation awaiting recording.
    EventAfterObservationStart,
}

/// Invalid orchestration timestamp relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionTimingError {
    pub(super) error: TimeError,
    pub(super) relation: MotionTimingRelation,
}

impl MotionTimingError {
    /// Returns the failed causal relation.
    #[must_use]
    pub const fn relation(self) -> MotionTimingRelation {
        self.relation
    }

    /// Returns the underlying time comparison failure.
    #[must_use]
    pub const fn time_error(self) -> TimeError {
        self.error
    }
}

impl fmt::Display for MotionTimingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "cannot prove motion timing relation {:?}: {}",
            self.relation, self.error
        )
    }
}

impl Error for MotionTimingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.error)
    }
}

/// Infrastructure or caller-contract failure while orchestrating execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionExecutionError {
    /// A World operation lacked a current owner-local projection.
    WorldProjectionRequired,
    /// A rejected World selection cannot resume movement; controlled cancellation remains available.
    WorldInvalidated,
    /// Trusted handoff rejected the Agent handle, family, status or current session.
    AgentAdmission(crate::AgentSessionError),
    /// Owner admission must monitor exactly the session's current accepted lease.
    AgentLeaseMismatch,
    /// Independently commissioned control lease widens or substitutes semantic scope.
    AgentControlLeaseMismatch,
    /// Static World selection validation failed before owner admission.
    WorldPrecondition(super::WorldMotionPreconditionError),
    /// Bound publication differs from the selected entity/scene or follows invocation.
    WorldPublicationMismatch,
    /// A method was called outside its legal phase.
    InvalidPhase {
        /// Phase required by the requested operation.
        expected: MotionExecutionPhase,
        /// Current runtime-owned phase.
        actual: MotionExecutionPhase,
    },
    /// Allowed authority evidence did not describe the request context.
    AuthorityContextMismatch {
        /// Identity or scope field that differed.
        field: MotionExecutionField,
        /// Stable value established by the request.
        expected: u128,
        /// Stable value carried by authority evidence.
        actual: u128,
    },
    /// Admission requested a fallback the V0.1 motion runtime cannot execute.
    UnsupportedOrphanBehavior {
        /// Fallback behavior requested for the execution permit.
        requested: OrphanBehavior,
    },
    /// Caller-supplied stage timing was causally invalid.
    InvalidTiming(MotionTimingError),
    /// Session lease construction, checking, or renewal failed.
    Lease(SessionLeaseError),
    /// A cross-clock lease was not checked for the current execution instant.
    ExternalWatchdogCheckRequired,
    /// A policy fallback deadline was invalid for the active permit or clock.
    PolicyDeadline(MotionPolicyDeadlineError),
    /// A second request or rule dispatch was attempted while inference was pending.
    ModelInferencePending,
    /// Model dispatch was attempted without a preceding bound request.
    NoModelInferencePending,
    /// A device observation was acquired but awaits coherent completion time.
    ObservationCompletionPending,
    /// Completion recovery was requested without a retained observation attempt.
    NoObservationCompletionPending,
    /// Descriptor fallback identity differs from the configured rule policy.
    ModelFallbackMismatch {
        /// Descriptor-declared fallback identity.
        declared: kinetra_core::PolicyId,
        /// Runtime-configured fallback identity.
        configured: kinetra_core::PolicyId,
    },
    /// Typed model input construction rejected request evidence.
    ModelInput(kinetra_core::MotionModelInputError),
    /// An internal selected outcome contradicted its validated branch.
    ModelSelectionInvariant,
    /// A permitted intent unexpectedly failed to produce permit evidence.
    PermitEvidenceInvariant,
    /// An allowed authority decision unexpectedly failed to produce a grant.
    AuthorityGrantInvariant,
    /// Terminal receipt construction rejected internal timestamps.
    TerminalReceipt(ExecutionTerminalReceiptError),
    /// Completed receipt construction rejected internal evidence.
    Receipt(ExecutionReceiptError),
    /// Typed event recording failed before the next physical stage.
    Recording(RecorderError),
    /// Sequential event identifiers reached `u128::MAX`.
    EventIdExhausted,
}

impl fmt::Display for MotionExecutionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AgentLeaseMismatch => {
                formatter.write_str("owner admission lease differs from the accepted Agent lease")
            }
            Self::AgentControlLeaseMismatch => formatter.write_str(
                "owner control lease must tighten the same accepted Agent session and clock",
            ),
            Self::AgentAdmission(error) => {
                write!(formatter, "Agent owner admission failed: {error}")
            }
            Self::WorldInvalidated => formatter.write_str("World motion selection was invalidated"),
            Self::WorldProjectionRequired => {
                formatter.write_str("World motion requires a current owner projection")
            }
            Self::WorldPublicationMismatch => {
                formatter.write_str("World publication does not match the admitted selection")
            }
            Self::WorldPrecondition(error) => {
                write!(formatter, "World motion precondition failed: {error}")
            }
            Self::InvalidPhase { expected, actual } => write!(
                formatter,
                "motion execution phase {actual:?} does not satisfy required phase {expected:?}"
            ),
            Self::AuthorityContextMismatch {
                field,
                expected,
                actual,
            } => write!(
                formatter,
                "authority context mismatch for {field:?}: expected {expected:032x}, got {actual:032x}"
            ),
            Self::UnsupportedOrphanBehavior { requested } => write!(
                formatter,
                "motion runtime cannot execute orphan behavior {requested:?}"
            ),
            Self::InvalidTiming(error) => error.fmt(formatter),
            Self::ObservationCompletionPending => {
                formatter.write_str("finish the retained observation before another device read")
            }
            Self::NoObservationCompletionPending => {
                formatter.write_str("no observation completion awaits clock recovery")
            }
            Self::Lease(error) => error.fmt(formatter),
            Self::ExternalWatchdogCheckRequired => formatter.write_str(
                "cross-clock watchdog was not checked for the current execution instant",
            ),
            Self::PolicyDeadline(error) => error.fmt(formatter),
            Self::ModelInferencePending => {
                formatter.write_str("a model inference is already pending")
            }
            Self::NoModelInferencePending => formatter.write_str("no model inference is pending"),
            Self::ModelFallbackMismatch {
                declared,
                configured,
            } => write!(
                formatter,
                "declared model fallback {declared} differs from configured policy {configured}"
            ),
            Self::ModelInput(error) => write!(formatter, "model input rejected: {error}"),
            Self::ModelSelectionInvariant => {
                formatter.write_str("validated model selection has no completed output")
            }
            Self::PermitEvidenceInvariant => {
                formatter.write_str("permitted intent did not produce permit evidence")
            }
            Self::AuthorityGrantInvariant => {
                formatter.write_str("allowed authority decision did not produce a grant")
            }
            Self::TerminalReceipt(error) => write!(formatter, "terminal receipt failed: {error}"),
            Self::Receipt(error) => write!(formatter, "execution receipt failed: {error}"),
            Self::Recording(error) => {
                write!(formatter, "execution event recording failed: {error}")
            }
            Self::EventIdExhausted => formatter.write_str("execution event identifiers exhausted"),
        }
    }
}

impl Error for MotionExecutionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::AgentAdmission(error) => Some(error),
            Self::WorldPrecondition(error) => Some(error),
            Self::InvalidTiming(error) => Some(error),
            Self::Lease(error) => Some(error),
            Self::PolicyDeadline(error) => Some(error),
            Self::ModelInput(error) => Some(error),
            Self::TerminalReceipt(error) => Some(error),
            Self::Receipt(error) => Some(error),
            Self::Recording(error) => Some(error),
            Self::WorldPublicationMismatch
            | Self::WorldProjectionRequired
            | Self::AgentLeaseMismatch
            | Self::AgentControlLeaseMismatch
            | Self::WorldInvalidated
            | Self::InvalidPhase { .. }
            | Self::ExternalWatchdogCheckRequired
            | Self::AuthorityContextMismatch { .. }
            | Self::UnsupportedOrphanBehavior { .. }
            | Self::ModelInferencePending
            | Self::NoModelInferencePending
            | Self::ObservationCompletionPending
            | Self::NoObservationCompletionPending
            | Self::ModelFallbackMismatch { .. }
            | Self::ModelSelectionInvariant
            | Self::PermitEvidenceInvariant
            | Self::AuthorityGrantInvariant
            | Self::EventIdExhausted => None,
        }
    }
}

pub(super) fn check_time(
    later: Timestamp,
    earlier: Timestamp,
    relation: MotionTimingRelation,
) -> Result<(), MotionTimingError> {
    later
        .checked_duration_since(earlier)
        .map(|_| ())
        .map_err(|error| MotionTimingError { error, relation })
}

impl From<MotionTimingError> for MotionExecutionError {
    fn from(error: MotionTimingError) -> Self {
        Self::InvalidTiming(error)
    }
}

impl From<SessionLeaseError> for MotionExecutionError {
    fn from(error: SessionLeaseError) -> Self {
        Self::Lease(error)
    }
}

impl From<MotionPolicyDeadlineError> for MotionExecutionError {
    fn from(error: MotionPolicyDeadlineError) -> Self {
        Self::PolicyDeadline(error)
    }
}
