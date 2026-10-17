//! Independent launch/call policy binding for pre-admission metadata.
use super::super::{WorldEvidenceRejection, WorldSessionEvidenceExpectation};
use super::WorldPreparedEvidence;
use kinetra_core::{
    AuthorityId, CapabilityId, CapabilityStatus, CorrelationId, DeviceId, ExecutionId, FrameId,
    IntentId, InvocationId, PermitUseLimit, PrincipalId, SessionId, SkillId, SkillRevision,
};
use kinetra_protocol::{WorldMoveToInvocationRequest, WorldSessionPreparation};
use std::time::Duration;

/// Trusted parent call composition, established before reading preparation.
/// Obtain identities and policy from launch/handshake/discovery and the original
/// request. These fields must never be copied from preparation or physical events.
#[derive(Debug, Clone, Copy)]
pub struct WorldSessionCallExpectation {
    /// Original entity-only request and exact finite duration.
    pub request: WorldMoveToInvocationRequest,
    /// Original call correlation.
    pub correlation: CorrelationId,
    /// Independently reserved invocation identity.
    pub invocation: InvocationId,
    /// Independently reserved physical execution identity.
    pub execution: ExecutionId,
    /// Independently reserved intent identity.
    pub intent: IntentId,
    /// Trusted caller, not peer-provided credentials.
    pub principal: PrincipalId,
    /// Checked handshake session identity.
    pub session: SessionId,
    /// Independently discovered/allowed Skill.
    pub skill: SkillId,
    /// Independently allowed Skill revision.
    pub revision: SkillRevision,
    /// Independently discovered/allowed capability.
    pub capability: CapabilityId,
    /// Trusted finite grant issuer identity.
    pub authority: AuthorityId,
    /// Independently configured device scope.
    pub device: DeviceId,
    /// Independently configured actuator body frame.
    pub body_frame: FrameId,
    /// Trusted initial lease and subsequent renewal window.
    pub heartbeat_window: Duration,
    /// Trusted finite maximum permit uses.
    pub permit_use_limit: PermitUseLimit,
}
impl WorldPreparedEvidence {
    /// Joins an original public World request and acceptance to the independently
    /// configured call and durable pre-admission evidence, preserving the complete
    /// selected record and scene revision rather than only its entity/coordinates.
    ///
    /// Acceptance is metadata admission, never physical success or authority.
    /// Execution/intent policy in `call` must be independently commissioned, not
    /// copied from acceptance. Recorded request time is not a live freshness check;
    /// the actual owner must revalidate using its own decision clock.
    /// # Errors
    /// Rejects changed identity, selection, time, budget or acceptance before the
    /// existing source/grant/lease binding. No evidence is consumed or acknowledged.
    pub fn bind_agent_session(
        &self,
        preparation: &WorldSessionPreparation,
        call: &WorldSessionCallExpectation,
        request: &kinetra_protocol::AgentInvocationRequest,
        accepted: kinetra_protocol::AgentInvocationAccepted,
    ) -> Result<WorldSessionEvidenceExpectation, WorldEvidenceRejection> {
        let proposal = preparation.spec().proposal;
        let kinetra_protocol::AgentInvocationArguments::WorldMoveTo(selection) =
            request.arguments()
        else {
            return Err(WorldEvidenceRejection::Configuration);
        };
        if request.session_id() != call.session
            || request.invocation_id() != call.invocation
            || request.correlation_id() != call.correlation
            || request.skill_id() != call.skill
            || request.revision() != call.revision
            || request.requested_at() != proposal.invoked_at()
            || request.deadline() != proposal.deadline()
            || selection != proposal.intent().selection()
            || accepted.session_id() != call.session
            || accepted.invocation_id() != call.invocation
            || accepted.execution_id() != call.execution
            || accepted.accepted_at() != request.requested_at()
        {
            return Err(WorldEvidenceRejection::Configuration);
        }
        self.bind_session(preparation, call)
    }

    /// Binds independently prepared sources and original call policy to a
    /// separately persisted pre-admission proposal/grant/lease. Receipt metadata
    /// must not redefine caller, budget, source validity, identity or policy.
    /// Only original owner-clock invocation/grant instants come from preparation;
    /// their causal ordering and finite original deadlines are checked, not renewed.
    /// This is metadata consistency, not authentication or permission to actuate.
    /// # Errors
    /// Rejects any changed launch/call policy, invalid source join, foreign clock,
    /// wrong original deadline, initial lease or source/grant validity.
    pub fn bind_session(
        &self,
        preparation: &WorldSessionPreparation,
        call: &WorldSessionCallExpectation,
    ) -> Result<WorldSessionEvidenceExpectation, WorldEvidenceRejection> {
        let s = preparation.spec();
        let p = s.proposal;
        let a = s.authority;
        if s.runtime != self.trust.runtime
            || s.generation != self.trust.generation
            || s.correlation != call.correlation
            || p.invocation_id() != call.invocation
            || p.execution_id() != call.execution
            || p.intent_id() != call.intent
            || p.principal_id() != call.principal
            || p.session_id() != call.session
            || p.skill_id() != call.skill
            || p.revision() != call.revision
            || p.capability_id() != call.capability
            || p.proposed_at() != p.invoked_at()
            || p.availability().evaluated_at() != p.invoked_at()
            || p.availability().status() != CapabilityStatus::Available
            || p.invoked_at().domain().id() != self.clock
            || p.intent().selection().record().entity_id() != call.request.entity()
            || p.deadline().checked_duration_since(p.invoked_at()).ok()
                != Some(Duration::from_nanos(call.request.max_duration_nanos()))
            || a.authority_id() != call.authority
            || a.device_id() != call.device
            || a.valid_until() != self.publication.selection().record().valid_until()
            || s.heartbeat_window != call.heartbeat_window
        {
            return Err(WorldEvidenceRejection::Configuration);
        }
        let world = self.bind(p, call.device, call.body_frame, call.permit_use_limit)?;
        let expected = WorldSessionEvidenceExpectation {
            world,
            authority: a,
            heartbeat_at: s.heartbeat_at,
            lease_until: s.lease_until,
            heartbeat_window: call.heartbeat_window,
        };
        if !expected.configured() {
            return Err(WorldEvidenceRejection::Configuration);
        }
        Ok(expected)
    }
}
