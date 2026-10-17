use std::{error::Error, fmt};

use kinetra_core::{
    ClockId, Device, DeviceDispatchAck, DeviceId, DispatchableAction, ExecutionEvent, ExecutionId,
    Health, MotionAction, MotionDevice, MotionObservation, PlanarPose, ResourceCapacity,
    ResourceDescriptor, ResourceGeneration, ResourceId, ResourceKind, ResourceLease,
    ResourceOwnerId, ResourceRequest, ResourceShareMode, SafetyRuleId, Timestamp,
};
use kinetra_runtime::{
    AngularControllerConfig, EventBufferCapacity, LinearControllerConfig,
    MotionExecutionOrchestrator, MotionSafetyRuntime, MotionVerificationConfig, MotionVerifier,
    MoveToPolicy, RegistryCapacity, ResourceRegistry, ResourceRegistryError, VelocityLimitRule,
    WorkspaceLimitRule,
};

use crate::{
    device::{MujocoDeviceError, MujocoMotionDevice, PreparedMujocoDevice},
    motion::{
        BODY, DEVICE, EPISODE, EVENT_CAPACITY, MAP, MAX_EVENT_DELTA, MotionEventDelta, POLICY,
    },
    simulation_time::{SimulationClock, timestamp},
};

pub(crate) type PreparedDevice = PreparedMujocoDevice;

pub(crate) fn prepare_device(clock_id: ClockId) -> Result<PreparedDevice, MotionError> {
    PreparedMujocoDevice::load(SimulationClock::new(clock_id))
        .map_err(MotionError::stage("MuJoCo preflight"))
}

pub(crate) const fn move_observation_delay_nanos() -> u64 {
    50_000_000
}

pub(crate) const fn movement_step_nanos() -> u64 {
    50_000_000
}

pub(crate) const fn stop_observation_delay_nanos() -> u64 {
    50_000_000
}

pub(crate) const fn fallback_observation_delay_nanos() -> u64 {
    50_000_000
}

pub(crate) fn simulation_time(clock_id: ClockId) -> impl Fn(u64) -> Timestamp {
    move |nanos| timestamp(clock_id, nanos)
}

/// Registers and immediately reserves the native actuator for one execution.
///
/// The registry and `MuJoCo` handle remain inside the sole owning process. Only
/// the typed lease is passed into permit evidence.
pub(crate) fn acquire_actuator_lease(
    resource_id: ResourceId,
    execution_id: ExecutionId,
    requested_at: Timestamp,
    valid_until: Timestamp,
) -> Result<ResourceLease, ResourceRegistryError> {
    let capacity = ResourceCapacity::new(1).ok_or(ResourceRegistryError::CapacityExhausted)?;
    let generation = ResourceGeneration::new(1).ok_or(ResourceRegistryError::CapacityExhausted)?;
    let descriptor = ResourceDescriptor::new(
        resource_id,
        ResourceOwnerId::from_u128(100),
        ResourceKind::Actuator,
        capacity,
        generation,
        ResourceShareMode::Exclusive,
    );
    let request = ResourceRequest::new(
        resource_id,
        generation,
        execution_id,
        capacity,
        0,
        requested_at,
        valid_until,
    )
    .map_err(ResourceRegistryError::InvalidRequest)?;
    let mut registry = ResourceRegistry::<1>::new()?;
    registry.register(descriptor)?;
    registry.acquire(request, requested_at)
}

pub(crate) fn checked_add(value: u64, additional: u64) -> Result<u64, MotionError> {
    value
        .checked_add(additional)
        .ok_or(MotionError::Contract("simulation time exhausted"))
}

pub(crate) fn copy_events(
    runtime: &MotionExecutionOrchestrator,
    events: &mut [Option<ExecutionEvent>; EVENT_CAPACITY],
) -> Result<usize, MotionError> {
    if runtime.event_loss().is_some() {
        return Err(MotionError::Contract(
            "trusted recorder lost execution evidence",
        ));
    }
    let event_count = runtime.event_count();
    if event_count == 0 || event_count > EVENT_CAPACITY {
        return Err(MotionError::Contract(
            "trusted recorder event count is invalid",
        ));
    }
    events.fill(None);
    for (slot, event) in events.iter_mut().zip(runtime.events()) {
        *slot = Some(*event);
    }
    Ok(event_count)
}

pub(crate) fn copy_event_delta(
    runtime: &MotionExecutionOrchestrator,
    emitted_event_count: &mut usize,
) -> Result<MotionEventDelta, MotionError> {
    if runtime.event_loss().is_some() {
        return Err(MotionError::Contract(
            "trusted recorder lost execution evidence",
        ));
    }
    let total = runtime.event_count();
    let event_count = total
        .checked_sub(*emitted_event_count)
        .ok_or(MotionError::Contract("recorder event count regressed"))?;
    if event_count == 0 || event_count > MAX_EVENT_DELTA {
        return Err(MotionError::Contract(
            "one worker evidence delta exceeds its fixed capacity",
        ));
    }
    #[allow(
        clippy::large_stack_arrays,
        reason = "fixed evidence batch avoids allocation in the native control path"
    )]
    let mut events = [None; MAX_EVENT_DELTA];
    for (slot, event) in events
        .iter_mut()
        .zip(runtime.events().skip(*emitted_event_count))
    {
        *slot = Some(*event);
    }
    *emitted_event_count = total;
    Ok(MotionEventDelta {
        event_count,
        events,
    })
}

#[derive(Debug)]
pub(crate) struct ControlSimDevice(MujocoMotionDevice);

impl ControlSimDevice {
    pub(crate) fn new(
        prepared: PreparedDevice,
        initial_pose: PlanarPose,
        initial_time: Timestamp,
        movement_step: std::time::Duration,
    ) -> Result<Self, MotionError> {
        MujocoMotionDevice::from_prepared(
            prepared,
            DEVICE,
            MAP,
            BODY,
            initial_pose,
            initial_time,
            movement_step,
        )
        .map(Self)
        .map_err(MotionError::stage("MuJoCo device"))
    }
}

impl Device for ControlSimDevice {
    fn id(&self) -> DeviceId {
        self.0.id()
    }

    fn health(&self) -> Health {
        self.0.health()
    }
}

impl MotionDevice for ControlSimDevice {
    type Error = MujocoDeviceError;

    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error> {
        self.0.dispatch_timestamp(not_before)
    }

    fn dispatch(
        &mut self,
        dispatchable: DispatchableAction<MotionAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        self.0.dispatch(dispatchable)
    }

    fn observe(&self) -> Result<MotionObservation, Self::Error> {
        self.0.observe()
    }
}

pub(crate) fn orchestrator(
    event_capacity: usize,
) -> Result<MotionExecutionOrchestrator, MotionError> {
    let linear = LinearControllerConfig::new(0.25, 4.0, 0.01)
        .map_err(MotionError::stage("linear policy"))?;
    let angular = AngularControllerConfig::new(0.25, 1.0, 0.01)
        .map_err(MotionError::stage("angular policy"))?;
    let workspace = WorkspaceLimitRule::new(SafetyRuleId::from_u128(12), MAP, -5.0, 5.0, -5.0, 5.0)
        .map_err(MotionError::stage("workspace safety"))?;
    let velocity = VelocityLimitRule::new(SafetyRuleId::from_u128(13), BODY, 0.25, 0.0, 0.25)
        .map_err(MotionError::stage("velocity safety"))?;
    let verification = MotionVerificationConfig::new(0.02, 0.02, 0.01, 0.01)
        .map_err(MotionError::stage("verification config"))?;
    Ok(MotionExecutionOrchestrator::new(
        EPISODE,
        EventBufferCapacity::new(event_capacity).map_err(MotionError::stage("event capacity"))?,
        kinetra_core::EventId::from_u128(1),
        MoveToPolicy::new_differential_drive(POLICY, BODY, linear, angular),
        MotionSafetyRuntime::new(SafetyRuleId::from_u128(14), workspace, velocity),
        MotionVerifier::new(verification),
    ))
}

pub(crate) fn capacity(value: usize) -> Result<RegistryCapacity, MotionError> {
    RegistryCapacity::new(value).map_err(MotionError::stage("registry capacity"))
}

#[derive(Debug)]
pub(crate) enum MotionError {
    Contract(&'static str),
    Stage {
        stage: &'static str,
        message: String,
    },
}

impl MotionError {
    pub(crate) fn stage<E: fmt::Display>(stage: &'static str) -> impl FnOnce(E) -> Self {
        move |error| Self::Stage {
            stage,
            message: error.to_string(),
        }
    }
}

impl fmt::Display for MotionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Contract(message) => formatter.write_str(message),
            Self::Stage { stage, message } => write!(formatter, "{stage}: {message}"),
        }
    }
}

impl Error for MotionError {}
