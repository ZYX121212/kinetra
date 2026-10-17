use std::{
    cell::{Cell, RefCell},
    error::Error,
    f64::consts::{PI, TAU},
    fmt,
};

use kinetra_core::{
    Device, DeviceDispatchAck, DeviceDispatchAckError, DeviceId, DispatchableAction, FrameId,
    Health, HealthStatus, MotionAction, MotionDevice, MotionObservation, MotionValueError,
    PlanarPose, PlanarVelocity, Timestamp,
};
use mujoco_rs::{
    mujoco_version,
    wrappers::{
        MjData, MjModel,
        mj_model::{MjtIntegrator, MjtObj, MjtSolver},
    },
};
use sha2::{Digest, Sha256};

use crate::{
    mapping::{MappingError, WheelCommand, map_velocity},
    simulation_time::{STEP_NANOS, SimulationClock, SimulationClockError},
};

const MODEL: &str = include_str!("../resources/differential_drive.xml");
const MODEL_SHA256: [u8; 32] = [
    0x0c, 0xd9, 0x76, 0x22, 0xac, 0x45, 0xc4, 0x29, 0x66, 0xa1, 0xb7, 0xdf, 0x9b, 0xaa, 0x67, 0x93,
    0xe2, 0x9a, 0x97, 0x92, 0x0c, 0x0f, 0x44, 0x72, 0x65, 0x74, 0xea, 0xf8, 0xd6, 0x01, 0x22, 0x94,
];
const REQUIRED_MUJOCO_VERSION: &str = "3.12.0";
const EXPECTED_ARENA_BYTES: i64 = 1_048_576;
const STOPPED_EPSILON: f64 = 1.0e-4;
const PLANAR_EPSILON: f64 = 1.0e-9;
const SIMULATION_SECONDS_EPSILON: f64 = 1.0e-9;

#[derive(Debug, Clone, Copy)]
struct ActuatorIds {
    left: usize,
    right: usize,
}

#[derive(Debug)]
struct EngineState {
    actuators: ActuatorIds,
    clock: SimulationClock,
    data: MjData<Box<MjModel>>,
}

#[derive(Debug)]
pub(crate) struct PreparedMujocoDevice {
    state: EngineState,
}

#[derive(Debug)]
pub(crate) struct MujocoMotionDevice {
    advance_to: Cell<Option<Timestamp>>,
    body_frame: FrameId,
    device_id: DeviceId,
    map_frame: FrameId,
    movement_step_nanos: u64,
    state: RefCell<EngineState>,
}

impl PreparedMujocoDevice {
    pub(crate) fn load(clock: SimulationClock) -> Result<Self, MujocoDeviceError> {
        validate_model_digest()?;
        if mujoco_version() != REQUIRED_MUJOCO_VERSION {
            return Err(MujocoDeviceError::Contract(format!(
                "linked MuJoCo version {} does not equal {REQUIRED_MUJOCO_VERSION}",
                mujoco_version()
            )));
        }

        let model = MjModel::from_xml_string(MODEL)
            .map_err(|error| MujocoDeviceError::ModelLoad(error.to_string()))?;
        let actuators = validate_model(&model)?;
        let mut data = MjData::try_new(Box::new(model))
            .map_err(|error| MujocoDeviceError::DataAllocation(error.to_string()))?;
        data.forward();
        let state = EngineState {
            actuators,
            clock,
            data,
        };
        state.validate_dynamic_state()?;
        validate_initial_state(&state)?;
        Ok(Self { state })
    }
}

impl MujocoMotionDevice {
    pub(crate) fn from_prepared(
        prepared: PreparedMujocoDevice,
        device_id: DeviceId,
        map_frame: FrameId,
        body_frame: FrameId,
        initial_pose: PlanarPose,
        initial_time: Timestamp,
        movement_step: std::time::Duration,
    ) -> Result<Self, MujocoDeviceError> {
        if initial_pose.frame() != map_frame
            || initial_pose.x_meters() != 0.0
            || initial_pose.y_meters() != 0.0
            || initial_pose.heading_radians() != 0.0
        {
            return Err(MujocoDeviceError::Contract(
                "prepared fixture requires the exact zero initial map pose".into(),
            ));
        }
        if initial_time != prepared.state.clock.current() {
            return Err(MujocoDeviceError::Contract(
                "prepared fixture clock does not match initial time".into(),
            ));
        }
        let movement_step_nanos = u64::try_from(movement_step.as_nanos())
            .map_err(|_| MujocoDeviceError::Contract("movement step is out of range".into()))?;
        if movement_step_nanos == 0 || movement_step_nanos % STEP_NANOS != 0 {
            return Err(MujocoDeviceError::Contract(
                "movement step must be a positive multiple of the fixed timestep".into(),
            ));
        }
        Ok(Self {
            advance_to: Cell::new(None),
            body_frame,
            device_id,
            map_frame,
            movement_step_nanos,
            state: RefCell::new(prepared.state),
        })
    }
}

impl Device for MujocoMotionDevice {
    fn id(&self) -> DeviceId {
        self.device_id
    }

    fn health(&self) -> Health {
        Health::new(HealthStatus::Healthy, self.state.borrow().clock.current())
    }
}

impl MotionDevice for MujocoMotionDevice {
    type Error = MujocoDeviceError;

    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error> {
        // MuJoCo execution uses the explicit virtual timeline, not wall time.
        Ok(not_before)
    }

    fn dispatch(
        &mut self,
        dispatchable: DispatchableAction<MotionAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        if dispatchable.scope().device_id() != self.device_id {
            return Err(MujocoDeviceError::DeviceScopeMismatch {
                expected: self.device_id,
                actual: dispatchable.scope().device_id(),
            });
        }
        let command = match dispatchable.action() {
            MotionAction::Stop => WheelCommand {
                left_radians_per_second: 0.0,
                right_radians_per_second: 0.0,
            },
            MotionAction::ApplyVelocity { velocity } => map_velocity(*velocity, self.body_frame)?,
        };

        let dispatched_at = dispatchable.dispatched_at();
        let state = self.state.get_mut();
        state.advance_to(dispatched_at)?;
        state.write_controls(command)?;
        let acknowledgement = DeviceDispatchAck::new(
            self.device_id,
            dispatchable.subject().execution_id(),
            dispatchable.subject().intent_id(),
            dispatchable.action_id(),
            dispatched_at,
            dispatched_at,
        )?;
        let observation_time = dispatched_at
            .checked_add(std::time::Duration::from_nanos(self.movement_step_nanos))
            .map_err(MujocoDeviceError::Time)?;
        self.advance_to.set(Some(observation_time));
        Ok(acknowledgement)
    }

    fn observe(&self) -> Result<MotionObservation, Self::Error> {
        if let Some(target) = self.advance_to.take() {
            self.state.borrow_mut().advance_to(target)?;
        }
        let observation =
            self.state
                .borrow()
                .observation(self.device_id, self.map_frame, self.body_frame);
        #[cfg(test)]
        if let Err(error) = &observation {
            eprintln!("native observation rejected: {error}");
        }
        observation
    }
}

impl EngineState {
    fn advance_to(&mut self, target: Timestamp) -> Result<(), MujocoDeviceError> {
        let steps = self.clock.steps_to(target)?;
        for _ in 0..steps {
            self.data.step();
        }
        self.validate_dynamic_state()?;
        let next_completed =
            self.clock
                .completed_steps()
                .checked_add(u64::try_from(steps).map_err(|_| {
                    MujocoDeviceError::Contract("step count is out of range".into())
                })?)
                .ok_or_else(|| MujocoDeviceError::Contract("step count exhausted".into()))?;
        let expected_nanos = next_completed
            .checked_mul(STEP_NANOS)
            .ok_or_else(|| MujocoDeviceError::Contract("native time exhausted".into()))?;
        let expected_seconds = std::time::Duration::from_nanos(expected_nanos).as_secs_f64();
        if (self.data.time() - expected_seconds).abs() > SIMULATION_SECONDS_EPSILON {
            return Err(MujocoDeviceError::Contract(format!(
                "native time {} differs from expected {expected_seconds}",
                self.data.time()
            )));
        }
        self.clock.advance_to(target, steps)?;
        Ok(())
    }

    fn write_controls(&mut self, command: WheelCommand) -> Result<(), MujocoDeviceError> {
        let controls = self.data.ctrl_mut();
        if controls.len() != 2 {
            return Err(MujocoDeviceError::Contract(
                "native control width changed after readiness".into(),
            ));
        }
        controls[self.actuators.left] = command.left_radians_per_second;
        controls[self.actuators.right] = command.right_radians_per_second;
        Ok(())
    }

    fn observation(
        &self,
        device_id: DeviceId,
        map_frame: FrameId,
        body_frame: FrameId,
    ) -> Result<MotionObservation, MujocoDeviceError> {
        let sensor = self.data.sensordata();
        if sensor.len() != 13 || !sensor.iter().all(|value| value.is_finite()) {
            return Err(MujocoDeviceError::Contract(
                "native sensor vector is invalid".into(),
            ));
        }
        validate_planar_sensor(sensor)?;
        let yaw = normalize_heading(2.0 * sensor[6].atan2(sensor[3]));
        let pose = PlanarPose::new(map_frame, sensor[0], sensor[1], yaw)?;
        let velocity = PlanarVelocity::new(
            body_frame,
            stopped(sensor[7]),
            stopped(sensor[8]),
            stopped(sensor[12]),
        )?;
        Ok(MotionObservation::new(
            device_id,
            self.clock.current(),
            pose,
            velocity,
        ))
    }

    fn validate_dynamic_state(&self) -> Result<(), MujocoDeviceError> {
        if !self.data.qpos().iter().all(|value| value.is_finite())
            || !self.data.qvel().iter().all(|value| value.is_finite())
            || !self.data.ctrl().iter().all(|value| value.is_finite())
            || !self.data.sensordata().iter().all(|value| value.is_finite())
        {
            return Err(MujocoDeviceError::Contract(
                "native state contains a non-finite value".into(),
            ));
        }
        if let Some((index, warning)) = self
            .data
            .warning()
            .iter()
            .enumerate()
            .find(|(_, warning)| warning.number != 0)
        {
            return Err(MujocoDeviceError::Contract(format!(
                "native warning {index} count is {}",
                warning.number
            )));
        }
        Ok(())
    }
}

fn validate_model_digest() -> Result<(), MujocoDeviceError> {
    let actual: [u8; 32] = Sha256::digest(MODEL.as_bytes()).into();
    if actual == MODEL_SHA256 {
        Ok(())
    } else {
        Err(MujocoDeviceError::Contract(
            "embedded MJCF digest does not match the reviewed fixture".into(),
        ))
    }
}

fn validate_model(model: &MjModel) -> Result<ActuatorIds, MujocoDeviceError> {
    require(
        model.nq() == 5
            && model.nv() == 5
            && model.nu() == 2
            && model.na() == 0
            && model.nbody() == 4
            && model.njnt() == 5
            && model.ngeom() == 4
            && model.nsite() == 1
            && model.nsensor() == 4
            && model.nsensordata() == 13,
        "compiled model dimensions differ from the frozen fixture",
    )?;
    require(
        model.nmesh() == 0
            && model.ntex() == 0
            && model.ncam() == 0
            && model.nplugin() == 0
            && model.narena() == EXPECTED_ARENA_BYTES,
        "compiled model resource surface differs from the frozen fixture",
    )?;
    let option = model.opt();
    require(
        option.timestep.to_bits() == 0.001_f64.to_bits()
            && option.iterations == 50
            && option.integrator == MjtIntegrator::mjINT_IMPLICITFAST as i32
            && option.solver == MjtSolver::mjSOL_NEWTON as i32,
        "compiled model solver configuration differs from the frozen fixture",
    )?;

    let joints = [
        ("base_x", 0),
        ("base_y", 1),
        ("base_yaw", 2),
        ("left_wheel_joint", 3),
        ("right_wheel_joint", 4),
    ];
    for (name, expected) in joints {
        require(
            named_id(model, MjtObj::mjOBJ_JOINT, name)? == expected,
            "joint ID mismatch",
        )?;
    }
    require(
        model.jnt_qposadr() == [0, 1, 2, 3, 4] && model.jnt_dofadr() == [0, 1, 2, 3, 4],
        "joint address layout mismatch",
    )?;

    let left = named_id(model, MjtObj::mjOBJ_ACTUATOR, "left_wheel_velocity")?;
    let right = named_id(model, MjtObj::mjOBJ_ACTUATOR, "right_wheel_velocity")?;
    require(left == 0 && right == 1, "actuator ID mismatch")?;
    require(
        model.actuator_ctrllimited().iter().all(|value| *value)
            && model.actuator_ctrlrange() == [[-20.0, 20.0], [-20.0, 20.0]],
        "actuator control limits mismatch",
    )?;

    for (name, expected) in [
        ("base_position", 0),
        ("base_orientation", 1),
        ("base_linear_velocity", 2),
        ("base_angular_velocity", 3),
    ] {
        require(
            named_id(model, MjtObj::mjOBJ_SENSOR, name)? == expected,
            "sensor ID mismatch",
        )?;
    }
    require(
        model.sensor_adr() == [0, 3, 7, 10] && model.sensor_dim() == [3, 4, 3, 3],
        "sensor address layout mismatch",
    )?;
    Ok(ActuatorIds { left, right })
}

fn validate_initial_state(state: &EngineState) -> Result<(), MujocoDeviceError> {
    require(state.data.time() == 0.0, "initial native time is not zero")?;
    require(
        state.data.qpos().iter().all(|value| *value == 0.0)
            && state.data.qvel().iter().all(|value| *value == 0.0)
            && state.data.ctrl().iter().all(|value| *value == 0.0),
        "initial generalized state or controls are not zero",
    )?;
    let sensor = state.data.sensordata();
    require(sensor.len() == 13, "initial sensor width mismatch")?;
    require(
        sensor[0] == 0.0
            && sensor[1] == 0.0
            && (sensor[2] - 0.15).abs() <= PLANAR_EPSILON
            && (sensor[3] - 1.0).abs() <= PLANAR_EPSILON
            && sensor[4..]
                .iter()
                .all(|value| value.abs() <= PLANAR_EPSILON),
        "initial sensor state differs from the frozen fixture",
    )
}

fn validate_planar_sensor(sensor: &[f64]) -> Result<(), MujocoDeviceError> {
    require(
        (sensor[2] - 0.15).abs() <= PLANAR_EPSILON
            && sensor[4].abs() <= PLANAR_EPSILON
            && sensor[5].abs() <= PLANAR_EPSILON
            && sensor[9].abs() <= PLANAR_EPSILON
            && sensor[10].abs() <= PLANAR_EPSILON
            && sensor[11].abs() <= PLANAR_EPSILON,
        "native observation escaped the qualified planar state",
    )
}

fn named_id(model: &MjModel, kind: MjtObj, name: &str) -> Result<usize, MujocoDeviceError> {
    model.name_to_id(kind, name).ok_or_else(|| {
        MujocoDeviceError::Contract(format!("compiled model is missing {kind:?} named {name}"))
    })
}

fn require(condition: bool, message: &'static str) -> Result<(), MujocoDeviceError> {
    if condition {
        Ok(())
    } else {
        Err(MujocoDeviceError::Contract(message.into()))
    }
}

fn stopped(value: f64) -> f64 {
    if value.abs() <= STOPPED_EPSILON {
        0.0
    } else {
        value
    }
}

fn normalize_heading(value: f64) -> f64 {
    (value + PI).rem_euclid(TAU) - PI
}

#[derive(Debug)]
pub(crate) enum MujocoDeviceError {
    Acknowledgement(DeviceDispatchAckError),
    Contract(String),
    DataAllocation(String),
    DeviceScopeMismatch {
        expected: DeviceId,
        actual: DeviceId,
    },
    InvalidMotion(MotionValueError),
    Mapping(MappingError),
    ModelLoad(String),
    SimulationClock(SimulationClockError),
    Time(kinetra_core::TimeError),
}

impl fmt::Display for MujocoDeviceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Acknowledgement(error) => write!(formatter, "invalid acknowledgement: {error}"),
            Self::Contract(message) => write!(formatter, "MuJoCo contract failed: {message}"),
            Self::DataAllocation(message) => {
                write!(formatter, "MuJoCo data allocation failed: {message}")
            }
            Self::DeviceScopeMismatch { expected, actual } => {
                write!(
                    formatter,
                    "permit device mismatch: expected {expected}, got {actual}"
                )
            }
            Self::InvalidMotion(error) => write!(formatter, "invalid MuJoCo observation: {error}"),
            Self::Mapping(error) => write!(formatter, "MuJoCo command mapping failed: {error}"),
            Self::ModelLoad(message) => write!(formatter, "MuJoCo model load failed: {message}"),
            Self::SimulationClock(error) => write!(formatter, "MuJoCo clock failed: {error}"),
            Self::Time(error) => write!(formatter, "MuJoCo timestamp failed: {error}"),
        }
    }
}

impl Error for MujocoDeviceError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Acknowledgement(error) => Some(error),
            Self::InvalidMotion(error) => Some(error),
            Self::Mapping(error) => Some(error),
            Self::SimulationClock(error) => Some(error),
            Self::Time(error) => Some(error),
            Self::Contract(_)
            | Self::DataAllocation(_)
            | Self::DeviceScopeMismatch { .. }
            | Self::ModelLoad(_) => None,
        }
    }
}

impl From<DeviceDispatchAckError> for MujocoDeviceError {
    fn from(error: DeviceDispatchAckError) -> Self {
        Self::Acknowledgement(error)
    }
}

impl From<MappingError> for MujocoDeviceError {
    fn from(error: MappingError) -> Self {
        Self::Mapping(error)
    }
}

impl From<MotionValueError> for MujocoDeviceError {
    fn from(error: MotionValueError) -> Self {
        Self::InvalidMotion(error)
    }
}

impl From<SimulationClockError> for MujocoDeviceError {
    fn from(error: SimulationClockError) -> Self {
        Self::SimulationClock(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation_time::timestamp;

    const BODY: FrameId = FrameId::from_u128(1);
    const DEVICE: DeviceId = DeviceId::from_u128(2);
    const MAP: FrameId = FrameId::from_u128(3);

    fn clock_id(value: u128) -> kinetra_core::ClockId {
        kinetra_core::ClockId::new(value).expect("test clock identity is non-zero")
    }

    fn prepared(value: u128) -> PreparedMujocoDevice {
        PreparedMujocoDevice::load(SimulationClock::new(clock_id(value)))
            .expect("reviewed fixture passes pre-ready validation")
    }

    #[test]
    fn preflight_freezes_version_digest_layout_and_initial_state() {
        let prepared = prepared(1);
        let observation = prepared
            .state
            .observation(DEVICE, MAP, BODY)
            .expect("initial observation is coherent");

        assert_eq!(mujoco_version(), REQUIRED_MUJOCO_VERSION);
        assert_eq!(observation.observed_at(), timestamp(clock_id(1), 0));
        assert!(observation.pose().x_meters().abs() <= PLANAR_EPSILON);
        assert!(observation.pose().y_meters().abs() <= PLANAR_EPSILON);
        assert!(observation.velocity().is_stationary());
    }

    #[test]
    fn fixed_model_moves_forward_with_bounded_planar_residuals() {
        let id = clock_id(2);
        let mut prepared = prepared(2);
        prepared
            .state
            .write_controls(WheelCommand {
                left_radians_per_second: 5.0,
                right_radians_per_second: 5.0,
            })
            .expect("bounded controls are writable");
        prepared
            .state
            .advance_to(timestamp(id, 2_000_000_000))
            .expect("fixed number of native steps succeeds");
        let observation = prepared
            .state
            .observation(DEVICE, MAP, BODY)
            .expect("straight observation is coherent");

        assert!(observation.pose().x_meters() > 0.90);
        assert!(observation.pose().y_meters().abs() < 0.01);
        assert!(observation.pose().heading_radians().abs() < 0.01);
        assert!((0.49..=0.51).contains(&observation.velocity().x_meters_per_second()));
        assert!(observation.velocity().y_meters_per_second().abs() < 1.0e-4);
        assert!(observation.velocity().yaw_radians_per_second().abs() < 0.01);
    }

    #[test]
    fn fixed_model_turns_with_positive_yaw_and_stops_boundedly() {
        let id = clock_id(3);
        let mut turning = prepared(3);
        turning
            .state
            .write_controls(WheelCommand {
                left_radians_per_second: -1.8,
                right_radians_per_second: 1.8,
            })
            .expect("bounded turn controls are writable");
        turning
            .state
            .advance_to(timestamp(id, 2_000_000_000))
            .expect("turn steps succeed");
        let turn = turning
            .state
            .observation(DEVICE, MAP, BODY)
            .expect("turn observation is coherent");
        assert!((1.0..=1.3).contains(&turn.pose().heading_radians()));
        assert!((0.90..=1.05).contains(&turn.velocity().yaw_radians_per_second()));

        turning
            .state
            .write_controls(WheelCommand {
                left_radians_per_second: 0.0,
                right_radians_per_second: 0.0,
            })
            .expect("stop controls are writable");
        turning
            .state
            .advance_to(timestamp(id, 2_250_000_000))
            .expect("stop steps succeed");
        let stopped = turning
            .state
            .observation(DEVICE, MAP, BODY)
            .expect("stopped observation is coherent");
        assert!(stopped.velocity().is_stationary());
    }

    #[test]
    fn fixed_model_soak_preserves_bounded_storage_time_and_warning_invariants() {
        let id = clock_id(4);
        let mut fixture = prepared(4);
        fixture
            .state
            .write_controls(WheelCommand {
                left_radians_per_second: 2.0,
                right_radians_per_second: 2.0,
            })
            .expect("bounded soak controls are writable");

        for second in 1..=20 {
            fixture
                .state
                .advance_to(timestamp(id, second * 1_000_000_000))
                .expect("each fixed soak interval remains valid");
            assert_eq!(fixture.state.data.qpos().len(), 5);
            assert_eq!(fixture.state.data.qvel().len(), 5);
            assert_eq!(fixture.state.data.ctrl().len(), 2);
            assert_eq!(fixture.state.data.sensordata().len(), 13);
            assert!(
                fixture
                    .state
                    .data
                    .warning()
                    .iter()
                    .all(|warning| warning.number == 0)
            );
        }

        assert_eq!(fixture.state.clock.completed_steps(), 20_000);
        assert_eq!(fixture.state.clock.current(), timestamp(id, 20_000_000_000));
        fixture
            .state
            .observation(DEVICE, MAP, BODY)
            .expect("the final soak observation is finite and planar");
    }
}
