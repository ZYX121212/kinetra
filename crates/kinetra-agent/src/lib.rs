//! Capability-limited adapter between the versioned Agent protocol and the
//! trusted local semantic runtime.
//!
//! This crate is an adapter boundary. Authentication, encryption, and socket
//! ownership remain the transport's responsibility; this layer only validates
//! already-decoded protocol values and invokes the session-bound runtime.

use std::{error::Error, fmt};

mod frame;
mod ingress;
mod replay;
mod service;
mod state;
mod state_service;
mod state_wire;
mod task;
pub use task::{
    AgentContextMemoryConflict, AgentContextMemoryInput, AgentContextMemoryReadView,
    AgentContextMemoryRecord, AgentContextMemoryRecordError, AgentContextProfile,
    AgentContextQueries, AgentContextQueryError, AgentContextRead, AgentContextReadAdmission,
    AgentContextResult, AgentContextViews, AgentContextWireRead, AgentMemoryAvailability,
    AgentMemoryEpisodeError, AgentMemoryEpisodeReader, AgentMemoryKnowledgeError,
    AgentMemoryKnowledgeReader, AgentMemoryQueries, AgentMemoryQueryError, AgentMemoryRead,
    AgentMemoryReadAdmission, AgentMemoryResult, AgentMemorySnapshot, AgentMemoryTaskError,
    AgentMemoryTaskReader, AgentMemoryUnavailable, AgentMemoryView, AgentMemoryWireRead,
    AgentMemoryWorldEpisodeReader, AgentTaskBinding, AgentTaskBindingError, MemoryEpisodeBinding,
    MemoryEpisodeProjection, MemoryKnowledgeError, MemoryKnowledgeProjection, MemoryTaskError,
    MemoryTaskProjection, MemoryWorldEpisodeBinding,
};

pub use frame::{
    AgentFrame, AgentFrameEnvelope, AgentFrameError, AgentFrameReader, AgentFrameWriter,
    MAX_VISUAL_OUTPUT_RECORDS, VisualDeploymentExpectation, VisualDeploymentReplayError,
    VisualEpisodeOutputBinding, VisualEpisodeOutputSet, VisualEpisodeReadError,
    VisualEpisodeReader, VisualEpisodeReplayProfile, VisualEpisodeTrust, VisualEpisodeTrustError,
    VisualOutputRecorder, VisualOutputRecordingError,
};
pub use ingress::{AgentIngressError, AgentIngressGuard};
pub use replay::{AgentNonceReplayTable, NonceReplayError};
pub use service::{AgentServiceError, AgentServiceResponse, LocalAgentService};
pub use state::{
    AgentGripperState, AgentRobotKinematics, AgentState, AgentStateError, AgentStateQuery,
    AgentStateReadError, AgentStateRequest, AgentStateResponse, AgentStateSource, AgentWorldScene,
    AgentWorldSelectionError, MAX_AGENT_WORLD_ENTITIES, RuntimeStateSource,
    RuntimeStateSourceError,
};
pub use state_service::{AgentStateRejected, AgentStateServiceError};
pub use state_wire::{
    AgentStateWireError, decode_agent_state_rejected, decode_agent_state_request,
    decode_agent_state_response, encode_agent_state_rejected, encode_agent_state_request,
    encode_agent_state_response,
};

use kinetra_core::{
    CapabilityEvidence, CapabilityId, InvocationId, SkillDescriptor, SkillId, Timestamp,
};
use kinetra_protocol::{
    AgentInvocationAccepted, AgentInvocationArguments, AgentInvocationProgress,
    AgentInvocationReceipt, AgentInvocationRequest, AgentProtocolError, AgentRejectionCode,
    AgentSessionHeartbeat,
};
use kinetra_runtime::{
    AgentCapabilitySnapshot, AgentEdgeError, AgentInvocationHandle, AgentInvocationStatus,
    AgentSession, AgentSessionError, AgentSessionRevocation, GripperSkillInvocation,
    MotionSkillInvocation, WorldMotionProfile, WorldMotionSkillInvocation,
};

use crate::state::read_from_session;

/// Initial finite route-table capacity used by examples and small adapters.
pub const DEFAULT_SKILL_ROUTE_CAPACITY: usize = 16;

/// Semantic invocation family selected by a trusted route registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillRouteKind {
    /// Motion/base invocation family.
    Motion,
    /// Navigation bound to a complete World selection.
    WorldMotion,
    /// Gripper invocation family.
    Gripper,
}

impl SkillRouteKind {
    fn from_arguments(arguments: AgentInvocationArguments) -> Self {
        match arguments {
            AgentInvocationArguments::MotionMoveTo(_) => Self::Motion,
            AgentInvocationArguments::WorldMoveTo(_) => Self::WorldMotion,
            AgentInvocationArguments::Gripper(_) => Self::Gripper,
        }
    }
}

/// Explicit binding between one public skill identity and its typed family.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillRoute {
    skill_id: SkillId,
    kind: SkillRouteKind,
    world_profile: Option<WorldMotionProfile>,
}

/// Errors raised while constructing the finite trusted route table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteTableError {
    /// Capacity must be non-zero.
    ZeroCapacity,
    /// A skill route may only be registered once.
    DuplicateSkill(SkillId),
    /// No free route slot remains.
    CapacityExhausted,
    /// World routes require a profile supplied by trusted configuration.
    WorldProfileRequired(SkillId),
}

impl fmt::Display for RouteTableError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorldProfileRequired(skill) => {
                write!(formatter, "World route {skill} requires a trusted profile")
            }
            Self::ZeroCapacity => formatter.write_str("agent route capacity must be non-zero"),
            Self::DuplicateSkill(skill_id) => {
                write!(formatter, "route for skill {skill_id} exists")
            }
            Self::CapacityExhausted => formatter.write_str("agent route table is full"),
        }
    }
}

impl Error for RouteTableError {}

impl SkillRoute {
    /// Creates a route that must be registered by trusted configuration.
    #[must_use]
    pub const fn new(skill_id: SkillId, kind: SkillRouteKind) -> Self {
        Self {
            skill_id,
            kind,
            world_profile: None,
        }
    }

    /// Creates a World route with immutable trusted frame/confidence limits.
    /// The public invocation carries a selection only, never this profile.
    #[must_use]
    pub const fn world_motion(skill_id: SkillId, profile: WorldMotionProfile) -> Self {
        Self {
            skill_id,
            kind: SkillRouteKind::WorldMotion,
            world_profile: Some(profile),
        }
    }

    /// Returns the routed skill identity.
    #[must_use]
    pub const fn skill_id(self) -> SkillId {
        self.skill_id
    }

    /// Returns the typed invocation family.
    #[must_use]
    pub const fn kind(self) -> SkillRouteKind {
        self.kind
    }
}

/// Fixed-capacity trusted route table; it never grows on an Agent request.
#[derive(Debug)]
pub struct SkillRouteTable {
    slots: Box<[Option<SkillRoute>]>,
    len: usize,
}

impl SkillRouteTable {
    /// Allocates a route table with a fixed non-zero capacity.
    ///
    /// # Errors
    ///
    /// Returns [`RouteTableError::ZeroCapacity`] for zero capacity.
    pub fn new(capacity: usize) -> Result<Self, RouteTableError> {
        if capacity == 0 {
            return Err(RouteTableError::ZeroCapacity);
        }
        Ok(Self {
            slots: (0..capacity).map(|_| None).collect(),
            len: 0,
        })
    }

    /// Registers one route without replacing an existing binding.
    ///
    /// # Errors
    ///
    /// Returns a duplicate or capacity error without mutating the table.
    pub fn register(&mut self, route: SkillRoute) -> Result<(), RouteTableError> {
        if route.kind() == SkillRouteKind::WorldMotion && route.world_profile.is_none() {
            return Err(RouteTableError::WorldProfileRequired(route.skill_id()));
        }
        if self
            .slots
            .iter()
            .flatten()
            .any(|current| current.skill_id() == route.skill_id())
        {
            return Err(RouteTableError::DuplicateSkill(route.skill_id()));
        }
        let slot = self
            .slots
            .iter_mut()
            .find(|entry| entry.is_none())
            .ok_or(RouteTableError::CapacityExhausted)?;
        *slot = Some(route);
        self.len += 1;
        Ok(())
    }

    /// Looks up a route without allocation.
    #[must_use]
    pub fn get(&self, skill_id: SkillId) -> Option<SkillRoute> {
        self.slots
            .iter()
            .flatten()
            .copied()
            .find(|route| route.skill_id() == skill_id)
    }

    /// Returns the number of registered routes.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns whether no routes are registered.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Supplies fresh local capability evidence to the Agent adapter.
pub trait CapabilityEvidenceSource {
    /// Error returned when local evidence cannot be produced.
    type Error: Error + Send + Sync + 'static;

    /// Returns evidence evaluated at the request's invocation time.
    ///
    /// # Errors
    ///
    /// Implementations return their typed local evidence-source error when a
    /// fresh capability snapshot cannot be produced.
    fn evidence(
        &mut self,
        capability_id: CapabilityId,
        evaluated_at: Timestamp,
    ) -> Result<CapabilityEvidence, Self::Error>;
}

/// Public update returned by a local adapter poll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentUpdate {
    /// The invocation is admitted but no progress snapshot has been published.
    Pending(InvocationId),
    /// A bounded public progress projection.
    Progress(AgentInvocationProgress),
    /// A bounded public terminal receipt projection.
    Receipt(AgentInvocationReceipt),
}

/// Local adapter that binds decoded Agent requests to a capability-limited
/// [`AgentSession`].
#[derive(Debug)]
pub struct LocalAgentAdapter<E> {
    evidence: E,
    routes: SkillRouteTable,
    session: AgentSession,
}

impl<E> LocalAgentAdapter<E> {
    /// Creates an adapter around an already authenticated session.
    #[must_use]
    pub const fn new(session: AgentSession, evidence: E, routes: SkillRouteTable) -> Self {
        Self {
            evidence,
            routes,
            session,
        }
    }

    /// Returns the session's immutable public capability projection.
    #[must_use]
    pub fn capabilities(&self) -> AgentCapabilitySnapshot {
        self.session.capabilities()
    }

    /// Returns the bound session identity.
    #[must_use]
    pub const fn session_id(&self) -> kinetra_core::SessionId {
        self.session.session_id()
    }

    /// Reads a bounded semantic state projection without exposing a state
    /// writer, device, actuator, permit, or execution handle.
    ///
    /// The requested instant must remain inside the session's half-open lease.
    /// The source is called synchronously only for a local, already-retained
    /// read model; it must not wait for a future observation or external I/O.
    ///
    /// # Errors
    ///
    /// Returns [`AgentStateReadError`] when session identity, lease, source,
    /// or projection validation fails.
    pub fn read_state<S>(
        &self,
        request: AgentStateRequest,
        source: &mut S,
    ) -> Result<AgentStateResponse, AgentStateReadError<S::Error>>
    where
        S: AgentStateSource,
    {
        read_from_session(&self.session, request, source)
    }

    /// Handles a validated heartbeat without entering the control path.
    ///
    /// # Errors
    ///
    /// Returns [`AgentAdapterError`] when the heartbeat belongs to another
    /// session or fails lease validation.
    pub fn heartbeat(
        &mut self,
        heartbeat: AgentSessionHeartbeat,
    ) -> Result<(), AgentAdapterError<E::Error>>
    where
        E: CapabilityEvidenceSource,
    {
        if heartbeat.session_id() != self.session_id() {
            return Err(AgentAdapterError::SessionMismatch {
                expected: self.session_id(),
                actual: heartbeat.session_id(),
            });
        }
        self.session
            .renew(heartbeat.received_at(), heartbeat.valid_until())
            .map_err(AgentAdapterError::Session)
    }

    /// Revokes the session and returns bounded evidence for trusted
    /// cancellation or fallback handling.
    ///
    /// This method only closes semantic admission. It does not fabricate a
    /// physical success/failure receipt and does not synchronously operate a
    /// device; the trusted execution owner must consume the returned handles.
    ///
    /// # Errors
    ///
    /// Returns the retained revocation conflict or invalid-time error.
    pub fn disconnect(
        &mut self,
        detected_at: Timestamp,
    ) -> Result<AgentSessionRevocation, AgentAdapterError<E::Error>>
    where
        E: CapabilityEvidenceSource,
    {
        self.session
            .revoke(detected_at)
            .map_err(AgentAdapterError::Session)
    }

    /// Converts one typed Agent request into a trusted semantic invocation.
    ///
    /// The route and skill descriptor must agree on the invocation family, and
    /// the current MVP requires exactly one declared capability so all evidence
    /// is checked before authority allocation.
    ///
    /// # Errors
    ///
    /// Returns [`AgentAdapterError`] for route, capability, lease, or runtime
    /// admission failures.
    pub fn invoke(
        &mut self,
        request: AgentInvocationRequest,
    ) -> Result<AgentInvocationAccepted, AgentAdapterError<E::Error>>
    where
        E: CapabilityEvidenceSource,
    {
        if request.session_id() != self.session_id() {
            return Err(AgentAdapterError::SessionMismatch {
                expected: self.session_id(),
                actual: request.session_id(),
            });
        }
        let route = self
            .routes
            .get(request.skill_id())
            .ok_or(AgentAdapterError::MissingRoute(request.skill_id()))?;
        let argument_kind = SkillRouteKind::from_arguments(request.arguments());
        if route.kind() != argument_kind {
            return Err(AgentAdapterError::RouteKindMismatch {
                skill_id: request.skill_id(),
                expected: route.kind(),
                actual: argument_kind,
            });
        }
        let capabilities = self.session.capabilities();
        let descriptor = capabilities
            .skills()
            .iter()
            .find(|descriptor| descriptor.skill_id() == request.skill_id())
            .ok_or(AgentAdapterError::UnknownSkill(request.skill_id()))?;
        let capability_id = sole_capability(descriptor)?;
        let evidence = self
            .evidence
            .evidence(capability_id, request.requested_at())
            .map_err(AgentAdapterError::Evidence)?;
        let handle = match request.arguments() {
            AgentInvocationArguments::MotionMoveTo(pose) => self
                .session
                .invoke_motion(
                    request.invocation_id(),
                    request.skill_id(),
                    request.revision(),
                    capability_id,
                    MotionSkillInvocation::move_to(pose),
                    evidence,
                    request.requested_at(),
                    request.deadline(),
                )
                .map_err(AgentAdapterError::Session)?,
            AgentInvocationArguments::WorldMoveTo(selection) => self
                .session
                .invoke_world_motion(
                    request.invocation_id(),
                    request.skill_id(),
                    request.revision(),
                    capability_id,
                    WorldMotionSkillInvocation::new(selection),
                    route
                        .world_profile
                        .ok_or(AgentAdapterError::MissingWorldProfile(request.skill_id()))?,
                    evidence,
                    request.requested_at(),
                    request.deadline(),
                )
                .map_err(AgentAdapterError::Session)?,
            AgentInvocationArguments::Gripper(intent) => self
                .session
                .invoke_gripper(
                    request.invocation_id(),
                    request.skill_id(),
                    request.revision(),
                    capability_id,
                    gripper_invocation(intent),
                    evidence,
                    request.requested_at(),
                    request.deadline(),
                )
                .map_err(AgentAdapterError::Session)?,
        };
        let execution_id = match self
            .session
            .read_invocation(handle)
            .map_err(AgentAdapterError::Session)?
        {
            AgentInvocationStatus::Pending { execution_id, .. } => execution_id,
            AgentInvocationStatus::Progress(_) | AgentInvocationStatus::Terminal(_) => {
                return Err(AgentAdapterError::UnexpectedAdmissionState);
            }
        };
        AgentInvocationAccepted::new(
            self.session_id(),
            request.invocation_id(),
            execution_id,
            request.requested_at(),
        )
        .map_err(AgentAdapterError::Protocol)
    }

    /// Reads one original pending World request for the trusted execution adapter.
    /// This does not claim or actuate; `begin_world_owner` must still be used.
    /// The supplied owner instant is checked against original request/session time;
    /// accepted World/calibration must independently be rechecked by the owner.
    /// # Errors
    /// Returns typed session/request/time errors without changing the invocation.
    pub fn pending_world_request(
        &self,
        invocation_id: InvocationId,
        at: Timestamp,
    ) -> Result<kinetra_runtime::WorldMotionSkillRequest, AgentAdapterError<E::Error>>
    where
        E: CapabilityEvidenceSource,
    {
        self.session
            .pending_world_request(
                AgentInvocationHandle::new(invocation_id, self.session_id()),
                at,
            )
            .map_err(AgentAdapterError::Session)
    }

    /// Hands one retained World invocation to the trusted execution owner.
    ///
    /// The caller supplies commissioned authority/state/limits outside the Agent
    /// frame. This does not store or return a device handle, call an actuator or
    /// reinterpret selection arguments as coordinates. The runtime checks the
    /// accepted session lease and claims the request once after recording.
    /// # Errors
    /// Returns typed owner admission errors for invalid handles, session state,
    /// request family, lease, World evidence or existing safety rules.
    pub fn begin_world_owner(
        &mut self,
        invocation_id: InvocationId,
        owner: &mut kinetra_runtime::WorldMotionExecutionOrchestrator,
        authority: kinetra_core::AuthorityDecision,
        snapshot: &kinetra_core::StateSnapshot<kinetra_core::PlanarPose>,
        config: kinetra_runtime::MotionAdmissionConfig,
        current: kinetra_runtime::WorldMotionProjection,
    ) -> Result<kinetra_runtime::MotionStepOutcome<()>, AgentAdapterError<E::Error>>
    where
        E: CapabilityEvidenceSource,
    {
        let handle = AgentInvocationHandle::new(invocation_id, self.session_id());
        owner
            .begin_agent(
                &mut self.session,
                handle,
                authority,
                snapshot,
                config,
                current,
            )
            .map_err(AgentAdapterError::Owner)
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
    ) -> Result<kinetra_runtime::MotionStepOutcome<()>, AgentAdapterError<E::Error>>
    where
        E: CapabilityEvidenceSource,
    {
        let handle = AgentInvocationHandle::new(invocation_id, self.session_id());
        owner
            .begin_agent_with_control_lease(
                &mut self.session,
                handle,
                authority,
                snapshot,
                config,
                current,
            )
            .map_err(AgentAdapterError::Owner)
    }

    /// Reads one invocation ID and projects it to an Agent-safe update.
    ///
    /// # Errors
    ///
    /// Returns [`AgentAdapterError`] when the invocation is unknown or a public
    /// projection fails identity validation.
    pub fn read(
        &self,
        invocation_id: InvocationId,
    ) -> Result<AgentUpdate, AgentAdapterError<E::Error>>
    where
        E: CapabilityEvidenceSource,
    {
        let handle = AgentInvocationHandle::new(invocation_id, self.session_id());
        match self
            .session
            .read_invocation(handle)
            .map_err(AgentAdapterError::Session)?
        {
            AgentInvocationStatus::Pending { .. } => Ok(AgentUpdate::Pending(invocation_id)),
            AgentInvocationStatus::Progress(progress) => Ok(AgentUpdate::Progress(
                AgentInvocationProgress::from_runtime(self.session_id(), progress)
                    .map_err(AgentAdapterError::Protocol)?,
            )),
            AgentInvocationStatus::Terminal(receipt) => Ok(AgentUpdate::Receipt(
                AgentInvocationReceipt::from_runtime(self.session_id(), &receipt)
                    .map_err(AgentAdapterError::Protocol)?,
            )),
        }
    }

    /// For the trusted execution adapter, publishes runtime progress.
    ///
    /// # Errors
    ///
    /// Returns the session's identity, ordering, or terminal-state error.
    pub fn publish_progress(
        &mut self,
        invocation_id: InvocationId,
        progress: kinetra_core::SkillRunProgress,
    ) -> Result<(), AgentAdapterError<E::Error>>
    where
        E: CapabilityEvidenceSource,
    {
        self.session
            .publish_progress(
                AgentInvocationHandle::new(invocation_id, self.session_id()),
                progress,
            )
            .map_err(AgentAdapterError::Session)
    }

    /// For the trusted execution adapter, settles a matching runtime receipt.
    ///
    /// # Errors
    ///
    /// Returns the session's identity or receipt validation error.
    pub fn settle(
        &mut self,
        invocation_id: InvocationId,
        receipt: kinetra_core::SkillRunReceipt,
    ) -> Result<(), AgentAdapterError<E::Error>>
    where
        E: CapabilityEvidenceSource,
    {
        self.session
            .settle(
                AgentInvocationHandle::new(invocation_id, self.session_id()),
                receipt,
            )
            .map_err(AgentAdapterError::Session)
    }
}

fn sole_capability<E>(descriptor: &SkillDescriptor) -> Result<CapabilityId, AgentAdapterError<E>> {
    match descriptor.required_capabilities() {
        [capability_id] => Ok(*capability_id),
        required => Err(AgentAdapterError::AmbiguousCapabilityScope {
            skill_id: descriptor.skill_id(),
            required: required.len(),
        }),
    }
}

fn gripper_invocation(intent: kinetra_core::GripperIntent) -> GripperSkillInvocation {
    match intent {
        kinetra_core::GripperIntent::Open => GripperSkillInvocation::Open,
        kinetra_core::GripperIntent::CloseToWidth { width } => {
            GripperSkillInvocation::CloseToWidth { width }
        }
        kinetra_core::GripperIntent::Hold { force } => GripperSkillInvocation::Hold { force },
    }
}

/// Errors raised by the local Agent adapter.
#[derive(Debug)]
pub enum AgentAdapterError<E> {
    /// The decoded protocol value failed strict conversion.
    Protocol(AgentProtocolError),
    /// The bound session rejected the operation.
    Session(AgentSessionError),
    /// Trusted owner admission failed; this is not a semantic peer rejection.
    Owner(kinetra_runtime::MotionExecutionError),
    /// The evidence source could not provide local evidence.
    Evidence(E),
    /// The session identity did not match the request.
    SessionMismatch {
        /// Identity bound by the adapter.
        expected: kinetra_core::SessionId,
        /// Identity supplied by the caller.
        actual: kinetra_core::SessionId,
    },
    /// No trusted route exists for the skill.
    MissingRoute(SkillId),
    /// Trusted configuration did not supply a World profile.
    MissingWorldProfile(SkillId),
    /// The route and typed arguments select different invocation families.
    RouteKindMismatch {
        /// Skill identity being invoked.
        skill_id: SkillId,
        /// Trusted route family.
        expected: SkillRouteKind,
        /// Wire argument family.
        actual: SkillRouteKind,
    },
    /// The session's public snapshot does not contain the requested skill.
    UnknownSkill(SkillId),
    /// The current single-evidence facade cannot admit this skill safely.
    AmbiguousCapabilityScope {
        /// Skill whose requirements are ambiguous.
        skill_id: SkillId,
        /// Number of declared requirements.
        required: usize,
    },
    /// The runtime returned a state other than pending directly after invoke.
    UnexpectedAdmissionState,
}

impl<E> AgentAdapterError<E> {
    /// Returns a public rejection code for deterministic admission failures.
    ///
    /// Evidence-source and unexpected internal failures intentionally return
    /// `None`; callers must keep those as local errors rather than emitting a
    /// misleading peer-visible admission result.
    pub(crate) fn rejection_code(&self) -> Option<AgentRejectionCode> {
        if matches!(
            self,
            Self::Session(AgentSessionError::Edge(AgentEdgeError::Busy))
        ) {
            return Some(AgentRejectionCode::Busy);
        }
        match self {
            Self::Protocol(_)
            | Self::MissingRoute(_)
            | Self::RouteKindMismatch { .. }
            | Self::UnknownSkill(_)
            | Self::AmbiguousCapabilityScope { .. }
            | Self::Session(
                AgentSessionError::Edge(_) | AgentSessionError::InvalidInvocationTime(_),
            ) => Some(AgentRejectionCode::Invalid),
            Self::Session(
                AgentSessionError::SessionExpired { .. }
                | AgentSessionError::DeadlineBeyondLease { .. },
            ) => Some(AgentRejectionCode::Expired),
            Self::Session(AgentSessionError::Lease(error)) => match error {
                kinetra_runtime::SessionLeaseError::AlreadyExpired { .. } => {
                    Some(AgentRejectionCode::Expired)
                }
                _ => Some(AgentRejectionCode::Invalid),
            },
            Self::Session(AgentSessionError::SessionRevoked { .. }) => {
                Some(AgentRejectionCode::Unauthorized)
            }
            Self::Session(
                AgentSessionError::InvalidRevocationTime(_)
                | AgentSessionError::RevocationConflict { .. },
            )
            | Self::Evidence(_)
            | Self::UnexpectedAdmissionState
            | Self::MissingWorldProfile(_)
            | Self::SessionMismatch { .. }
            | Self::Owner(_) => None,
        }
    }
}

impl<E: fmt::Display> fmt::Display for AgentAdapterError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protocol(error) => write!(formatter, "agent protocol error: {error}"),
            Self::Session(error) => write!(formatter, "agent session error: {error}"),
            Self::Owner(error) => write!(formatter, "World execution admission failed: {error}"),
            Self::Evidence(error) => write!(formatter, "capability evidence error: {error}"),
            Self::SessionMismatch { expected, actual } => {
                write!(
                    formatter,
                    "session mismatch: expected {expected}, got {actual}"
                )
            }
            Self::MissingWorldProfile(skill_id) => {
                write!(formatter, "World route {skill_id} has no profile")
            }
            Self::MissingRoute(skill_id) => write!(formatter, "no route for skill {skill_id}"),
            Self::RouteKindMismatch {
                skill_id,
                expected,
                actual,
            } => write!(
                formatter,
                "skill {skill_id} route kind {expected:?} disagrees with arguments {actual:?}"
            ),
            Self::UnknownSkill(skill_id) => write!(formatter, "skill {skill_id} is unknown"),
            Self::AmbiguousCapabilityScope { skill_id, required } => write!(
                formatter,
                "skill {skill_id} declares {required} capabilities and needs an evidence set"
            ),
            Self::UnexpectedAdmissionState => {
                formatter.write_str("runtime did not return pending admission state")
            }
        }
    }
}

impl<E: Error + 'static> Error for AgentAdapterError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Protocol(error) => Some(error),
            Self::Session(error) => Some(error),
            Self::Owner(error) => Some(error),
            Self::Evidence(error) => Some(error),
            Self::SessionMismatch { .. }
            | Self::MissingRoute(_)
            | Self::RouteKindMismatch { .. }
            | Self::UnknownSkill(_)
            | Self::AmbiguousCapabilityScope { .. }
            | Self::UnexpectedAdmissionState
            | Self::MissingWorldProfile(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    use kinetra_core::{
        CancellationSupport, CapabilityDescriptor, ClockDomain, ConfigurationRevision,
        CorrelationId, DeviceId, ExecutionId, FrameId, Health, HealthStatus, LifecycleState,
        OperatingMode, PlanStepCount, PlanarPose, PrincipalId, SessionId, SkillProgressVersion,
        SkillRequirementLimit, SkillRevision, SkillRunOutcome, SkillRunPhase, SkillRunProgress,
        SkillRunReceipt, StateFieldId, StateSnapshot, StateSourceId, StateVersion, Timestamp,
        WorldSceneRevision,
    };
    use kinetra_protocol::{
        AgentInvocationArguments, AgentInvocationRequest, decode_agent_invocation,
        encode_agent_invocation,
    };
    use kinetra_runtime::{
        AgentEdge, CapabilityRegistry, RegistryCapacity, SessionLease, SkillRegistry,
    };

    const CAPABILITY: CapabilityId = CapabilityId::from_u128(10);
    const DEVICE: DeviceId = DeviceId::from_u128(11);
    const SKILL: SkillId = SkillId::from_u128(12);
    const PRINCIPAL: PrincipalId = PrincipalId::from_u128(13);
    const SESSION: SessionId = SessionId::from_u128(14);
    const INVOCATION: InvocationId = InvocationId::from_u128(15);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), nanos)
    }

    fn evidence() -> CapabilityEvidence {
        CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(1)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            time(100),
        )
        .expect("evidence")
    }

    #[derive(Debug)]
    struct StaticEvidence(CapabilityEvidence);

    impl CapabilityEvidenceSource for StaticEvidence {
        type Error = Infallible;

        fn evidence(
            &mut self,
            _capability_id: CapabilityId,
            _evaluated_at: Timestamp,
        ) -> Result<CapabilityEvidence, Self::Error> {
            Ok(self.0)
        }
    }

    fn adapter() -> LocalAgentAdapter<StaticEvidence> {
        let mut capabilities = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
        capabilities
            .register(CapabilityDescriptor::new(
                CAPABILITY,
                DEVICE,
                LifecycleState::Running,
                OperatingMode::Autonomous,
                true,
            ))
            .expect("capability");
        let mut skills = SkillRegistry::new(
            RegistryCapacity::new(1).expect("capacity"),
            SkillRequirementLimit::new(1).expect("limit"),
        );
        skills
            .register(
                SkillDescriptor::new(
                    SKILL,
                    SkillRevision::new(1).expect("revision"),
                    &[CAPABILITY],
                    SkillRequirementLimit::new(1).expect("limit"),
                    CancellationSupport::Supported,
                )
                .expect("skill"),
                &capabilities,
            )
            .expect("skill registration");
        let edge = AgentEdge::new(
            capabilities,
            skills,
            RegistryCapacity::new(1).expect("capacity"),
        )
        .expect("edge");
        let session = AgentSession::new(
            edge,
            PRINCIPAL,
            SessionLease::new(SESSION, time(1), time(100)).expect("lease"),
        );
        let mut routes = SkillRouteTable::new(1).expect("route table");
        routes
            .register(SkillRoute::new(SKILL, SkillRouteKind::Motion))
            .expect("route");
        LocalAgentAdapter::new(session, StaticEvidence(evidence()), routes)
    }

    fn request() -> AgentInvocationRequest {
        AgentInvocationRequest::new(
            SESSION,
            INVOCATION,
            CorrelationId::new(16).expect("correlation"),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            time(10),
            time(90),
            AgentInvocationArguments::MotionMoveTo(
                PlanarPose::new(FrameId::from_u128(17), 1.0, 0.0, 0.0).expect("pose"),
            ),
        )
        .expect("request")
    }

    #[derive(Debug)]
    struct StaticState;

    impl AgentStateSource for StaticState {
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
                AgentStateQuery::RobotKinematics => {
                    let pose = StateSnapshot::with_ttl(
                        PlanarPose::new(FrameId::from_u128(17), 0.0, 0.0, 0.0).expect("pose"),
                        StateVersion::new(1),
                        StateSourceId::from_u128(2),
                        time(10),
                        std::time::Duration::from_nanos(100),
                    )
                    .expect("pose snapshot");
                    let velocity = StateSnapshot::with_ttl(
                        kinetra_core::PlanarVelocity::stationary(FrameId::from_u128(17)),
                        StateVersion::new(1),
                        StateSourceId::from_u128(2),
                        time(10),
                        std::time::Duration::from_nanos(100),
                    )
                    .expect("velocity snapshot");
                    AgentState::RobotKinematics(Box::new(
                        AgentRobotKinematics::new(
                            StateFieldId::from_u128(3),
                            pose,
                            StateFieldId::from_u128(4),
                            velocity,
                            at,
                        )
                        .expect("kinematics"),
                    ))
                }
                AgentStateQuery::GripperState => unreachable!("test state source has no gripper"),
            })
        }
    }

    #[test]
    fn local_adapter_reads_state_without_exposing_runtime_handles() {
        let adapter = adapter();
        let request = AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(20))
            .expect("state request");
        let response = adapter
            .read_state(request, &mut StaticState)
            .expect("state read");
        assert_eq!(response.session_id(), SESSION);
        assert_eq!(response.query(), AgentStateQuery::WorldScene);
        assert_eq!(response.at(), time(20));
        assert!(
            matches!(response.state(), AgentState::WorldScene(scene) if scene.entities().is_empty())
        );
    }

    #[test]
    fn local_adapter_bridges_wire_request_and_projects_runtime_updates() {
        let mut adapter = adapter();
        let request =
            decode_agent_invocation(encode_agent_invocation(request())).expect("wire request");
        let accepted = adapter.invoke(request).expect("invocation");
        assert_eq!(accepted.session_id(), SESSION);
        assert_eq!(accepted.invocation_id(), INVOCATION);
        assert_eq!(accepted.execution_id(), ExecutionId::from_u128(1));
        assert_eq!(
            adapter.read(INVOCATION).expect("pending"),
            AgentUpdate::Pending(INVOCATION)
        );

        let progress = SkillRunProgress::new(
            ExecutionId::from_u128(1),
            INVOCATION,
            SkillProgressVersion::INITIAL,
            time(20),
            PlanStepCount::new(1),
            PlanStepCount::new(0),
            None,
            None,
            SkillRunPhase::Ready,
        );
        adapter
            .publish_progress(INVOCATION, progress)
            .expect("progress");
        assert!(matches!(
            adapter.read(INVOCATION).expect("progress read"),
            AgentUpdate::Progress(progress) if progress.phase() == kinetra_protocol::AgentInvocationPhase::Ready
        ));

        let receipt = SkillRunReceipt::new(
            ExecutionId::from_u128(1),
            INVOCATION,
            SkillRunOutcome::Succeeded,
            time(30),
            PlanStepCount::new(1),
            Vec::new().into_boxed_slice(),
        );
        adapter.settle(INVOCATION, receipt).expect("settle");
        assert!(matches!(
            adapter.read(INVOCATION).expect("receipt read"),
            AgentUpdate::Receipt(receipt) if receipt.outcome() == SkillRunOutcome::Succeeded
        ));
    }

    #[test]
    fn local_adapter_rejects_route_kind_and_session_substitution() {
        let mut adapter = adapter();
        let wrong_kind = AgentInvocationRequest::new(
            SESSION,
            INVOCATION,
            CorrelationId::new(16).expect("correlation"),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            time(10),
            time(90),
            AgentInvocationArguments::Gripper(kinetra_core::GripperIntent::Open),
        )
        .expect("request");
        assert!(matches!(
            adapter.invoke(wrong_kind),
            Err(AgentAdapterError::RouteKindMismatch { .. })
        ));
        let wrong_session = AgentInvocationRequest::new(
            SessionId::from_u128(99),
            InvocationId::from_u128(18),
            CorrelationId::new(19).expect("correlation"),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            time(10),
            time(90),
            AgentInvocationArguments::MotionMoveTo(
                PlanarPose::new(FrameId::from_u128(17), 1.0, 0.0, 0.0).expect("pose"),
            ),
        )
        .expect("request");
        assert!(matches!(
            adapter.invoke(wrong_session),
            Err(AgentAdapterError::SessionMismatch { .. })
        ));
    }

    #[test]
    fn route_table_is_fixed_and_rejects_duplicates() {
        assert!(matches!(
            SkillRouteTable::new(0),
            Err(RouteTableError::ZeroCapacity)
        ));
        let mut routes = SkillRouteTable::new(1).expect("routes");
        routes
            .register(SkillRoute::new(SKILL, SkillRouteKind::Motion))
            .expect("route");
        assert_eq!(
            routes.register(SkillRoute::new(SKILL, SkillRouteKind::Gripper)),
            Err(RouteTableError::DuplicateSkill(SKILL))
        );
        assert_eq!(routes.len(), 1);
    }

    #[test]
    fn disconnect_revokes_admission_and_returns_active_invocations() {
        let mut adapter = adapter();
        let accepted = adapter.invoke(request()).expect("invocation");
        let revocation = adapter.disconnect(time(20)).expect("disconnect");
        assert_eq!(revocation.session_id(), SESSION);
        assert_eq!(revocation.revoked_at(), time(20));
        assert_eq!(revocation.active_invocations().len(), 1);
        assert_eq!(
            revocation.active_invocations()[0].invocation_id(),
            accepted.invocation_id()
        );
        assert!(matches!(
            adapter.heartbeat(
                AgentSessionHeartbeat::new(SESSION, time(21), time(120)).expect("heartbeat")
            ),
            Err(AgentAdapterError::Session(
                AgentSessionError::SessionRevoked { .. }
            ))
        ));
        let request = AgentInvocationRequest::new(
            SESSION,
            InvocationId::from_u128(18),
            CorrelationId::new(19).expect("correlation"),
            SKILL,
            SkillRevision::new(1).expect("revision"),
            time(21),
            time(90),
            AgentInvocationArguments::MotionMoveTo(
                PlanarPose::new(FrameId::from_u128(17), 1.0, 0.0, 0.0).expect("pose"),
            ),
        )
        .expect("request");
        assert!(matches!(
            adapter.invoke(request),
            Err(AgentAdapterError::Session(
                AgentSessionError::SessionRevoked { .. }
            ))
        ));

        let progress = SkillRunProgress::new(
            ExecutionId::from_u128(1),
            accepted.invocation_id(),
            SkillProgressVersion::INITIAL,
            time(22),
            PlanStepCount::new(1),
            PlanStepCount::new(0),
            None,
            None,
            SkillRunPhase::Ready,
        );
        adapter
            .publish_progress(accepted.invocation_id(), progress)
            .expect("trusted progress");
        let receipt = SkillRunReceipt::new(
            ExecutionId::from_u128(1),
            accepted.invocation_id(),
            SkillRunOutcome::Cancelled,
            time(23),
            PlanStepCount::new(1),
            Vec::new().into_boxed_slice(),
        );
        adapter
            .settle(accepted.invocation_id(), receipt)
            .expect("trusted settlement");
        assert!(adapter.disconnect(time(20)).is_ok());
    }
    fn world_selection(confidence: f64) -> kinetra_core::WorldEntitySelection {
        use kinetra_core::{
            WorldEntityClass, WorldEntityConfidence, WorldEntityGeometry, WorldEntityId,
            WorldEntityRecord, WorldEntitySelection,
        };
        WorldEntitySelection::new(
            WorldEntityRecord::new(
                WorldEntityId::from_u128(80),
                WorldEntityClass::Landmark,
                WorldEntityGeometry::point(
                    PlanarPose::new(FrameId::from_u128(17), 1.0, 2.0, 0.5).expect("pose"),
                ),
                WorldEntityConfidence::new(confidence).expect("confidence"),
                StateVersion::new(5),
                StateSourceId::from_u128(81),
                time(1),
                time(100),
            )
            .expect("record"),
            WorldSceneRevision::new(7),
        )
    }

    fn world_request(confidence: f64) -> AgentInvocationRequest {
        let original = request();
        AgentInvocationRequest::new(
            original.session_id(),
            original.invocation_id(),
            original.correlation_id(),
            original.skill_id(),
            original.revision(),
            original.requested_at(),
            original.deadline(),
            AgentInvocationArguments::WorldMoveTo(world_selection(confidence)),
        )
        .expect("World request")
    }

    fn world_adapter() -> LocalAgentAdapter<StaticEvidence> {
        let mut adapter = adapter();
        let mut routes = SkillRouteTable::new(1).expect("capacity");
        routes
            .register(SkillRoute::world_motion(
                SKILL,
                WorldMotionProfile::new(
                    FrameId::from_u128(17),
                    kinetra_core::WorldEntityConfidence::new(0.8).expect("confidence"),
                ),
            ))
            .expect("trusted route");
        adapter.routes = routes;
        adapter
    }

    #[test]
    fn world_agent_route_requires_trusted_profile_before_registration() {
        let mut routes = SkillRouteTable::new(1).expect("capacity");
        assert_eq!(
            routes.register(SkillRoute::new(SKILL, SkillRouteKind::WorldMotion)),
            Err(RouteTableError::WorldProfileRequired(SKILL))
        );
        assert_eq!(routes.len(), 0);
        let profile = WorldMotionProfile::new(
            FrameId::from_u128(17),
            kinetra_core::WorldEntityConfidence::new(0.8).expect("confidence"),
        );
        routes
            .register(SkillRoute::world_motion(SKILL, profile))
            .expect("valid registration reuses slot");
        assert_eq!(
            routes.get(SKILL).expect("route").world_profile,
            Some(profile)
        );
    }

    #[test]
    fn world_agent_route_accepts_selection_through_a_bounded_frame() {
        use kinetra_core::{RuntimeGenerationId, RuntimeId};
        use std::io::Cursor;
        let request = world_request(0.9);
        let runtime = RuntimeId::new(21).expect("runtime");
        let generation = RuntimeGenerationId::new(22).expect("generation");
        let mut bytes = Vec::new();
        AgentFrameWriter::new(runtime, generation)
            .write(
                &mut bytes,
                request.correlation_id(),
                &AgentFrame::InvokeSkill(request),
            )
            .expect("frame encoding");
        let envelope = AgentFrameReader::new(runtime, generation)
            .read(&mut Cursor::new(bytes))
            .expect("frame decoding");
        let AgentFrame::InvokeSkill(decoded) = envelope.into_frame() else {
            panic!("invocation frame");
        };
        assert_eq!(decoded, request);
        let mut adapter = world_adapter();
        let accepted = adapter.invoke(decoded).expect("World semantic admission");
        assert_eq!(accepted.execution_id(), ExecutionId::from_u128(1));
        assert_eq!(
            adapter.read(INVOCATION).expect("status"),
            AgentUpdate::Pending(INVOCATION)
        );
    }

    #[test]
    fn world_agent_route_rejects_coordinate_downgrade_and_untrusted_confidence_without_allocating()
    {
        let mut world = world_adapter();
        assert!(matches!(
            world.invoke(request()),
            Err(AgentAdapterError::RouteKindMismatch {
                expected: SkillRouteKind::WorldMotion,
                actual: SkillRouteKind::Motion,
                ..
            })
        ));
        assert!(matches!(
            world.invoke(world_request(0.79)),
            Err(AgentAdapterError::Session(AgentSessionError::Edge(
                AgentEdgeError::WorldSkill(_)
            )))
        ));
        assert_eq!(
            world
                .invoke(world_request(0.9))
                .expect("same slot remains free")
                .execution_id(),
            ExecutionId::from_u128(1)
        );
        let mut coordinate = adapter();
        assert!(matches!(
            coordinate.invoke(world_request(0.9)),
            Err(AgentAdapterError::RouteKindMismatch {
                expected: SkillRouteKind::Motion,
                actual: SkillRouteKind::WorldMotion,
                ..
            })
        ));
    }
    #[test]
    fn world_agent_route_rejects_older_frame_version_without_coordinate_fallback() {
        let request = world_request(0.9);
        let runtime = kinetra_core::RuntimeId::new(21).expect("runtime");
        let generation = kinetra_core::RuntimeGenerationId::new(22).expect("generation");
        let mut bytes = Vec::new();
        AgentFrameWriter::new(runtime, generation)
            .write(
                &mut bytes,
                request.correlation_id(),
                &AgentFrame::InvokeSkill(request),
            )
            .expect("encode");
        bytes[10..12].copy_from_slice(&(kinetra_protocol::PROTOCOL_MINOR - 1).to_le_bytes());
        let result =
            AgentFrameReader::new(runtime, generation).read(&mut std::io::Cursor::new(bytes));
        assert!(matches!(
            result,
            Err(AgentFrameError::Io(kinetra_protocol::FrameIoError::Header(
                kinetra_protocol::HeaderError::ProtocolVersion { .. }
            )))
        ));
    }
}
