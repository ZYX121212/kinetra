//! SDK composition in the existing sole World owner; no transport or model work.
use super::{
    BootstrapError, CapabilityEvidence, CapabilityId, CapabilityRegistry, Device, LifecycleState,
    MotionExecutionPhase, OperatingMode, PrincipalId, RegistryCapacity, SessionId,
    SkillRequirementLimit, Timestamp, VisionWorldOwner, WORLD_SKILL, WorldMotionProfile,
    WorldMotionSkillRequest, capability_snapshot,
};
use kinetra_agent::{
    CapabilityEvidenceSource, LocalAgentAdapter, LocalAgentService, SkillRoute, SkillRouteTable,
};
use kinetra_runtime::{AgentEdge, AgentSession, SessionLease, SkillRegistry};
use std::convert::Infallible;

#[derive(Debug)]
pub(crate) struct WorldAgentEvidence(CapabilityEvidence);
impl CapabilityEvidenceSource for WorldAgentEvidence {
    type Error = Infallible;
    fn evidence(
        &mut self,
        _: CapabilityId,
        _: Timestamp,
    ) -> Result<CapabilityEvidence, Self::Error> {
        Ok(self.0)
    }
}
impl VisionWorldOwner {
    /// Local simulation commissioning, not peer authentication. All allocation
    /// happens before control; the source/calibration original horizon is kept.
    pub(crate) fn agent_service(
        &mut self,
        session: SessionId,
        at: Timestamp,
    ) -> Result<
        (
            LocalAgentService<WorldAgentEvidence>,
            kinetra_protocol::AgentSessionAccepted,
        ),
        BootstrapError,
    > {
        let selected = self.selected(at)?;
        let until = if selected.record().valid_until().as_nanos()
            < self.trust.visual.calibration.spec().valid_until.as_nanos()
        {
            selected.record().valid_until()
        } else {
            self.trust.visual.calibration.spec().valid_until
        };
        let manifest = capability_snapshot()?;
        let capacity = RegistryCapacity::new(1).map_err(BootstrapError::contract)?;
        let mut capabilities = CapabilityRegistry::new(capacity);
        for capability in manifest.capabilities() {
            capabilities
                .register(*capability)
                .map_err(BootstrapError::contract)?;
        }
        let mut skills = SkillRegistry::new(
            capacity,
            SkillRequirementLimit::new(1).map_err(BootstrapError::contract)?,
        );
        for skill in manifest.skills() {
            skills
                .register(skill.clone(), &capabilities)
                .map_err(BootstrapError::contract)?;
        }
        let edge = AgentEdge::new_with_identity_start(
            capabilities,
            skills,
            capacity,
            kinetra_core::ExecutionId::from_u128(0xfd61),
            kinetra_core::IntentId::from_u128(0xfd62),
        )
        .map_err(BootstrapError::contract)?;
        // Commission at actual time, keeping the original finite source horizon.
        let lease = SessionLease::new(session, selected.record().observed_at(), until)
            .map_err(BootstrapError::contract)?;
        let session_runtime = AgentSession::new(edge, PrincipalId::from_u128(0xfd63), lease);
        let mut routes = SkillRouteTable::new(1).map_err(BootstrapError::contract)?;
        routes
            .register(SkillRoute::world_motion(
                WORLD_SKILL,
                WorldMotionProfile::new(self.trust.control_frame, self.trust.minimum_confidence),
            ))
            .map_err(BootstrapError::contract)?;
        let evidence = CapabilityEvidence::new(
            self.device.health(),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            None,
            until,
        )
        .map_err(BootstrapError::contract)?;
        let adapter = LocalAgentAdapter::new(session_runtime, WorldAgentEvidence(evidence), routes);
        let service = LocalAgentService::try_new(
            adapter,
            kinetra_protocol::AgentCapabilitySnapshot::from_manifest(&manifest),
            session,
        )
        .map_err(BootstrapError::contract)?;
        let accepted =
            kinetra_protocol::AgentSessionAccepted::new(session, at, until, manifest.digest())
                .map_err(BootstrapError::contract)?;
        Ok((service, accepted))
    }
    /// Projects only a proven stopped outcome, after archive and exact final ACK.
    pub(crate) fn agent_receipt(
        &self,
        service: &mut LocalAgentService<WorldAgentEvidence>,
        request: &WorldMotionSkillRequest,
        correlation: kinetra_core::CorrelationId,
    ) -> Result<kinetra_protocol::AgentInvocationReceipt, BootstrapError> {
        use kinetra_core::{
            ChildIdentityReservation, ChildLedgerEntry, ChildRole, ChildStatus,
            ExecutionFailureReason, ExecutionTermination, PlanStepCount, PlanStepIndex,
            SkillRunOutcome, SkillRunReceipt,
        };
        let (outcome, status, at, completed) =
            if self.execution.phase() == MotionExecutionPhase::Completed {
                let receipt = self.retained_receipt()?;
                (
                    SkillRunOutcome::Succeeded,
                    ChildStatus::Succeeded,
                    receipt.recorded_at(),
                    1,
                )
            } else {
                let receipt = self.terminal_delivery_receipt()?;
                match receipt.termination() {
                    ExecutionTermination::Cancelled { .. } => {
                        let expired = self.execution.events().any(|e| {
                            matches!(
                                e.payload(),
                                kinetra_core::ExecutionEventPayload::WatchdogExpired { .. }
                            )
                        });
                        (
                            if expired {
                                SkillRunOutcome::LeaseExpired
                            } else {
                                SkillRunOutcome::Cancelled
                            },
                            ChildStatus::Cancelled,
                            receipt.recorded_at(),
                            0,
                        )
                    }
                    ExecutionTermination::Failed {
                        reason: ExecutionFailureReason::DeadlineExceeded,
                        ..
                    } => (
                        SkillRunOutcome::DeadlineReached,
                        ChildStatus::Failed,
                        receipt.recorded_at(),
                        0,
                    ),
                    _ => return Err(BootstrapError::FileEvidence),
                }
            };
        let proposal = request.proposal();
        let ledger = ChildLedgerEntry::new(
            ChildIdentityReservation::new(
                PlanStepIndex::new(0),
                ChildRole::Primary,
                proposal.execution_id(),
                proposal.intent_id(),
            ),
            status,
        );
        let receipt = SkillRunReceipt::new(
            proposal.execution_id(),
            proposal.invocation_id(),
            outcome,
            at,
            PlanStepCount::new(completed),
            vec![ledger].into_boxed_slice(),
        );
        service
            .settle(proposal.invocation_id(), receipt)
            .map_err(BootstrapError::contract)?;
        let response = service
            .poll(proposal.invocation_id(), correlation)
            .map_err(BootstrapError::contract)?
            .ok_or(BootstrapError::FileEvidence)?;
        match response.into_frame() {
            kinetra_agent::AgentFrame::InvocationReceipt(receipt) => Ok(receipt),
            _ => Err(BootstrapError::FileEvidence),
        }
    }
}
