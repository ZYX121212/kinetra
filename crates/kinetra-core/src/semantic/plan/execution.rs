use std::{error::Error, fmt};

use crate::{
    CancellationReason, CapabilityId, ExecutionId, IntentId, InvocationId, MotionIntent,
    PrincipalId, SessionId, SkillId, SkillRevision, Timestamp,
};

use super::construction::{PlanStepCount, PlanStepIndex};

/// Role of one independently admitted child execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChildRole {
    /// Ordered primary effect declared by the skill.
    Primary,
    /// Optional forward recovery effect for one failed primary.
    Recovery,
}

/// Trusted child identity reserved during atomic plan binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChildIdentityReservation {
    step: PlanStepIndex,
    role: ChildRole,
    execution_id: ExecutionId,
    intent_id: IntentId,
}

impl ChildIdentityReservation {
    /// Creates one reservation supplied by the trusted identity allocator.
    #[must_use]
    pub const fn new(
        step: PlanStepIndex,
        role: ChildRole,
        execution_id: ExecutionId,
        intent_id: IntentId,
    ) -> Self {
        Self {
            step,
            role,
            execution_id,
            intent_id,
        }
    }
    /// Returns the owning primary index.
    #[must_use]
    pub const fn step(self) -> PlanStepIndex {
        self.step
    }
    /// Returns primary or recovery role.
    #[must_use]
    pub const fn role(self) -> ChildRole {
        self.role
    }
    /// Returns reserved execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns reserved intent identity.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent_id
    }
}

/// Exact status of one reserved child in the parent ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChildStatus {
    /// Reserved but never activated.
    NotStarted,
    /// Currently the only active child.
    Active,
    /// Completed its declared verified outcome.
    Succeeded,
    /// Ended in a known, safely settled failure.
    Failed,
    /// Ended after verified cancellation settlement.
    Cancelled,
    /// Physical settlement could not be proven.
    Uncertain,
}

/// Replayable physical settlement category for one child.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillChildSettlementKind {
    /// Declared physical outcome was verified.
    VerifiedSuccess,
    /// Goal failed but a capability-specific safe state was verified.
    VerifiedSafeFailure,
    /// Replay proves no finite permit use or device dispatch occurred.
    FailedBeforePhysicalEffect,
    /// Bounded fallback was dispatched and verified.
    VerifiedFallback,
    /// Retained evidence cannot prove a safe physical state.
    PhysicalStateUncertain,
}

/// Exact Copy binding evidence for one motion-domain child.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundMotionChildEvidence {
    reservation: ChildIdentityReservation,
    capability_id: CapabilityId,
    intent: MotionIntent,
}

impl BoundMotionChildEvidence {
    /// Creates evidence directly from a sealed plan binding.
    #[must_use]
    pub const fn new(
        reservation: ChildIdentityReservation,
        capability_id: CapabilityId,
        intent: MotionIntent,
    ) -> Self {
        Self {
            reservation,
            capability_id,
            intent,
        }
    }
    /// Returns the trusted identity reservation.
    #[must_use]
    pub const fn reservation(self) -> ChildIdentityReservation {
        self.reservation
    }
    /// Returns the exact capability sealed into the plan.
    #[must_use]
    pub const fn capability_id(self) -> CapabilityId {
        self.capability_id
    }
    /// Returns the exact typed motion intent sealed into the plan.
    #[must_use]
    pub const fn intent(self) -> MotionIntent {
        self.intent
    }
}

/// Exact Copy binding evidence for one motion primary and optional recovery.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundMotionPlanStepEvidence {
    root_execution_id: ExecutionId,
    step: PlanStepIndex,
    primary: BoundMotionChildEvidence,
    recovery: Option<BoundMotionChildEvidence>,
}

impl BoundMotionPlanStepEvidence {
    /// Creates one sealed motion step mapping.
    #[must_use]
    pub const fn new(
        root_execution_id: ExecutionId,
        step: PlanStepIndex,
        primary: BoundMotionChildEvidence,
        recovery: Option<BoundMotionChildEvidence>,
    ) -> Self {
        Self {
            root_execution_id,
            step,
            primary,
            recovery,
        }
    }
    /// Returns the parent execution identity.
    #[must_use]
    pub const fn root_execution_id(self) -> ExecutionId {
        self.root_execution_id
    }
    /// Returns the primary plan position.
    #[must_use]
    pub const fn step(self) -> PlanStepIndex {
        self.step
    }
    /// Returns exact primary evidence.
    #[must_use]
    pub const fn primary(self) -> BoundMotionChildEvidence {
        self.primary
    }
    /// Returns optional exact recovery evidence.
    #[must_use]
    pub const fn recovery(self) -> Option<BoundMotionChildEvidence> {
        self.recovery
    }
}

/// One bounded ledger entry with role separate from outcome status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChildLedgerEntry {
    reservation: ChildIdentityReservation,
    status: ChildStatus,
}

impl ChildLedgerEntry {
    /// Creates a ledger entry from trusted reservation and status evidence.
    #[must_use]
    pub const fn new(reservation: ChildIdentityReservation, status: ChildStatus) -> Self {
        Self {
            reservation,
            status,
        }
    }
    /// Returns the reserved child identity.
    #[must_use]
    pub const fn reservation(self) -> ChildIdentityReservation {
        self.reservation
    }
    /// Returns the exact child state.
    #[must_use]
    pub const fn status(self) -> ChildStatus {
        self.status
    }
}

/// Why the parent closed future child admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParentStopCause {
    /// Authenticated owner cancellation request.
    Requested(CancellationReason),
    /// Parent ownership lease reached its exclusive expiry.
    LeaseExpired,
    /// Immutable parent deadline was reached.
    DeadlineReached,
}

/// Exact nonterminal or terminal phase of one parent run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillRunPhase {
    /// No child is active and the next primary may be admitted.
    Ready,
    /// One primary child is active.
    Executing {
        /// Active primary index.
        step: PlanStepIndex,
        /// Active child execution identity.
        child: ExecutionId,
    },
    /// A primary failed safely and its recovery awaits fresh admission.
    RecoveryPending {
        /// Primary whose declared recovery is awaiting admission.
        failed_step: PlanStepIndex,
    },
    /// One recovery child is active for a safely failed primary.
    Recovering {
        /// Primary whose declared recovery is running.
        failed_step: PlanStepIndex,
        /// Recovery child execution identity.
        child: ExecutionId,
    },
    /// Future admission is closed while an active child settles.
    Cancelling {
        /// Child whose physical settlement is awaited, if any.
        active_child: Option<ExecutionId>,
        /// Authoritative cause that closed admission.
        cause: ParentStopCause,
    },
    /// Every primary completed successfully.
    Succeeded,
    /// A primary failed safely and declared abort.
    Failed,
    /// A failed primary's recovery completed successfully.
    FailedRecovered,
    /// A recovery child failed in a known safe state.
    RecoveryFailed,
    /// Owner-requested cancellation settled safely.
    Cancelled,
    /// Lease expiry settled safely.
    LeaseExpired,
    /// Deadline arrival settled safely.
    DeadlineReached,
    /// Physical state is uncertain and requires external intervention.
    NeedsIntervention,
}

impl SkillRunPhase {
    /// Returns whether this phase has no outgoing transition.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded
                | Self::Failed
                | Self::FailedRecovered
                | Self::RecoveryFailed
                | Self::Cancelled
                | Self::LeaseExpired
                | Self::DeadlineReached
                | Self::NeedsIntervention
        )
    }
}

/// Monotonic version of parent progress evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SkillProgressVersion(u64);

impl SkillProgressVersion {
    /// Initial version before the first activation.
    pub const INITIAL: Self = Self(0);
    /// Creates a version from an already validated wire or replay value.
    #[must_use]
    pub const fn from_u64(value: u64) -> Self {
        Self(value)
    }
    /// Returns the numeric representation.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
    /// Advances without wrapping.
    ///
    /// # Errors
    ///
    /// Returns [`SkillProgressError::VersionOverflow`] at `u64::MAX`.
    pub const fn checked_next(self) -> Result<Self, SkillProgressError> {
        match self.0.checked_add(1) {
            Some(value) => Ok(Self(value)),
            None => Err(SkillProgressError::VersionOverflow),
        }
    }
}

/// Copy snapshot of exact parent progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkillRunProgress {
    root_execution_id: ExecutionId,
    invocation_id: InvocationId,
    version: SkillProgressVersion,
    observed_at: Timestamp,
    total_primary_steps: PlanStepCount,
    completed_primary_steps: PlanStepCount,
    current_primary_step: Option<PlanStepIndex>,
    failed_primary_step: Option<PlanStepIndex>,
    phase: SkillRunPhase,
}

impl SkillRunProgress {
    /// Creates replay-derived progress from trusted coordinator state.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub const fn new(
        root_execution_id: ExecutionId,
        invocation_id: InvocationId,
        version: SkillProgressVersion,
        observed_at: Timestamp,
        total_primary_steps: PlanStepCount,
        completed_primary_steps: PlanStepCount,
        current_primary_step: Option<PlanStepIndex>,
        failed_primary_step: Option<PlanStepIndex>,
        phase: SkillRunPhase,
    ) -> Self {
        Self {
            root_execution_id,
            invocation_id,
            version,
            observed_at,
            total_primary_steps,
            completed_primary_steps,
            current_primary_step,
            failed_primary_step,
            phase,
        }
    }
    /// Returns the parent execution identity.
    #[must_use]
    pub const fn root_execution_id(self) -> ExecutionId {
        self.root_execution_id
    }
    /// Returns the external invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the authoritative transition version.
    #[must_use]
    pub const fn version(self) -> SkillProgressVersion {
        self.version
    }
    /// Returns when this snapshot became authoritative.
    #[must_use]
    pub const fn observed_at(self) -> Timestamp {
        self.observed_at
    }
    /// Returns the immutable primary count.
    #[must_use]
    pub const fn total_primary_steps(self) -> PlanStepCount {
        self.total_primary_steps
    }
    /// Returns only verified successful primary completions.
    #[must_use]
    pub const fn completed_primary_steps(self) -> PlanStepCount {
        self.completed_primary_steps
    }
    /// Returns the current primary position, including during its recovery.
    #[must_use]
    pub const fn current_primary_step(self) -> Option<PlanStepIndex> {
        self.current_primary_step
    }
    /// Returns the safely or uncertainly failed primary when present.
    #[must_use]
    pub const fn failed_primary_step(self) -> Option<PlanStepIndex> {
        self.failed_primary_step
    }
    /// Returns the exact parent phase.
    #[must_use]
    pub const fn phase(self) -> SkillRunPhase {
        self.phase
    }
}

/// Terminal parent outcome retained in the final receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillRunOutcome {
    /// Every primary completed successfully.
    Succeeded,
    /// A primary failed safely and no recovery was run.
    Failed,
    /// A recovery succeeded after a primary failure.
    FailedRecovered,
    /// The declared recovery failed safely.
    RecoveryFailed,
    /// Owner-requested cancellation settled safely.
    Cancelled,
    /// Parent lease expiry settled safely.
    LeaseExpired,
    /// Parent deadline arrival settled safely.
    DeadlineReached,
    /// Physical state remains uncertain.
    NeedsIntervention,
}

/// Final bounded parent receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillRunReceipt {
    root_execution_id: ExecutionId,
    invocation_id: InvocationId,
    outcome: SkillRunOutcome,
    terminal_at: Timestamp,
    completed_primary_steps: PlanStepCount,
    ledger: Box<[ChildLedgerEntry]>,
}

impl SkillRunReceipt {
    /// Creates an immutable receipt from the coordinator's exact ledger.
    #[must_use]
    pub fn new(
        root_execution_id: ExecutionId,
        invocation_id: InvocationId,
        outcome: SkillRunOutcome,
        terminal_at: Timestamp,
        completed_primary_steps: PlanStepCount,
        ledger: Box<[ChildLedgerEntry]>,
    ) -> Self {
        Self {
            root_execution_id,
            invocation_id,
            outcome,
            terminal_at,
            completed_primary_steps,
            ledger,
        }
    }
    /// Returns the parent execution identity.
    #[must_use]
    pub const fn root_execution_id(&self) -> ExecutionId {
        self.root_execution_id
    }
    /// Returns the external invocation identity.
    #[must_use]
    pub const fn invocation_id(&self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the exact terminal outcome.
    #[must_use]
    pub const fn outcome(&self) -> SkillRunOutcome {
        self.outcome
    }
    /// Returns when the parent became terminal.
    #[must_use]
    pub const fn terminal_at(&self) -> Timestamp {
        self.terminal_at
    }
    /// Returns only verified successful primary completions.
    #[must_use]
    pub const fn completed_primary_steps(&self) -> PlanStepCount {
        self.completed_primary_steps
    }
    /// Borrows the bounded ordered child ledger.
    #[must_use]
    pub fn ledger(&self) -> &[ChildLedgerEntry] {
        &self.ledger
    }
}

/// Failure to advance an exact progress version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillProgressError {
    /// Version reached its numeric representation limit.
    VersionOverflow,
}

impl fmt::Display for SkillProgressError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("skill progress version overflowed")
    }
}

impl Error for SkillProgressError {}

/// Immutable identity shared by every child of one parent run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkillRunIdentity {
    invocation_id: InvocationId,
    root_execution_id: ExecutionId,
    skill_id: SkillId,
    revision: SkillRevision,
    principal_id: PrincipalId,
    session_id: SessionId,
    invoked_at: Timestamp,
    deadline: Timestamp,
}

impl SkillRunIdentity {
    /// Creates immutable parent ownership and timing identity.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub const fn new(
        invocation_id: InvocationId,
        root_execution_id: ExecutionId,
        skill_id: SkillId,
        revision: SkillRevision,
        principal_id: PrincipalId,
        session_id: SessionId,
        invoked_at: Timestamp,
        deadline: Timestamp,
    ) -> Self {
        Self {
            invocation_id,
            root_execution_id,
            skill_id,
            revision,
            principal_id,
            session_id,
            invoked_at,
            deadline,
        }
    }
    /// Returns the external invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the parent execution identity.
    #[must_use]
    pub const fn root_execution_id(self) -> ExecutionId {
        self.root_execution_id
    }
    /// Returns the selected skill identity.
    #[must_use]
    pub const fn skill_id(self) -> SkillId {
        self.skill_id
    }
    /// Returns the executable skill revision.
    #[must_use]
    pub const fn revision(self) -> SkillRevision {
        self.revision
    }
    /// Returns the owner principal.
    #[must_use]
    pub const fn principal_id(self) -> PrincipalId {
        self.principal_id
    }
    /// Returns the owner session.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }
    /// Returns when the parent invocation became authoritative.
    #[must_use]
    pub const fn invoked_at(self) -> Timestamp {
        self.invoked_at
    }
    /// Returns the immutable exclusive parent deadline.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }
}
