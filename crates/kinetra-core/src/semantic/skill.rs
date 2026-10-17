use std::{error::Error, fmt};

use crate::{
    CapabilityAvailability, CapabilityAvailabilityError, CapabilityId, ExecutionId, IntentId,
    InvocationId, PrincipalId, SessionId, SkillId, TimeError, Timestamp,
};

/// Monotonic revision of a skill definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SkillRevision(u64);

impl SkillRevision {
    /// Creates a non-zero skill revision.
    ///
    /// # Errors
    ///
    /// Returns [`SkillRevisionError::Zero`] when `value` is zero.
    pub const fn new(value: u64) -> Result<Self, SkillRevisionError> {
        if value == 0 {
            Err(SkillRevisionError::Zero)
        } else {
            Ok(Self(value))
        }
    }

    /// Returns the numeric revision.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Failure to construct a valid skill revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillRevisionError {
    /// Revisions start at one; zero does not identify executable semantics.
    Zero,
}

impl fmt::Display for SkillRevisionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("skill revision must be non-zero")
    }
}

impl Error for SkillRevisionError {}

/// Validated upper bound for capability requirements on one skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkillRequirementLimit(usize);

impl SkillRequirementLimit {
    /// Creates a non-zero requirement limit.
    ///
    /// # Errors
    ///
    /// Returns [`SkillDescriptorError::ZeroRequirementLimit`] for zero.
    pub const fn new(value: usize) -> Result<Self, SkillDescriptorError> {
        if value == 0 {
            Err(SkillDescriptorError::ZeroRequirementLimit)
        } else {
            Ok(Self(value))
        }
    }

    /// Returns the maximum requirement count.
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

/// Declares whether a skill accepts cancellation requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CancellationSupport {
    /// Cancellation is not part of this skill revision's contract.
    Unsupported,
    /// The skill revision supports bounded cancellation.
    Supported,
}

/// Stable, immutable discovery metadata for one skill revision.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SkillDescriptor {
    cancellation: CancellationSupport,
    required_capabilities: Box<[CapabilityId]>,
    revision: SkillRevision,
    skill_id: SkillId,
}

impl SkillDescriptor {
    /// Creates bounded discovery metadata and canonicalizes requirement order.
    ///
    /// # Errors
    ///
    /// Returns [`SkillDescriptorError`] if the requirement count exceeds
    /// `limit` or contains a duplicate capability identity.
    pub fn new(
        skill_id: SkillId,
        revision: SkillRevision,
        required_capabilities: &[CapabilityId],
        limit: SkillRequirementLimit,
        cancellation: CancellationSupport,
    ) -> Result<Self, SkillDescriptorError> {
        if required_capabilities.len() > limit.get() {
            return Err(SkillDescriptorError::RequirementLimitExceeded {
                actual: required_capabilities.len(),
                limit: limit.get(),
            });
        }
        let mut requirements = required_capabilities.to_vec();
        requirements.sort_unstable();
        if let Some(duplicate) = requirements
            .windows(2)
            .find(|pair| pair[0] == pair[1])
            .map(|pair| pair[0])
        {
            return Err(SkillDescriptorError::DuplicateCapability(duplicate));
        }
        Ok(Self {
            cancellation,
            required_capabilities: requirements.into_boxed_slice(),
            revision,
            skill_id,
        })
    }

    /// Returns the stable skill identity.
    #[must_use]
    pub const fn skill_id(&self) -> SkillId {
        self.skill_id
    }

    /// Returns the executable semantic revision.
    #[must_use]
    pub const fn revision(&self) -> SkillRevision {
        self.revision
    }

    /// Returns required capabilities in deterministic identity order.
    #[must_use]
    pub fn required_capabilities(&self) -> &[CapabilityId] {
        &self.required_capabilities
    }

    /// Returns the declared cancellation contract.
    #[must_use]
    pub const fn cancellation_support(&self) -> CancellationSupport {
        self.cancellation
    }

    /// Returns whether this skill declares the capability as a dependency.
    #[must_use]
    pub fn requires(&self, capability_id: CapabilityId) -> bool {
        self.required_capabilities
            .binary_search(&capability_id)
            .is_ok()
    }
}

/// Failure to construct bounded skill discovery metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillDescriptorError {
    /// A zero limit would make configuration intent ambiguous.
    ZeroRequirementLimit,
    /// The descriptor declares more requirements than its configured bound.
    RequirementLimitExceeded {
        /// Actual requirement count.
        actual: usize,
        /// Configured upper bound.
        limit: usize,
    },
    /// The same capability appears more than once.
    DuplicateCapability(CapabilityId),
}

impl fmt::Display for SkillDescriptorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroRequirementLimit => {
                formatter.write_str("skill requirement limit must be non-zero")
            }
            Self::RequirementLimitExceeded { actual, limit } => {
                write!(
                    formatter,
                    "skill has {actual} requirements but limit is {limit}"
                )
            }
            Self::DuplicateCapability(capability_id) => {
                write!(
                    formatter,
                    "duplicate skill capability requirement {capability_id}"
                )
            }
        }
    }
}

impl Error for SkillDescriptorError {}

/// Immutable identity, timing, and capability evidence supplied to a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkillContext {
    availability: CapabilityAvailability,
    deadline: Timestamp,
    execution_id: ExecutionId,
    intent_id: IntentId,
    invocation_id: InvocationId,
    invoked_at: Timestamp,
    principal_id: PrincipalId,
    revision: SkillRevision,
    session_id: SessionId,
    skill_id: SkillId,
}

impl SkillContext {
    /// Creates a context only when capability evidence is available and fresh.
    ///
    /// # Errors
    ///
    /// Returns [`SkillContextError`] for a capability mismatch, incoherent or
    /// empty deadline, unavailable evidence, or stale evidence.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        invocation_id: InvocationId,
        execution_id: ExecutionId,
        intent_id: IntentId,
        skill_id: SkillId,
        revision: SkillRevision,
        principal_id: PrincipalId,
        session_id: SessionId,
        capability_id: CapabilityId,
        invoked_at: Timestamp,
        deadline: Timestamp,
        availability: CapabilityAvailability,
    ) -> Result<Self, SkillContextError> {
        if availability.capability_id() != capability_id {
            return Err(SkillContextError::CapabilityMismatch {
                requested: capability_id,
                evaluated: availability.capability_id(),
            });
        }
        let duration = deadline
            .checked_duration_since(invoked_at)
            .map_err(SkillContextError::InvalidDeadline)?;
        if duration.is_zero() {
            return Err(SkillContextError::EmptyDeadline);
        }
        availability
            .evaluated_at()
            .checked_duration_since(invoked_at)
            .map_err(SkillContextError::InvalidCapabilityEvaluationTime)?;
        if availability.evaluated_at().as_nanos() >= deadline.as_nanos() {
            return Err(SkillContextError::CapabilityEvaluationMissedDeadline);
        }
        availability
            .require_available_at(availability.evaluated_at())
            .map_err(SkillContextError::CapabilityUnavailable)?;
        Ok(Self {
            availability,
            deadline,
            execution_id,
            intent_id,
            invocation_id,
            invoked_at,
            principal_id,
            revision,
            session_id,
            skill_id,
        })
    }

    /// Returns the invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the reserved execution identity.
    #[must_use]
    pub const fn execution_id(self) -> ExecutionId {
        self.execution_id
    }
    /// Returns the reserved intent identity.
    #[must_use]
    pub const fn intent_id(self) -> IntentId {
        self.intent_id
    }
    /// Returns the selected skill identity.
    #[must_use]
    pub const fn skill_id(self) -> SkillId {
        self.skill_id
    }
    /// Returns the selected skill revision.
    #[must_use]
    pub const fn revision(self) -> SkillRevision {
        self.revision
    }
    /// Returns the requesting principal.
    #[must_use]
    pub const fn principal_id(self) -> PrincipalId {
        self.principal_id
    }
    /// Returns the owning session.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }
    /// Returns when the invocation became authoritative evidence.
    #[must_use]
    pub const fn invoked_at(self) -> Timestamp {
        self.invoked_at
    }
    /// Returns the exclusive proposal deadline.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }
    /// Returns the exact capability-availability evidence.
    #[must_use]
    pub const fn availability(self) -> CapabilityAvailability {
        self.availability
    }

    /// Binds a typed intent to every immutable identity in this context.
    ///
    /// # Errors
    ///
    /// Returns [`IntentProposalError`] if the descriptor differs from the
    /// selected skill, does not require the evaluated capability, or proposal
    /// time is outside the invocation and evidence validity windows.
    pub fn propose<I>(
        self,
        descriptor: &SkillDescriptor,
        intent: I,
        proposed_at: Timestamp,
    ) -> Result<IntentProposal<I>, IntentProposalError> {
        if descriptor.skill_id() != self.skill_id || descriptor.revision() != self.revision {
            return Err(IntentProposalError::SkillMismatch);
        }
        if !descriptor.requires(self.availability.capability_id()) {
            return Err(IntentProposalError::UndeclaredCapability(
                self.availability.capability_id(),
            ));
        }
        proposed_at
            .checked_duration_since(self.availability.evaluated_at())
            .map_err(IntentProposalError::InvalidProposalTime)?;
        if proposed_at.as_nanos() >= self.deadline.as_nanos() {
            return Err(IntentProposalError::DeadlineReached);
        }
        self.availability
            .require_available_at(proposed_at)
            .map_err(IntentProposalError::CapabilityUnavailable)?;
        Ok(IntentProposal {
            availability: self.availability,
            deadline: self.deadline,
            execution_id: self.execution_id,
            intent,
            intent_id: self.intent_id,
            invocation_id: self.invocation_id,
            invoked_at: self.invoked_at,
            principal_id: self.principal_id,
            proposed_at,
            revision: self.revision,
            session_id: self.session_id,
            skill_id: self.skill_id,
        })
    }
}

/// Failure to create a safe immutable skill context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillContextError {
    /// Requested and evaluated capability identities differ.
    CapabilityMismatch {
        /// Capability requested by the invocation.
        requested: CapabilityId,
        /// Capability represented by the evaluation.
        evaluated: CapabilityId,
    },
    /// The deadline cannot be compared with the invocation time.
    InvalidDeadline(TimeError),
    /// The deadline contains no instant at which a proposal can be created.
    EmptyDeadline,
    /// Capability evaluation precedes or uses another clock than invocation.
    InvalidCapabilityEvaluationTime(TimeError),
    /// Capability evaluation reached or passed the proposal deadline.
    CapabilityEvaluationMissedDeadline,
    /// Capability evidence does not prove availability at invocation time.
    CapabilityUnavailable(CapabilityAvailabilityError),
}

impl fmt::Display for SkillContextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CapabilityMismatch {
                requested,
                evaluated,
            } => write!(
                formatter,
                "requested capability {requested} differs from evaluated capability {evaluated}"
            ),
            Self::InvalidDeadline(error) => write!(formatter, "invalid skill deadline: {error}"),
            Self::EmptyDeadline => formatter.write_str("skill proposal deadline is empty"),
            Self::InvalidCapabilityEvaluationTime(error) => {
                write!(formatter, "invalid capability evaluation time: {error}")
            }
            Self::CapabilityEvaluationMissedDeadline => {
                formatter.write_str("capability evaluation missed skill proposal deadline")
            }
            Self::CapabilityUnavailable(error) => write!(formatter, "{error}"),
        }
    }
}

impl Error for SkillContextError {}

/// Typed high-level intent bound to one skill invocation and its evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IntentProposal<I> {
    availability: CapabilityAvailability,
    deadline: Timestamp,
    execution_id: ExecutionId,
    intent: I,
    intent_id: IntentId,
    invocation_id: InvocationId,
    invoked_at: Timestamp,
    principal_id: PrincipalId,
    proposed_at: Timestamp,
    revision: SkillRevision,
    session_id: SessionId,
    skill_id: SkillId,
}

impl<I> IntentProposal<I> {
    /// Returns the invocation identity.
    #[must_use]
    pub const fn invocation_id(&self) -> InvocationId {
        self.invocation_id
    }
    /// Returns when invocation evidence became authoritative.
    #[must_use]
    pub const fn invoked_at(&self) -> Timestamp {
        self.invoked_at
    }
    /// Returns the reserved execution identity.
    #[must_use]
    pub const fn execution_id(&self) -> ExecutionId {
        self.execution_id
    }
    /// Returns the intent identity.
    #[must_use]
    pub const fn intent_id(&self) -> IntentId {
        self.intent_id
    }
    /// Returns the skill identity.
    #[must_use]
    pub const fn skill_id(&self) -> SkillId {
        self.skill_id
    }
    /// Returns the skill revision.
    #[must_use]
    pub const fn revision(&self) -> SkillRevision {
        self.revision
    }
    /// Returns the requesting principal.
    #[must_use]
    pub const fn principal_id(&self) -> PrincipalId {
        self.principal_id
    }
    /// Returns the owning session.
    #[must_use]
    pub const fn session_id(&self) -> SessionId {
        self.session_id
    }
    /// Returns the requested capability identity.
    #[must_use]
    pub const fn capability_id(&self) -> CapabilityId {
        self.availability.capability_id()
    }
    /// Returns the exact availability evidence.
    #[must_use]
    pub const fn availability(&self) -> CapabilityAvailability {
        self.availability
    }
    /// Returns when this proposal was produced.
    #[must_use]
    pub const fn proposed_at(&self) -> Timestamp {
        self.proposed_at
    }
    /// Returns the exclusive proposal deadline inherited from the invocation.
    #[must_use]
    pub const fn deadline(&self) -> Timestamp {
        self.deadline
    }
    /// Borrows the proposed typed intent.
    #[must_use]
    pub const fn intent(&self) -> &I {
        &self.intent
    }
    /// Consumes the proposal and returns its typed intent.
    #[must_use]
    pub fn into_intent(self) -> I {
        self.intent
    }
}

/// Failure to bind a typed intent to immutable invocation evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentProposalError {
    /// The descriptor identity or revision differs from the context.
    SkillMismatch,
    /// The descriptor did not declare the evaluated capability.
    UndeclaredCapability(CapabilityId),
    /// Proposal time precedes or uses another clock than invocation time.
    InvalidProposalTime(TimeError),
    /// Proposal time reached or passed the exclusive deadline.
    DeadlineReached,
    /// Capability evidence was unavailable or stale by proposal time.
    CapabilityUnavailable(CapabilityAvailabilityError),
}

impl fmt::Display for IntentProposalError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SkillMismatch => formatter.write_str("skill descriptor differs from context"),
            Self::UndeclaredCapability(capability_id) => {
                write!(
                    formatter,
                    "skill does not require capability {capability_id}"
                )
            }
            Self::InvalidProposalTime(error) => write!(formatter, "invalid proposal time: {error}"),
            Self::DeadlineReached => formatter.write_str("skill proposal deadline reached"),
            Self::CapabilityUnavailable(error) => write!(formatter, "{error}"),
        }
    }
}

impl Error for IntentProposalError {}

/// Side-effect-free typed transformation from one invocation into one intent.
pub trait Skill {
    /// Input value accepted by this skill revision.
    type Invocation;
    /// High-level typed intent produced for trusted admission.
    type Intent;
    /// Skill-local transformation failure.
    type Error;

    /// Returns stable discovery metadata for this skill revision.
    fn descriptor(&self) -> &SkillDescriptor;

    /// Produces one typed proposal without device or runtime authority handles.
    ///
    /// # Errors
    ///
    /// Returns the skill-local error when transformation cannot complete.
    fn propose(
        &self,
        invocation: &Self::Invocation,
        context: SkillContext,
    ) -> Result<IntentProposal<Self::Intent>, Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CapabilityDescriptor, CapabilityEvidence, ClockDomain, ConfigurationRevision, DeviceId,
        Health, HealthStatus, LifecycleState, OperatingMode,
    };

    const CAPABILITY: CapabilityId = CapabilityId::from_u128(1);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    fn revision() -> SkillRevision {
        SkillRevision::new(1).expect("test revision is non-zero")
    }

    fn descriptor() -> SkillDescriptor {
        SkillDescriptor::new(
            SkillId::from_u128(2),
            revision(),
            &[CAPABILITY],
            SkillRequirementLimit::new(2).expect("test limit is non-zero"),
            CancellationSupport::Supported,
        )
        .expect("test descriptor is bounded and unique")
    }

    fn availability(valid_until: u64) -> CapabilityAvailability {
        let descriptor = CapabilityDescriptor::new(
            CAPABILITY,
            DeviceId::from_u128(3),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        );
        let evidence = CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            time(valid_until),
        )
        .expect("test evidence is coherent");
        descriptor
            .evaluate(evidence, time(16))
            .expect("test evaluation time is coherent")
    }

    fn context(valid_until: u64) -> SkillContext {
        SkillContext::new(
            InvocationId::from_u128(4),
            ExecutionId::from_u128(5),
            IntentId::from_u128(6),
            SkillId::from_u128(2),
            revision(),
            PrincipalId::from_u128(7),
            SessionId::from_u128(8),
            CAPABILITY,
            time(15),
            time(25),
            availability(valid_until),
        )
        .expect("test context is coherent and available")
    }

    #[test]
    fn test_descriptor_canonicalizes_capability_order() {
        let first = CapabilityId::from_u128(10);
        let second = CapabilityId::from_u128(5);
        let descriptor = SkillDescriptor::new(
            SkillId::from_u128(2),
            revision(),
            &[first, second],
            SkillRequirementLimit::new(2).expect("test limit is non-zero"),
            CancellationSupport::Unsupported,
        )
        .expect("requirements are within limit");

        assert_eq!(descriptor.required_capabilities(), &[second, first]);
    }

    #[test]
    fn test_descriptor_rejects_duplicate_capability() {
        assert_eq!(
            SkillDescriptor::new(
                SkillId::from_u128(2),
                revision(),
                &[CAPABILITY, CAPABILITY],
                SkillRequirementLimit::new(2).expect("test limit is non-zero"),
                CancellationSupport::Unsupported,
            ),
            Err(SkillDescriptorError::DuplicateCapability(CAPABILITY))
        );
    }

    #[test]
    fn test_context_propose_binds_all_reserved_identities() {
        let proposal = context(30)
            .propose(&descriptor(), "typed-intent", time(20))
            .expect("proposal is within all validity windows");

        assert_eq!(proposal.invocation_id(), InvocationId::from_u128(4));
        assert_eq!(proposal.execution_id(), ExecutionId::from_u128(5));
        assert_eq!(proposal.intent_id(), IntentId::from_u128(6));
        assert_eq!(proposal.principal_id(), PrincipalId::from_u128(7));
        assert_eq!(proposal.session_id(), SessionId::from_u128(8));
        assert_eq!(proposal.capability_id(), CAPABILITY);
        assert_eq!(proposal.intent(), &"typed-intent");
    }

    #[test]
    fn test_context_propose_rejects_capability_that_became_stale() {
        assert_eq!(
            context(20).propose(&descriptor(), "typed-intent", time(20)),
            Err(IntentProposalError::CapabilityUnavailable(
                CapabilityAvailabilityError::Unavailable(
                    crate::CapabilityUnavailableReason::StaleEvidence
                )
            ))
        );
    }
}
