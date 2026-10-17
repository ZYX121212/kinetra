//! Bounded, read-only semantic state projection for the local Agent edge.
//!
//! The first public projections are intentionally small: planar robot
//! kinematics, gripper telemetry, and a bounded semantic world scene. They carry the same
//! provenance and freshness evidence used by the trusted runtime, but never
//! exposes a state-store writer, device, actuator, permit, or bulk handle.
use std::{error::Error, fmt};

use kinetra_core::{
    GripperObservation, PlanarPose, PlanarVelocity, StateFieldId, StateFreshnessError,
    StateSnapshot, StateSnapshotError, StateViewBinding, StateViewLineageError, TimeError,
    Timestamp, WorldEntityId, WorldEntityRecord, WorldEntitySelection, WorldEntityValueError,
    WorldSceneRevision,
};
use kinetra_runtime::{
    RobotStateStore, SessionLeaseError, StateReadOutcome, StateStoreError, WorldEntityCatalog,
    WorldEntityCatalogError,
};
/// Maximum number of semantic entities exposed by one Agent world read.
pub const MAX_AGENT_WORLD_ENTITIES: usize = 64;

/// A bounded semantic state query accepted by the local Agent edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentStateQuery {
    /// Read the current planar pose and velocity fields.
    RobotKinematics,
    /// Read the current all-fresh semantic world scene.
    WorldScene,
    /// Read the current gripper observation and its provenance.
    GripperState,
}

/// A session-bound read-only Agent state request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AgentStateRequest {
    session_id: kinetra_core::SessionId,
    query: AgentStateQuery,
    at: Timestamp,
}

impl AgentStateRequest {
    /// Creates a request evaluated at one explicit clocked instant.
    ///
    /// # Errors
    ///
    /// Returns [`AgentStateError::ZeroSession`] when the request is not bound
    /// to a valid session identity.
    pub fn new(
        session_id: kinetra_core::SessionId,
        query: AgentStateQuery,
        at: Timestamp,
    ) -> Result<Self, AgentStateError> {
        ensure_non_zero(session_id.as_u128())?;
        Ok(Self {
            session_id,
            query,
            at,
        })
    }

    /// Returns the session requesting the read.
    #[must_use]
    pub const fn session_id(self) -> kinetra_core::SessionId {
        self.session_id
    }

    /// Returns the semantic state projection requested.
    #[must_use]
    pub const fn query(self) -> AgentStateQuery {
        self.query
    }

    /// Returns the instant at which freshness is evaluated.
    #[must_use]
    pub const fn at(self) -> Timestamp {
        self.at
    }
}

/// A validated planar robot state projection with exact two-field lineage.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentRobotKinematics {
    at: Timestamp,
    pose: StateSnapshot<PlanarPose>,
    velocity: StateSnapshot<PlanarVelocity>,
    binding: StateViewBinding<2>,
}

impl AgentRobotKinematics {
    /// Creates a fresh, two-field kinematics projection.
    ///
    /// The pose and velocity snapshots must both be fresh at `at`. Their
    /// field identities, sources, versions, observation times, and validity
    /// deadlines are retained in the exact binding returned by [`Self::lineage`].
    ///
    /// # Errors
    ///
    /// Returns [`AgentStateError`] when either snapshot is stale, the read
    /// instant is incomparable, or the two fields form invalid lineage.
    pub fn new(
        pose_field: StateFieldId,
        pose: StateSnapshot<PlanarPose>,
        velocity_field: StateFieldId,
        velocity: StateSnapshot<PlanarVelocity>,
        at: Timestamp,
    ) -> Result<Self, AgentStateError> {
        pose.require_fresh_at(at)
            .map_err(AgentStateError::StalePose)?;
        velocity
            .require_fresh_at(at)
            .map_err(AgentStateError::StaleVelocity)?;

        let binding = StateViewBinding::new(kinetra_core::StateViewLineage::new(
            at,
            [
                kinetra_core::StateFieldLineage::new(
                    pose_field,
                    pose.source(),
                    pose.version(),
                    pose.observed_at(),
                    pose.valid_until(),
                ),
                kinetra_core::StateFieldLineage::new(
                    velocity_field,
                    velocity.source(),
                    velocity.version(),
                    velocity.observed_at(),
                    velocity.valid_until(),
                ),
            ],
        ))
        .map_err(AgentStateError::Lineage)?;

        Ok(Self {
            at,
            pose,
            velocity,
            binding,
        })
    }

    /// Returns the read instant used for the freshness proof.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.at
    }

    /// Returns the immutable pose snapshot and its provenance.
    #[must_use]
    pub const fn pose(&self) -> &StateSnapshot<PlanarPose> {
        &self.pose
    }

    /// Returns the immutable velocity snapshot and its provenance.
    #[must_use]
    pub const fn velocity(&self) -> &StateSnapshot<PlanarVelocity> {
        &self.velocity
    }

    /// Returns the exact ordered pose/velocity lineage.
    #[must_use]
    pub const fn lineage(&self) -> kinetra_core::StateViewLineage<2> {
        self.binding.lineage()
    }
}

/// A validated gripper state projection with one-field lineage.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentGripperState {
    at: Timestamp,
    field_id: StateFieldId,
    observation: StateSnapshot<GripperObservation>,
}

impl AgentGripperState {
    /// Creates a fresh gripper projection at the requested read instant.
    ///
    /// # Errors
    ///
    /// Returns [`AgentStateError::StaleGripper`] when the observation is not
    /// fresh or its clock cannot be compared with `at`.
    pub fn new(
        field_id: StateFieldId,
        observation: StateSnapshot<GripperObservation>,
        at: Timestamp,
    ) -> Result<Self, AgentStateError> {
        observation
            .require_fresh_at(at)
            .map_err(AgentStateError::StaleGripper)?;
        Ok(Self {
            at,
            field_id,
            observation,
        })
    }

    /// Returns the read instant used for freshness validation.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.at
    }

    /// Returns the logical field identity.
    #[must_use]
    pub const fn field_id(&self) -> StateFieldId {
        self.field_id
    }

    /// Returns the immutable observation and its provenance.
    #[must_use]
    pub const fn observation(&self) -> &StateSnapshot<GripperObservation> {
        &self.observation
    }
}

/// A bounded, all-fresh semantic world scene visible to an Agent.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentWorldScene {
    at: Timestamp,
    entities: Box<[WorldEntityRecord]>,
    scene_revision: WorldSceneRevision,
}

impl AgentWorldScene {
    /// Creates an all-fresh world projection from a bounded entity slice.
    ///
    /// Entity values are copied into a bounded owned projection so the Agent
    /// edge never retains a borrow into a mutable perception catalog.
    ///
    /// # Errors
    ///
    /// Returns [`AgentStateError`] when the entity count exceeds the public
    /// bound, an identity is duplicated, or an entity is stale/incomparable at
    /// `at`.
    pub fn new(
        scene_revision: WorldSceneRevision,
        at: Timestamp,
        entities: &[WorldEntityRecord],
    ) -> Result<Self, AgentStateError> {
        if entities.len() > MAX_AGENT_WORLD_ENTITIES {
            return Err(AgentStateError::TooManyWorldEntities {
                actual: entities.len(),
                maximum: MAX_AGENT_WORLD_ENTITIES,
            });
        }
        for (index, entity) in entities.iter().copied().enumerate() {
            if entities[..index]
                .iter()
                .any(|previous| previous.entity_id() == entity.entity_id())
            {
                return Err(AgentStateError::DuplicateWorldEntity(entity.entity_id()));
            }
            match entity.is_stale_at(at) {
                Ok(false) => {}
                Ok(true) => return Err(AgentStateError::StaleWorldEntity(entity.entity_id())),
                Err(error) => {
                    return Err(AgentStateError::InvalidWorldEntityTime {
                        entity_id: entity.entity_id(),
                        error,
                    });
                }
            }
        }
        Ok(Self {
            at,
            entities: entities.to_vec().into_boxed_slice(),
            scene_revision,
        })
    }

    /// Returns the read instant used for the freshness proof.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.at
    }

    /// Returns the accepted semantic scene revision.
    #[must_use]
    pub const fn scene_revision(&self) -> WorldSceneRevision {
        self.scene_revision
    }

    /// Returns the bounded immutable entity projection.
    #[must_use]
    pub fn entities(&self) -> &[WorldEntityRecord] {
        &self.entities
    }

    /// Looks up one entity without exposing the backing catalog.
    #[must_use]
    pub fn entity(&self, entity_id: WorldEntityId) -> Option<WorldEntityRecord> {
        self.entities
            .iter()
            .copied()
            .find(|entity| entity.entity_id() == entity_id)
    }
}

/// One validated semantic state projection returned by an Agent read.
#[derive(Debug, Clone, PartialEq)]
pub enum AgentState {
    /// Planar robot kinematics and exact field lineage.
    RobotKinematics(Box<AgentRobotKinematics>),
    /// Bounded all-fresh semantic world scene.
    WorldScene(AgentWorldScene),
    /// Fresh gripper observation and one-field lineage.
    GripperState(Box<AgentGripperState>),
}

impl AgentState {
    /// Returns the query family represented by this projection.
    #[must_use]
    pub const fn query(&self) -> AgentStateQuery {
        match self {
            Self::RobotKinematics(_) => AgentStateQuery::RobotKinematics,
            Self::WorldScene(_) => AgentStateQuery::WorldScene,
            Self::GripperState(_) => AgentStateQuery::GripperState,
        }
    }

    /// Returns the read instant carried by this projection.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        match self {
            Self::RobotKinematics(state) => state.at(),
            Self::WorldScene(state) => state.at(),
            Self::GripperState(state) => state.at(),
        }
    }
}

/// A session-bound response carrying one validated semantic state projection.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentStateResponse {
    session_id: kinetra_core::SessionId,
    state: AgentState,
}

impl AgentStateResponse {
    /// Creates a response after checking session and query identity.
    ///
    /// # Errors
    ///
    /// Returns [`AgentStateError::ZeroSession`] or
    /// [`AgentStateError::QueryMismatch`] or
    /// [`AgentStateError::ReadTimeMismatch`] when the response is not
    /// coherent.
    pub fn new(
        session_id: kinetra_core::SessionId,
        query: AgentStateQuery,
        at: Timestamp,
        state: AgentState,
    ) -> Result<Self, AgentStateError> {
        ensure_non_zero(session_id.as_u128())?;
        if state.query() != query {
            return Err(AgentStateError::QueryMismatch {
                expected: query,
                actual: state.query(),
            });
        }
        if state.at() != at {
            return Err(AgentStateError::ReadTimeMismatch {
                expected: at,
                actual: state.at(),
            });
        }
        Ok(Self { session_id, state })
    }

    /// Selects the original World record after rechecking a later decision instant.
    ///
    /// A tool bridge supplies the session, scene revision and state version from
    /// its retained context binding, rather than accepting model-supplied coordinates
    /// or reconstructing provenance. The returned selection preserves every original
    /// record field and the original scene revision; it does not extend freshness.
    ///
    /// This checks only the immutable read projection. It does not authenticate
    /// the caller, establish current catalog equality, validate a session lease or
    /// issue authority. The trusted invocation path must still perform those checks,
    /// including current calibration, intent safety and command safety.
    ///
    /// # Errors
    ///
    /// Returns a named scope, family, revision, identity, version or time error.
    /// Decision time must be comparable and no earlier than the read; the selected
    /// entity must remain valid at that instant, with an exclusive expiry boundary.
    pub fn select_world_entity_at(
        &self,
        session_id: kinetra_core::SessionId,
        scene_revision: WorldSceneRevision,
        entity_id: WorldEntityId,
        version: kinetra_core::StateVersion,
        at: Timestamp,
    ) -> Result<WorldEntitySelection, AgentWorldSelectionError> {
        if session_id != self.session_id {
            return Err(AgentWorldSelectionError::SessionMismatch {
                expected: session_id,
                actual: self.session_id,
            });
        }
        let AgentState::WorldScene(scene) = &self.state else {
            return Err(AgentWorldSelectionError::WrongStateFamily(self.query()));
        };
        if scene_revision != scene.scene_revision() {
            return Err(AgentWorldSelectionError::SceneRevisionMismatch {
                expected: scene_revision,
                actual: scene.scene_revision(),
            });
        }
        let record = scene
            .entity(entity_id)
            .ok_or(AgentWorldSelectionError::MissingEntity(entity_id))?;
        if version != record.version() {
            return Err(AgentWorldSelectionError::StateVersionMismatch {
                expected: version,
                actual: record.version(),
            });
        }
        at.checked_duration_since(self.at())
            .map_err(AgentWorldSelectionError::InvalidDecisionTime)?;
        if record
            .is_stale_at(at)
            .map_err(AgentWorldSelectionError::InvalidDecisionTime)?
        {
            return Err(AgentWorldSelectionError::ExpiredEntity(entity_id));
        }
        Ok(WorldEntitySelection::new(record, scene.scene_revision()))
    }

    /// Returns the response session identity.
    #[must_use]
    pub const fn session_id(&self) -> kinetra_core::SessionId {
        self.session_id
    }

    /// Returns the semantic query family.
    #[must_use]
    pub const fn query(&self) -> AgentStateQuery {
        self.state.query()
    }

    /// Returns the read instant carried by the response.
    #[must_use]
    pub const fn at(&self) -> Timestamp {
        self.state.at()
    }

    /// Returns the immutable state projection.
    #[must_use]
    pub const fn state(&self) -> &AgentState {
        &self.state
    }
}

/// Failure to bind a delayed tool decision to one original World read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentWorldSelectionError {
    /// Retained projection belongs to another session.
    SessionMismatch {
        /// Session expected by the tool context owner.
        expected: kinetra_core::SessionId,
        /// Session actually carried by the projection.
        actual: kinetra_core::SessionId,
    },
    /// The projection is not a World scene.
    WrongStateFamily(AgentStateQuery),
    /// Context revision differs from the original scene revision.
    SceneRevisionMismatch {
        /// Revision expected by the tool context owner.
        expected: WorldSceneRevision,
        /// Revision actually carried by the projection.
        actual: WorldSceneRevision,
    },
    /// The requested entity did not appear in the original read.
    MissingEntity(WorldEntityId),
    /// Context version differs from the original entity version.
    StateVersionMismatch {
        /// Version expected by the tool context owner.
        expected: kinetra_core::StateVersion,
        /// Version actually carried by the entity.
        actual: kinetra_core::StateVersion,
    },
    /// Decision predates the read or uses an incomparable clock.
    InvalidDecisionTime(TimeError),
    /// Entity validity expired before or exactly at decision time.
    ExpiredEntity(WorldEntityId),
}
impl fmt::Display for AgentWorldSelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "Agent World context selection rejected: {self:?}"
        )
    }
}
impl Error for AgentWorldSelectionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidDecisionTime(error) => Some(error),
            _ => None,
        }
    }
}

/// Supplies bounded local state to the Agent edge without granting writers.
pub trait AgentStateSource {
    /// Error returned when the local read model cannot produce a projection.
    type Error: Error + Send + Sync + 'static;

    /// Reads one semantic projection at the requested instant.
    ///
    /// Implementations must return a validated [`AgentState`] and must not
    /// wait for a future sample, network response, model, or device operation.
    ///
    /// # Errors
    ///
    /// Returns the typed local read-model error when evidence is unavailable.
    fn read_state(
        &mut self,
        query: AgentStateQuery,
        at: Timestamp,
    ) -> Result<AgentState, Self::Error>;
}

/// Read-only bridge from the runtime's typed stores to the Agent projection.
///
/// The bridge is configured with separate pose and velocity stores plus a
/// bounded world catalog. It only borrows those stores and therefore cannot
/// publish state, acquire a device, or retain a mutable catalog handle.
#[derive(Debug)]
pub struct RuntimeStateSource<
    'a,
    const POSE_CAPACITY: usize,
    const VELOCITY_CAPACITY: usize,
    const WORLD_CAPACITY: usize,
    const GRIPPER_CAPACITY: usize = 1,
> {
    pose_field: StateFieldId,
    pose_store: &'a RobotStateStore<PlanarPose, POSE_CAPACITY>,
    velocity_field: StateFieldId,
    velocity_store: &'a RobotStateStore<PlanarVelocity, VELOCITY_CAPACITY>,
    world_catalog: &'a WorldEntityCatalog<WORLD_CAPACITY>,
    gripper_field: Option<StateFieldId>,
    gripper_store: Option<&'a RobotStateStore<GripperObservation, GRIPPER_CAPACITY>>,
}

impl<'a, const POSE_CAPACITY: usize, const VELOCITY_CAPACITY: usize, const WORLD_CAPACITY: usize>
    RuntimeStateSource<'a, POSE_CAPACITY, VELOCITY_CAPACITY, WORLD_CAPACITY, 1>
{
    /// Binds read-only typed stores to the Agent state projection.
    #[must_use]
    pub const fn new(
        pose_store: &'a RobotStateStore<PlanarPose, POSE_CAPACITY>,
        pose_field: StateFieldId,
        velocity_store: &'a RobotStateStore<PlanarVelocity, VELOCITY_CAPACITY>,
        velocity_field: StateFieldId,
        world_catalog: &'a WorldEntityCatalog<WORLD_CAPACITY>,
    ) -> Self {
        Self {
            pose_field,
            pose_store,
            velocity_field,
            velocity_store,
            world_catalog,
            gripper_field: None,
            gripper_store: None,
        }
    }
}

impl<
    'a,
    const POSE_CAPACITY: usize,
    const VELOCITY_CAPACITY: usize,
    const WORLD_CAPACITY: usize,
    const GRIPPER_CAPACITY: usize,
> RuntimeStateSource<'a, POSE_CAPACITY, VELOCITY_CAPACITY, WORLD_CAPACITY, GRIPPER_CAPACITY>
{
    /// Binds a read-only gripper store in addition to robot and world stores.
    #[must_use]
    pub const fn with_gripper(
        pose_store: &'a RobotStateStore<PlanarPose, POSE_CAPACITY>,
        pose_field: StateFieldId,
        velocity_store: &'a RobotStateStore<PlanarVelocity, VELOCITY_CAPACITY>,
        velocity_field: StateFieldId,
        world_catalog: &'a WorldEntityCatalog<WORLD_CAPACITY>,
        gripper_store: &'a RobotStateStore<GripperObservation, GRIPPER_CAPACITY>,
        gripper_field: StateFieldId,
    ) -> Self {
        Self {
            pose_field,
            pose_store,
            velocity_field,
            velocity_store,
            world_catalog,
            gripper_field: Some(gripper_field),
            gripper_store: Some(gripper_store),
        }
    }
}

impl<
    const POSE_CAPACITY: usize,
    const VELOCITY_CAPACITY: usize,
    const WORLD_CAPACITY: usize,
    const GRIPPER_CAPACITY: usize,
> AgentStateSource
    for RuntimeStateSource<'_, POSE_CAPACITY, VELOCITY_CAPACITY, WORLD_CAPACITY, GRIPPER_CAPACITY>
{
    type Error = RuntimeStateSourceError;

    fn read_state(
        &mut self,
        query: AgentStateQuery,
        at: Timestamp,
    ) -> Result<AgentState, Self::Error> {
        match query {
            AgentStateQuery::RobotKinematics => {
                let pose = self
                    .pose_store
                    .read(self.pose_field, at)
                    .map_err(RuntimeStateSourceError::Pose)?;
                let pose = fresh_snapshot(&pose, at).map_err(|error| {
                    RuntimeStateSourceError::State(AgentStateError::StalePose(error))
                })?;
                let velocity = self
                    .velocity_store
                    .read(self.velocity_field, at)
                    .map_err(RuntimeStateSourceError::Velocity)?;
                let velocity = fresh_snapshot(&velocity, at).map_err(|error| {
                    RuntimeStateSourceError::State(AgentStateError::StaleVelocity(error))
                })?;
                AgentRobotKinematics::new(self.pose_field, pose, self.velocity_field, velocity, at)
                    .map(|state| AgentState::RobotKinematics(Box::new(state)))
                    .map_err(RuntimeStateSourceError::State)
            }
            AgentStateQuery::WorldScene => {
                let view = self
                    .world_catalog
                    .read_view(at)
                    .map_err(RuntimeStateSourceError::World)?;
                let count = view.len();
                if count > MAX_AGENT_WORLD_ENTITIES {
                    return Err(RuntimeStateSourceError::State(
                        AgentStateError::TooManyWorldEntities {
                            actual: count,
                            maximum: MAX_AGENT_WORLD_ENTITIES,
                        },
                    ));
                }
                let entities = view.iter().collect::<Vec<_>>();
                AgentWorldScene::new(view.scene_revision(), at, &entities)
                    .map(AgentState::WorldScene)
                    .map_err(RuntimeStateSourceError::State)
            }
            AgentStateQuery::GripperState => {
                let field = self
                    .gripper_field
                    .ok_or(RuntimeStateSourceError::GripperNotConfigured)?;
                let store = self
                    .gripper_store
                    .ok_or(RuntimeStateSourceError::GripperNotConfigured)?;
                let outcome = store
                    .read(field, at)
                    .map_err(RuntimeStateSourceError::Gripper)?;
                let snapshot = fresh_snapshot(&outcome, at).map_err(|error| {
                    RuntimeStateSourceError::State(AgentStateError::StaleGripper(error))
                })?;
                AgentGripperState::new(field, snapshot, at)
                    .map(|state| AgentState::GripperState(Box::new(state)))
                    .map_err(RuntimeStateSourceError::State)
            }
        }
    }
}

fn fresh_snapshot<T: Clone>(
    outcome: &StateReadOutcome<'_, T>,
    at: Timestamp,
) -> Result<kinetra_core::StateSnapshot<T>, StateFreshnessError> {
    let snapshot = outcome.snapshot().clone();
    snapshot.require_fresh_at(at).map(|()| snapshot)
}

/// Errors raised while reading the runtime-owned typed stores.
#[derive(Debug)]
pub enum RuntimeStateSourceError {
    /// The pose field could not be read.
    Pose(StateStoreError),
    /// The velocity field could not be read.
    Velocity(StateStoreError),
    /// The world catalog could not produce an all-fresh view.
    World(WorldEntityCatalogError),
    /// No gripper store was supplied to this source.
    GripperNotConfigured,
    /// The gripper field could not be read.
    Gripper(StateStoreError),
    /// The source stores returned a projection that failed Agent validation.
    State(AgentStateError),
}

impl fmt::Display for RuntimeStateSourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pose(error) => write!(formatter, "pose state read failed: {error}"),
            Self::Velocity(error) => write!(formatter, "velocity state read failed: {error}"),
            Self::World(error) => write!(formatter, "world state read failed: {error}"),
            Self::GripperNotConfigured => {
                formatter.write_str("gripper state source is not configured")
            }
            Self::Gripper(error) => write!(formatter, "gripper state read failed: {error}"),
            Self::State(error) => write!(formatter, "Agent state projection failed: {error}"),
        }
    }
}

impl Error for RuntimeStateSourceError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Pose(error) | Self::Velocity(error) | Self::Gripper(error) => Some(error),
            Self::World(error) => Some(error),
            Self::GripperNotConfigured => None,
            Self::State(error) => Some(error),
        }
    }
}

/// Errors raised by the local read-only Agent state edge.
#[derive(Debug)]
pub enum AgentStateReadError<E> {
    /// The request session differs from the adapter session.
    SessionMismatch {
        /// Session bound to the adapter.
        expected: kinetra_core::SessionId,
        /// Session supplied by the request.
        actual: kinetra_core::SessionId,
    },
    /// The adapter session was explicitly revoked.
    SessionRevoked {
        /// Authoritative revocation timestamp.
        revoked_at: Timestamp,
    },
    /// The requested read instant is outside the half-open session lease.
    SessionExpired {
        /// Exclusive session deadline.
        valid_until: Timestamp,
        /// Requested read instant.
        attempted_at: Timestamp,
    },
    /// The lease clock could not be compared with the request instant.
    Lease(SessionLeaseError),
    /// The local state source could not produce evidence.
    Source(E),
    /// The source returned an internally incoherent projection.
    State(AgentStateError),
}

impl<E: fmt::Display> fmt::Display for AgentStateReadError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SessionMismatch { expected, actual } => {
                write!(
                    formatter,
                    "state read session mismatch: expected {expected}, got {actual}"
                )
            }
            Self::SessionRevoked { revoked_at } => {
                write!(
                    formatter,
                    "state read session was revoked at {revoked_at:?}"
                )
            }
            Self::SessionExpired {
                valid_until,
                attempted_at,
            } => write!(
                formatter,
                "state read at {attempted_at:?} is outside session deadline {valid_until:?}"
            ),
            Self::Lease(error) => write!(formatter, "state read lease check failed: {error}"),
            Self::Source(error) => write!(formatter, "state source failed: {error}"),
            Self::State(error) => write!(formatter, "state projection is invalid: {error}"),
        }
    }
}

impl<E: Error + 'static> Error for AgentStateReadError<E> {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Lease(error) => Some(error),
            Self::Source(error) => Some(error),
            Self::State(error) => Some(error),
            Self::SessionMismatch { .. }
            | Self::SessionRevoked { .. }
            | Self::SessionExpired { .. } => None,
        }
    }
}

/// Invalid bounded Agent state projection or request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStateError {
    /// The session identity was zero.
    ZeroSession,
    /// A pose snapshot was not fresh or comparable at the requested instant.
    StalePose(StateFreshnessError),
    /// A velocity snapshot was not fresh or comparable at the requested instant.
    StaleVelocity(StateFreshnessError),
    /// A gripper observation was not fresh or comparable at the requested instant.
    StaleGripper(StateFreshnessError),
    /// A decoded pose snapshot had an invalid validity interval.
    InvalidPoseSnapshot(StateSnapshotError),
    /// A decoded velocity snapshot had an invalid validity interval.
    InvalidVelocitySnapshot(StateSnapshotError),
    /// A decoded gripper snapshot had an invalid validity interval.
    InvalidGripperSnapshot(StateSnapshotError),
    /// The two robot fields did not form a valid exact lineage.
    Lineage(StateViewLineageError),
    /// The world projection exceeded its fixed public bound.
    TooManyWorldEntities {
        /// Submitted entity count.
        actual: usize,
        /// Compiled maximum entity count.
        maximum: usize,
    },
    /// An entity appeared more than once in one public scene.
    DuplicateWorldEntity(WorldEntityId),
    /// An entity was stale at the requested read instant.
    StaleWorldEntity(WorldEntityId),
    /// An entity timestamp could not be compared with the read instant.
    InvalidWorldEntityTime {
        /// Entity whose time was invalid.
        entity_id: WorldEntityId,
        /// Underlying clock comparison failure.
        error: TimeError,
    },
    /// A decoded world entity failed core value validation.
    InvalidWorldEntity(WorldEntityValueError),
    /// The response query and projection family differed.
    QueryMismatch {
        /// Query supplied by the caller.
        expected: AgentStateQuery,
        /// Projection family returned by the source.
        actual: AgentStateQuery,
    },
    /// The source returned a projection captured at another instant.
    ReadTimeMismatch {
        /// Instant requested by the Agent.
        expected: Timestamp,
        /// Instant carried by the source projection.
        actual: Timestamp,
    },
}

impl fmt::Display for AgentStateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroSession => {
                formatter.write_str("agent state request needs a non-zero session")
            }
            Self::StalePose(error) => write!(formatter, "robot pose is not fresh: {error}"),
            Self::StaleVelocity(error) => write!(formatter, "robot velocity is not fresh: {error}"),
            Self::StaleGripper(error) => write!(formatter, "gripper state is not fresh: {error}"),
            Self::InvalidPoseSnapshot(error) => {
                write!(formatter, "robot pose snapshot is invalid: {error}")
            }
            Self::InvalidVelocitySnapshot(error) => {
                write!(formatter, "robot velocity snapshot is invalid: {error}")
            }
            Self::InvalidGripperSnapshot(error) => {
                write!(formatter, "gripper state snapshot is invalid: {error}")
            }
            Self::Lineage(error) => write!(formatter, "robot state lineage is invalid: {error}"),
            Self::TooManyWorldEntities { actual, maximum } => write!(
                formatter,
                "world state contains {actual} entities; maximum is {maximum}"
            ),
            Self::DuplicateWorldEntity(entity_id) => {
                write!(formatter, "world state repeats entity {entity_id}")
            }
            Self::StaleWorldEntity(entity_id) => {
                write!(formatter, "world entity {entity_id} is stale")
            }
            Self::InvalidWorldEntityTime { entity_id, error } => {
                write!(
                    formatter,
                    "world entity {entity_id} time is invalid: {error}"
                )
            }
            Self::InvalidWorldEntity(error) => {
                write!(formatter, "world entity is invalid: {error}")
            }
            Self::QueryMismatch { expected, actual } => {
                write!(formatter, "state query {expected:?} returned {actual:?}")
            }
            Self::ReadTimeMismatch { expected, actual } => write!(
                formatter,
                "state read time mismatch: expected {expected:?}, got {actual:?}"
            ),
        }
    }
}

impl Error for AgentStateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::StalePose(error) | Self::StaleVelocity(error) | Self::StaleGripper(error) => {
                Some(error)
            }
            Self::InvalidPoseSnapshot(error)
            | Self::InvalidVelocitySnapshot(error)
            | Self::InvalidGripperSnapshot(error) => Some(error),
            Self::Lineage(error) => Some(error),
            Self::InvalidWorldEntityTime { error, .. } => Some(error),
            Self::InvalidWorldEntity(error) => Some(error),
            Self::ZeroSession
            | Self::TooManyWorldEntities { .. }
            | Self::DuplicateWorldEntity(_)
            | Self::StaleWorldEntity(_)
            | Self::QueryMismatch { .. }
            | Self::ReadTimeMismatch { .. } => None,
        }
    }
}

fn ensure_non_zero(value: u128) -> Result<(), AgentStateError> {
    if value == 0 {
        Err(AgentStateError::ZeroSession)
    } else {
        Ok(())
    }
}

/// Validates a state request against one session and reads it from a local
/// source. This helper is kept separate from the adapter implementation so
/// the session/lease boundary remains explicit and testable.
pub(crate) fn read_from_session<S: AgentStateSource>(
    session: &kinetra_runtime::AgentSession,
    request: AgentStateRequest,
    source: &mut S,
) -> Result<AgentStateResponse, AgentStateReadError<S::Error>> {
    if request.session_id() != session.session_id() {
        return Err(AgentStateReadError::SessionMismatch {
            expected: session.session_id(),
            actual: request.session_id(),
        });
    }
    if let Some(revocation) = session.revocation() {
        return Err(AgentStateReadError::SessionRevoked {
            revoked_at: revocation.revoked_at(),
        });
    }
    if session
        .lease()
        .is_expired_at(request.at())
        .map_err(AgentStateReadError::Lease)?
    {
        return Err(AgentStateReadError::SessionExpired {
            valid_until: session.lease().valid_until(),
            attempted_at: request.at(),
        });
    }
    let state = source
        .read_state(request.query(), request.at())
        .map_err(AgentStateReadError::Source)?;
    AgentStateResponse::new(session.session_id(), request.query(), request.at(), state)
        .map_err(AgentStateReadError::State)
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use kinetra_core::{
        ClockDomain, DeviceId, FrameId, GripperForce, GripperObservation, GripperVelocity,
        GripperWidth, StateSourceId, StateVersion,
    };
    use kinetra_runtime::{
        CapabilityRegistry, RegistryCapacity, RobotStateStore, SkillRegistry, StateFieldDescriptor,
        WorldEntityCatalog,
    };

    use super::*;

    const SESSION: kinetra_core::SessionId = kinetra_core::SessionId::from_u128(1);
    const SOURCE: StateSourceId = StateSourceId::from_u128(2);
    const POSE_FIELD: StateFieldId = StateFieldId::from_u128(3);
    const VELOCITY_FIELD: StateFieldId = StateFieldId::from_u128(4);
    const GRIPPER_FIELD: StateFieldId = StateFieldId::from_u128(5);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::monotonic(1).expect("test clock"), nanos)
    }

    fn pose_snapshot() -> StateSnapshot<PlanarPose> {
        StateSnapshot::with_ttl(
            PlanarPose::new(FrameId::from_u128(5), 1.0, 2.0, 0.1).expect("pose"),
            StateVersion::new(1),
            SOURCE,
            time(10),
            std::time::Duration::from_nanos(100),
        )
        .expect("pose snapshot")
    }

    fn velocity_snapshot() -> StateSnapshot<PlanarVelocity> {
        StateSnapshot::with_ttl(
            PlanarVelocity::stationary(FrameId::from_u128(5)),
            StateVersion::new(2),
            SOURCE,
            time(10),
            std::time::Duration::from_nanos(100),
        )
        .expect("velocity snapshot")
    }

    fn gripper_snapshot() -> StateSnapshot<GripperObservation> {
        StateSnapshot::with_ttl(
            GripperObservation::new(
                DeviceId::from_u128(6),
                time(10),
                GripperWidth::new(20.0).expect("width"),
                GripperForce::new(1.0).expect("force"),
                GripperVelocity::new(0.0).expect("velocity"),
                true,
            ),
            StateVersion::new(3),
            SOURCE,
            time(10),
            std::time::Duration::from_nanos(100),
        )
        .expect("gripper snapshot")
    }

    fn world_entity(id: u128) -> WorldEntityRecord {
        WorldEntityRecord::new(
            WorldEntityId::from_u128(id),
            kinetra_core::WorldEntityClass::Object,
            kinetra_core::WorldEntityGeometry::point(
                PlanarPose::new(FrameId::from_u128(5), 0.0, 0.0, 0.0).expect("pose"),
            ),
            kinetra_core::WorldEntityConfidence::new(0.9).expect("confidence"),
            StateVersion::new(1),
            SOURCE,
            time(10),
            time(110),
        )
        .expect("entity")
    }

    fn retained_world_response() -> AgentStateResponse {
        AgentStateResponse::new(
            kinetra_core::SessionId::from_u128(7),
            AgentStateQuery::WorldScene,
            time(20),
            AgentState::WorldScene(
                AgentWorldScene::new(WorldSceneRevision::new(3), time(20), &[world_entity(8)])
                    .expect("original bounded World projection"),
            ),
        )
        .expect("original response")
    }

    #[test]
    fn delayed_world_selection_preserves_original_record_and_exclusive_validity() {
        let response = retained_world_response();
        for at in [20, 100, 109] {
            let selected = response
                .select_world_entity_at(
                    response.session_id(),
                    WorldSceneRevision::new(3),
                    WorldEntityId::from_u128(8),
                    StateVersion::new(1),
                    time(at),
                )
                .expect("fresh original selection at actual decision time");
            assert_eq!(selected.record(), world_entity(8));
            assert_eq!(selected.scene_revision(), WorldSceneRevision::new(3));
            assert_eq!(selected.record().observed_at(), time(10));
            assert_eq!(selected.record().valid_until(), time(110));
        }
        for at in [110, 111] {
            assert_eq!(
                response.select_world_entity_at(
                    response.session_id(),
                    WorldSceneRevision::new(3),
                    WorldEntityId::from_u128(8),
                    StateVersion::new(1),
                    time(at),
                ),
                Err(AgentWorldSelectionError::ExpiredEntity(
                    WorldEntityId::from_u128(8)
                ))
            );
        }
        assert_eq!(
            response,
            retained_world_response(),
            "decisions never refresh retained state"
        );
    }

    #[test]
    fn delayed_world_selection_rejects_context_substitution_and_retrospective_reads() {
        let response = retained_world_response();
        let select = |session, revision, entity, version, at| {
            response.select_world_entity_at(session, revision, entity, version, at)
        };
        let session = response.session_id();
        let revision = WorldSceneRevision::new(3);
        let entity = WorldEntityId::from_u128(8);
        let version = StateVersion::new(1);
        assert!(matches!(
            select(
                kinetra_core::SessionId::from_u128(9),
                revision,
                entity,
                version,
                time(20)
            ),
            Err(AgentWorldSelectionError::SessionMismatch { .. })
        ));
        assert!(matches!(
            select(
                session,
                WorldSceneRevision::new(4),
                entity,
                version,
                time(20)
            ),
            Err(AgentWorldSelectionError::SceneRevisionMismatch { .. })
        ));
        assert_eq!(
            select(
                session,
                revision,
                WorldEntityId::from_u128(9),
                version,
                time(20)
            ),
            Err(AgentWorldSelectionError::MissingEntity(
                WorldEntityId::from_u128(9)
            ))
        );
        assert!(matches!(
            select(session, revision, entity, StateVersion::new(2), time(20)),
            Err(AgentWorldSelectionError::StateVersionMismatch { .. })
        ));
        for at in [
            time(19),
            Timestamp::from_nanos(ClockDomain::monotonic(99).expect("foreign clock"), 20),
        ] {
            let error = select(session, revision, entity, version, at)
                .expect_err("future read or foreign clock is not usable context");
            assert!(matches!(
                error,
                AgentWorldSelectionError::InvalidDecisionTime(_)
            ));
            assert!(error.source().is_some(), "retain original time cause");
        }
        let other = AgentStateResponse::new(
            session,
            AgentStateQuery::RobotKinematics,
            time(20),
            AgentState::RobotKinematics(Box::new(
                AgentRobotKinematics::new(
                    POSE_FIELD,
                    pose_snapshot(),
                    VELOCITY_FIELD,
                    velocity_snapshot(),
                    time(20),
                )
                .expect("robot projection"),
            )),
        )
        .expect("robot response");
        assert_eq!(
            other.select_world_entity_at(session, revision, entity, version, time(20)),
            Err(AgentWorldSelectionError::WrongStateFamily(
                AgentStateQuery::RobotKinematics
            ))
        );
        assert_eq!(response, retained_world_response());
    }

    #[test]
    fn robot_projection_keeps_exact_lineage_and_values() {
        let state = AgentRobotKinematics::new(
            POSE_FIELD,
            pose_snapshot(),
            VELOCITY_FIELD,
            velocity_snapshot(),
            time(20),
        )
        .expect("fresh kinematics");
        assert_eq!(state.pose().state().x_meters().to_bits(), 1.0_f64.to_bits());
        assert_eq!(state.lineage().fields()[0].field_id(), POSE_FIELD);
        assert_eq!(state.lineage().fields()[1].field_id(), VELOCITY_FIELD);
    }

    #[test]
    fn robot_projection_rejects_stale_or_mixed_clock_values() {
        assert!(matches!(
            AgentRobotKinematics::new(
                POSE_FIELD,
                pose_snapshot(),
                VELOCITY_FIELD,
                velocity_snapshot(),
                time(110),
            ),
            Err(AgentStateError::StalePose(_))
        ));
        let other_clock = Timestamp::from_nanos(ClockDomain::monotonic(9).expect("clock"), 10);
        let velocity = StateSnapshot::with_ttl(
            PlanarVelocity::stationary(FrameId::from_u128(5)),
            StateVersion::new(2),
            SOURCE,
            other_clock,
            std::time::Duration::from_nanos(100),
        )
        .expect("snapshot");
        assert!(matches!(
            AgentRobotKinematics::new(
                POSE_FIELD,
                pose_snapshot(),
                VELOCITY_FIELD,
                velocity,
                time(20),
            ),
            Err(AgentStateError::StaleVelocity(_))
        ));
    }

    #[test]
    fn gripper_projection_rejects_stale_observation() {
        assert!(matches!(
            AgentGripperState::new(GRIPPER_FIELD, gripper_snapshot(), time(110)),
            Err(AgentStateError::StaleGripper(_))
        ));
    }

    #[test]
    fn world_projection_is_bounded_fresh_and_duplicate_free() {
        let scene = AgentWorldScene::new(
            WorldSceneRevision::new(4),
            time(20),
            &[world_entity(7), world_entity(8)],
        )
        .expect("scene");
        assert_eq!(scene.scene_revision(), WorldSceneRevision::new(4));
        assert_eq!(scene.entities().len(), 2);
        assert!(scene.entity(WorldEntityId::from_u128(8)).is_some());
        assert!(matches!(
            AgentWorldScene::new(
                WorldSceneRevision::new(5),
                time(20),
                &[world_entity(7), world_entity(7)],
            ),
            Err(AgentStateError::DuplicateWorldEntity(_))
        ));
    }

    #[test]
    fn response_rejects_query_substitution() {
        let state = AgentState::WorldScene(
            AgentWorldScene::new(WorldSceneRevision::new(1), time(20), &[]).expect("scene"),
        );
        assert!(matches!(
            AgentStateResponse::new(SESSION, AgentStateQuery::RobotKinematics, time(20), state),
            Err(AgentStateError::QueryMismatch { .. })
        ));
    }

    #[derive(Debug)]
    struct Source;

    impl AgentStateSource for Source {
        type Error = Infallible;

        fn read_state(
            &mut self,
            query: AgentStateQuery,
            at: Timestamp,
        ) -> Result<AgentState, Self::Error> {
            Ok(match query {
                AgentStateQuery::RobotKinematics => AgentState::RobotKinematics(Box::new(
                    AgentRobotKinematics::new(
                        POSE_FIELD,
                        pose_snapshot(),
                        VELOCITY_FIELD,
                        velocity_snapshot(),
                        at,
                    )
                    .expect("source state"),
                )),
                AgentStateQuery::WorldScene => AgentState::WorldScene(
                    AgentWorldScene::new(WorldSceneRevision::new(1), at, &[])
                        .expect("source state"),
                ),
                AgentStateQuery::GripperState => AgentState::GripperState(Box::new(
                    AgentGripperState::new(StateFieldId::from_u128(5), gripper_snapshot(), at)
                        .expect("source state"),
                )),
            })
        }
    }

    #[derive(Debug)]
    struct WrongTimeSource;

    impl AgentStateSource for WrongTimeSource {
        type Error = Infallible;

        fn read_state(
            &mut self,
            _query: AgentStateQuery,
            _at: Timestamp,
        ) -> Result<AgentState, Self::Error> {
            Ok(AgentState::WorldScene(
                AgentWorldScene::new(WorldSceneRevision::new(1), time(19), &[]).expect("scene"),
            ))
        }
    }

    #[test]
    fn source_trait_returns_only_session_checked_read_projection() {
        let lease = kinetra_runtime::SessionLease::new(SESSION, time(1), time(100)).expect("lease");
        let capabilities = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
        let skills = SkillRegistry::new(
            RegistryCapacity::new(1).expect("capacity"),
            kinetra_core::SkillRequirementLimit::new(1).expect("limit"),
        );
        let edge = kinetra_runtime::AgentEdge::new(
            capabilities,
            skills,
            RegistryCapacity::new(1).expect("capacity"),
        )
        .expect("edge");
        let session = kinetra_runtime::AgentSession::new(
            edge,
            kinetra_core::PrincipalId::from_u128(9),
            lease,
        );
        let request = AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(20))
            .expect("request");
        let response = read_from_session(&session, request, &mut Source).expect("read");
        assert_eq!(response.session_id(), SESSION);
        assert_eq!(response.query(), AgentStateQuery::WorldScene);
    }

    #[test]
    fn session_boundary_rejects_source_time_substitution() {
        let lease = kinetra_runtime::SessionLease::new(SESSION, time(1), time(100)).expect("lease");
        let capabilities = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
        let skills = SkillRegistry::new(
            RegistryCapacity::new(1).expect("capacity"),
            kinetra_core::SkillRequirementLimit::new(1).expect("limit"),
        );
        let edge = kinetra_runtime::AgentEdge::new(
            capabilities,
            skills,
            RegistryCapacity::new(1).expect("capacity"),
        )
        .expect("edge");
        let session = kinetra_runtime::AgentSession::new(
            edge,
            kinetra_core::PrincipalId::from_u128(9),
            lease,
        );
        let request = AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(20))
            .expect("request");
        assert!(matches!(
            read_from_session(&session, request, &mut WrongTimeSource),
            Err(AgentStateReadError::State(AgentStateError::ReadTimeMismatch {
                expected,
                actual,
            })) if expected == time(20) && actual == time(19)
        ));
    }

    #[derive(Debug, Clone, Copy)]
    struct PerceptionInput(kinetra_core::StateViewBinding<1>);

    impl kinetra_core::ModelStatePayload<1> for PerceptionInput {
        fn state_binding(&self) -> kinetra_core::StateViewBinding<1> {
            self.0
        }
    }

    fn perception_read_session() -> kinetra_runtime::AgentSession {
        let lease = kinetra_runtime::SessionLease::new(SESSION, time(1), time(200)).expect("lease");
        let capabilities = CapabilityRegistry::new(RegistryCapacity::new(1).expect("capacity"));
        let skills = SkillRegistry::new(
            RegistryCapacity::new(1).expect("capacity"),
            kinetra_core::SkillRequirementLimit::new(1).expect("limit"),
        );
        let edge = kinetra_runtime::AgentEdge::new(
            capabilities,
            skills,
            RegistryCapacity::new(1).expect("capacity"),
        )
        .expect("edge");
        kinetra_runtime::AgentSession::new(edge, kinetra_core::PrincipalId::from_u128(9), lease)
    }

    fn framed_world_response(response: &AgentStateResponse) -> AgentStateResponse {
        let runtime = kinetra_core::RuntimeId::new(50).expect("non-zero runtime");
        let generation = kinetra_core::RuntimeGenerationId::new(2).expect("generation");
        let correlation = kinetra_core::CorrelationId::new(51).expect("non-zero correlation");
        let mut bytes = Vec::new();
        let mut writer = crate::AgentFrameWriter::new(runtime, generation);
        writer
            .write(
                &mut bytes,
                correlation,
                &crate::AgentFrame::StateResponse(response.clone()),
            )
            .expect("bounded response frame");
        let mut reader = crate::AgentFrameReader::new(runtime, generation);
        let decoded = reader.read(&mut bytes.as_slice()).expect("decoded frame");
        assert_eq!(decoded.correlation_id(), correlation);
        let crate::AgentFrame::StateResponse(response) = decoded.into_frame() else {
            panic!("state response changed frame family");
        };
        response
    }

    fn perception_result()
    -> kinetra_core::BoundModelStateOutput<PerceptionInput, [WorldEntityRecord; 2], 1> {
        let binding = kinetra_core::StateViewBinding::new(kinetra_core::StateViewLineage::new(
            time(12),
            [kinetra_core::StateFieldLineage::new(
                StateFieldId::from_u128(40),
                StateSourceId::from_u128(41),
                StateVersion::new(3),
                time(10),
                time(110),
            )],
        ))
        .expect("fresh observation");
        let envelope = kinetra_core::ModelStateInput::new(
            kinetra_core::ModelId::from_u128(42),
            kinetra_core::ModelRevision::new(1).expect("non-zero revision"),
            kinetra_core::InferenceId::from_u128(43),
            kinetra_core::ExecutionId::from_u128(44),
            time(12),
            time(100),
            binding,
        )
        .expect("model request");
        let input = kinetra_core::BoundModelStateInput::new(envelope, PerceptionInput(binding))
            .expect("bound payload");
        let entities = [world_entity(7), world_entity(8)];
        kinetra_core::BoundModelStateOutput::new(input, entities, time(15))
            .expect("in-window model result")
    }

    #[test]
    fn model_published_world_reaches_agent_wire_without_refreshing_evidence() {
        let pose = RobotStateStore::<PlanarPose, 1>::new().expect("pose store");
        let velocity = RobotStateStore::<PlanarVelocity, 1>::new().expect("velocity store");
        let result = perception_result();
        let envelope = result.input().input();
        let entities = *result.output();
        let mut world = WorldEntityCatalog::<2>::new().expect("world catalog");
        let mut recorder = kinetra_runtime::BoundedEventRecorder::new(
            kinetra_core::EpisodeId::from_u128(45),
            kinetra_runtime::EventBufferCapacity::new(2).expect("event capacity"),
        );
        world
            .publish_model_frame_with_recording(
                &result,
                SOURCE,
                [
                    kinetra_core::EventId::from_u128(46),
                    kinetra_core::EventId::from_u128(47),
                ],
                &mut recorder,
                time(16),
            )
            .expect("atomic model frame publication");
        let mut source =
            RuntimeStateSource::new(&pose, POSE_FIELD, &velocity, VELOCITY_FIELD, &world);
        let session = perception_read_session();
        let request = AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(20))
            .expect("state request");
        let response = read_from_session(&session, request, &mut source)
            .expect("session-bound read of model-derived World");
        let decoded = framed_world_response(&response);
        assert_eq!(decoded, response);
        let AgentState::WorldScene(scene) = decoded.state() else {
            panic!("world query changed family");
        };
        assert_eq!(scene.scene_revision(), WorldSceneRevision::new(1));
        assert_eq!(scene.entities(), entities);
        let selected = scene
            .entity(WorldEntityId::from_u128(7))
            .expect("decoded entity");
        assert_eq!(
            world.validate_selection(selected, scene.scene_revision(), time(25)),
            Ok(selected)
        );
        assert!(matches!(
            read_from_session(
                &session,
                AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(110))
                    .expect("late read request"),
                &mut source
            ),
            Err(AgentStateReadError::Source(RuntimeStateSourceError::World(
                WorldEntityCatalogError::StaleEntity { .. }
            )))
        ));
        assert!(matches!(
            world.validate_selection(selected, scene.scene_revision(), time(110)),
            Err(WorldEntityCatalogError::StaleEntity { .. })
        ));
        assert_eq!(recorder.len(), 2);
        assert!(recorder.loss().is_none());
        for event in recorder.events() {
            assert_eq!(event.execution_id(), envelope.execution_id());
            assert_eq!(event.evidence_at(), time(10));
            assert_eq!(event.recorded_at(), time(16));
        }
        let newer = WorldEntityRecord::new(
            selected.entity_id(),
            selected.class(),
            selected.geometry(),
            selected.confidence(),
            StateVersion::new(2),
            selected.source(),
            time(30),
            time(130),
        )
        .expect("newer entity evidence");
        world
            .publish(newer)
            .expect("trusted publisher updates entity");
        assert!(matches!(
            world.validate_selection(selected, scene.scene_revision(), time(35)),
            Err(WorldEntityCatalogError::SceneRevisionMismatch { .. })
        ));
    }

    #[test]
    fn runtime_world_projection_accepts_limit_and_rejects_excess_without_truncation() {
        let pose = RobotStateStore::<PlanarPose, 1>::new().expect("pose store");
        let velocity = RobotStateStore::<PlanarVelocity, 1>::new().expect("velocity store");
        let mut world = WorldEntityCatalog::<65>::new().expect("world catalog");
        for index in 0..MAX_AGENT_WORLD_ENTITIES {
            world
                .publish(world_entity(index as u128 + 1))
                .expect("entity fits");
        }
        {
            let mut source =
                RuntimeStateSource::new(&pose, POSE_FIELD, &velocity, VELOCITY_FIELD, &world);
            let projection = source
                .read_state(AgentStateQuery::WorldScene, time(20))
                .expect("public limit fits");
            assert!(matches!(projection, AgentState::WorldScene(scene)
                if scene.entities().len() == MAX_AGENT_WORLD_ENTITIES));
        }
        world
            .publish(world_entity(65))
            .expect("catalog has one more slot");
        let revision = world.scene_revision();
        let mut source =
            RuntimeStateSource::new(&pose, POSE_FIELD, &velocity, VELOCITY_FIELD, &world);
        assert!(matches!(
            source.read_state(AgentStateQuery::WorldScene, time(20)),
            Err(RuntimeStateSourceError::State(
                AgentStateError::TooManyWorldEntities {
                    actual: 65,
                    maximum: MAX_AGENT_WORLD_ENTITIES,
                }
            ))
        ));
        assert_eq!(world.len(), 65);
        assert_eq!(world.scene_revision(), revision);
    }

    #[test]
    fn runtime_state_source_bridges_typed_stores_without_mutable_access() {
        let mut pose_store = RobotStateStore::<PlanarPose, 1>::new().expect("pose store");
        pose_store
            .register(StateFieldDescriptor::new(POSE_FIELD, SOURCE))
            .expect("pose field");
        pose_store
            .publish(POSE_FIELD, pose_snapshot())
            .expect("pose publication");

        let mut velocity_store =
            RobotStateStore::<PlanarVelocity, 1>::new().expect("velocity store");
        velocity_store
            .register(StateFieldDescriptor::new(VELOCITY_FIELD, SOURCE))
            .expect("velocity field");
        velocity_store
            .publish(VELOCITY_FIELD, velocity_snapshot())
            .expect("velocity publication");

        let mut world_catalog = WorldEntityCatalog::<2>::new().expect("world catalog");
        world_catalog
            .publish(world_entity(7))
            .expect("world entity");

        let mut gripper_store =
            RobotStateStore::<GripperObservation, 1>::new().expect("gripper store");
        gripper_store
            .register(StateFieldDescriptor::new(GRIPPER_FIELD, SOURCE))
            .expect("gripper field");
        gripper_store
            .publish(GRIPPER_FIELD, gripper_snapshot())
            .expect("gripper publication");

        let mut source = RuntimeStateSource::with_gripper(
            &pose_store,
            POSE_FIELD,
            &velocity_store,
            VELOCITY_FIELD,
            &world_catalog,
            &gripper_store,
            GRIPPER_FIELD,
        );
        let robot = source
            .read_state(AgentStateQuery::RobotKinematics, time(20))
            .expect("robot read");
        assert!(
            matches!(robot, AgentState::RobotKinematics(state) if state.lineage().fields().len() == 2)
        );
        let world = source
            .read_state(AgentStateQuery::WorldScene, time(20))
            .expect("world read");
        assert!(matches!(world, AgentState::WorldScene(state) if state.entities().len() == 1));
        let gripper = source
            .read_state(AgentStateQuery::GripperState, time(20))
            .expect("gripper read");
        assert!(matches!(
            gripper,
            AgentState::GripperState(state) if state.observation().state().contact()
        ));
    }
}
