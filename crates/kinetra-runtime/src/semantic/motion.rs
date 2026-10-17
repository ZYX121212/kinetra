use std::{error::Error, fmt};

use kinetra_core::{
    CapabilityAvailability, CapabilityAvailabilityError, CapabilityId, IntentProposal,
    IntentProposalError, InvocationId, MotionIntent, PlanarPose, SessionId, Skill, SkillContext,
    SkillDescriptor, SkillId, SkillRevision, TimeError, Timestamp,
};

use super::CapabilityRegistry;
use crate::MotionExecutionRequest;

/// Typed invocation accepted by the initial planar move skill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionSkillInvocation {
    target: PlanarPose,
}

impl MotionSkillInvocation {
    /// Creates a high-level request to reach `target`.
    #[must_use]
    pub const fn move_to(target: PlanarPose) -> Self {
        Self { target }
    }

    /// Returns the desired target pose.
    #[must_use]
    pub const fn target(self) -> PlanarPose {
        self.target
    }
}

/// Side-effect-free concrete skill that proposes one planar motion intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveToSkill {
    descriptor: SkillDescriptor,
}

impl MoveToSkill {
    /// Creates a move skill from immutable discovery metadata.
    #[must_use]
    pub const fn new(descriptor: SkillDescriptor) -> Self {
        Self { descriptor }
    }
}

impl Skill for MoveToSkill {
    type Invocation = MotionSkillInvocation;
    type Intent = MotionIntent;
    type Error = IntentProposalError;

    fn descriptor(&self) -> &SkillDescriptor {
        &self.descriptor
    }

    fn propose(
        &self,
        invocation: &Self::Invocation,
        context: SkillContext,
    ) -> Result<IntentProposal<Self::Intent>, Self::Error> {
        context.propose(
            &self.descriptor,
            MotionIntent::MoveTo {
                target: invocation.target(),
            },
            context.availability().evaluated_at(),
        )
    }
}

/// Immutable semantic evidence retained while entering V0.1 motion admission.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionSkillRequest {
    execution_request: MotionExecutionRequest,
    proposal: IntentProposal<MotionIntent>,
}

impl MotionSkillRequest {
    /// Returns the skill invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.proposal.invocation_id()
    }

    /// Returns the skill identity.
    #[must_use]
    pub const fn skill_id(self) -> SkillId {
        self.proposal.skill_id()
    }

    /// Returns the skill revision.
    #[must_use]
    pub const fn revision(self) -> SkillRevision {
        self.proposal.revision()
    }

    /// Returns the session that owns the invocation.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.proposal.session_id()
    }

    /// Returns the exact availability evidence used by the bridge.
    #[must_use]
    pub const fn availability(self) -> CapabilityAvailability {
        self.proposal.availability()
    }

    /// Returns the exact typed proposal retained for causal recording.
    #[must_use]
    pub const fn proposal(self) -> IntentProposal<MotionIntent> {
        self.proposal
    }

    /// Returns the derived trusted-path request.
    #[must_use]
    pub const fn execution_request(self) -> MotionExecutionRequest {
        self.execution_request
    }

    /// Consumes the semantic wrapper into the existing trusted-path request.
    #[must_use]
    pub const fn into_execution_request(self) -> MotionExecutionRequest {
        self.execution_request
    }
}

/// Stateless bridge that derives a motion request without caller-substitutable scope.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct MotionSkillBridge;

impl MotionSkillBridge {
    /// Converts a typed proposal into the existing motion admission request.
    ///
    /// Device, execution, intent, principal, and capability identities are
    /// derived from registered or proposal evidence; callers cannot provide
    /// replacements at this boundary.
    ///
    /// # Errors
    ///
    /// Returns [`MotionSkillBridgeError`] when request time is incoherent,
    /// proposal or capability validity has expired, or the capability is no
    /// longer registered.
    pub fn bridge(
        proposal: IntentProposal<MotionIntent>,
        capabilities: &CapabilityRegistry,
        requested_at: Timestamp,
    ) -> Result<MotionSkillRequest, MotionSkillBridgeError> {
        requested_at
            .checked_duration_since(proposal.proposed_at())
            .map_err(MotionSkillBridgeError::InvalidRequestTime)?;
        if requested_at.as_nanos() >= proposal.deadline().as_nanos() {
            return Err(MotionSkillBridgeError::ProposalDeadlineReached);
        }
        proposal
            .availability()
            .require_available_at(requested_at)
            .map_err(MotionSkillBridgeError::CapabilityUnavailable)?;
        let descriptor = capabilities.get(proposal.capability_id()).ok_or(
            MotionSkillBridgeError::CapabilityNotRegistered(proposal.capability_id()),
        )?;
        let execution_request = MotionExecutionRequest::new(
            proposal.execution_id(),
            proposal.intent_id(),
            proposal.principal_id(),
            proposal.capability_id(),
            descriptor.device_id(),
            requested_at,
            *proposal.intent(),
        );
        Ok(MotionSkillRequest {
            execution_request,
            proposal,
        })
    }
}

/// Failure to bridge a semantic proposal into trusted motion admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionSkillBridgeError {
    /// Request time precedes or uses another clock than proposal time.
    InvalidRequestTime(TimeError),
    /// The proposal's exclusive invocation deadline has been reached.
    ProposalDeadlineReached,
    /// Capability evidence was unavailable or stale at request time.
    CapabilityUnavailable(CapabilityAvailabilityError),
    /// The proposal references a capability no longer in the local registry.
    CapabilityNotRegistered(CapabilityId),
}

impl fmt::Display for MotionSkillBridgeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequestTime(error) => write!(formatter, "invalid request time: {error}"),
            Self::ProposalDeadlineReached => {
                formatter.write_str("skill proposal deadline reached before admission")
            }
            Self::CapabilityUnavailable(error) => write!(formatter, "{error}"),
            Self::CapabilityNotRegistered(capability_id) => {
                write!(formatter, "capability {capability_id} is not registered")
            }
        }
    }
}

impl Error for MotionSkillBridgeError {}

#[cfg(test)]
mod tests {
    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, CapabilityEvidence, ClockDomain,
        ConfigurationRevision, DeviceId, ExecutionId, FrameId, Health, HealthStatus, IntentId,
        LifecycleState, OperatingMode, PrincipalId, SkillRequirementLimit,
    };

    use super::*;
    use crate::RegistryCapacity;

    const CAPABILITY: CapabilityId = CapabilityId::from_u128(1);
    const DEVICE: DeviceId = DeviceId::from_u128(2);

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
            SkillId::from_u128(3),
            revision(),
            &[CAPABILITY],
            SkillRequirementLimit::new(1).expect("test limit is non-zero"),
            CancellationSupport::Supported,
        )
        .expect("test descriptor is valid")
    }

    fn registry() -> CapabilityRegistry {
        let mut registry =
            CapabilityRegistry::new(RegistryCapacity::new(1).expect("test capacity is non-zero"));
        registry
            .register(CapabilityDescriptor::new(
                CAPABILITY,
                DEVICE,
                LifecycleState::Running,
                OperatingMode::Autonomous,
                true,
            ))
            .expect("capability fits");
        registry
    }

    fn context(valid_until: u64) -> SkillContext {
        let evidence = CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            time(valid_until),
        )
        .expect("test evidence is coherent");
        let availability = registry()
            .evaluate(CAPABILITY, evidence, time(16))
            .expect("test evaluation is coherent");
        SkillContext::new(
            InvocationId::from_u128(4),
            ExecutionId::from_u128(5),
            IntentId::from_u128(6),
            SkillId::from_u128(3),
            revision(),
            PrincipalId::from_u128(7),
            SessionId::from_u128(8),
            CAPABILITY,
            time(15),
            time(30),
            availability,
        )
        .expect("test context is available")
    }

    fn invocation() -> MotionSkillInvocation {
        MotionSkillInvocation::move_to(
            PlanarPose::new(FrameId::from_u128(9), 1.0, 2.0, 0.5).expect("test target is finite"),
        )
    }

    #[test]
    fn test_move_to_skill_produces_typed_intent_without_privileged_handles() {
        let proposal = MoveToSkill::new(descriptor())
            .propose(&invocation(), context(40))
            .expect("typed transformation succeeds");

        assert_eq!(
            proposal.intent(),
            &MotionIntent::MoveTo {
                target: invocation().target()
            }
        );
        assert_eq!(proposal.capability_id(), CAPABILITY);
    }

    #[test]
    fn test_bridge_derives_all_scope_without_substitution_arguments() {
        let proposal = MoveToSkill::new(descriptor())
            .propose(&invocation(), context(40))
            .expect("typed transformation succeeds");
        let bridged = MotionSkillBridge::bridge(proposal, &registry(), time(20))
            .expect("fresh proposal bridges to admission");
        let request = bridged.execution_request();

        assert_eq!(request.execution_id(), ExecutionId::from_u128(5));
        assert_eq!(request.intent_id(), IntentId::from_u128(6));
        assert_eq!(request.principal_id(), PrincipalId::from_u128(7));
        assert_eq!(request.capability_id(), CAPABILITY);
        assert_eq!(request.device_id(), DEVICE);
        assert_eq!(bridged.session_id(), SessionId::from_u128(8));
    }

    #[test]
    fn test_bridge_rejects_capability_that_became_stale() {
        let proposal = MoveToSkill::new(descriptor())
            .propose(&invocation(), context(20))
            .expect("proposal is fresh at invocation time");

        assert_eq!(
            MotionSkillBridge::bridge(proposal, &registry(), time(20)),
            Err(MotionSkillBridgeError::CapabilityUnavailable(
                CapabilityAvailabilityError::Unavailable(
                    kinetra_core::CapabilityUnavailableReason::StaleEvidence
                )
            ))
        );
    }
}
