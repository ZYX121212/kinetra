//! Strict Protobuf conversion for the bounded public Agent state edge.
//!
//! The wire projection is deliberately isomorphic to the local read model:
//! only `RobotKinematics`, `GripperState`, and `WorldScene` are supported,
//! every value carries provenance and an exclusive freshness deadline, and
//! world entity count is checked before ownership crosses the adapter boundary.

use std::{error::Error, fmt};

use kinetra_core::{
    ClockDomain, ClockId, ClockKind, GripperForce, GripperObservation, GripperVelocity,
    GripperWidth, PlanarPose, PlanarVelocity, StateFieldId, StateSnapshot, StateSourceId,
    StateVersion, Timestamp, WorldEntityClass, WorldEntityConfidence, WorldEntityGeometry,
    WorldEntityId, WorldEntityRecord,
};
use kinetra_protocol::{AgentProtocolError, agent_wire};

use crate::{
    AgentGripperState, AgentRobotKinematics, AgentState, AgentStateError, AgentStateQuery,
    AgentStateRejected, AgentStateRequest, AgentStateResponse, AgentWorldScene,
    MAX_AGENT_WORLD_ENTITIES,
};

/// Errors raised while decoding a public Agent state body.
#[derive(Debug)]
pub enum AgentStateWireError {
    /// A required identifier, timestamp, enum, or scalar was malformed.
    Protocol(AgentProtocolError),
    /// The decoded projection failed local bounded-state validation.
    State(AgentStateError),
}

impl fmt::Display for AgentStateWireError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protocol(error) => {
                write!(formatter, "invalid Agent state wire metadata: {error}")
            }
            Self::State(error) => write!(formatter, "invalid Agent state projection: {error}"),
        }
    }
}

impl Error for AgentStateWireError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Protocol(error) => Some(error),
            Self::State(error) => Some(error),
        }
    }
}

impl From<AgentProtocolError> for AgentStateWireError {
    fn from(error: AgentProtocolError) -> Self {
        Self::Protocol(error)
    }
}

/// Converts a validated local Agent state request to its wire body.
#[must_use]
pub fn encode_agent_state_request(value: AgentStateRequest) -> agent_wire::StateRequest {
    agent_wire::StateRequest {
        session_id: id(value.session_id().as_u128()),
        query: encode_query(value.query()) as i32,
        at: Some(encode_timestamp(value.at())),
    }
}

/// Decodes and validates a public Agent state request.
///
/// # Errors
///
/// Returns [`AgentStateWireError`] when an identity, query, or timestamp is
/// malformed.
pub fn decode_agent_state_request(
    value: agent_wire::StateRequest,
) -> Result<AgentStateRequest, AgentStateWireError> {
    AgentStateRequest::new(
        kinetra_core::SessionId::from_u128(parse_id(&value.session_id, "session_id")?),
        decode_query(value.query)?,
        decode_timestamp(&required(value.at, "at")?)?,
    )
    .map_err(AgentStateWireError::State)
}

/// Converts a validated local Agent state response to its wire body.
#[must_use]
pub fn encode_agent_state_response(value: &AgentStateResponse) -> agent_wire::StateResponse {
    let state = match value.state() {
        AgentState::RobotKinematics(kinematics) => {
            let fields = kinematics.lineage().fields();
            agent_wire::state_response::State::RobotKinematics(agent_wire::RobotKinematics {
                pose: Some(encode_pose_snapshot(
                    kinematics.pose(),
                    fields[0].field_id(),
                )),
                velocity: Some(encode_velocity_snapshot(
                    kinematics.velocity(),
                    fields[1].field_id(),
                )),
            })
        }
        AgentState::WorldScene(scene) => {
            agent_wire::state_response::State::WorldScene(agent_wire::WorldScene {
                scene_revision: scene.scene_revision().get(),
                entities: scene
                    .entities()
                    .iter()
                    .copied()
                    .map(encode_entity)
                    .collect(),
            })
        }
        AgentState::GripperState(gripper) => {
            agent_wire::state_response::State::GripperState(encode_gripper_state(gripper))
        }
    };
    agent_wire::StateResponse {
        session_id: id(value.session_id().as_u128()),
        at: Some(encode_timestamp(value.at())),
        state: Some(state),
    }
}

/// Decodes and validates a public Agent state response.
///
/// # Errors
///
/// Returns [`AgentStateWireError`] when required values are absent, metadata
/// is malformed, or the bounded projection fails freshness/lineage checks.
pub fn decode_agent_state_response(
    value: agent_wire::StateResponse,
) -> Result<AgentStateResponse, AgentStateWireError> {
    let session_id = kinetra_core::SessionId::from_u128(parse_id(&value.session_id, "session_id")?);
    let at = decode_timestamp(&required(value.at, "at")?)?;
    let state = match required(value.state, "state")? {
        agent_wire::state_response::State::RobotKinematics(kinematics) => {
            let pose = decode_pose_snapshot(required(kinematics.pose, "pose")?)?;
            let velocity = decode_velocity_snapshot(required(kinematics.velocity, "velocity")?)?;
            AgentState::RobotKinematics(Box::new(
                AgentRobotKinematics::new(pose.0, pose.1, velocity.0, velocity.1, at)
                    .map_err(AgentStateWireError::State)?,
            ))
        }
        agent_wire::state_response::State::WorldScene(scene) => {
            if scene.entities.len() > MAX_AGENT_WORLD_ENTITIES {
                return Err(AgentStateWireError::State(
                    AgentStateError::TooManyWorldEntities {
                        actual: scene.entities.len(),
                        maximum: MAX_AGENT_WORLD_ENTITIES,
                    },
                ));
            }
            let entities = scene
                .entities
                .into_iter()
                .map(decode_entity)
                .collect::<Result<Vec<_>, _>>()?;
            AgentState::WorldScene(
                AgentWorldScene::new(
                    kinetra_core::WorldSceneRevision::new(scene.scene_revision),
                    at,
                    &entities,
                )
                .map_err(AgentStateWireError::State)?,
            )
        }
        agent_wire::state_response::State::GripperState(gripper) => {
            AgentState::GripperState(Box::new(decode_gripper_state(gripper, at)?))
        }
    };
    AgentStateResponse::new(session_id, state.query(), at, state)
        .map_err(AgentStateWireError::State)
}

/// Converts a deterministic state-read rejection to its wire body.
#[must_use]
pub fn encode_agent_state_rejected(value: AgentStateRejected) -> agent_wire::StateRejected {
    agent_wire::StateRejected {
        session_id: id(value.session_id().as_u128()),
        code: encode_rejection_code(value.code()) as i32,
        rejected_at: Some(encode_timestamp(value.rejected_at())),
    }
}

/// Decodes and validates a deterministic state-read rejection.
///
/// # Errors
///
/// Returns [`AgentStateWireError`] when the session, rejection code, or
/// timestamp is malformed.
pub fn decode_agent_state_rejected(
    value: agent_wire::StateRejected,
) -> Result<AgentStateRejected, AgentStateWireError> {
    AgentStateRejected::new(
        kinetra_core::SessionId::from_u128(parse_id(&value.session_id, "session_id")?),
        decode_rejection_code(value.code)?,
        decode_timestamp(&required(value.rejected_at, "rejected_at")?)?,
    )
    .map_err(AgentStateWireError::Protocol)
}

fn encode_pose_snapshot(
    snapshot: &StateSnapshot<PlanarPose>,
    field_id: StateFieldId,
) -> agent_wire::PlanarPoseSnapshot {
    let value = snapshot.state();
    agent_wire::PlanarPoseSnapshot {
        field_id: id(field_id.as_u128()),
        source_id: id(snapshot.source().as_u128()),
        version: snapshot.version().get(),
        observed_at: Some(encode_timestamp(snapshot.observed_at())),
        valid_until: Some(encode_timestamp(snapshot.valid_until())),
        value: Some(agent_wire::PlanarPose {
            frame_id: id(value.frame().as_u128()),
            x_meters: value.x_meters(),
            y_meters: value.y_meters(),
            heading_radians: value.heading_radians(),
        }),
    }
}

fn encode_velocity_snapshot(
    snapshot: &StateSnapshot<PlanarVelocity>,
    field_id: StateFieldId,
) -> agent_wire::PlanarVelocitySnapshot {
    let value = snapshot.state();
    agent_wire::PlanarVelocitySnapshot {
        field_id: id(field_id.as_u128()),
        source_id: id(snapshot.source().as_u128()),
        version: snapshot.version().get(),
        observed_at: Some(encode_timestamp(snapshot.observed_at())),
        valid_until: Some(encode_timestamp(snapshot.valid_until())),
        value: Some(agent_wire::PlanarVelocity {
            frame_id: id(value.frame().as_u128()),
            x_meters_per_second: value.x_meters_per_second(),
            y_meters_per_second: value.y_meters_per_second(),
            yaw_radians_per_second: value.yaw_radians_per_second(),
        }),
    }
}

fn encode_gripper_state(value: &AgentGripperState) -> agent_wire::GripperState {
    let snapshot = value.observation();
    let observation = snapshot.state();
    agent_wire::GripperState {
        field_id: id(value.field_id().as_u128()),
        source_id: id(snapshot.source().as_u128()),
        version: snapshot.version().get(),
        observed_at: Some(encode_timestamp(snapshot.observed_at())),
        valid_until: Some(encode_timestamp(snapshot.valid_until())),
        value: Some(agent_wire::GripperObservation {
            device_id: id(observation.device_id().as_u128()),
            width_millimetres: observation.width().millimetres(),
            force_newtons: observation.force().newtons(),
            velocity_millimetres_per_second: observation.velocity().millimetres_per_second(),
            contact: observation.contact(),
        }),
    }
}

fn decode_gripper_state(
    value: agent_wire::GripperState,
    at: Timestamp,
) -> Result<AgentGripperState, AgentStateWireError> {
    let observation = required(value.value, "gripper.value")?;
    let observation = GripperObservation::new(
        kinetra_core::DeviceId::from_u128(parse_nonzero_id(&observation.device_id, "device_id")?),
        decode_timestamp(&required(value.observed_at.clone(), "gripper.observed_at")?)?,
        GripperWidth::new(observation.width_millimetres)
            .map_err(AgentProtocolError::InvalidGripper)?,
        GripperForce::new(observation.force_newtons).map_err(AgentProtocolError::InvalidGripper)?,
        GripperVelocity::new(observation.velocity_millimetres_per_second)
            .map_err(AgentProtocolError::InvalidGripper)?,
        observation.contact,
    );
    let snapshot = StateSnapshot::new(
        observation,
        StateVersion::new(value.version),
        StateSourceId::from_u128(parse_nonzero_id(&value.source_id, "source_id")?),
        decode_timestamp(&required(value.observed_at, "gripper.observed_at")?)?,
        decode_timestamp(&required(value.valid_until, "gripper.valid_until")?)?,
    )
    .map_err(|error| AgentStateWireError::State(AgentStateError::InvalidGripperSnapshot(error)))?;
    AgentGripperState::new(
        StateFieldId::from_u128(parse_nonzero_id(&value.field_id, "field_id")?),
        snapshot,
        at,
    )
    .map_err(AgentStateWireError::State)
}

fn decode_pose_snapshot(
    value: agent_wire::PlanarPoseSnapshot,
) -> Result<(StateFieldId, StateSnapshot<PlanarPose>), AgentStateWireError> {
    let pose = required(value.value, "pose.value")?;
    let pose = PlanarPose::new(
        kinetra_core::FrameId::from_u128(parse_nonzero_id(&pose.frame_id, "frame_id")?),
        pose.x_meters,
        pose.y_meters,
        pose.heading_radians,
    )
    .map_err(AgentProtocolError::InvalidPose)?;
    let snapshot = StateSnapshot::new(
        pose,
        StateVersion::new(value.version),
        StateSourceId::from_u128(parse_nonzero_id(&value.source_id, "source_id")?),
        decode_timestamp(&required(value.observed_at, "pose.observed_at")?)?,
        decode_timestamp(&required(value.valid_until, "pose.valid_until")?)?,
    )
    .map_err(|error| AgentStateWireError::State(AgentStateError::InvalidPoseSnapshot(error)))?;
    Ok((
        StateFieldId::from_u128(parse_nonzero_id(&value.field_id, "field_id")?),
        snapshot,
    ))
}

fn decode_velocity_snapshot(
    value: agent_wire::PlanarVelocitySnapshot,
) -> Result<(StateFieldId, StateSnapshot<PlanarVelocity>), AgentStateWireError> {
    let velocity = required(value.value, "velocity.value")?;
    let velocity = PlanarVelocity::new(
        kinetra_core::FrameId::from_u128(parse_nonzero_id(&velocity.frame_id, "frame_id")?),
        velocity.x_meters_per_second,
        velocity.y_meters_per_second,
        velocity.yaw_radians_per_second,
    )
    .map_err(AgentProtocolError::InvalidPose)?;
    let snapshot = StateSnapshot::new(
        velocity,
        StateVersion::new(value.version),
        StateSourceId::from_u128(parse_nonzero_id(&value.source_id, "source_id")?),
        decode_timestamp(&required(value.observed_at, "velocity.observed_at")?)?,
        decode_timestamp(&required(value.valid_until, "velocity.valid_until")?)?,
    )
    .map_err(|error| AgentStateWireError::State(AgentStateError::InvalidVelocitySnapshot(error)))?;
    Ok((
        StateFieldId::from_u128(parse_nonzero_id(&value.field_id, "field_id")?),
        snapshot,
    ))
}

fn encode_entity(value: WorldEntityRecord) -> agent_wire::WorldEntity {
    let geometry = match value.geometry() {
        WorldEntityGeometry::Point { pose } => {
            agent_wire::world_entity::Geometry::Point(encode_pose(pose))
        }
        WorldEntityGeometry::Box {
            pose,
            half_extent_x_meters,
            half_extent_y_meters,
        } => agent_wire::world_entity::Geometry::Box(agent_wire::PlanarBox {
            center: Some(encode_pose(pose)),
            half_extent_x_meters,
            half_extent_y_meters,
        }),
    };
    agent_wire::WorldEntity {
        entity_id: id(value.entity_id().as_u128()),
        class: encode_class(value.class()) as i32,
        confidence: value.confidence().get(),
        version: value.version().get(),
        source_id: id(value.source().as_u128()),
        observed_at: Some(encode_timestamp(value.observed_at())),
        valid_until: Some(encode_timestamp(value.valid_until())),
        geometry: Some(geometry),
    }
}

fn decode_entity(value: agent_wire::WorldEntity) -> Result<WorldEntityRecord, AgentStateWireError> {
    let geometry = match required(value.geometry, "entity.geometry")? {
        agent_wire::world_entity::Geometry::Point(pose) => {
            WorldEntityGeometry::point(decode_pose(&pose)?)
        }
        agent_wire::world_entity::Geometry::Box(box_value) => WorldEntityGeometry::planar_box(
            decode_pose(&required(box_value.center, "entity.box.center")?)?,
            box_value.half_extent_x_meters,
            box_value.half_extent_y_meters,
        )
        .map_err(|error| AgentStateWireError::State(AgentStateError::InvalidWorldEntity(error)))?,
    };
    WorldEntityRecord::new(
        WorldEntityId::from_u128(parse_nonzero_id(&value.entity_id, "entity_id")?),
        decode_class(value.class)?,
        geometry,
        WorldEntityConfidence::new(value.confidence).map_err(|error| {
            AgentStateWireError::State(AgentStateError::InvalidWorldEntity(error))
        })?,
        StateVersion::new(value.version),
        StateSourceId::from_u128(parse_nonzero_id(&value.source_id, "source_id")?),
        decode_timestamp(&required(value.observed_at, "entity.observed_at")?)?,
        decode_timestamp(&required(value.valid_until, "entity.valid_until")?)?,
    )
    .map_err(|error| AgentStateWireError::State(AgentStateError::InvalidWorldEntity(error)))
}

fn encode_pose(value: PlanarPose) -> agent_wire::PlanarPose {
    agent_wire::PlanarPose {
        frame_id: id(value.frame().as_u128()),
        x_meters: value.x_meters(),
        y_meters: value.y_meters(),
        heading_radians: value.heading_radians(),
    }
}

fn decode_pose(value: &agent_wire::PlanarPose) -> Result<PlanarPose, AgentStateWireError> {
    PlanarPose::new(
        kinetra_core::FrameId::from_u128(parse_nonzero_id(&value.frame_id, "frame_id")?),
        value.x_meters,
        value.y_meters,
        value.heading_radians,
    )
    .map_err(|error| AgentStateWireError::Protocol(AgentProtocolError::InvalidPose(error)))
}

fn encode_query(value: AgentStateQuery) -> agent_wire::StateQuery {
    match value {
        AgentStateQuery::RobotKinematics => agent_wire::StateQuery::RobotKinematics,
        AgentStateQuery::WorldScene => agent_wire::StateQuery::WorldScene,
        AgentStateQuery::GripperState => agent_wire::StateQuery::GripperState,
    }
}

fn encode_rejection_code(value: kinetra_protocol::AgentRejectionCode) -> agent_wire::RejectionCode {
    match value {
        kinetra_protocol::AgentRejectionCode::Invalid => agent_wire::RejectionCode::Invalid,
        kinetra_protocol::AgentRejectionCode::Busy => agent_wire::RejectionCode::Busy,
        kinetra_protocol::AgentRejectionCode::Expired => agent_wire::RejectionCode::Expired,
        kinetra_protocol::AgentRejectionCode::Unauthorized => {
            agent_wire::RejectionCode::Unauthorized
        }
    }
}

fn decode_rejection_code(
    value: i32,
) -> Result<kinetra_protocol::AgentRejectionCode, AgentStateWireError> {
    match agent_wire::RejectionCode::try_from(value)
        .map_err(|_| AgentProtocolError::InvalidArgument("state rejection code"))?
    {
        agent_wire::RejectionCode::Invalid => Ok(kinetra_protocol::AgentRejectionCode::Invalid),
        agent_wire::RejectionCode::Busy => Ok(kinetra_protocol::AgentRejectionCode::Busy),
        agent_wire::RejectionCode::Expired => Ok(kinetra_protocol::AgentRejectionCode::Expired),
        agent_wire::RejectionCode::Unauthorized => {
            Ok(kinetra_protocol::AgentRejectionCode::Unauthorized)
        }
        agent_wire::RejectionCode::Unspecified => {
            Err(AgentProtocolError::InvalidArgument("state rejection code").into())
        }
    }
}

fn decode_query(value: i32) -> Result<AgentStateQuery, AgentStateWireError> {
    match agent_wire::StateQuery::try_from(value)
        .map_err(|_| AgentProtocolError::InvalidArgument("state query"))?
    {
        agent_wire::StateQuery::RobotKinematics => Ok(AgentStateQuery::RobotKinematics),
        agent_wire::StateQuery::WorldScene => Ok(AgentStateQuery::WorldScene),
        agent_wire::StateQuery::GripperState => Ok(AgentStateQuery::GripperState),
        agent_wire::StateQuery::Unspecified => {
            Err(AgentProtocolError::InvalidArgument("state query").into())
        }
    }
}

fn encode_class(value: WorldEntityClass) -> agent_wire::WorldEntityClass {
    match value {
        WorldEntityClass::Human => agent_wire::WorldEntityClass::Human,
        WorldEntityClass::Object => agent_wire::WorldEntityClass::Object,
        WorldEntityClass::Obstacle => agent_wire::WorldEntityClass::Obstacle,
        WorldEntityClass::Landmark => agent_wire::WorldEntityClass::Landmark,
        WorldEntityClass::Unknown => agent_wire::WorldEntityClass::Unknown,
    }
}

fn decode_class(value: i32) -> Result<WorldEntityClass, AgentStateWireError> {
    match agent_wire::WorldEntityClass::try_from(value)
        .map_err(|_| AgentProtocolError::InvalidArgument("world entity class"))?
    {
        agent_wire::WorldEntityClass::Human => Ok(WorldEntityClass::Human),
        agent_wire::WorldEntityClass::Object => Ok(WorldEntityClass::Object),
        agent_wire::WorldEntityClass::Obstacle => Ok(WorldEntityClass::Obstacle),
        agent_wire::WorldEntityClass::Landmark => Ok(WorldEntityClass::Landmark),
        agent_wire::WorldEntityClass::Unknown => Ok(WorldEntityClass::Unknown),
        agent_wire::WorldEntityClass::Unspecified => {
            Err(AgentProtocolError::InvalidArgument("world entity class").into())
        }
    }
}

fn id(value: u128) -> Vec<u8> {
    value.to_be_bytes().to_vec()
}

fn parse_id(bytes: &[u8], field: &'static str) -> Result<u128, AgentProtocolError> {
    let value: [u8; 16] = bytes
        .try_into()
        .map_err(|_| AgentProtocolError::IdentifierLength {
            field,
            actual: bytes.len(),
        })?;
    Ok(u128::from_be_bytes(value))
}

fn parse_nonzero_id(bytes: &[u8], field: &'static str) -> Result<u128, AgentProtocolError> {
    let value = parse_id(bytes, field)?;
    if value == 0 {
        return Err(AgentProtocolError::ZeroIdentifier(field));
    }
    Ok(value)
}

fn required<T>(value: Option<T>, field: &'static str) -> Result<T, AgentProtocolError> {
    value.ok_or(AgentProtocolError::MissingField(field))
}

fn encode_timestamp(value: Timestamp) -> agent_wire::Timestamp {
    agent_wire::Timestamp {
        kind: match value.domain().kind() {
            ClockKind::Monotonic => agent_wire::ClockKind::Monotonic,
            ClockKind::Realtime => agent_wire::ClockKind::Realtime,
            ClockKind::Simulation => agent_wire::ClockKind::Simulation,
            ClockKind::External => agent_wire::ClockKind::External,
        } as i32,
        clock_id: id(value.domain().id().get()),
        nanos: value.as_nanos(),
    }
}

fn decode_timestamp(value: &agent_wire::Timestamp) -> Result<Timestamp, AgentProtocolError> {
    let kind = match agent_wire::ClockKind::try_from(value.kind)
        .map_err(|_| AgentProtocolError::InvalidTimestamp("clock kind"))?
    {
        agent_wire::ClockKind::Monotonic => ClockKind::Monotonic,
        agent_wire::ClockKind::Realtime => ClockKind::Realtime,
        agent_wire::ClockKind::Simulation => ClockKind::Simulation,
        agent_wire::ClockKind::External => ClockKind::External,
        agent_wire::ClockKind::Unspecified => {
            return Err(AgentProtocolError::InvalidTimestamp("clock kind"));
        }
    };
    let clock_id = ClockId::new(parse_nonzero_id(&value.clock_id, "clock_id")?)
        .ok_or(AgentProtocolError::InvalidTimestamp("clock id"))?;
    Ok(Timestamp::from_nanos(
        ClockDomain::new(kind, clock_id),
        value.nanos,
    ))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use kinetra_core::{
        ClockDomain, DeviceId, FrameId, GripperForce, GripperObservation, GripperVelocity,
        GripperWidth, WorldSceneRevision,
    };

    use super::*;

    const SESSION: kinetra_core::SessionId = kinetra_core::SessionId::from_u128(1);
    const SOURCE: StateSourceId = StateSourceId::from_u128(2);
    const POSE_FIELD: StateFieldId = StateFieldId::from_u128(3);
    const VELOCITY_FIELD: StateFieldId = StateFieldId::from_u128(4);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::monotonic(7).expect("clock"), nanos)
    }

    fn robot_response() -> AgentStateResponse {
        let pose = StateSnapshot::with_ttl(
            PlanarPose::new(FrameId::from_u128(5), 1.0, 2.0, 0.25).expect("pose"),
            StateVersion::new(10),
            SOURCE,
            time(10),
            Duration::from_nanos(100),
        )
        .expect("pose snapshot");
        let velocity = StateSnapshot::with_ttl(
            PlanarVelocity::new(FrameId::from_u128(5), 0.1, -0.2, 0.3).expect("velocity"),
            StateVersion::new(11),
            SOURCE,
            time(10),
            Duration::from_nanos(100),
        )
        .expect("velocity snapshot");
        let state = AgentRobotKinematics::new(POSE_FIELD, pose, VELOCITY_FIELD, velocity, time(20))
            .expect("kinematics");
        AgentStateResponse::new(
            SESSION,
            AgentStateQuery::RobotKinematics,
            time(20),
            AgentState::RobotKinematics(Box::new(state)),
        )
        .expect("response")
    }

    fn world_response() -> AgentStateResponse {
        let entity = WorldEntityRecord::new(
            WorldEntityId::from_u128(20),
            WorldEntityClass::Obstacle,
            WorldEntityGeometry::planar_box(
                PlanarPose::new(FrameId::from_u128(5), 3.0, 4.0, 0.0).expect("pose"),
                0.5,
                0.25,
            )
            .expect("box"),
            WorldEntityConfidence::new(0.8).expect("confidence"),
            StateVersion::new(12),
            SOURCE,
            time(10),
            time(100),
        )
        .expect("entity");
        let state =
            AgentWorldScene::new(WorldSceneRevision::new(4), time(20), &[entity]).expect("scene");
        AgentStateResponse::new(
            SESSION,
            AgentStateQuery::WorldScene,
            time(20),
            AgentState::WorldScene(state),
        )
        .expect("response")
    }

    fn gripper_response() -> AgentStateResponse {
        let state = AgentGripperState::new(
            StateFieldId::from_u128(6),
            StateSnapshot::with_ttl(
                GripperObservation::new(
                    DeviceId::from_u128(7),
                    time(10),
                    GripperWidth::new(21.0).expect("width"),
                    GripperForce::new(2.5).expect("force"),
                    GripperVelocity::new(0.0).expect("velocity"),
                    true,
                ),
                StateVersion::new(13),
                SOURCE,
                time(10),
                Duration::from_nanos(100),
            )
            .expect("gripper snapshot"),
            time(20),
        )
        .expect("gripper state");
        AgentStateResponse::new(
            SESSION,
            AgentStateQuery::GripperState,
            time(20),
            AgentState::GripperState(Box::new(state)),
        )
        .expect("response")
    }

    #[test]
    fn request_round_trip_preserves_query_session_and_read_time() {
        let request = AgentStateRequest::new(SESSION, AgentStateQuery::WorldScene, time(20))
            .expect("request");
        let wire = encode_agent_state_request(request);
        assert_eq!(decode_agent_state_request(wire).expect("decode"), request);
    }

    #[test]
    fn rejection_round_trip_preserves_identity_code_and_time() {
        let rejection = AgentStateRejected::new(
            SESSION,
            kinetra_protocol::AgentRejectionCode::Expired,
            time(30),
        )
        .expect("rejection");
        let wire = encode_agent_state_rejected(rejection);
        assert_eq!(
            decode_agent_state_rejected(wire).expect("decode"),
            rejection
        );
    }

    #[test]
    fn robot_response_round_trip_preserves_lineage_and_values() {
        let response = robot_response();
        let wire = encode_agent_state_response(&response);
        let decoded = decode_agent_state_response(wire).expect("decode");
        assert_eq!(decoded, response);
        let AgentState::RobotKinematics(state) = decoded.state() else {
            panic!("robot response changed query family");
        };
        assert_eq!(state.lineage().fields()[0].field_id(), POSE_FIELD);
        assert_eq!(state.pose().state().x_meters().to_bits(), 1.0_f64.to_bits());
    }

    #[test]
    fn world_response_round_trip_preserves_scene_revision_and_geometry() {
        let response = world_response();
        let wire = encode_agent_state_response(&response);
        let decoded = decode_agent_state_response(wire).expect("decode");
        assert_eq!(decoded, response);
        let AgentState::WorldScene(scene) = decoded.state() else {
            panic!("world response changed query family");
        };
        assert_eq!(scene.scene_revision(), WorldSceneRevision::new(4));
        assert_eq!(scene.entities().len(), 1);
        assert!(matches!(
            scene.entities()[0].geometry(),
            WorldEntityGeometry::Box { .. }
        ));
    }

    #[test]
    fn gripper_response_round_trip_preserves_provenance_and_measurements() {
        let response = gripper_response();
        let wire = encode_agent_state_response(&response);
        let decoded = decode_agent_state_response(wire).expect("decode");
        assert_eq!(decoded, response);
        let AgentState::GripperState(state) = decoded.state() else {
            panic!("gripper response changed query family");
        };
        assert_eq!(state.field_id(), StateFieldId::from_u128(6));
        assert!(state.observation().state().contact());
        assert_eq!(
            state.observation().state().width().millimetres().to_bits(),
            21.0_f64.to_bits()
        );
    }

    #[test]
    fn malformed_state_wire_fails_closed_before_projection() {
        let mut wire = encode_agent_state_response(&robot_response());
        wire.session_id.clear();
        assert!(matches!(
            decode_agent_state_response(wire),
            Err(AgentStateWireError::Protocol(
                AgentProtocolError::IdentifierLength {
                    field: "session_id",
                    ..
                }
            ))
        ));

        let mut wire = encode_agent_state_response(&world_response());
        wire.state = Some(agent_wire::state_response::State::WorldScene(
            agent_wire::WorldScene {
                scene_revision: 1,
                entities: (0..=MAX_AGENT_WORLD_ENTITIES)
                    .map(|_| agent_wire::WorldEntity::default())
                    .collect(),
            },
        ));
        assert!(matches!(
            decode_agent_state_response(wire),
            Err(AgentStateWireError::State(
                AgentStateError::TooManyWorldEntities { .. }
            ))
        ));

        let mut wire = encode_agent_state_response(&robot_response());
        let agent_wire::state_response::State::RobotKinematics(kinematics) =
            wire.state.as_mut().expect("robot state")
        else {
            panic!("robot response changed variant");
        };
        kinematics.pose.as_mut().expect("pose").valid_until = Some(encode_timestamp(time(15)));
        assert!(matches!(
            decode_agent_state_response(wire),
            Err(AgentStateWireError::State(AgentStateError::StalePose(_)))
        ));

        let mut wire = encode_agent_state_response(&gripper_response());
        let agent_wire::state_response::State::GripperState(gripper) =
            wire.state.as_mut().expect("gripper state")
        else {
            panic!("gripper response changed variant");
        };
        gripper.value.as_mut().expect("gripper value").force_newtons = f64::NAN;
        assert!(matches!(
            decode_agent_state_response(wire),
            Err(AgentStateWireError::Protocol(
                AgentProtocolError::InvalidGripper(_)
            ))
        ));

        let mut wire = encode_agent_state_rejected(
            AgentStateRejected::new(
                SESSION,
                kinetra_protocol::AgentRejectionCode::Invalid,
                time(31),
            )
            .expect("rejection"),
        );
        wire.code = 0;
        assert!(matches!(
            decode_agent_state_rejected(wire),
            Err(AgentStateWireError::Protocol(
                AgentProtocolError::InvalidArgument("state rejection code")
            ))
        ));
    }
}
