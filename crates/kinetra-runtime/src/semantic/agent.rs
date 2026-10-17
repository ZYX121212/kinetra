//! Capability-limited local edge for Agent skill invocations.

use std::{error::Error, fmt};

use kinetra_core::{
    CapabilityAvailabilityError, CapabilityEvidence, CapabilityId, ExecutionId, IntentId,
    IntentProposalError, InvocationId, PrincipalId, SessionId, Skill, SkillContext,
    SkillContextError, SkillDescriptor, SkillId, SkillProgressVersion, SkillRevision,
    SkillRunProgress, SkillRunReceipt, Timestamp,
};

use crate::{
    SessionLease, SessionLeaseError, WorldMotionProfile, WorldMotionSkillBridge,
    WorldMotionSkillBridgeError, WorldMotionSkillError, WorldMotionSkillInvocation,
    WorldMotionSkillRequest, WorldMoveToSkill,
};

use super::{
    AgentCapabilitySnapshot, CapabilityRegistry, GripperSkill, GripperSkillBridge,
    GripperSkillBridgeError, GripperSkillInvocation, GripperSkillRequest, MotionSkillBridge,
    MotionSkillBridgeError, MotionSkillInvocation, MotionSkillRequest, MoveToSkill,
    RegistryCapacity, SkillRegistry,
};

/// Opaque handle returned to an Agent for one admitted semantic invocation.
///
/// The handle contains only invocation/session identity. It is not a device,
/// actuator, permit, resource, or transport handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentInvocationHandle {
    invocation_id: InvocationId,
    session_id: SessionId,
}

/// Immutable evidence emitted when an Agent session is revoked.
///
/// The invocation list is bounded by the edge's preallocated invocation table
/// and contains only nonterminal work that must enter trusted cancellation or
/// fallback handling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSessionRevocation {
    active_invocations: Box<[AgentInvocationHandle]>,
    revoked_at: Timestamp,
    session_id: SessionId,
}

impl AgentSessionRevocation {
    fn new(
        session_id: SessionId,
        revoked_at: Timestamp,
        active_invocations: Box<[AgentInvocationHandle]>,
    ) -> Self {
        Self {
            active_invocations,
            revoked_at,
            session_id,
        }
    }

    /// Returns the revoked session identity.
    #[must_use]
    pub const fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// Returns when revocation became authoritative.
    #[must_use]
    pub const fn revoked_at(&self) -> Timestamp {
        self.revoked_at
    }

    /// Returns bounded nonterminal invocations requiring trusted settlement.
    #[must_use]
    pub fn active_invocations(&self) -> &[AgentInvocationHandle] {
        &self.active_invocations
    }
}

impl AgentInvocationHandle {
    /// Creates a handle for one invocation/session pair.
    #[must_use]
    pub const fn new(invocation_id: InvocationId, session_id: SessionId) -> Self {
        Self {
            invocation_id,
            session_id,
        }
    }

    /// Returns the external invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }

    /// Returns the owning session identity.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }
}

/// Typed semantic request retained by the edge for the trusted runtime.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AgentSkillRequest {
    /// Motion request whose device scope was derived by the bridge.
    Motion(MotionSkillRequest),
    /// Complete World request; selection is retained for independent owner checks.
    WorldMotion(WorldMotionSkillRequest),
    /// Gripper request whose device scope was derived by the bridge.
    Gripper(GripperSkillRequest),
}

impl AgentSkillRequest {
    /// Returns the external invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        match self {
            Self::Motion(request) => request.invocation_id(),
            Self::WorldMotion(request) => request.proposal().invocation_id(),
            Self::Gripper(request) => request.invocation_id(),
        }
    }

    /// Returns the selected skill identity.
    #[must_use]
    pub const fn skill_id(self) -> SkillId {
        match self {
            Self::Motion(request) => request.skill_id(),
            Self::WorldMotion(request) => request.proposal().skill_id(),
            Self::Gripper(request) => request.skill_id(),
        }
    }

    /// Returns the selected immutable skill revision.
    #[must_use]
    pub const fn revision(self) -> SkillRevision {
        match self {
            Self::Motion(request) => request.revision(),
            Self::WorldMotion(request) => request.proposal().revision(),
            Self::Gripper(request) => request.revision(),
        }
    }
}

/// Bounded progress visible through an Agent invocation handle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentInvocationStatus {
    /// The semantic request is admitted and awaits trusted execution updates.
    Pending {
        /// Selected skill identity.
        skill_id: SkillId,
        /// Selected immutable skill revision.
        revision: SkillRevision,
        /// Runtime-derived execution identity.
        execution_id: ExecutionId,
    },
    /// The trusted runtime published the latest causally ordered progress.
    Progress(SkillRunProgress),
    /// The trusted runtime settled the invocation with a bounded receipt.
    Terminal(SkillRunReceipt),
}

#[derive(Debug, Clone)]
struct AgentInvocationRecord {
    execution_id: ExecutionId,
    handle: AgentInvocationHandle,
    owner_admitted_at: Option<Timestamp>,
    // Consumed by the trusted execution adapter after semantic admission.
    #[allow(dead_code)]
    request: AgentSkillRequest,
    status: AgentInvocationStatus,
}

/// Errors at the capability-limited Agent edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentEdgeError {
    /// The bounded invocation table has no free slot.
    Busy,
    /// The invocation identity is already active in this session.
    DuplicateInvocation(AgentInvocationHandle),
    /// No registered skill matches the requested identity.
    UnknownSkill(SkillId),
    /// The requested revision differs from the registered immutable revision.
    SkillRevisionMismatch {
        /// Registered revision.
        expected: SkillRevision,
        /// Revision supplied by the caller.
        actual: SkillRevision,
    },
    /// Capability evaluation failed before semantic admission.
    CapabilityEvaluation(CapabilityAvailabilityError),
    /// The skill declares more than one capability and this single-evidence
    /// Agent API cannot safely bind all of them.
    AmbiguousCapabilityScope {
        /// Skill whose requirements were ambiguous.
        skill_id: SkillId,
        /// Number of declared requirements.
        required: usize,
    },
    /// The requested capability is not the skill's sole declared requirement.
    CapabilityNotDeclared {
        /// Skill being invoked.
        skill_id: SkillId,
        /// Capability supplied by the caller.
        capability_id: CapabilityId,
    },
    /// The typed skill context could not be constructed.
    SkillContext(SkillContextError),
    /// The skill could not produce a typed intent proposal.
    IntentProposal(IntentProposalError),
    /// Motion proposal bridging failed.
    MotionBridge(MotionSkillBridgeError),
    /// World selection, profile or immutable deadline rejected the proposal.
    WorldSkill(WorldMotionSkillError),
    /// World proposal bridging failed without allocating an invocation.
    WorldBridge(WorldMotionSkillBridgeError),
    /// A trusted World owner was handed another semantic request family.
    WorldRequestRequired,
    /// Owner admission cannot start work that already has progress or a receipt.
    RequestNotPending,
    /// Gripper proposal bridging failed.
    GripperBridge(GripperSkillBridgeError),
    /// Runtime-derived identity allocation reached its finite limit.
    IdentityExhausted,
    /// Trusted identity allocation must start at nonzero identities.
    InvalidIdentityStart,
    /// The handle does not identify an active invocation.
    UnknownInvocation(AgentInvocationHandle),
    /// The handle belongs to another session.
    SessionMismatch {
        /// Session carried by the handle.
        expected: SessionId,
        /// Session supplied by the caller.
        actual: SessionId,
    },
    /// The settled receipt does not match the invocation identity.
    ReceiptMismatch,
    /// Progress does not match the invocation identity.
    ProgressMismatch,
    /// Progress version regressed relative to the retained snapshot.
    ProgressRegression {
        /// Last accepted progress version.
        expected_at_least: SkillProgressVersion,
        /// Received progress version.
        actual: SkillProgressVersion,
    },
    /// A duplicate progress version carried different evidence.
    ProgressConflict(SkillProgressVersion),
    /// Invocation is already terminal and cannot be settled again.
    AlreadyTerminal,
    /// Invocation capacity must be non-zero.
    ZeroCapacity,
}

/// Errors raised by the session-bound Agent edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentSessionError {
    /// The underlying semantic edge rejected the invocation or handle.
    Edge(AgentEdgeError),
    /// The session lease could not be checked or renewed.
    Lease(SessionLeaseError),
    /// The invocation was attempted at or after the lease deadline.
    SessionExpired {
        /// Exclusive session deadline.
        valid_until: Timestamp,
        /// Time at which the invocation was attempted.
        attempted_at: Timestamp,
    },
    /// The invocation deadline would outlive the session lease.
    DeadlineBeyondLease {
        /// Exclusive session deadline.
        valid_until: Timestamp,
        /// Requested invocation deadline.
        deadline: Timestamp,
    },
    /// Invocation and deadline timestamps use incompatible time domains.
    InvalidInvocationTime(kinetra_core::TimeError),
    /// The session was explicitly revoked after disconnect or authentication
    /// loss and cannot accept new work or renewal.
    SessionRevoked {
        /// Time at which revocation became authoritative.
        revoked_at: Timestamp,
    },
    /// Revocation time moved backwards or crossed clock domains.
    InvalidRevocationTime(kinetra_core::TimeError),
    /// A second revocation attempted to replace the retained evidence.
    RevocationConflict {
        /// Retained authoritative revocation time.
        revoked_at: Timestamp,
        /// Conflicting attempted revocation time.
        attempted_at: Timestamp,
    },
}

impl fmt::Display for AgentSessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Edge(error) => write!(formatter, "agent edge rejected request: {error}"),
            Self::Lease(error) => write!(formatter, "agent session lease failed: {error}"),
            Self::SessionExpired {
                valid_until,
                attempted_at,
            } => write!(
                formatter,
                "agent session expired at {}ns before request at {}ns",
                valid_until.as_nanos(),
                attempted_at.as_nanos()
            ),
            Self::DeadlineBeyondLease {
                valid_until,
                deadline,
            } => write!(
                formatter,
                "invocation deadline {}ns exceeds session lease deadline {}ns",
                deadline.as_nanos(),
                valid_until.as_nanos()
            ),
            Self::InvalidInvocationTime(error) => {
                write!(formatter, "invalid agent invocation time: {error}")
            }
            Self::SessionRevoked { revoked_at } => write!(
                formatter,
                "agent session was revoked at {}ns",
                revoked_at.as_nanos()
            ),
            Self::InvalidRevocationTime(error) => {
                write!(formatter, "invalid agent session revocation time: {error}")
            }
            Self::RevocationConflict {
                revoked_at,
                attempted_at,
            } => write!(
                formatter,
                "agent session revocation at {}ns cannot be replaced by {}ns",
                revoked_at.as_nanos(),
                attempted_at.as_nanos()
            ),
        }
    }
}

impl Error for AgentSessionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Edge(error) => Some(error),
            Self::Lease(error) => Some(error),
            Self::InvalidInvocationTime(error) | Self::InvalidRevocationTime(error) => Some(error),
            Self::SessionExpired { .. }
            | Self::DeadlineBeyondLease { .. }
            | Self::SessionRevoked { .. }
            | Self::RevocationConflict { .. } => None,
        }
    }
}

impl From<AgentEdgeError> for AgentSessionError {
    fn from(error: AgentEdgeError) -> Self {
        Self::Edge(error)
    }
}

impl From<SessionLeaseError> for AgentSessionError {
    fn from(error: SessionLeaseError) -> Self {
        Self::Lease(error)
    }
}

/// Session-bound Agent facade over the capability-limited semantic edge.
///
/// The principal and session identity are fixed at construction. Every new
/// invocation is checked against the finite half-open lease before entering
/// the edge, and its deadline must fit inside that lease. Lease expiry only
/// rejects future semantic admission; it never synchronously enters the
/// actuator-owning control path.
#[derive(Debug)]
pub struct AgentSession {
    edge: AgentEdge,
    lease: SessionLease,
    principal_id: PrincipalId,
    revocation: Option<AgentSessionRevocation>,
}

impl AgentSession {
    /// Binds an Agent edge to one principal and an already-validated lease.
    #[must_use]
    pub const fn new(edge: AgentEdge, principal_id: PrincipalId, lease: SessionLease) -> Self {
        Self {
            edge,
            lease,
            principal_id,
            revocation: None,
        }
    }

    /// Returns the fixed principal bound to this session.
    #[must_use]
    pub const fn principal_id(&self) -> PrincipalId {
        self.principal_id
    }

    /// Returns the fixed session identity.
    #[must_use]
    pub const fn session_id(&self) -> SessionId {
        self.lease.session_id()
    }

    /// Returns the current immutable lease.
    #[must_use]
    pub const fn lease(&self) -> SessionLease {
        self.lease
    }

    /// Returns the retained revocation evidence, when this session is closed.
    #[must_use]
    pub fn revocation(&self) -> Option<&AgentSessionRevocation> {
        self.revocation.as_ref()
    }

    /// Revokes this session and snapshots every nonterminal invocation.
    ///
    /// Repeating the same revocation is idempotent. A different timestamp is a
    /// conflict so disconnect evidence cannot be rewritten.
    ///
    /// # Errors
    ///
    /// Returns [`AgentSessionError`] when time moves backwards, crosses clock
    /// domains, or conflicts with retained revocation evidence.
    pub fn revoke(
        &mut self,
        revoked_at: Timestamp,
    ) -> Result<AgentSessionRevocation, AgentSessionError> {
        if let Some(existing) = &self.revocation {
            if existing.revoked_at() == revoked_at {
                return Ok(existing.clone());
            }
            return Err(AgentSessionError::RevocationConflict {
                revoked_at: existing.revoked_at(),
                attempted_at: revoked_at,
            });
        }
        revoked_at
            .checked_duration_since(self.lease.heartbeat_at())
            .map_err(AgentSessionError::InvalidRevocationTime)?;
        let revocation =
            AgentSessionRevocation::new(self.session_id(), revoked_at, self.edge.active_handles());
        self.revocation = Some(revocation.clone());
        Ok(revocation)
    }

    /// Returns the semantic capability snapshot without exposing device access.
    #[must_use]
    pub fn capabilities(&self) -> AgentCapabilitySnapshot {
        self.edge.capabilities()
    }

    /// Renews the session lease with a strictly extending deadline.
    ///
    /// # Errors
    ///
    /// Returns [`AgentSessionError::Lease`] when the heartbeat is late,
    /// belongs to another session, or does not extend the current lease, or
    /// [`AgentSessionError::SessionRevoked`] after explicit disconnect.
    pub fn renew(
        &mut self,
        received_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<(), AgentSessionError> {
        if let Some(revocation) = &self.revocation {
            return Err(AgentSessionError::SessionRevoked {
                revoked_at: revocation.revoked_at(),
            });
        }
        self.lease = self
            .lease
            .renewed(self.session_id(), received_at, valid_until)?;
        Ok(())
    }

    /// Invokes a World motion Skill under this session's fixed principal and lease.
    ///
    /// The profile is supplied by trusted registration, never by Agent arguments.
    /// Success admits a semantic selection only; the owner independently checks
    /// accepted catalog evidence before activation, movement and completion.
    /// # Errors
    /// Rejects revoked/expired leases, deadlines outside the lease, and typed
    /// capability, skill, selection, profile or bridge errors before allocation.
    #[allow(clippy::too_many_arguments)]
    pub fn invoke_world_motion(
        &mut self,
        invocation_id: InvocationId,
        skill_id: SkillId,
        revision: SkillRevision,
        capability_id: CapabilityId,
        invocation: WorldMotionSkillInvocation,
        profile: WorldMotionProfile,
        evidence: CapabilityEvidence,
        invoked_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<AgentInvocationHandle, AgentSessionError> {
        self.check_invocation_window(invoked_at, deadline)?;
        self.edge
            .invoke_world_motion(
                invocation_id,
                self.principal_id,
                self.session_id(),
                skill_id,
                revision,
                capability_id,
                invocation,
                profile,
                evidence,
                invoked_at,
                deadline,
            )
            .map_err(AgentSessionError::Edge)
    }

    /// Invokes a motion Skill using the session's principal and session ID.
    ///
    /// # Errors
    ///
    /// Returns a typed lease or edge error before any physical authority is
    /// allocated.
    #[allow(clippy::too_many_arguments)]
    pub fn invoke_motion(
        &mut self,
        invocation_id: InvocationId,
        skill_id: SkillId,
        revision: SkillRevision,
        capability_id: CapabilityId,
        invocation: MotionSkillInvocation,
        evidence: CapabilityEvidence,
        invoked_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<AgentInvocationHandle, AgentSessionError> {
        self.check_invocation_window(invoked_at, deadline)?;
        self.edge
            .invoke_motion(
                invocation_id,
                self.principal_id,
                self.session_id(),
                skill_id,
                revision,
                capability_id,
                invocation,
                evidence,
                invoked_at,
                deadline,
            )
            .map_err(AgentSessionError::Edge)
    }

    /// Invokes a gripper Skill using the session's principal and session ID.
    ///
    /// # Errors
    ///
    /// Returns a typed lease or edge error before any physical authority is
    /// allocated.
    #[allow(clippy::too_many_arguments)]
    pub fn invoke_gripper(
        &mut self,
        invocation_id: InvocationId,
        skill_id: SkillId,
        revision: SkillRevision,
        capability_id: CapabilityId,
        invocation: GripperSkillInvocation,
        evidence: CapabilityEvidence,
        invoked_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<AgentInvocationHandle, AgentSessionError> {
        self.check_invocation_window(invoked_at, deadline)?;
        self.edge
            .invoke_gripper(
                invocation_id,
                self.principal_id,
                self.session_id(),
                skill_id,
                revision,
                capability_id,
                invocation,
                evidence,
                invoked_at,
                deadline,
            )
            .map_err(AgentSessionError::Edge)
    }

    /// Reads progress for a handle belonging to this session.
    ///
    /// # Errors
    ///
    /// Returns a typed session or unknown-handle error.
    pub fn read_invocation(
        &self,
        handle: AgentInvocationHandle,
    ) -> Result<AgentInvocationStatus, AgentSessionError> {
        self.edge
            .read_invocation(handle)
            .map_err(AgentSessionError::Edge)
    }

    /// Publishes one causally ordered progress snapshot for a session-owned
    /// invocation.
    ///
    /// # Errors
    ///
    /// Returns a typed identity, version, conflict, or terminal-state error.
    pub fn publish_progress(
        &mut self,
        handle: AgentInvocationHandle,
        progress: SkillRunProgress,
    ) -> Result<(), AgentSessionError> {
        self.edge
            .publish_progress(handle, progress)
            .map_err(AgentSessionError::Edge)
    }

    /// Returns the retained typed request for a session-owned handle.
    ///
    /// # Errors
    ///
    /// Returns a typed session or unknown-handle error.
    // Consumed by the trusted execution adapter after semantic admission.
    #[allow(dead_code)]
    pub(crate) fn request(
        &self,
        handle: AgentInvocationHandle,
    ) -> Result<AgentSkillRequest, AgentSessionError> {
        self.edge.request(handle).map_err(AgentSessionError::Edge)
    }

    /// Reads the exact pending World request for a trusted execution composition.
    ///
    /// Preserves SDK-allocated identities, complete selection and original times.
    /// This read claims no invocation and exposes no device or permit. The caller
    /// must still use the trusted owner's `begin_agent` path, which rechecks and
    /// claims after recording, rather than directly executing the returned request.
    /// Current World/calibration freshness remains the owner's responsibility.
    /// # Errors
    /// Rejects foreign, unknown, nonpending/non-World handles, revoked/expired
    /// leases, backdated owner instants and deadlines outside the current lease.
    pub fn pending_world_request(
        &self,
        handle: AgentInvocationHandle,
        at: Timestamp,
    ) -> Result<WorldMotionSkillRequest, AgentSessionError> {
        self.world_request_for_owner(handle, at)
    }

    /// Retrieves retained World evidence for the trusted owner without exposing it to Agents.
    pub(crate) fn world_request_for_owner(
        &self,
        handle: AgentInvocationHandle,
        admission_at: Timestamp,
    ) -> Result<WorldMotionSkillRequest, AgentSessionError> {
        let record = self.edge.record(handle)?;
        if record.owner_admitted_at.is_some()
            || !matches!(record.status, AgentInvocationStatus::Pending { .. })
        {
            return Err(AgentEdgeError::RequestNotPending.into());
        }
        let AgentSkillRequest::WorldMotion(request) = record.request else {
            return Err(AgentEdgeError::WorldRequestRequired.into());
        };
        admission_at
            .checked_duration_since(request.proposal().invoked_at())
            .map_err(AgentSessionError::InvalidInvocationTime)?;
        self.check_invocation_window(admission_at, request.proposal().deadline())?;
        Ok(request)
    }

    /// Claims a request after its owner has recorded admission, preventing replay into another owner.
    pub(crate) fn claim_world_request_for_owner(
        &mut self,
        handle: AgentInvocationHandle,
        admission_at: Timestamp,
    ) -> Result<(), AgentSessionError> {
        self.world_request_for_owner(handle, admission_at)?;
        self.edge.record_mut(handle)?.owner_admitted_at = Some(admission_at);
        Ok(())
    }

    /// Settles a session-owned invocation with a matching trusted receipt.
    ///
    /// # Errors
    ///
    /// Returns a typed identity or receipt mismatch error.
    pub fn settle(
        &mut self,
        handle: AgentInvocationHandle,
        receipt: SkillRunReceipt,
    ) -> Result<(), AgentSessionError> {
        self.edge
            .settle(handle, receipt)
            .map_err(AgentSessionError::Edge)
    }

    fn check_invocation_window(
        &self,
        invoked_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<(), AgentSessionError> {
        if let Some(revocation) = &self.revocation {
            return Err(AgentSessionError::SessionRevoked {
                revoked_at: revocation.revoked_at(),
            });
        }
        if self.lease.is_expired_at(invoked_at)? {
            return Err(AgentSessionError::SessionExpired {
                valid_until: self.lease.valid_until(),
                attempted_at: invoked_at,
            });
        }
        deadline
            .checked_duration_since(invoked_at)
            .map_err(AgentSessionError::InvalidInvocationTime)?;
        if deadline.as_nanos() > self.lease.valid_until().as_nanos() {
            return Err(AgentSessionError::DeadlineBeyondLease {
                valid_until: self.lease.valid_until(),
                deadline,
            });
        }
        Ok(())
    }
}

impl fmt::Display for AgentEdgeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorldRequestRequired => {
                formatter.write_str("World owner requires a World request")
            }
            Self::RequestNotPending => {
                formatter.write_str("owner admission requires a pending invocation")
            }
            Self::Busy => formatter.write_str("agent invocation table is full"),
            Self::DuplicateInvocation(handle) => {
                write!(
                    formatter,
                    "invocation {} is already active",
                    handle.invocation_id()
                )
            }
            Self::UnknownSkill(skill_id) => write!(formatter, "skill {skill_id} is unknown"),
            Self::SkillRevisionMismatch { expected, actual } => write!(
                formatter,
                "skill revision mismatch: expected {}, got {}",
                expected.get(),
                actual.get()
            ),
            Self::CapabilityEvaluation(error) => {
                write!(formatter, "capability evaluation failed: {error}")
            }
            Self::AmbiguousCapabilityScope { skill_id, required } => write!(
                formatter,
                "skill {skill_id} declares {required} capabilities; single-evidence invocation is rejected"
            ),
            Self::CapabilityNotDeclared {
                skill_id,
                capability_id,
            } => write!(
                formatter,
                "capability {capability_id} is not the declared scope of skill {skill_id}"
            ),
            Self::SkillContext(error) => write!(formatter, "skill context rejected: {error}"),
            Self::IntentProposal(error) => write!(formatter, "intent proposal rejected: {error}"),
            Self::MotionBridge(error) => {
                write!(formatter, "motion proposal bridge failed: {error}")
            }
            Self::WorldSkill(error) => write!(formatter, "World skill admission failed: {error}"),
            Self::WorldBridge(error) => write!(formatter, "World bridge admission failed: {error}"),
            Self::GripperBridge(error) => {
                write!(formatter, "gripper proposal bridge failed: {error}")
            }
            Self::InvalidIdentityStart => {
                formatter.write_str("agent identity starts must be nonzero")
            }
            Self::IdentityExhausted => formatter.write_str("agent edge identities exhausted"),
            Self::UnknownInvocation(handle) => {
                write!(
                    formatter,
                    "invocation {} is unknown",
                    handle.invocation_id()
                )
            }
            Self::SessionMismatch { expected, actual } => {
                write!(
                    formatter,
                    "session mismatch: expected {expected}, got {actual}"
                )
            }
            Self::ReceiptMismatch => formatter.write_str("skill receipt does not match invocation"),
            Self::ProgressMismatch => {
                formatter.write_str("skill progress does not match invocation")
            }
            Self::ProgressRegression {
                expected_at_least,
                actual,
            } => write!(
                formatter,
                "skill progress version regressed: expected at least {}, got {}",
                expected_at_least.get(),
                actual.get()
            ),
            Self::ProgressConflict(version) => write!(
                formatter,
                "skill progress version {} changed its evidence",
                version.get()
            ),
            Self::AlreadyTerminal => formatter.write_str("invocation is already terminal"),
            Self::ZeroCapacity => formatter.write_str("agent invocation capacity must be non-zero"),
        }
    }
}

impl Error for AgentEdgeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CapabilityEvaluation(error) => Some(error),
            Self::SkillContext(error) => Some(error),
            Self::IntentProposal(error) => Some(error),
            Self::MotionBridge(error) => Some(error),
            Self::WorldSkill(error) => Some(error),
            Self::WorldBridge(error) => Some(error),
            Self::GripperBridge(error) => Some(error),
            Self::WorldRequestRequired
            | Self::RequestNotPending
            | Self::Busy
            | Self::DuplicateInvocation(_)
            | Self::UnknownSkill(_)
            | Self::SkillRevisionMismatch { .. }
            | Self::AmbiguousCapabilityScope { .. }
            | Self::CapabilityNotDeclared { .. }
            | Self::IdentityExhausted
            | Self::InvalidIdentityStart
            | Self::UnknownInvocation(_)
            | Self::SessionMismatch { .. }
            | Self::ReceiptMismatch
            | Self::ProgressMismatch
            | Self::ProgressRegression { .. }
            | Self::ProgressConflict(_)
            | Self::AlreadyTerminal
            | Self::ZeroCapacity => None,
        }
    }
}

/// Bounded local Agent edge.
///
/// It performs capability and skill admission, produces typed semantic
/// requests, and retains bounded progress. It never stores a device handle or
/// invokes a hardware API.
#[derive(Debug)]
pub struct AgentEdge {
    capabilities: CapabilityRegistry,
    invocations: Box<[Option<AgentInvocationRecord>]>,
    next_execution_id: u128,
    next_intent_id: u128,
    skills: SkillRegistry,
}

impl AgentEdge {
    /// Creates an edge with a fixed invocation table.
    ///
    /// # Errors
    ///
    /// Returns [`AgentEdgeError::ZeroCapacity`] when no invocation slot is
    /// available.
    pub fn new(
        capabilities: CapabilityRegistry,
        skills: SkillRegistry,
        invocation_capacity: RegistryCapacity,
    ) -> Result<Self, AgentEdgeError> {
        Self::new_with_identity_start(
            capabilities,
            skills,
            invocation_capacity,
            ExecutionId::from_u128(1),
            IntentId::from_u128(1),
        )
    }

    /// Creates a bounded edge with independently commissioned identity ranges.
    /// The host must reserve disjoint ranges from other producers in the same
    /// runtime generation. Caller input must never choose these starting values.
    /// Identifiers advance only after successful admission; exhaustion refuses it.
    /// # Errors
    /// Rejects zero capacity or a zero execution/intent starting identity.
    pub fn new_with_identity_start(
        capabilities: CapabilityRegistry,
        skills: SkillRegistry,
        invocation_capacity: RegistryCapacity,
        execution: ExecutionId,
        intent: IntentId,
    ) -> Result<Self, AgentEdgeError> {
        if execution.as_u128() == 0 || intent.as_u128() == 0 {
            return Err(AgentEdgeError::InvalidIdentityStart);
        }
        if invocation_capacity.get() == 0 {
            return Err(AgentEdgeError::ZeroCapacity);
        }
        Ok(Self {
            capabilities,
            invocations: (0..invocation_capacity.get()).map(|_| None).collect(),
            next_execution_id: execution.as_u128(),
            next_intent_id: intent.as_u128(),
            skills,
        })
    }

    /// Returns the immutable capability-limited discovery snapshot.
    #[must_use]
    pub fn capabilities(&self) -> AgentCapabilitySnapshot {
        self.capabilities.snapshot(&self.skills)
    }

    /// Admits a registered World motion Skill into the bounded invocation table.
    ///
    /// Retains the complete immutable selection and bridge-derived scope with no
    /// coordinate conversion. The trusted profile does not authorize a device
    /// write or prove that the selection belongs to the current accepted catalog.
    /// # Errors
    /// Rejects table, descriptor, capability, profile, selection and deadline
    /// errors without consuming a slot or execution/intent identifiers.
    #[allow(clippy::too_many_arguments)]
    pub fn invoke_world_motion(
        &mut self,
        invocation_id: InvocationId,
        principal_id: PrincipalId,
        session_id: SessionId,
        skill_id: SkillId,
        revision: SkillRevision,
        capability_id: CapabilityId,
        invocation: WorldMotionSkillInvocation,
        profile: WorldMotionProfile,
        evidence: CapabilityEvidence,
        invoked_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<AgentInvocationHandle, AgentEdgeError> {
        self.invoke_typed(
            invocation_id,
            principal_id,
            session_id,
            skill_id,
            revision,
            capability_id,
            evidence,
            invoked_at,
            deadline,
            |context, descriptor| {
                WorldMoveToSkill::new(descriptor.clone(), profile)
                    .propose(&invocation, context)
                    .map_err(AgentEdgeError::WorldSkill)
            },
            |proposal, capabilities| {
                WorldMotionSkillBridge::bridge(proposal, capabilities, profile, invoked_at)
                    .map(AgentSkillRequest::WorldMotion)
                    .map_err(AgentEdgeError::WorldBridge)
            },
        )
    }

    /// Invokes a registered motion skill without exposing device access.
    ///
    /// # Errors
    ///
    /// Returns a bounded admission, capability, skill, or bridge error.
    #[allow(clippy::too_many_arguments)]
    pub fn invoke_motion(
        &mut self,
        invocation_id: InvocationId,
        principal_id: PrincipalId,
        session_id: SessionId,
        skill_id: SkillId,
        revision: SkillRevision,
        capability_id: CapabilityId,
        invocation: MotionSkillInvocation,
        evidence: CapabilityEvidence,
        invoked_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<AgentInvocationHandle, AgentEdgeError> {
        self.invoke_typed(
            invocation_id,
            principal_id,
            session_id,
            skill_id,
            revision,
            capability_id,
            evidence,
            invoked_at,
            deadline,
            |context, descriptor| {
                MoveToSkill::new(descriptor.clone())
                    .propose(&invocation, context)
                    .map_err(AgentEdgeError::IntentProposal)
            },
            |proposal, capabilities| {
                MotionSkillBridge::bridge(proposal, capabilities, invoked_at)
                    .map(AgentSkillRequest::Motion)
                    .map_err(AgentEdgeError::MotionBridge)
            },
        )
    }

    /// Invokes a registered gripper skill without exposing device access.
    ///
    /// # Errors
    ///
    /// Returns a bounded admission, capability, skill, or bridge error.
    #[allow(clippy::too_many_arguments)]
    pub fn invoke_gripper(
        &mut self,
        invocation_id: InvocationId,
        principal_id: PrincipalId,
        session_id: SessionId,
        skill_id: SkillId,
        revision: SkillRevision,
        capability_id: CapabilityId,
        invocation: GripperSkillInvocation,
        evidence: CapabilityEvidence,
        invoked_at: Timestamp,
        deadline: Timestamp,
    ) -> Result<AgentInvocationHandle, AgentEdgeError> {
        self.invoke_typed(
            invocation_id,
            principal_id,
            session_id,
            skill_id,
            revision,
            capability_id,
            evidence,
            invoked_at,
            deadline,
            |context, descriptor| {
                GripperSkill::new(descriptor.clone())
                    .propose(&invocation, context)
                    .map_err(AgentEdgeError::IntentProposal)
            },
            |proposal, capabilities| {
                GripperSkillBridge::bridge(proposal, capabilities, invoked_at)
                    .map(AgentSkillRequest::Gripper)
                    .map_err(AgentEdgeError::GripperBridge)
            },
        )
    }

    /// Returns the typed semantic request retained for the trusted runtime.
    ///
    /// The request contains intent evidence, not a device or actuator handle.
    /// It remains available until the invocation is settled.
    ///
    /// # Errors
    ///
    /// Returns [`AgentEdgeError`] when the handle is unknown or belongs to a
    /// different session.
    // Consumed by the trusted execution adapter after semantic admission.
    #[allow(dead_code)]
    pub(crate) fn request(
        &self,
        handle: AgentInvocationHandle,
    ) -> Result<AgentSkillRequest, AgentEdgeError> {
        Ok(self.record(handle)?.request)
    }

    /// Reads bounded invocation progress or its terminal receipt.
    ///
    /// # Errors
    ///
    /// Returns [`AgentEdgeError`] when the handle is unknown or belongs to a
    /// different session.
    pub fn read_invocation(
        &self,
        handle: AgentInvocationHandle,
    ) -> Result<AgentInvocationStatus, AgentEdgeError> {
        Ok(self.record(handle)?.status.clone())
    }

    /// Publishes a progress snapshot after verifying its invocation and root
    /// execution identities and enforcing monotonic version semantics.
    ///
    /// # Errors
    ///
    /// Returns [`AgentEdgeError::ProgressMismatch`] for substituted identity,
    /// [`AgentEdgeError::ProgressRegression`] for an older version, or
    /// [`AgentEdgeError::ProgressConflict`] for changed evidence at one version.
    pub fn publish_progress(
        &mut self,
        handle: AgentInvocationHandle,
        progress: SkillRunProgress,
    ) -> Result<(), AgentEdgeError> {
        let record = self.record_mut(handle)?;
        if progress.invocation_id() != handle.invocation_id()
            || progress.root_execution_id() != record.execution_id
        {
            return Err(AgentEdgeError::ProgressMismatch);
        }
        match &record.status {
            AgentInvocationStatus::Terminal(_) => return Err(AgentEdgeError::AlreadyTerminal),
            AgentInvocationStatus::Pending { .. } => {
                record.status = AgentInvocationStatus::Progress(progress);
            }
            AgentInvocationStatus::Progress(previous) => {
                if progress.version() < previous.version() {
                    return Err(AgentEdgeError::ProgressRegression {
                        expected_at_least: previous.version(),
                        actual: progress.version(),
                    });
                }
                if progress.version() == previous.version() {
                    if progress != *previous {
                        return Err(AgentEdgeError::ProgressConflict(progress.version()));
                    }
                } else {
                    record.status = AgentInvocationStatus::Progress(progress);
                }
            }
        }
        Ok(())
    }

    /// Settles one invocation with a matching bounded Skill receipt.
    ///
    /// # Errors
    ///
    /// Returns [`AgentEdgeError::ReceiptMismatch`] when identity evidence does
    /// not match the invocation, or [`AgentEdgeError::AlreadyTerminal`] when a
    /// second settlement is attempted.
    pub fn settle(
        &mut self,
        handle: AgentInvocationHandle,
        receipt: SkillRunReceipt,
    ) -> Result<(), AgentEdgeError> {
        let record = self.record_mut(handle)?;
        if matches!(record.status, AgentInvocationStatus::Terminal(_)) {
            return Err(AgentEdgeError::AlreadyTerminal);
        }
        if receipt.invocation_id() != handle.invocation_id()
            || receipt.root_execution_id() != record.execution_id
        {
            return Err(AgentEdgeError::ReceiptMismatch);
        }
        record.status = AgentInvocationStatus::Terminal(receipt);
        Ok(())
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "the bounded edge keeps all caller identity and timing evidence explicit"
    )]
    fn invoke_typed<R, P, B>(
        &mut self,
        invocation_id: InvocationId,
        principal_id: PrincipalId,
        session_id: SessionId,
        skill_id: SkillId,
        revision: SkillRevision,
        capability_id: CapabilityId,
        evidence: CapabilityEvidence,
        invoked_at: Timestamp,
        deadline: Timestamp,
        propose: P,
        bridge: B,
    ) -> Result<AgentInvocationHandle, AgentEdgeError>
    where
        P: FnOnce(
            SkillContext,
            &SkillDescriptor,
        ) -> Result<kinetra_core::IntentProposal<R>, AgentEdgeError>,
        B: FnOnce(
            kinetra_core::IntentProposal<R>,
            &CapabilityRegistry,
        ) -> Result<AgentSkillRequest, AgentEdgeError>,
    {
        let handle = AgentInvocationHandle::new(invocation_id, session_id);
        let slot = self.reserve_slot(handle)?;
        let descriptor = self
            .skills
            .get(skill_id)
            .ok_or(AgentEdgeError::UnknownSkill(skill_id))?;
        if descriptor.revision() != revision {
            return Err(AgentEdgeError::SkillRevisionMismatch {
                expected: descriptor.revision(),
                actual: revision,
            });
        }
        let requirements = descriptor.required_capabilities();
        if requirements.len() != 1 {
            return Err(AgentEdgeError::AmbiguousCapabilityScope {
                skill_id,
                required: requirements.len(),
            });
        }
        if requirements[0] != capability_id {
            return Err(AgentEdgeError::CapabilityNotDeclared {
                skill_id,
                capability_id,
            });
        }
        let availability = self
            .capabilities
            .evaluate(capability_id, evidence, invoked_at)
            .map_err(AgentEdgeError::CapabilityEvaluation)?;
        let execution_id = ExecutionId::from_u128(self.next_execution_id);
        let intent_id = IntentId::from_u128(self.next_intent_id);
        let context = SkillContext::new(
            invocation_id,
            execution_id,
            intent_id,
            skill_id,
            revision,
            principal_id,
            session_id,
            capability_id,
            invoked_at,
            deadline,
            availability,
        )
        .map_err(AgentEdgeError::SkillContext)?;
        let request = bridge(propose(context, descriptor)?, &self.capabilities)?;
        let next_execution_id = self
            .next_execution_id
            .checked_add(1)
            .ok_or(AgentEdgeError::IdentityExhausted)?;
        let next_intent_id = self
            .next_intent_id
            .checked_add(1)
            .ok_or(AgentEdgeError::IdentityExhausted)?;
        self.next_execution_id = next_execution_id;
        self.next_intent_id = next_intent_id;
        self.invocations[slot] = Some(AgentInvocationRecord {
            execution_id,
            handle,
            owner_admitted_at: None,
            request,
            status: AgentInvocationStatus::Pending {
                skill_id,
                revision,
                execution_id,
            },
        });
        Ok(handle)
    }

    fn reserve_slot(&self, handle: AgentInvocationHandle) -> Result<usize, AgentEdgeError> {
        if self
            .invocations
            .iter()
            .flatten()
            .any(|record| record.handle == handle)
        {
            return Err(AgentEdgeError::DuplicateInvocation(handle));
        }
        self.invocations
            .iter()
            .position(Option::is_none)
            .ok_or(AgentEdgeError::Busy)
    }

    fn active_handles(&self) -> Box<[AgentInvocationHandle]> {
        self.invocations
            .iter()
            .flatten()
            .filter(|record| !matches!(record.status, AgentInvocationStatus::Terminal(_)))
            .map(|record| record.handle)
            .collect::<Vec<_>>()
            .into_boxed_slice()
    }

    fn record(
        &self,
        handle: AgentInvocationHandle,
    ) -> Result<&AgentInvocationRecord, AgentEdgeError> {
        if let Some(record) = self
            .invocations
            .iter()
            .flatten()
            .find(|record| record.handle == handle)
        {
            return Ok(record);
        }
        if self
            .invocations
            .iter()
            .flatten()
            .any(|record| record.handle.invocation_id() == handle.invocation_id())
        {
            let expected = self
                .invocations
                .iter()
                .flatten()
                .find(|record| record.handle.invocation_id() == handle.invocation_id())
                .map_or(handle.session_id(), |record| record.handle.session_id());
            return Err(AgentEdgeError::SessionMismatch {
                expected,
                actual: handle.session_id(),
            });
        }
        Err(AgentEdgeError::UnknownInvocation(handle))
    }

    fn record_mut(
        &mut self,
        handle: AgentInvocationHandle,
    ) -> Result<&mut AgentInvocationRecord, AgentEdgeError> {
        if let Some(index) = self.invocations.iter().position(|record| {
            record
                .as_ref()
                .is_some_and(|record| record.handle == handle)
        }) {
            return self.invocations[index]
                .as_mut()
                .ok_or(AgentEdgeError::UnknownInvocation(handle));
        }
        if self
            .invocations
            .iter()
            .flatten()
            .any(|record| record.handle.invocation_id() == handle.invocation_id())
        {
            let expected = self
                .invocations
                .iter()
                .flatten()
                .find(|record| record.handle.invocation_id() == handle.invocation_id())
                .map_or(handle.session_id(), |record| record.handle.session_id());
            return Err(AgentEdgeError::SessionMismatch {
                expected,
                actual: handle.session_id(),
            });
        }
        Err(AgentEdgeError::UnknownInvocation(handle))
    }
}

#[cfg(test)]
mod tests;
