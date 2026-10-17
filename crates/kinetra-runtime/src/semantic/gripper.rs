//! Semantic Skill → Intent bridge for gripper capabilities.

use std::{error::Error, fmt};

use kinetra_core::{
    CapabilityAvailability, CapabilityAvailabilityError, CapabilityId, GripperForce, GripperIntent,
    GripperWidth, IntentProposal, IntentProposalError, InvocationId, SessionId, Skill,
    SkillContext, SkillDescriptor, SkillId, SkillRevision, TimeError, Timestamp,
};

use super::CapabilityRegistry;
use crate::GripperExecutionRequest;

/// High-level invocation accepted by the gripper Skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GripperSkillInvocation {
    /// Open the jaws to the configured safe maximum.
    Open,
    /// Close toward a semantic target width.
    CloseToWidth {
        /// Desired jaw width.
        width: GripperWidth,
    },
    /// Hold the current position under a bounded force.
    Hold {
        /// Desired holding force.
        force: GripperForce,
    },
}

impl GripperSkillInvocation {
    /// Converts the invocation into its typed semantic intent.
    #[must_use]
    pub const fn intent(self) -> GripperIntent {
        match self {
            Self::Open => GripperIntent::Open,
            Self::CloseToWidth { width } => GripperIntent::CloseToWidth { width },
            Self::Hold { force } => GripperIntent::Hold { force },
        }
    }
}

/// Side-effect-free Skill that proposes one semantic gripper intent.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GripperSkill {
    descriptor: SkillDescriptor,
}

impl GripperSkill {
    /// Creates a gripper Skill from immutable discovery metadata.
    #[must_use]
    pub const fn new(descriptor: SkillDescriptor) -> Self {
        Self { descriptor }
    }
}

impl Skill for GripperSkill {
    type Invocation = GripperSkillInvocation;
    type Intent = GripperIntent;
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
            invocation.intent(),
            context.availability().evaluated_at(),
        )
    }
}

/// Immutable semantic evidence retained before gripper admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GripperSkillRequest {
    execution_request: GripperExecutionRequest,
    proposal: IntentProposal<GripperIntent>,
}

impl GripperSkillRequest {
    /// Returns the invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.proposal.invocation_id()
    }
    /// Returns the Skill identity.
    #[must_use]
    pub const fn skill_id(self) -> SkillId {
        self.proposal.skill_id()
    }
    /// Returns the Skill revision.
    #[must_use]
    pub const fn revision(self) -> SkillRevision {
        self.proposal.revision()
    }
    /// Returns the owning session.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.proposal.session_id()
    }
    /// Returns the exact capability evidence.
    #[must_use]
    pub const fn availability(self) -> CapabilityAvailability {
        self.proposal.availability()
    }
    /// Returns the retained typed proposal.
    #[must_use]
    pub const fn proposal(self) -> IntentProposal<GripperIntent> {
        self.proposal
    }
    /// Returns the derived trusted execution request.
    #[must_use]
    pub const fn execution_request(self) -> GripperExecutionRequest {
        self.execution_request
    }
    /// Consumes the wrapper into the trusted execution request.
    #[must_use]
    pub const fn into_execution_request(self) -> GripperExecutionRequest {
        self.execution_request
    }
}

/// Stateless bridge that derives gripper scope from capability evidence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct GripperSkillBridge;

impl GripperSkillBridge {
    /// Converts a semantic proposal into a trusted gripper request.
    ///
    /// Device scope is derived from the registered capability; callers cannot
    /// substitute a different device at this boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GripperSkillBridgeError`] when proposal time, capability
    /// validity, or local capability registration is invalid.
    pub fn bridge(
        proposal: IntentProposal<GripperIntent>,
        capabilities: &CapabilityRegistry,
        requested_at: Timestamp,
    ) -> Result<GripperSkillRequest, GripperSkillBridgeError> {
        requested_at
            .checked_duration_since(proposal.proposed_at())
            .map_err(GripperSkillBridgeError::InvalidRequestTime)?;
        if requested_at.as_nanos() >= proposal.deadline().as_nanos() {
            return Err(GripperSkillBridgeError::ProposalDeadlineReached);
        }
        proposal
            .availability()
            .require_available_at(requested_at)
            .map_err(GripperSkillBridgeError::CapabilityUnavailable)?;
        let descriptor = capabilities.get(proposal.capability_id()).ok_or(
            GripperSkillBridgeError::CapabilityNotRegistered(proposal.capability_id()),
        )?;
        Ok(GripperSkillRequest {
            execution_request: GripperExecutionRequest::new(
                proposal.execution_id(),
                proposal.intent_id(),
                proposal.principal_id(),
                proposal.capability_id(),
                descriptor.device_id(),
                requested_at,
                *proposal.intent(),
            ),
            proposal,
        })
    }
}

/// Failure to bridge a gripper Skill proposal into trusted admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GripperSkillBridgeError {
    /// Request time precedes or uses another clock than proposal time.
    InvalidRequestTime(TimeError),
    /// The proposal deadline has been reached.
    ProposalDeadlineReached,
    /// Capability evidence was unavailable or stale.
    CapabilityUnavailable(CapabilityAvailabilityError),
    /// The proposal references an unregistered capability.
    CapabilityNotRegistered(CapabilityId),
}

impl fmt::Display for GripperSkillBridgeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRequestTime(error) => {
                write!(formatter, "invalid gripper request time: {error}")
            }
            Self::ProposalDeadlineReached => {
                formatter.write_str("gripper Skill proposal deadline reached")
            }
            Self::CapabilityUnavailable(error) => write!(formatter, "{error}"),
            Self::CapabilityNotRegistered(capability) => {
                write!(
                    formatter,
                    "gripper capability {capability} is not registered"
                )
            }
        }
    }
}

impl Error for GripperSkillBridgeError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RegistryCapacity;
    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, CapabilityEvidence, ClockDomain,
        ConfigurationRevision, DeviceId, ExecutionId, Health, HealthStatus, IntentId,
        LifecycleState, OperatingMode, PrincipalId, SessionId,
    };

    const CAPABILITY: CapabilityId = CapabilityId::from_u128(1);
    const DEVICE: DeviceId = DeviceId::from_u128(2);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("test clock identity is non-zero"),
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
            kinetra_core::SkillRequirementLimit::new(1).expect("test limit is non-zero"),
            CancellationSupport::Supported,
        )
        .expect("test descriptor is valid")
    }

    fn registry() -> CapabilityRegistry {
        let mut registry =
            CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity is non-zero"));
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

    fn context() -> SkillContext {
        let evidence = CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(10)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            time(30),
        )
        .expect("evidence is coherent");
        let availability = registry()
            .get(CAPABILITY)
            .expect("capability is registered")
            .evaluate(evidence, time(15))
            .expect("availability is coherent");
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
            time(25),
            availability,
        )
        .expect("skill context is coherent")
    }

    #[test]
    fn skill_proposes_semantic_gripper_intent_without_device_handle() {
        let skill = GripperSkill::new(descriptor());
        let proposal = skill
            .propose(
                &GripperSkillInvocation::CloseToWidth {
                    width: GripperWidth::new(12.0).expect("width is valid"),
                },
                context(),
            )
            .expect("skill proposal is valid");
        assert!(matches!(
            proposal.into_intent(),
            GripperIntent::CloseToWidth { .. }
        ));
    }

    #[test]
    fn bridge_derives_device_scope_and_rejects_expired_proposal() {
        let skill = GripperSkill::new(descriptor());
        let proposal = skill
            .propose(&GripperSkillInvocation::Open, context())
            .expect("skill proposal is valid");
        let request = GripperSkillBridge::bridge(proposal, &registry(), time(16))
            .expect("proposal bridges while capability is live")
            .execution_request();
        assert_eq!(request.device_id(), DEVICE);
        assert_eq!(request.capability_id(), CAPABILITY);

        assert!(matches!(
            GripperSkillBridge::bridge(proposal, &registry(), time(25)),
            Err(GripperSkillBridgeError::ProposalDeadlineReached)
        ));
    }
}
