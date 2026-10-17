//! Side-effect-free joint Skill and trusted capability/session bridge.

use crate::{CapabilityRegistry, SessionLease, SessionLeaseError};
use kinetra_core::{
    CapabilityAvailabilityError, CapabilityId, DeviceId, IntentProposal, IntentProposalError,
    JointAngle, JointIntent, Skill, SkillContext, SkillDescriptor, TimeError, Timestamp,
};
use std::{error::Error, fmt};

/// Semantic angle-target Skill with no device, policy or actuator access.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct JointSkill {
    descriptor: SkillDescriptor,
}
impl JointSkill {
    /// Creates a Skill from its immutable registered discovery metadata.
    #[must_use]
    pub const fn new(descriptor: SkillDescriptor) -> Self {
        Self { descriptor }
    }
}
impl Skill for JointSkill {
    type Invocation = JointAngle;
    type Intent = JointIntent;
    type Error = IntentProposalError;

    fn descriptor(&self) -> &SkillDescriptor {
        &self.descriptor
    }
    fn propose(
        &self,
        target: &JointAngle,
        context: SkillContext,
    ) -> Result<IntentProposal<JointIntent>, Self::Error> {
        context.propose(
            &self.descriptor,
            JointIntent::MoveTo(*target),
            context.availability().evaluated_at(),
        )
    }
}

/// Immutable semantic admission input; this is not authority or command approval.
///
/// The trusted caller authenticates the session/principal and deduplicates invocation
/// IDs. Authority, intent safety, policy and command safety still precede execution.
#[derive(Debug, Clone, Copy)]
pub struct JointSkillRequest {
    proposal: IntentProposal<JointIntent>,
    device_id: DeviceId,
    lease: SessionLease,
    requested_at: Timestamp,
}
impl JointSkillRequest {
    /// Derives device scope from the registry and checks the bound live session.
    ///
    /// No caller-supplied device identity can replace the registered scope.
    /// Registration/evidence changes after this bridge must be rechecked at admission.
    ///
    /// # Errors
    /// Rejects foreign/expired sessions, incoherent or expired proposal timing,
    /// stale capability evidence and unregistered capability scope.
    pub fn from_proposal(
        proposal: IntentProposal<JointIntent>,
        capabilities: &CapabilityRegistry,
        lease: SessionLease,
        requested_at: Timestamp,
    ) -> Result<Self, JointSkillRequestError> {
        if proposal.session_id() != lease.session_id() {
            return Err(JointSkillRequestError::SessionMismatch);
        }
        requested_at
            .checked_duration_since(proposal.proposed_at())
            .map_err(JointSkillRequestError::Time)?;
        if requested_at.as_nanos() >= proposal.deadline().as_nanos() {
            return Err(JointSkillRequestError::ProposalExpired);
        }
        if lease
            .is_expired_at(requested_at)
            .map_err(JointSkillRequestError::Lease)?
        {
            return Err(JointSkillRequestError::SessionExpired);
        }
        proposal
            .availability()
            .require_available_at(requested_at)
            .map_err(JointSkillRequestError::Capability)?;
        let descriptor = capabilities.get(proposal.capability_id()).ok_or(
            JointSkillRequestError::Unregistered(proposal.capability_id()),
        )?;
        Ok(Self {
            proposal,
            device_id: descriptor.device_id(),
            lease,
            requested_at,
        })
    }
    /// Returns the complete causal Skill/intent/capability evidence.
    #[must_use]
    pub const fn proposal(self) -> IntentProposal<JointIntent> {
        self.proposal
    }
    /// Returns the registry-derived device identity, never an actuator handle.
    #[must_use]
    pub const fn device_id(self) -> DeviceId {
        self.device_id
    }
    /// Returns the exact checked session lease.
    #[must_use]
    pub const fn lease(self) -> SessionLease {
        self.lease
    }
    /// Returns when this request was bridged into trusted admission.
    #[must_use]
    pub const fn requested_at(self) -> Timestamp {
        self.requested_at
    }
}

/// Rejection before a semantic joint request enters trusted execution admission.
#[derive(Debug)]
pub enum JointSkillRequestError {
    /// Proposal belongs to another session.
    SessionMismatch,
    /// Bound session reached its exclusive expiry.
    SessionExpired,
    /// Proposal reached its exclusive deadline.
    ProposalExpired,
    /// Request time is foreign or precedes proposal time.
    Time(TimeError),
    /// Session timing could not be validated.
    Lease(SessionLeaseError),
    /// Capability evidence does not prove current availability.
    Capability(CapabilityAvailabilityError),
    /// Capability has no current local registration.
    Unregistered(CapabilityId),
}
impl fmt::Display for JointSkillRequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "joint Skill request: {self:?}")
    }
}
impl Error for JointSkillRequestError {}

#[cfg(test)]
mod tests;
