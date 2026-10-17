//! Synchronous local Agent service lifecycle.
//!
//! The service consumes already-framed messages and performs only bounded
//! semantic admission. It owns no socket, authentication state, AI call, or
//! actuator handle. A transport may therefore run it from a bounded receive
//! loop while the trusted execution owner remains the sole device writer.

use std::{error::Error, fmt};

use kinetra_core::{
    CorrelationId, InvocationId, SessionId, SkillRunProgress, SkillRunReceipt, Timestamp,
};
use kinetra_protocol::{
    AgentCapabilitySnapshot, AgentInvocationRejected, AgentProtocolError, AgentSkillArguments,
    AgentWorldMotionProfile, MessageKind,
};

use crate::{
    AgentAdapterError, AgentFrame, AgentFrameEnvelope, AgentStateReadError, AgentStateRequest,
    AgentStateResponse, AgentStateSource, LocalAgentAdapter,
};

/// One response correlated to an inbound Agent frame.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentServiceResponse {
    correlation_id: CorrelationId,
    frame: AgentFrame,
}

impl AgentServiceResponse {
    pub(crate) fn new(correlation_id: CorrelationId, frame: AgentFrame) -> Self {
        Self {
            correlation_id,
            frame,
        }
    }

    /// Returns the inbound causal correlation identity.
    #[must_use]
    pub const fn correlation_id(&self) -> CorrelationId {
        self.correlation_id
    }

    /// Returns the typed response frame.
    #[must_use]
    pub fn frame(&self) -> &AgentFrame {
        &self.frame
    }

    /// Consumes the response and returns its frame.
    #[must_use]
    pub fn into_frame(self) -> AgentFrame {
        self.frame
    }
}

/// Errors raised while dispatching one local Agent request.
#[derive(Debug)]
pub enum AgentServiceError<E> {
    /// The semantic adapter rejected the request.
    Adapter(AgentAdapterError<E>),
    /// A locally constructed public rejection envelope was invalid.
    Protocol(AgentProtocolError),
    /// The request's session does not match this service.
    SessionMismatch {
        /// Session bound to this service.
        expected: SessionId,
        /// Session supplied by the peer.
        actual: SessionId,
    },
    /// The session was explicitly revoked and no new request may be admitted.
    SessionRevoked {
        /// Timestamp retained as revocation evidence.
        revoked_at: Timestamp,
    },
    /// The peer sent a response or lifecycle frame in the request direction.
    UnexpectedFrame(MessageKind),
    /// The configured public snapshot does not carry this service session.
    SnapshotSessionMismatch {
        /// Session bound to this service.
        expected: SessionId,
        /// Session carried by the snapshot.
        actual: SessionId,
    },
}

impl<E: fmt::Display> fmt::Display for AgentServiceError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Adapter(error) => write!(formatter, "agent adapter rejected request: {error}"),
            Self::Protocol(error) => write!(formatter, "agent response protocol error: {error}"),
            Self::SessionMismatch { expected, actual } => {
                write!(
                    formatter,
                    "agent service session mismatch: expected {expected}, got {actual}"
                )
            }
            Self::SessionRevoked { revoked_at } => {
                write!(
                    formatter,
                    "agent service session was revoked at {revoked_at:?}"
                )
            }
            Self::UnexpectedFrame(kind) => write!(formatter, "unexpected Agent frame {kind:?}"),
            Self::SnapshotSessionMismatch { expected, actual } => write!(
                formatter,
                "capability snapshot session mismatch: expected {expected}, got {actual}"
            ),
        }
    }
}

impl<E: Error + 'static> Error for AgentServiceError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Adapter(error) => Some(error),
            Self::Protocol(error) => Some(error),
            Self::SessionMismatch { .. }
            | Self::SessionRevoked { .. }
            | Self::UnexpectedFrame(_)
            | Self::SnapshotSessionMismatch { .. } => None,
        }
    }
}

/// Bounded local service for one already-authenticated Agent session.
#[derive(Debug)]
pub struct LocalAgentService<E> {
    adapter: LocalAgentAdapter<E>,
    revoked_at: Option<Timestamp>,
    snapshot: AgentCapabilitySnapshot,
}

impl<E> LocalAgentService<E> {
    /// Creates a service from a trusted local adapter and an accepted public
    /// capability snapshot. The snapshot is supplied by the control-plane
    /// owner because its digest may include private device identity that the
    /// Agent-facing projection intentionally does not expose.
    ///
    /// # Errors
    ///
    /// Returns [`AgentServiceError::SnapshotSessionMismatch`] when the
    /// trusted snapshot is associated with another session. Returns
    /// [`AgentServiceError::Protocol`] for a mismatched skill registry, unknown
    /// route or invalid trusted profile. Advertised argument families are always
    /// derived from the immutable local routes, replacing supplied descriptions.
    /// Their limits are informational and are not part of the private manifest digest.
    pub fn try_new(
        adapter: LocalAgentAdapter<E>,
        snapshot: AgentCapabilitySnapshot,
        snapshot_session: SessionId,
    ) -> Result<Self, AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        if snapshot_session != adapter.session_id() {
            return Err(AgentServiceError::SnapshotSessionMismatch {
                expected: adapter.session_id(),
                actual: snapshot_session,
            });
        }
        let runtime = adapter.capabilities();
        if snapshot.skills() != runtime.skills() {
            return Err(AgentServiceError::Protocol(
                AgentProtocolError::InvalidArgument("snapshot skill registry mismatch"),
            ));
        }
        let mut arguments = Vec::with_capacity(snapshot.skills().len());
        for skill in snapshot.skills() {
            if let Some(route) = adapter.routes.get(skill.skill_id()) {
                let family = match route.kind() {
                    crate::SkillRouteKind::Motion => AgentSkillArguments::MotionMoveTo,
                    crate::SkillRouteKind::Gripper => AgentSkillArguments::GripperCommand,
                    crate::SkillRouteKind::WorldMotion => {
                        let profile = route.world_profile.ok_or(AgentServiceError::Protocol(
                            AgentProtocolError::MissingField("trusted World route profile"),
                        ))?;
                        AgentSkillArguments::WorldMoveTo(
                            AgentWorldMotionProfile::new(
                                profile.control_frame(),
                                profile.minimum_confidence(),
                            )
                            .map_err(AgentServiceError::Protocol)?,
                        )
                    }
                };
                arguments.push((skill.skill_id(), family));
            }
        }
        if arguments.len() != adapter.routes.len() {
            return Err(AgentServiceError::Protocol(
                AgentProtocolError::InvalidArgument("unknown routed skill"),
            ));
        }
        let snapshot = snapshot
            .with_skill_arguments(&arguments)
            .map_err(AgentServiceError::Protocol)?;
        Ok(Self {
            adapter,
            revoked_at: None,
            snapshot,
        })
    }

    /// Returns the service session identity.
    #[must_use]
    pub const fn session_id(&self) -> SessionId {
        self.adapter.session_id()
    }

    /// Returns the immutable public capability snapshot.
    #[must_use]
    pub fn snapshot(&self) -> &AgentCapabilitySnapshot {
        &self.snapshot
    }

    /// Reads a session-checked semantic state projection from a local source.
    ///
    /// This is the local Gate A read API used by both direct callers and the
    /// framed `handle_state` path; no transport, socket, device, or actuator
    /// handle is owned here.
    ///
    /// # Errors
    ///
    /// Returns [`AgentStateReadError`] when the session/lease, source, or
    /// bounded projection validation fails.
    pub fn read_state<S>(
        &self,
        request: AgentStateRequest,
        source: &mut S,
    ) -> Result<AgentStateResponse, AgentStateReadError<S::Error>>
    where
        S: AgentStateSource,
    {
        self.adapter.read_state(request, source)
    }

    /// Dispatches one inbound frame. Heartbeats are accepted without a
    /// response; requests that produce a response preserve the envelope's
    /// correlation ID. No operation waits on AI, network, or device I/O.
    ///
    /// # Errors
    ///
    /// Returns a typed adapter, session, direction, or snapshot error.
    pub fn handle(
        &mut self,
        envelope: AgentFrameEnvelope,
    ) -> Result<Option<AgentServiceResponse>, AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        let correlation_id = envelope.correlation_id();
        let kind = envelope.frame().kind();
        match envelope.into_frame() {
            AgentFrame::CapabilityRequest(request) => {
                self.ensure_session(request.session_id())?;
                self.ensure_active()?;
                Ok(Some(AgentServiceResponse::new(
                    correlation_id,
                    AgentFrame::CapabilitySnapshot {
                        session_id: self.session_id(),
                        snapshot: self.snapshot.clone(),
                    },
                )))
            }
            AgentFrame::SessionHeartbeat(heartbeat) => {
                self.ensure_session(heartbeat.session_id())?;
                self.ensure_active()?;
                self.adapter
                    .heartbeat(heartbeat)
                    .map_err(AgentServiceError::Adapter)?;
                Ok(None)
            }
            AgentFrame::InvokeSkill(request) => {
                self.ensure_session(request.session_id())?;
                self.ensure_active()?;
                let accepted = self
                    .adapter
                    .invoke(request)
                    .map_err(AgentServiceError::Adapter)?;
                Ok(Some(AgentServiceResponse::new(
                    correlation_id,
                    AgentFrame::InvocationAccepted(accepted),
                )))
            }
            AgentFrame::SessionOpen(_)
            | AgentFrame::SessionAccepted(_)
            | AgentFrame::SessionRejected(_)
            | AgentFrame::CapabilitySnapshot { .. }
            | AgentFrame::InvocationAccepted(_)
            | AgentFrame::InvocationRejected(_)
            | AgentFrame::InvocationProgress(_)
            | AgentFrame::InvocationReceipt(_)
            | AgentFrame::StateRequest(_)
            | AgentFrame::StateResponse(_)
            | AgentFrame::StateRejected(_)
            | AgentFrame::MemoryQuery(_)
            | AgentFrame::MemoryResponse(_)
            | AgentFrame::MemoryRejected(_)
            | AgentFrame::ContextQuery(_)
            | AgentFrame::ContextResponse(_)
            | AgentFrame::ContextRejected(_) => Err(AgentServiceError::UnexpectedFrame(kind)),
        }
    }

    /// Dispatches one inbound frame and turns deterministic admission failures
    /// into a correlated [`AgentFrame::InvocationRejected`] response.
    ///
    /// The caller supplies the rejection timestamp from its trusted clock
    /// source. Evidence-source and unexpected internal errors remain returned
    /// as [`AgentServiceError`] so they cannot be mistaken for a physical or
    /// semantic outcome.
    ///
    /// # Errors
    ///
    /// Returns a typed service error for malformed service state, unexpected
    /// frame direction, or failures without a safe public rejection code.
    pub fn handle_with_rejections(
        &mut self,
        envelope: AgentFrameEnvelope,
        rejected_at: Timestamp,
    ) -> Result<Option<AgentServiceResponse>, AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        let invocation = match envelope.frame() {
            AgentFrame::InvokeSkill(request) => Some(*request),
            _ => None,
        };
        match self.handle(envelope) {
            Ok(response) => Ok(response),
            Err(AgentServiceError::SessionRevoked { revoked_at }) => {
                let Some(request) = invocation else {
                    return Err(AgentServiceError::SessionRevoked { revoked_at });
                };
                Self::invocation_rejection(
                    &request,
                    kinetra_protocol::AgentRejectionCode::Unauthorized,
                    rejected_at,
                )
            }
            Err(AgentServiceError::SessionMismatch { expected, actual }) => {
                let Some(request) = invocation else {
                    return Err(AgentServiceError::SessionMismatch { expected, actual });
                };
                Self::invocation_rejection(
                    &request,
                    kinetra_protocol::AgentRejectionCode::Unauthorized,
                    rejected_at,
                )
            }
            Err(AgentServiceError::Adapter(error)) => {
                let Some(request) = invocation else {
                    return Err(AgentServiceError::Adapter(error));
                };
                let Some(code) = error.rejection_code() else {
                    return Err(AgentServiceError::Adapter(error));
                };
                Self::invocation_rejection(&request, code, rejected_at)
            }
            Err(error) => Err(error),
        }
    }

    fn invocation_rejection(
        request: &kinetra_protocol::AgentInvocationRequest,
        code: kinetra_protocol::AgentRejectionCode,
        rejected_at: Timestamp,
    ) -> Result<Option<AgentServiceResponse>, AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        rejected_at
            .checked_duration_since(request.requested_at())
            .map_err(|error| AgentServiceError::Protocol(AgentProtocolError::InvalidTime(error)))?;
        let rejection = AgentInvocationRejected::new(
            request.session_id(),
            request.invocation_id(),
            code,
            rejected_at,
        )
        .map_err(AgentServiceError::Protocol)?;
        Ok(Some(AgentServiceResponse::new(
            request.correlation_id(),
            AgentFrame::InvocationRejected(rejection),
        )))
    }

    /// Reads the exact SDK-retained pending request for trusted preparation.
    /// No invocation is claimed, device is exposed or physical result is published.
    /// The owner must independently recheck current sources and use
    /// [`Self::begin_world_owner`] for one-time admission rather than bypassing it.
    /// # Errors
    /// Rejects nonpending, foreign, revoked/expired or backdated requests.
    pub fn pending_world_request(
        &self,
        invocation_id: InvocationId,
        at: Timestamp,
    ) -> Result<kinetra_runtime::WorldMotionSkillRequest, AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        self.adapter
            .pending_world_request(invocation_id, at)
            .map_err(AgentServiceError::Adapter)
    }

    /// Transfers a retained World invocation to its independently commissioned owner.
    ///
    /// This trusted composition entry supplies authority and state outside public
    /// messages. It neither owns nor invokes a device and does not publish success.
    /// # Errors
    /// Returns typed adapter/owner errors; revoked sessions cannot start execution.
    pub fn begin_world_owner(
        &mut self,
        invocation_id: InvocationId,
        owner: &mut kinetra_runtime::WorldMotionExecutionOrchestrator,
        authority: kinetra_core::AuthorityDecision,
        snapshot: &kinetra_core::StateSnapshot<kinetra_core::PlanarPose>,
        config: kinetra_runtime::MotionAdmissionConfig,
        current: kinetra_runtime::WorldMotionProjection,
    ) -> Result<kinetra_runtime::MotionStepOutcome<()>, AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        self.adapter
            .begin_world_owner(invocation_id, owner, authority, snapshot, config, current)
            .map_err(AgentServiceError::Adapter)
    }

    /// Transfers the original pending World call with a tighter control watchdog.
    /// Semantic admission still checks the original deadline inside its current
    /// lease. The independently commissioned control lease must name the same
    /// session, use the same clock, start no earlier and end no later. It may
    /// expire before the task deadline and triggers the owner's existing Stop.
    /// No device handle or permission is created; the one-time SDK claim and
    /// current World/calibration/safety checks remain in the trusted owner.
    /// # Errors
    /// Rejects invalid control scope or any original semantic/owner precondition.
    pub fn begin_world_owner_with_control_lease(
        &mut self,
        invocation_id: InvocationId,
        owner: &mut kinetra_runtime::WorldMotionExecutionOrchestrator,
        authority: kinetra_core::AuthorityDecision,
        snapshot: &kinetra_core::StateSnapshot<kinetra_core::PlanarPose>,
        config: kinetra_runtime::MotionAdmissionConfig,
        current: kinetra_runtime::WorldMotionProjection,
    ) -> Result<kinetra_runtime::MotionStepOutcome<()>, AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        self.adapter
            .begin_world_owner_with_control_lease(
                invocation_id,
                owner,
                authority,
                snapshot,
                config,
                current,
            )
            .map_err(AgentServiceError::Adapter)
    }

    /// Polls one admitted invocation and projects progress or a terminal
    /// receipt into a correlated response frame. A pending invocation yields
    /// `None`; the trusted execution owner remains responsible for publishing
    /// physical progress and settlement through the adapter.
    ///
    /// # Errors
    ///
    /// Returns a typed adapter or public-projection error.
    pub fn poll(
        &mut self,
        invocation_id: InvocationId,
        correlation_id: CorrelationId,
    ) -> Result<Option<AgentServiceResponse>, AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        let update = self
            .adapter
            .read(invocation_id)
            .map_err(AgentServiceError::Adapter)?;
        let frame = match update {
            crate::AgentUpdate::Pending(_) => return Ok(None),
            crate::AgentUpdate::Progress(progress) => AgentFrame::InvocationProgress(progress),
            crate::AgentUpdate::Receipt(receipt) => AgentFrame::InvocationReceipt(receipt),
        };
        Ok(Some(AgentServiceResponse::new(correlation_id, frame)))
    }

    /// Publishes trusted runtime progress for an admitted invocation.
    ///
    /// This is intended for the execution owner, not the Agent peer. It only
    /// updates the bounded semantic ledger; it does not dispatch a device.
    ///
    /// # Errors
    ///
    /// Returns [`AgentServiceError::Adapter`] when identity or progress order
    /// is invalid.
    pub fn publish_progress(
        &mut self,
        invocation_id: InvocationId,
        progress: SkillRunProgress,
    ) -> Result<(), AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        self.adapter
            .publish_progress(invocation_id, progress)
            .map_err(AgentServiceError::Adapter)
    }

    /// Settles trusted runtime evidence for an admitted invocation.
    ///
    /// # Errors
    ///
    /// Returns [`AgentServiceError::Adapter`] when receipt identity or causal
    /// ordering is invalid.
    pub fn settle(
        &mut self,
        invocation_id: InvocationId,
        receipt: SkillRunReceipt,
    ) -> Result<(), AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        self.adapter
            .settle(invocation_id, receipt)
            .map_err(AgentServiceError::Adapter)
    }

    /// Revokes the session and returns bounded cancellation evidence.
    ///
    /// # Errors
    ///
    /// Returns [`AgentServiceError::Adapter`] when the session's revocation
    /// evidence is invalid or conflicts with an earlier disconnect.
    pub fn disconnect(
        &mut self,
        detected_at: Timestamp,
    ) -> Result<kinetra_runtime::AgentSessionRevocation, AgentServiceError<E::Error>>
    where
        E: crate::CapabilityEvidenceSource,
    {
        let revocation = self
            .adapter
            .disconnect(detected_at)
            .map_err(AgentServiceError::Adapter)?;
        self.revoked_at = Some(revocation.revoked_at());
        Ok(revocation)
    }

    fn ensure_session<T>(&self, actual: SessionId) -> Result<(), AgentServiceError<T>> {
        if actual != self.session_id() {
            return Err(AgentServiceError::SessionMismatch {
                expected: self.session_id(),
                actual,
            });
        }
        Ok(())
    }

    fn ensure_active<T>(&self) -> Result<(), AgentServiceError<T>> {
        if let Some(revoked_at) = self.revoked_at {
            return Err(AgentServiceError::SessionRevoked { revoked_at });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, CapabilityEvidence, CapabilityId, ClockDomain,
        DeviceId, FrameId, GripperForce, GripperObservation, GripperVelocity, GripperWidth,
        LifecycleState, OperatingMode, PlanStepCount, PlanarPose, PrincipalId, SkillDescriptor,
        SkillProgressVersion, SkillRequirementLimit, SkillRevision, SkillRunOutcome, SkillRunPhase,
        SkillRunProgress, SkillRunReceipt, StateFieldId, StateSnapshot, StateSourceId,
        StateVersion, Timestamp, WorldSceneRevision,
    };
    use kinetra_protocol::{
        AgentCapabilityRequest, AgentCapabilitySnapshot, AgentInvocationArguments,
        AgentInvocationRequest, AgentRejectionCode, CapabilityManifestSnapshot,
    };
    use kinetra_runtime::{
        AgentEdge, AgentSession, CapabilityRegistry, RegistryCapacity, SessionLease, SkillRegistry,
    };

    use super::*;
    use crate::{
        AgentGripperState, AgentState, AgentStateQuery, AgentStateRequest, AgentStateSource,
        AgentWorldScene, CapabilityEvidenceSource, SkillRoute, SkillRouteKind, SkillRouteTable,
    };

    const SESSION: SessionId = SessionId::from_u128(11);
    const PRINCIPAL: PrincipalId = PrincipalId::from_u128(12);
    const CAPABILITY: CapabilityId = CapabilityId::from_u128(13);
    const SKILL: kinetra_core::SkillId = kinetra_core::SkillId::from_u128(14);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), nanos)
    }

    #[derive(Debug)]
    struct Evidence(CapabilityEvidence);

    impl CapabilityEvidenceSource for Evidence {
        type Error = Infallible;

        fn evidence(
            &mut self,
            _capability_id: CapabilityId,
            _evaluated_at: Timestamp,
        ) -> Result<CapabilityEvidence, Self::Error> {
            Ok(self.0)
        }
    }

    #[derive(Debug)]
    struct StateSource;

    impl AgentStateSource for StateSource {
        type Error = Infallible;

        fn read_state(
            &mut self,
            query: AgentStateQuery,
            at: Timestamp,
        ) -> Result<AgentState, Self::Error> {
            Ok(match query {
                AgentStateQuery::WorldScene => AgentState::WorldScene(
                    AgentWorldScene::new(WorldSceneRevision::new(1), at, &[])
                        .expect("empty scene is valid"),
                ),
                AgentStateQuery::RobotKinematics => unreachable!("test only serves world reads"),
                AgentStateQuery::GripperState => AgentState::GripperState(Box::new(
                    AgentGripperState::new(
                        StateFieldId::from_u128(16),
                        StateSnapshot::with_ttl(
                            GripperObservation::new(
                                DeviceId::from_u128(17),
                                time(10),
                                GripperWidth::new(10.0).expect("width"),
                                GripperForce::new(1.0).expect("force"),
                                GripperVelocity::new(0.0).expect("velocity"),
                                false,
                            ),
                            StateVersion::new(1),
                            StateSourceId::from_u128(18),
                            time(10),
                            std::time::Duration::from_nanos(100),
                        )
                        .expect("gripper snapshot"),
                        at,
                    )
                    .expect("gripper state"),
                )),
            })
        }
    }

    fn service() -> LocalAgentService<Evidence> {
        let capability = CapabilityDescriptor::new(
            CAPABILITY,
            DeviceId::from_u128(15),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            false,
        );
        let skill = SkillDescriptor::new(
            SKILL,
            SkillRevision::new(1).expect("revision"),
            &[CAPABILITY],
            SkillRequirementLimit::new(1).expect("limit"),
            CancellationSupport::Supported,
        )
        .expect("skill");
        let mut capabilities = CapabilityRegistry::new(RegistryCapacity::new(1).expect("cap"));
        capabilities.register(capability).expect("register cap");
        let mut skills = SkillRegistry::new(
            RegistryCapacity::new(1).expect("skill cap"),
            SkillRequirementLimit::new(1).expect("limit"),
        );
        skills
            .register(skill.clone(), &capabilities)
            .expect("register skill");
        let edge = AgentEdge::new(
            capabilities,
            skills,
            RegistryCapacity::new(1).expect("inv cap"),
        )
        .expect("edge");
        let session = AgentSession::new(
            edge,
            PRINCIPAL,
            SessionLease::new(SESSION, time(1), time(100)).expect("lease"),
        );
        let mut routes = SkillRouteTable::new(1).expect("routes");
        routes
            .register(SkillRoute::new(SKILL, SkillRouteKind::Motion))
            .expect("route");
        let adapter = crate::LocalAgentAdapter::new(
            session,
            Evidence(
                CapabilityEvidence::new(
                    kinetra_core::Health::new(kinetra_core::HealthStatus::Healthy, time(1)),
                    LifecycleState::Running,
                    OperatingMode::Autonomous,
                    None,
                    time(100),
                )
                .expect("evidence"),
            ),
            routes,
        );
        let manifest = CapabilityManifestSnapshot::new(&[capability], &[skill]).expect("manifest");
        let snapshot = AgentCapabilitySnapshot::from_manifest(&manifest);
        LocalAgentService::try_new(adapter, snapshot, SESSION).expect("service")
    }

    #[test]
    fn discovery_is_derived_from_trusted_routes_and_overrides_supplied_families() {
        let original = service();
        let supplied = original
            .snapshot
            .clone()
            .with_skill_arguments(&[(SKILL, AgentSkillArguments::GripperCommand)])
            .expect("supplied metadata");
        let service =
            LocalAgentService::try_new(original.adapter, supplied, SESSION).expect("service");
        assert_eq!(
            service.snapshot().arguments_for(SKILL),
            Some(AgentSkillArguments::MotionMoveTo)
        );
        let fixture = world_service_fixture();
        let Some(AgentSkillArguments::WorldMoveTo(profile)) =
            fixture.service.snapshot().arguments_for(SKILL)
        else {
            panic!("trusted World discovery");
        };
        assert_eq!(profile.control_frame(), FrameId::from_u128(22));
        assert_eq!(
            profile.minimum_confidence(),
            kinetra_core::WorldEntityConfidence::new(0.8).expect("confidence")
        );
    }

    #[test]
    fn discovery_refuses_stale_skill_registry_and_unknown_routes() {
        let original = service();
        let manifest = CapabilityManifestSnapshot::new(&[], &[]).expect("empty manifest");
        assert!(matches!(
            LocalAgentService::try_new(
                original.adapter,
                AgentCapabilitySnapshot::from_manifest(&manifest),
                SESSION
            ),
            Err(AgentServiceError::Protocol(
                AgentProtocolError::InvalidArgument("snapshot skill registry mismatch")
            ))
        ));
        let mut original = service();
        let mut routes = SkillRouteTable::new(1).expect("capacity");
        routes
            .register(SkillRoute::new(
                kinetra_core::SkillId::from_u128(999),
                SkillRouteKind::Motion,
            ))
            .expect("route");
        original.adapter.routes = routes;
        assert!(matches!(
            LocalAgentService::try_new(original.adapter, original.snapshot, SESSION),
            Err(AgentServiceError::Protocol(
                AgentProtocolError::InvalidArgument("unknown routed skill")
            ))
        ));
    }

    #[test]
    fn discovery_refuses_zero_world_frame_and_marks_unrouted_skills() {
        let mut original = service();
        let mut routes = SkillRouteTable::new(1).expect("capacity");
        routes
            .register(SkillRoute::world_motion(
                SKILL,
                kinetra_runtime::WorldMotionProfile::new(
                    FrameId::from_u128(0),
                    kinetra_core::WorldEntityConfidence::new(0.8).expect("confidence"),
                ),
            ))
            .expect("route");
        original.adapter.routes = routes;
        assert!(matches!(
            LocalAgentService::try_new(original.adapter, original.snapshot, SESSION),
            Err(AgentServiceError::Protocol(
                AgentProtocolError::ZeroIdentifier("control_frame_id")
            ))
        ));
        let mut original = service();
        original.adapter.routes = SkillRouteTable::new(1).expect("capacity");
        let service = LocalAgentService::try_new(original.adapter, original.snapshot, SESSION)
            .expect("unrouted service");
        assert_eq!(service.snapshot().skills().len(), 1);
        assert_eq!(service.snapshot().arguments_for(SKILL), None);
    }

    #[test]
    fn capability_request_preserves_correlation_and_session() {
        let mut service = service();
        let request = AgentCapabilityRequest::new(SESSION).expect("request");
        let frame = AgentFrame::CapabilityRequest(request);
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(
                &mut bytes,
                CorrelationId::new(77).expect("correlation"),
                &frame,
            )
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        let response = service.handle(envelope).expect("handle").expect("response");
        assert_eq!(
            response.correlation_id(),
            CorrelationId::new(77).expect("correlation")
        );
        assert!(
            matches!(response.frame(), AgentFrame::CapabilitySnapshot { session_id, .. } if *session_id == SESSION)
        );
    }

    #[test]
    fn state_request_dispatch_returns_correlated_bounded_response() {
        let mut service = service();
        let request = AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(20))
            .expect("state request");
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(
                &mut bytes,
                CorrelationId::new(88).expect("correlation"),
                &AgentFrame::StateRequest(request),
            )
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        let response = service
            .handle_state(envelope, &mut StateSource)
            .expect("state read")
            .expect("response");
        assert_eq!(
            response.correlation_id(),
            CorrelationId::new(88).expect("correlation")
        );
        assert!(matches!(
            response.frame(),
            AgentFrame::StateResponse(state)
                if state.session_id() == SESSION
                    && state.query() == AgentStateQuery::WorldScene
                    && state.at() == time(20)
        ));
    }

    #[test]
    fn gripper_state_request_dispatch_returns_typed_telemetry() {
        let mut service = service();
        let request = AgentStateRequest::new(SESSION, AgentStateQuery::GripperState, time(20))
            .expect("state request");
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(
                &mut bytes,
                CorrelationId::new(90).expect("correlation"),
                &AgentFrame::StateRequest(request),
            )
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        let response = service
            .handle_state(envelope, &mut StateSource)
            .expect("state read")
            .expect("response");
        assert_eq!(
            response.correlation_id(),
            CorrelationId::new(90).expect("correlation")
        );
        assert!(matches!(
            response.frame(),
            AgentFrame::StateResponse(state)
                if state.query() == AgentStateQuery::GripperState
                    && state.at() == time(20)
        ));
    }

    #[test]
    fn expired_state_request_returns_correlated_semantic_rejection() {
        let mut service = service();
        let request = AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(100))
            .expect("state request");
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(
                &mut bytes,
                CorrelationId::new(89).expect("correlation"),
                &AgentFrame::StateRequest(request),
            )
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        let response = service
            .handle_state_with_rejections(envelope, &mut StateSource, time(101))
            .expect("deterministic state rejection")
            .expect("response");
        assert_eq!(
            response.correlation_id(),
            CorrelationId::new(89).expect("correlation")
        );
        assert!(matches!(
            response.frame(),
            AgentFrame::StateRejected(rejection)
                if rejection.session_id() == SESSION
                    && rejection.code() == AgentRejectionCode::Expired
                    && rejection.rejected_at() == time(101)
        ));
    }

    #[test]
    fn service_rejects_response_direction_frames() {
        let mut service = service();
        let frame = AgentFrame::SessionAccepted(
            kinetra_protocol::AgentSessionAccepted::new(
                SESSION,
                time(1),
                time(10),
                service.snapshot().digest(),
            )
            .expect("accepted"),
        );
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(
                &mut bytes,
                CorrelationId::new(78).expect("correlation"),
                &frame,
            )
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        assert!(matches!(
            service.handle(envelope),
            Err(AgentServiceError::UnexpectedFrame(_))
        ));
    }

    #[test]
    fn handle_with_rejections_projects_deterministic_admission_failure() {
        let mut service = service();
        let request = AgentInvocationRequest::new(
            SESSION,
            kinetra_core::InvocationId::from_u128(31),
            CorrelationId::new(82).expect("correlation"),
            kinetra_core::SkillId::from_u128(99),
            SkillRevision::new(1).expect("revision"),
            time(10),
            time(90),
            AgentInvocationArguments::MotionMoveTo(
                PlanarPose::new(FrameId::from_u128(22), 1.0, 0.0, 0.0).expect("pose"),
            ),
        )
        .expect("request");
        let frame = AgentFrame::InvokeSkill(request);
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(&mut bytes, request.correlation_id(), &frame)
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        let response = service
            .handle_with_rejections(envelope, time(11))
            .expect("deterministic rejection is a response")
            .expect("rejection response");
        assert_eq!(response.correlation_id(), request.correlation_id());
        assert!(matches!(
            response.frame(),
            AgentFrame::InvocationRejected(rejection)
                if rejection.session_id() == SESSION
                    && rejection.invocation_id() == request.invocation_id()
                    && rejection.code() == AgentRejectionCode::Invalid
                    && rejection.rejected_at() == time(11)
        ));
    }

    #[test]
    fn handle_with_rejections_rejects_backdated_rejection_evidence() {
        let mut service = service();
        let request = AgentInvocationRequest::new(
            SESSION,
            kinetra_core::InvocationId::from_u128(32),
            CorrelationId::new(83).expect("correlation"),
            kinetra_core::SkillId::from_u128(99),
            SkillRevision::new(1).expect("revision"),
            time(10),
            time(90),
            AgentInvocationArguments::MotionMoveTo(
                PlanarPose::new(FrameId::from_u128(22), 1.0, 0.0, 0.0).expect("pose"),
            ),
        )
        .expect("request");
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(
                &mut bytes,
                request.correlation_id(),
                &AgentFrame::InvokeSkill(request),
            )
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        assert!(matches!(
            service.handle_with_rejections(envelope, time(9)),
            Err(AgentServiceError::Protocol(
                AgentProtocolError::InvalidTime(_)
            ))
        ));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn invoke_request_returns_correlated_admission_without_device_access() {
        let mut service = service();
        let request = AgentInvocationRequest::new(
            SESSION,
            kinetra_core::InvocationId::from_u128(21),
            CorrelationId::new(79).expect("correlation"),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            time(10),
            time(90),
            AgentInvocationArguments::MotionMoveTo(
                PlanarPose::new(FrameId::from_u128(22), 1.0, 0.0, 0.0).expect("pose"),
            ),
        )
        .expect("request");
        let frame = AgentFrame::InvokeSkill(request);
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(
                &mut bytes,
                CorrelationId::new(79).expect("correlation"),
                &frame,
            )
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        let response = service.handle(envelope).expect("handle").expect("response");
        assert_eq!(
            response.correlation_id(),
            CorrelationId::new(79).expect("correlation")
        );
        assert!(matches!(
            response.frame(),
            AgentFrame::InvocationAccepted(accepted)
                if accepted.invocation_id() == kinetra_core::InvocationId::from_u128(21)
        ));
        assert!(
            service
                .poll(
                    kinetra_core::InvocationId::from_u128(21),
                    CorrelationId::new(80).expect("correlation"),
                )
                .expect("poll")
                .is_none()
        );
        service
            .publish_progress(
                kinetra_core::InvocationId::from_u128(21),
                SkillRunProgress::new(
                    kinetra_core::ExecutionId::from_u128(1),
                    kinetra_core::InvocationId::from_u128(21),
                    SkillProgressVersion::INITIAL,
                    time(20),
                    PlanStepCount::new(1),
                    PlanStepCount::new(0),
                    None,
                    None,
                    SkillRunPhase::Ready,
                ),
            )
            .expect("progress");
        assert!(matches!(
            service
                .poll(
                    kinetra_core::InvocationId::from_u128(21),
                    CorrelationId::new(81).expect("correlation"),
                )
                .expect("poll")
                .expect("progress response")
                .frame(),
            AgentFrame::InvocationProgress(progress)
                if progress.version() == SkillProgressVersion::INITIAL
        ));
        service
            .settle(
                kinetra_core::InvocationId::from_u128(21),
                SkillRunReceipt::new(
                    kinetra_core::ExecutionId::from_u128(1),
                    kinetra_core::InvocationId::from_u128(21),
                    SkillRunOutcome::Succeeded,
                    time(30),
                    PlanStepCount::new(1),
                    Vec::new().into_boxed_slice(),
                ),
            )
            .expect("settle");
        assert!(matches!(
            service
                .poll(
                    kinetra_core::InvocationId::from_u128(21),
                    CorrelationId::new(82).expect("correlation"),
                )
                .expect("poll")
                .expect("receipt response")
                .frame(),
            AgentFrame::InvocationReceipt(receipt)
                if receipt.outcome() == SkillRunOutcome::Succeeded
        ));
    }

    #[test]
    fn revoked_service_rejects_new_capability_requests_but_keeps_evidence_polling() {
        let mut service = service();
        service.disconnect(time(20)).expect("disconnect");
        let frame =
            AgentFrame::CapabilityRequest(AgentCapabilityRequest::new(SESSION).expect("request"));
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(
                &mut bytes,
                CorrelationId::new(83).expect("correlation"),
                &frame,
            )
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        assert!(matches!(
            service.handle(envelope),
            Err(AgentServiceError::SessionRevoked { revoked_at }) if revoked_at == time(20)
        ));

        let request = AgentInvocationRequest::new(
            SESSION,
            kinetra_core::InvocationId::from_u128(41),
            CorrelationId::new(84).expect("correlation"),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            time(21),
            time(90),
            AgentInvocationArguments::MotionMoveTo(
                PlanarPose::new(FrameId::from_u128(22), 1.0, 0.0, 0.0).expect("pose"),
            ),
        )
        .expect("request");
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        writer
            .write(
                &mut bytes,
                request.correlation_id(),
                &AgentFrame::InvokeSkill(request),
            )
            .expect("write");
        let mut reader = crate::AgentFrameReader::new(
            kinetra_core::RuntimeId::new(1).expect("runtime"),
            kinetra_core::RuntimeGenerationId::new(2).expect("generation"),
        );
        let envelope = reader.read(&mut std::io::Cursor::new(bytes)).expect("read");
        let response = service
            .handle_with_rejections(envelope, time(22))
            .expect("rejection response")
            .expect("response");
        assert!(matches!(
            response.frame(),
            AgentFrame::InvocationRejected(rejection)
                if rejection.code() == AgentRejectionCode::Unauthorized
                    && rejection.invocation_id() == request.invocation_id()
        ));
    }
    struct WorldServiceFixture {
        service: LocalAgentService<Evidence>,
        owner: kinetra_runtime::WorldMotionExecutionOrchestrator,
        catalog: kinetra_runtime::WorldEntityCatalog<1>,
        snapshot: kinetra_core::StateSnapshot<PlanarPose>,
        config: kinetra_runtime::MotionAdmissionConfig,
        authority: kinetra_core::AuthorityDecision,
        request: AgentInvocationRequest,
    }

    #[allow(clippy::too_many_lines)] // Explicit commissioned admission/state fixture for a complete frame handoff.
    fn world_service_fixture() -> WorldServiceFixture {
        use kinetra_core::{
            AuthorityDecision, AuthorityEvaluation, AuthorityId, EpisodeId, EventId,
            OrphanBehavior, PermitUseLimit, PermitValidity, StateSourceId, StateVersion,
            WorldEntityClass, WorldEntityConfidence, WorldEntityGeometry, WorldEntityId,
            WorldEntityRecord, WorldEntitySelection,
        };
        use kinetra_runtime::{
            AngularControllerConfig, EventBufferCapacity, LinearControllerConfig,
            MotionSafetyRuntime, MotionVerificationConfig, MotionVerifier, MoveToPolicy,
            VelocityLimitRule, WorkspaceLimitRule, WorldMotionProfile,
        };
        let map = FrameId::from_u128(22);
        let body = FrameId::from_u128(23);
        let pose = PlanarPose::new(map, 0.0, 0.0, 0.0).expect("pose");
        let record = WorldEntityRecord::new(
            WorldEntityId::from_u128(80),
            WorldEntityClass::Landmark,
            WorldEntityGeometry::point(pose),
            WorldEntityConfidence::new(0.9).expect("confidence"),
            StateVersion::new(3),
            StateSourceId::from_u128(81),
            time(1),
            time(100),
        )
        .expect("record");
        let mut catalog = kinetra_runtime::WorldEntityCatalog::<1>::new().expect("catalog");
        let revision = catalog.publish(record).expect("publish");
        let profile =
            WorldMotionProfile::new(map, WorldEntityConfidence::new(0.8).expect("confidence"));
        let mut service = service();
        let mut routes = SkillRouteTable::new(1).expect("capacity");
        routes
            .register(SkillRoute::world_motion(SKILL, profile))
            .expect("route");
        service.adapter.routes = routes;
        let snapshot = service.snapshot.clone();
        let service =
            LocalAgentService::try_new(service.adapter, snapshot, SESSION).expect("World service");
        let owner = kinetra_runtime::WorldMotionExecutionOrchestrator::new(
            EpisodeId::from_u128(20),
            EventBufferCapacity::new(64).expect("capacity"),
            EventId::from_u128(1),
            MoveToPolicy::new(
                kinetra_core::PolicyId::from_u128(24),
                body,
                LinearControllerConfig::new(1.0, 1.0, 0.01).expect("linear"),
                AngularControllerConfig::new(1.0, 1.0, 0.01).expect("angular"),
            ),
            MotionSafetyRuntime::new(
                kinetra_core::SafetyRuleId::from_u128(25),
                WorkspaceLimitRule::new(
                    kinetra_core::SafetyRuleId::from_u128(26),
                    map,
                    -5.0,
                    5.0,
                    -5.0,
                    5.0,
                )
                .expect("workspace"),
                VelocityLimitRule::new(
                    kinetra_core::SafetyRuleId::from_u128(27),
                    body,
                    1.0,
                    1.0,
                    1.0,
                )
                .expect("velocity"),
            ),
            MotionVerifier::new(
                MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("verification"),
            ),
            profile,
        );
        let snapshot = kinetra_core::StateSnapshot::new(
            pose,
            StateVersion::new(1),
            StateSourceId::from_u128(82),
            time(1),
            time(100),
        )
        .expect("snapshot");
        let config = kinetra_runtime::MotionAdmissionConfig::new(
            time(20),
            PermitValidity::new(time(30), time(90), PermitUseLimit::new(3).expect("uses"))
                .expect("validity"),
            OrphanBehavior::ControlledStop,
            SessionLease::new(SESSION, time(1), time(100)).expect("lease"),
        );
        let authority = AuthorityDecision::Allow {
            evaluation: AuthorityEvaluation::new(
                AuthorityId::from_u128(28),
                PRINCIPAL,
                CAPABILITY,
                DeviceId::from_u128(15),
                time(15),
                time(100),
            )
            .expect("authority"),
        };
        let request = AgentInvocationRequest::new(
            SESSION,
            InvocationId::from_u128(31),
            CorrelationId::new(82).expect("correlation"),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            time(10),
            time(90),
            AgentInvocationArguments::WorldMoveTo(WorldEntitySelection::new(record, revision)),
        )
        .expect("request");
        WorldServiceFixture {
            service,
            owner,
            catalog,
            snapshot,
            config,
            authority,
            request,
        }
    }

    fn accept_world_frame(fixture: &mut WorldServiceFixture) {
        let runtime = kinetra_core::RuntimeId::new(1).expect("runtime");
        let generation = kinetra_core::RuntimeGenerationId::new(2).expect("generation");
        let mut bytes = Vec::new();
        crate::AgentFrameWriter::new(runtime, generation)
            .write(
                &mut bytes,
                fixture.request.correlation_id(),
                &AgentFrame::InvokeSkill(fixture.request),
            )
            .expect("write frame");
        let envelope = crate::AgentFrameReader::new(runtime, generation)
            .read(&mut std::io::Cursor::new(bytes))
            .expect("read frame");
        let response = fixture
            .service
            .handle(envelope)
            .expect("handle")
            .expect("response");
        assert_eq!(response.correlation_id(), fixture.request.correlation_id());
        assert!(
            matches!(response.frame(), AgentFrame::InvocationAccepted(accepted)
            if accepted.execution_id() == kinetra_core::ExecutionId::from_u128(1))
        );
    }

    #[test]
    fn world_agent_service_frame_hands_exact_selection_to_one_trusted_owner() {
        let mut fixture = world_service_fixture();
        accept_world_frame(&mut fixture);
        let AgentInvocationArguments::WorldMoveTo(selection) = fixture.request.arguments() else {
            panic!("World request");
        };
        let current = kinetra_runtime::WorldMotionProjection::from_catalog(
            &fixture.catalog,
            selection.record().entity_id(),
        );
        assert!(matches!(
            fixture.service.begin_world_owner(
                fixture.request.invocation_id(),
                &mut fixture.owner,
                fixture.authority,
                &fixture.snapshot,
                fixture.config,
                current
            ),
            Ok(kinetra_runtime::MotionStepOutcome::Advanced(()))
        ));
        assert!(fixture.owner.events().any(|event| matches!(event.payload(), kinetra_core::ExecutionEventPayload::WorldIntentProposed { proposal }
            if proposal.intent().selection() == selection && proposal.execution_id() == kinetra_core::ExecutionId::from_u128(1))));
        let mut second = world_service_fixture().owner;
        assert!(matches!(
            fixture.service.begin_world_owner(
                fixture.request.invocation_id(),
                &mut second,
                fixture.authority,
                &fixture.snapshot,
                fixture.config,
                current
            ),
            Err(AgentServiceError::Adapter(crate::AgentAdapterError::Owner(
                kinetra_runtime::MotionExecutionError::AgentAdmission(
                    kinetra_runtime::AgentSessionError::Edge(
                        kinetra_runtime::AgentEdgeError::RequestNotPending
                    )
                )
            )))
        ));
        assert_eq!(second.events().count(), 0);
    }

    #[test]
    fn tighter_control_lease_keeps_semantic_deadline_and_exact_once_owner_claim() {
        let mut fixture = world_service_fixture();
        accept_world_frame(&mut fixture);
        let semantic_lease = fixture.service.adapter.session.lease();
        let current = kinetra_runtime::WorldMotionProjection::from_catalog(
            &fixture.catalog,
            kinetra_core::WorldEntityId::from_u128(80),
        );
        let config = kinetra_runtime::MotionAdmissionConfig::new(
            time(20),
            fixture.config.permit_validity(),
            kinetra_core::OrphanBehavior::ControlledStop,
            kinetra_runtime::SessionLease::new(SESSION, time(20), time(60))
                .expect("tighter control lease"),
        );
        assert!(matches!(
            fixture.service.begin_world_owner(
                fixture.request.invocation_id(),
                &mut fixture.owner,
                fixture.authority,
                &fixture.snapshot,
                config,
                current
            ),
            Err(AgentServiceError::Adapter(crate::AgentAdapterError::Owner(
                kinetra_runtime::MotionExecutionError::AgentLeaseMismatch
            )))
        ));
        assert_eq!(fixture.owner.events().count(), 0);
        let pending = fixture
            .service
            .pending_world_request(fixture.request.invocation_id(), time(30))
            .expect("original pending request");
        assert_eq!(pending.proposal().deadline(), time(90));
        assert!(matches!(
            fixture.service.begin_world_owner_with_control_lease(
                fixture.request.invocation_id(),
                &mut fixture.owner,
                fixture.authority,
                &fixture.snapshot,
                config,
                current
            ),
            Ok(kinetra_runtime::MotionStepOutcome::Advanced(()))
        ));
        assert!(
            fixture
                .service
                .pending_world_request(fixture.request.invocation_id(), time(30))
                .is_err()
        );
        assert_eq!(fixture.service.adapter.session.lease(), semantic_lease);
        let mut second = world_service_fixture().owner;
        assert!(matches!(
            fixture.service.begin_world_owner_with_control_lease(
                fixture.request.invocation_id(),
                &mut second,
                fixture.authority,
                &fixture.snapshot,
                config,
                current
            ),
            Err(AgentServiceError::Adapter(crate::AgentAdapterError::Owner(
                kinetra_runtime::MotionExecutionError::AgentAdmission(
                    kinetra_runtime::AgentSessionError::Edge(
                        kinetra_runtime::AgentEdgeError::RequestNotPending
                    )
                )
            )))
        ));
        assert_eq!(second.events().count(), 0);
    }

    #[test]
    fn independent_control_lease_cannot_widen_or_substitute_semantic_scope() {
        let foreign_clock = kinetra_core::ClockDomain::monotonic(99).expect("foreign clock");
        for lease in [
            kinetra_runtime::SessionLease::new(
                kinetra_core::SessionId::from_u128(99),
                time(20),
                time(60),
            )
            .expect("foreign session"),
            kinetra_runtime::SessionLease::new(SESSION, time(0), time(60))
                .expect("earlier heartbeat"),
            kinetra_runtime::SessionLease::new(SESSION, time(20), time(101)).expect("longer lease"),
            kinetra_runtime::SessionLease::new(
                SESSION,
                kinetra_core::Timestamp::from_nanos(foreign_clock, 20),
                kinetra_core::Timestamp::from_nanos(foreign_clock, 60),
            )
            .expect("foreign clock"),
        ] {
            let mut fixture = world_service_fixture();
            accept_world_frame(&mut fixture);
            let current = kinetra_runtime::WorldMotionProjection::from_catalog(
                &fixture.catalog,
                kinetra_core::WorldEntityId::from_u128(80),
            );
            let config = kinetra_runtime::MotionAdmissionConfig::new(
                time(20),
                fixture.config.permit_validity(),
                kinetra_core::OrphanBehavior::ControlledStop,
                lease,
            );
            assert!(matches!(
                fixture.service.begin_world_owner_with_control_lease(
                    fixture.request.invocation_id(),
                    &mut fixture.owner,
                    fixture.authority,
                    &fixture.snapshot,
                    config,
                    current
                ),
                Err(AgentServiceError::Adapter(crate::AgentAdapterError::Owner(
                    kinetra_runtime::MotionExecutionError::AgentControlLeaseMismatch
                )))
            ));
            assert_eq!(fixture.owner.events().count(), 0);
            assert_eq!(
                fixture
                    .service
                    .pending_world_request(fixture.request.invocation_id(), time(30))
                    .expect("unclaimed original")
                    .proposal()
                    .deadline(),
                fixture.request.deadline()
            );
        }
    }

    #[test]
    fn tighter_control_path_still_refuses_revoked_and_expired_semantic_sessions() {
        for revoked in [false, true] {
            let mut fixture = world_service_fixture();
            accept_world_frame(&mut fixture);
            let current = kinetra_runtime::WorldMotionProjection::from_catalog(
                &fixture.catalog,
                kinetra_core::WorldEntityId::from_u128(80),
            );
            let (issued, until) = if revoked {
                fixture
                    .service
                    .disconnect(time(25))
                    .expect("original revocation");
                (time(30), time(90))
            } else {
                (time(101), time(150))
            };
            let permit = kinetra_core::PermitValidity::new(
                issued,
                until,
                kinetra_core::PermitUseLimit::new(3).expect("uses"),
            )
            .expect("permit");
            let config = kinetra_runtime::MotionAdmissionConfig::new(
                time(20),
                permit,
                kinetra_core::OrphanBehavior::ControlledStop,
                kinetra_runtime::SessionLease::new(SESSION, time(20), time(60))
                    .expect("subset control lease"),
            );
            let error = fixture
                .service
                .begin_world_owner_with_control_lease(
                    fixture.request.invocation_id(),
                    &mut fixture.owner,
                    fixture.authority,
                    &fixture.snapshot,
                    config,
                    current,
                )
                .expect_err("semantic session remains authoritative");
            match error {
                AgentServiceError::Adapter(crate::AgentAdapterError::Owner(
                    kinetra_runtime::MotionExecutionError::AgentAdmission(reason),
                )) => {
                    assert!(
                        matches!(
                            reason,
                            kinetra_runtime::AgentSessionError::SessionRevoked { .. }
                        ) == revoked
                    );
                    assert!(
                        matches!(
                            reason,
                            kinetra_runtime::AgentSessionError::SessionExpired { .. }
                        ) != revoked
                    );
                }
                other => panic!("original semantic rejection required: {other}"),
            }
            assert_eq!(fixture.owner.events().count(), 0);
        }
    }

    #[test]
    fn pending_world_read_retains_original_request_without_claiming_execution() {
        let mut fixture = world_service_fixture();
        accept_world_frame(&mut fixture);
        let original = fixture
            .service
            .pending_world_request(fixture.request.invocation_id(), time(20))
            .expect("pending request");
        assert_eq!(
            original,
            fixture
                .service
                .pending_world_request(fixture.request.invocation_id(), time(21))
                .expect("still pending")
        );
        let proposal = original.proposal();
        let AgentInvocationArguments::WorldMoveTo(selection) = fixture.request.arguments() else {
            panic!("World request");
        };
        assert_eq!(proposal.intent().selection(), selection);
        assert_eq!(proposal.invoked_at(), fixture.request.requested_at());
        assert_eq!(proposal.deadline(), fixture.request.deadline());
        assert_eq!(
            proposal.execution_id(),
            kinetra_core::ExecutionId::from_u128(1)
        );
        assert_eq!(fixture.owner.events().count(), 0);
        let current = kinetra_runtime::WorldMotionProjection::from_catalog(
            &fixture.catalog,
            selection.record().entity_id(),
        );
        fixture
            .service
            .begin_world_owner(
                fixture.request.invocation_id(),
                &mut fixture.owner,
                fixture.authority,
                &fixture.snapshot,
                fixture.config,
                current,
            )
            .expect("one trusted owner");
        assert!(matches!(
            fixture
                .service
                .pending_world_request(fixture.request.invocation_id(), time(21)),
            Err(AgentServiceError::Adapter(
                crate::AgentAdapterError::Session(kinetra_runtime::AgentSessionError::Edge(
                    kinetra_runtime::AgentEdgeError::RequestNotPending
                ))
            ))
        ));
    }

    #[test]
    fn backdated_world_owner_is_refused_before_recording_and_preserves_pending_retry() {
        let mut fixture = world_service_fixture();
        accept_world_frame(&mut fixture);
        let current = kinetra_runtime::WorldMotionProjection::from_catalog(
            &fixture.catalog,
            kinetra_core::WorldEntityId::from_u128(80),
        );
        let backdated = kinetra_runtime::MotionAdmissionConfig::new(
            time(9),
            kinetra_core::PermitValidity::new(
                time(9),
                time(90),
                kinetra_core::PermitUseLimit::new(3).expect("uses"),
            )
            .expect("permit"),
            kinetra_core::OrphanBehavior::ControlledStop,
            fixture.config.lease(),
        );
        assert!(matches!(
            fixture.service.begin_world_owner(
                fixture.request.invocation_id(),
                &mut fixture.owner,
                fixture.authority,
                &fixture.snapshot,
                backdated,
                current
            ),
            Err(AgentServiceError::Adapter(crate::AgentAdapterError::Owner(
                kinetra_runtime::MotionExecutionError::AgentAdmission(
                    kinetra_runtime::AgentSessionError::InvalidInvocationTime(_)
                )
            )))
        ));
        assert_eq!(fixture.owner.events().count(), 0);
        assert!(matches!(
            fixture
                .service
                .pending_world_request(fixture.request.invocation_id(), time(9)),
            Err(AgentServiceError::Adapter(
                crate::AgentAdapterError::Session(
                    kinetra_runtime::AgentSessionError::InvalidInvocationTime(_)
                )
            ))
        ));
        let original = fixture
            .service
            .pending_world_request(fixture.request.invocation_id(), time(20))
            .expect("pending survives refusal");
        assert_eq!(
            original.proposal().invoked_at(),
            fixture.request.requested_at()
        );
        assert!(matches!(
            fixture.service.begin_world_owner(
                fixture.request.invocation_id(),
                &mut fixture.owner,
                fixture.authority,
                &fixture.snapshot,
                fixture.config,
                current
            ),
            Ok(kinetra_runtime::MotionStepOutcome::Advanced(()))
        ));
    }

    #[test]
    fn world_agent_service_disconnect_after_frame_acceptance_prevents_owner_start() {
        let mut fixture = world_service_fixture();
        accept_world_frame(&mut fixture);
        fixture
            .service
            .disconnect(time(25))
            .expect("session revocation");
        assert!(matches!(
            fixture
                .service
                .pending_world_request(fixture.request.invocation_id(), time(25)),
            Err(AgentServiceError::Adapter(
                crate::AgentAdapterError::Session(
                    kinetra_runtime::AgentSessionError::SessionRevoked { .. }
                )
            ))
        ));

        let current = kinetra_runtime::WorldMotionProjection::from_catalog(
            &fixture.catalog,
            kinetra_core::WorldEntityId::from_u128(80),
        );
        assert!(matches!(
            fixture.service.begin_world_owner(
                fixture.request.invocation_id(),
                &mut fixture.owner,
                fixture.authority,
                &fixture.snapshot,
                fixture.config,
                current
            ),
            Err(AgentServiceError::Adapter(crate::AgentAdapterError::Owner(
                kinetra_runtime::MotionExecutionError::AgentAdmission(
                    kinetra_runtime::AgentSessionError::SessionRevoked { .. }
                )
            )))
        ));
        assert_eq!(fixture.owner.events().count(), 0);
    }
}
