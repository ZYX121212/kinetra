use std::{
    cell::Cell,
    error::Error,
    f64::consts::{PI, TAU},
    fmt,
};

use kinetra_core::{
    Device, DeviceDispatchAck, DeviceDispatchAckError, DeviceId, DispatchableAction, FrameId,
    Health, HealthStatus, MotionAction, MotionDevice, MotionObservation, MotionValueError,
    PlanarPose, PlanarVelocity, TimeError, Timestamp,
};

/// Failure produced by the deterministic planar mobile-base simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimMobileBaseError {
    /// The execution permit targets another device.
    DeviceScopeMismatch {
        /// Device receiving the dispatch.
        expected: DeviceId,
        /// Device authorized by the permit.
        actual: DeviceId,
    },
    /// A pose or velocity used a frame different from the adapter contract.
    FrameMismatch {
        /// Frame required by the adapter at this boundary.
        expected: FrameId,
        /// Frame carried by the supplied value.
        actual: FrameId,
    },
    /// Simulation arithmetic could not produce a valid finite motion value.
    InvalidMotion(MotionValueError),
    /// A timestamp used another clock, moved backwards, or overflowed.
    Time(TimeError),
    /// The adapter could not form coherent acknowledgement evidence.
    Acknowledgement(DeviceDispatchAckError),
}

impl fmt::Display for SimMobileBaseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeviceScopeMismatch { expected, actual } => write!(
                formatter,
                "permit device mismatch: expected {expected}, got {actual}"
            ),
            Self::FrameMismatch { expected, actual } => {
                write!(
                    formatter,
                    "motion frame mismatch: expected {expected}, got {actual}"
                )
            }
            Self::InvalidMotion(error) => write!(formatter, "invalid simulated motion: {error}"),
            Self::Time(error) => write!(formatter, "invalid simulation time: {error}"),
            Self::Acknowledgement(error) => {
                write!(formatter, "invalid simulated acknowledgement: {error}")
            }
        }
    }
}

impl Error for SimMobileBaseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::DeviceScopeMismatch { .. } | Self::FrameMismatch { .. } => None,
            Self::InvalidMotion(error) => Some(error),
            Self::Time(error) => Some(error),
            Self::Acknowledgement(error) => Some(error),
        }
    }
}

impl From<TimeError> for SimMobileBaseError {
    fn from(error: TimeError) -> Self {
        Self::Time(error)
    }
}

impl From<DeviceDispatchAckError> for SimMobileBaseError {
    fn from(error: DeviceDispatchAckError) -> Self {
        Self::Acknowledgement(error)
    }
}

/// Deterministic planar mobile base driven by an explicit simulation clock.
///
/// Pose is reported in `map_frame`; commands and observed velocity use
/// `body_frame`. Time advances only through [`Self::advance_to`] or a dispatch
/// at a later timestamp, so tests and replay do not depend on wall-clock time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimMobileBase {
    body_frame: FrameId,
    commanded_velocity: PlanarVelocity,
    device_id: DeviceId,
    health: Health,
    last_update: Timestamp,
    map_frame: FrameId,
    pose: PlanarPose,
}

impl SimMobileBase {
    /// Creates a stopped simulated base at `initial_pose`.
    ///
    /// # Errors
    ///
    /// Returns [`SimMobileBaseError::FrameMismatch`] when `initial_pose` is not
    /// expressed in `map_frame`.
    pub fn new(
        device_id: DeviceId,
        map_frame: FrameId,
        body_frame: FrameId,
        initial_pose: PlanarPose,
        initial_time: Timestamp,
    ) -> Result<Self, SimMobileBaseError> {
        require_frame(map_frame, initial_pose.frame())?;

        Ok(Self {
            body_frame,
            commanded_velocity: PlanarVelocity::stationary(body_frame),
            device_id,
            health: Health::new(HealthStatus::Healthy, initial_time),
            last_update: initial_time,
            map_frame,
            pose: initial_pose,
        })
    }

    /// Advances the simulation deterministically to `target_time`.
    ///
    /// The active body-frame velocity is integrated as constant over the
    /// interval. State is updated atomically only after a valid pose is formed.
    ///
    /// # Errors
    ///
    /// Returns [`SimMobileBaseError::Time`] for mixed clocks or backwards time,
    /// or [`SimMobileBaseError::InvalidMotion`] if arithmetic becomes non-finite.
    pub fn advance_to(&mut self, target_time: Timestamp) -> Result<(), SimMobileBaseError> {
        let elapsed = target_time.checked_duration_since(self.last_update)?;
        let elapsed_seconds = elapsed.as_secs_f64();
        let heading = self.pose.heading_radians();
        let cosine = heading.cos();
        let sine = heading.sin();
        let body_x = self.commanded_velocity.x_meters_per_second();
        let body_y = self.commanded_velocity.y_meters_per_second();
        let world_x = cosine * body_x - sine * body_y;
        let world_y = sine * body_x + cosine * body_y;
        let next_heading = normalize_heading(
            heading + self.commanded_velocity.yaw_radians_per_second() * elapsed_seconds,
        );
        let next_pose = PlanarPose::new(
            self.map_frame,
            self.pose.x_meters() + world_x * elapsed_seconds,
            self.pose.y_meters() + world_y * elapsed_seconds,
            next_heading,
        )
        .map_err(SimMobileBaseError::InvalidMotion)?;

        self.pose = next_pose;
        self.last_update = target_time;
        self.health = Health::new(HealthStatus::Healthy, target_time);
        Ok(())
    }
}

impl Device for SimMobileBase {
    fn id(&self) -> DeviceId {
        self.device_id
    }

    fn health(&self) -> Health {
        self.health
    }
}

impl MotionDevice for SimMobileBase {
    type Error = SimMobileBaseError;

    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error> {
        // This adapter advances a deterministic virtual clock in dispatch.
        Ok(not_before)
    }

    fn dispatch(
        &mut self,
        dispatchable: DispatchableAction<MotionAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        if dispatchable.scope().device_id() != self.device_id {
            return Err(SimMobileBaseError::DeviceScopeMismatch {
                expected: self.device_id,
                actual: dispatchable.scope().device_id(),
            });
        }

        let next_velocity = match dispatchable.action() {
            MotionAction::Stop => PlanarVelocity::stationary(self.body_frame),
            MotionAction::ApplyVelocity { velocity } => {
                require_frame(self.body_frame, velocity.frame())?;
                *velocity
            }
        };
        let dispatched_at = dispatchable.dispatched_at();
        self.advance_to(dispatched_at)?;
        self.commanded_velocity = next_velocity;

        DeviceDispatchAck::new(
            self.device_id,
            dispatchable.subject().execution_id(),
            dispatchable.subject().intent_id(),
            dispatchable.action_id(),
            dispatched_at,
            dispatched_at,
        )
        .map_err(Into::into)
    }

    fn observe(&self) -> Result<MotionObservation, Self::Error> {
        Ok(MotionObservation::new(
            self.device_id,
            self.last_update,
            self.pose,
            self.commanded_velocity,
        ))
    }
}

fn require_frame(expected: FrameId, actual: FrameId) -> Result<(), SimMobileBaseError> {
    if expected == actual {
        Ok(())
    } else {
        Err(SimMobileBaseError::FrameMismatch { expected, actual })
    }
}

fn normalize_heading(heading_radians: f64) -> f64 {
    (heading_radians + PI).rem_euclid(TAU) - PI
}

/// Failure at a sampled-clock simulation boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockedSimMobileBaseError {
    /// The injected clock failed or moved backwards/across domains.
    Clock(TimeError),
    /// Dispatch did not consume the most recent, unused dispatch-clock sample.
    DispatchBoundaryMismatch {
        /// Unused sample, if one remains after the last operation.
        sampled_at: Option<Timestamp>,
        /// Timestamp authorized by the runtime.
        dispatched_at: Timestamp,
    },
    /// The underlying planar simulator rejected the operation.
    Simulation(SimMobileBaseError),
}

impl fmt::Display for ClockedSimMobileBaseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clock(error) => write!(formatter, "simulation clock: {error}"),
            Self::DispatchBoundaryMismatch {
                sampled_at,
                dispatched_at,
            } => write!(
                formatter,
                "dispatch {dispatched_at:?} does not match unused sample {sampled_at:?}"
            ),
            Self::Simulation(error) => write!(formatter, "clocked simulation: {error}"),
        }
    }
}

impl Error for ClockedSimMobileBaseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Clock(error) => Some(error),
            Self::Simulation(error) => Some(error),
            Self::DispatchBoundaryMismatch { .. } => None,
        }
    }
}

/// Single-owner planar simulation advanced by a caller-owned clock.
///
/// Unlike [`SimMobileBase`], observation advances to a fresh clock sample rather
/// than a predeclared simulation step. A host-monotonic clock can therefore be
/// shared with a model task and an observed control loop without relabeling
/// virtual timestamps. The clock must be bounded and nonblocking; this adapter
/// adds no sleep, worker, allocation or catch-up loop. Its integration remains
/// the simple constant-command planar model, not a physical timing guarantee.
///
/// Dispatch uses exactly the timestamp sampled by [`MotionDevice::dispatch_timestamp`]
/// and authorized by the runtime. The sample is consumed once; observations and
/// subsequent sampling attempts invalidate it. This avoids accepting arbitrary
/// scheduled timestamps, but does not make sampling and actuation atomic.
/// The adapter must stay inside the actuator-owning control loop.
#[derive(Debug)]
pub struct ClockedSimMobileBase<C> {
    clock: C,
    inner: Cell<SimMobileBase>,
    last_sample: Cell<Timestamp>,
    dispatch_sample: Cell<Option<Timestamp>>,
}

impl<C: Fn() -> Result<Timestamp, TimeError>> ClockedSimMobileBase<C> {
    /// Creates a stopped base using one actual clock sample as its initial time.
    ///
    /// # Errors
    ///
    /// Returns a clock failure or an invalid initial pose/frame contract.
    pub fn new(
        device_id: DeviceId,
        map_frame: FrameId,
        body_frame: FrameId,
        initial_pose: PlanarPose,
        clock: C,
    ) -> Result<Self, ClockedSimMobileBaseError> {
        let at = clock().map_err(ClockedSimMobileBaseError::Clock)?;
        let inner = SimMobileBase::new(device_id, map_frame, body_frame, initial_pose, at)
            .map_err(ClockedSimMobileBaseError::Simulation)?;
        Ok(Self {
            clock,
            inner: Cell::new(inner),
            last_sample: Cell::new(at),
            dispatch_sample: Cell::new(None),
        })
    }

    fn sample(&self) -> Result<Timestamp, ClockedSimMobileBaseError> {
        self.dispatch_sample.set(None);
        let at = (self.clock)().map_err(ClockedSimMobileBaseError::Clock)?;
        at.checked_duration_since(self.last_sample.get())
            .map_err(ClockedSimMobileBaseError::Clock)?;
        self.last_sample.set(at);
        Ok(at)
    }
}

impl<C> Device for ClockedSimMobileBase<C> {
    fn id(&self) -> DeviceId {
        self.inner.get().id()
    }

    fn health(&self) -> Health {
        // Preserve the last committed simulation update; health reads neither
        // sample the clock nor fabricate a newer observation.
        self.inner.get().health()
    }
}

impl<C: Fn() -> Result<Timestamp, TimeError>> MotionDevice for ClockedSimMobileBase<C> {
    type Error = ClockedSimMobileBaseError;

    fn dispatch_timestamp(&self, not_before: Timestamp) -> Result<Timestamp, Self::Error> {
        let at = self.sample()?;
        at.checked_duration_since(not_before)
            .map_err(ClockedSimMobileBaseError::Clock)?;
        self.dispatch_sample.set(Some(at));
        Ok(at)
    }

    fn dispatch(
        &mut self,
        dispatchable: DispatchableAction<MotionAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        let sampled_at = self.dispatch_sample.take();
        if sampled_at != Some(dispatchable.dispatched_at()) {
            return Err(Self::Error::DispatchBoundaryMismatch {
                sampled_at,
                dispatched_at: dispatchable.dispatched_at(),
            });
        }
        // Commit only after all simulator and acknowledgement checks succeed.
        let mut next = self.inner.get();
        let acknowledgement = next
            .dispatch(dispatchable)
            .map_err(Self::Error::Simulation)?;
        self.inner.set(next);
        Ok(acknowledgement)
    }

    fn observe(&self) -> Result<MotionObservation, Self::Error> {
        let at = self.sample()?;
        let mut next = self.inner.get();
        next.advance_to(at).map_err(Self::Error::Simulation)?;
        let observation = next.observe().map_err(Self::Error::Simulation)?;
        self.inner.set(next);
        Ok(observation)
    }
}

#[cfg(test)]
#[path = "clocked_mobile_base_tests.rs"]
mod clocked_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{
        ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CapabilityId, ClockDomain,
        CommandSafetyDecision, ExecutionId, ExecutionPermit, IntentId, IntentSafetyDecision,
        OrphanBehavior, PermitDispatchError, PermitDispatchTimeRelation, PermitStateEvidence,
        PermitUseLimit, PermitValidity, PermittedAction, PrincipalId, SafetyEvaluation,
        StateSourceId, StateVersion,
    };

    const ACTION: ActionId = ActionId::from_u128(1);
    pub(super) const BODY: FrameId = FrameId::from_u128(2);
    pub(super) const DEVICE: DeviceId = DeviceId::from_u128(3);
    pub(super) const MAP: FrameId = FrameId::from_u128(4);
    pub(super) const OTHER_FRAME: FrameId = FrameId::from_u128(5);
    const SOURCE: StateSourceId = StateSourceId::from_u128(6);
    const AUTHORITY: AuthorityId = AuthorityId::from_u128(7);
    const CAPABILITY: CapabilityId = CapabilityId::from_u128(8);
    const EXECUTION: ExecutionId = ExecutionId::from_u128(9);
    const INTENT: IntentId = IntentId::from_u128(10);
    const PRINCIPAL: PrincipalId = PrincipalId::from_u128(11);
    const OTHER_DEVICE: DeviceId = DeviceId::from_u128(12);

    pub(super) fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::simulation(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    pub(super) fn initial_pose() -> PlanarPose {
        PlanarPose::new(MAP, 0.0, 0.0, 0.0).expect("test pose is valid")
    }

    fn base() -> SimMobileBase {
        SimMobileBase::new(DEVICE, MAP, BODY, initial_pose(), time(0))
            .expect("test base contract is valid")
    }

    fn permitted_for(
        action: MotionAction,
        evaluated_at: Timestamp,
        used_at: Timestamp,
        device_id: DeviceId,
    ) -> PermittedAction<MotionAction> {
        let intent_decision = IntentSafetyDecision::Allow {
            evaluation: SafetyEvaluation::new(time(0), SOURCE, StateVersion::new(1)),
            intent: 1_u8,
        };
        let evidence = PermitStateEvidence::from_intent_decision(&intent_decision)
            .expect("allowed intent produces permit evidence");
        let authority_evaluation = AuthorityEvaluation::new(
            AUTHORITY,
            PRINCIPAL,
            CAPABILITY,
            device_id,
            time(0),
            time(u64::MAX),
        )
        .expect("test authority validity is coherent");
        let authority = AuthorityDecision::Allow {
            evaluation: authority_evaluation,
        }
        .into_grant()
        .expect("allowed authority produces a grant");
        let limit = PermitUseLimit::new(1).expect("one permit use is valid");
        let validity = PermitValidity::new(time(0), time(u64::MAX), limit)
            .expect("test permit validity is coherent");
        let mut permit = ExecutionPermit::issue(
            EXECUTION,
            INTENT,
            authority,
            OrphanBehavior::ControlledStop,
            validity,
            evidence,
        )
        .expect("permit issuance follows authority and intent safety");
        let approved = CommandSafetyDecision::Allow {
            action,
            evaluation: SafetyEvaluation::new(evaluated_at, SOURCE, StateVersion::new(1)),
        }
        .into_approved(ACTION)
        .expect("allow decision is command-safe");
        permit
            .authorize(approved, used_at)
            .expect("test permit use is causally valid")
    }

    fn permitted(action: MotionAction, at: Timestamp) -> PermittedAction<MotionAction> {
        permitted_for(action, at, at, DEVICE)
    }

    pub(super) fn dispatchable(
        action: MotionAction,
        evaluated_and_used_at: Timestamp,
        dispatched_at: Timestamp,
    ) -> DispatchableAction<MotionAction> {
        permitted(action, evaluated_and_used_at)
            .authorize_dispatch(dispatched_at)
            .expect("test dispatch occurs inside the permit validity window")
    }

    pub(super) fn velocity(frame: FrameId, x: f64, y: f64, yaw: f64) -> MotionAction {
        MotionAction::ApplyVelocity {
            velocity: PlanarVelocity::new(frame, x, y, yaw).expect("test velocity is finite"),
        }
    }

    #[test]
    fn test_constructor_rejects_pose_outside_map_frame() {
        let pose = PlanarPose::new(OTHER_FRAME, 0.0, 0.0, 0.0).expect("test pose is valid");

        assert_eq!(
            SimMobileBase::new(DEVICE, MAP, BODY, pose, time(0)),
            Err(SimMobileBaseError::FrameMismatch {
                expected: MAP,
                actual: OTHER_FRAME,
            })
        );
    }

    #[test]
    fn test_dispatch_rejects_wrong_velocity_frame_without_changing_command() {
        let mut base = base();
        let result = base.dispatch(dispatchable(
            velocity(OTHER_FRAME, 1.0, 0.0, 0.0),
            time(0),
            time(0),
        ));

        assert_eq!(
            result,
            Err(SimMobileBaseError::FrameMismatch {
                expected: BODY,
                actual: OTHER_FRAME,
            })
        );
        assert!(
            base.observe()
                .expect("observation is available")
                .velocity()
                .is_stationary()
        );
    }

    #[test]
    fn test_dispatch_rejects_permit_scoped_to_another_device() {
        let mut base = base();
        let action = permitted_for(MotionAction::Stop, time(0), time(0), OTHER_DEVICE)
            .authorize_dispatch(time(0))
            .expect("test dispatch occurs inside the permit validity window");

        assert_eq!(
            base.dispatch(action),
            Err(SimMobileBaseError::DeviceScopeMismatch {
                expected: DEVICE,
                actual: OTHER_DEVICE,
            })
        );
    }

    #[test]
    fn test_backdated_dispatch_cannot_reach_simulated_hal() {
        let result = permitted(MotionAction::Stop, time(2)).authorize_dispatch(time(1));

        assert!(matches!(
            result,
            Err(PermitDispatchError::InvalidTime {
                relation: PermitDispatchTimeRelation::DispatchAfterUse,
                error: TimeError::BeforeStart {
                    start_nanos: 2,
                    end_nanos: 1,
                },
            })
        ));
    }

    #[test]
    fn test_advance_rejects_mixed_clock_and_backwards_time() {
        let mut base = base();

        assert!(matches!(
            base.advance_to(Timestamp::from_nanos(
                ClockDomain::monotonic(1).expect("clock identity is non-zero"),
                1
            )),
            Err(SimMobileBaseError::Time(
                TimeError::ClockDomainMismatch { .. }
            ))
        ));
        base.advance_to(time(2))
            .expect("forward simulation time is valid");
        assert_eq!(
            base.advance_to(time(1)),
            Err(SimMobileBaseError::Time(TimeError::BeforeStart {
                start_nanos: 2,
                end_nanos: 1,
            }))
        );
    }

    #[test]
    fn test_constant_body_velocity_integrates_deterministically() {
        let pose = PlanarPose::new(MAP, 1.0, 2.0, PI / 2.0).expect("test pose is valid");
        let mut base = SimMobileBase::new(DEVICE, MAP, BODY, pose, time(0))
            .expect("test base contract is valid");
        base.dispatch(dispatchable(
            velocity(BODY, 1.0, 0.0, 0.5),
            time(0),
            time(0),
        ))
        .expect("safe body command is accepted");

        base.advance_to(time(2_000_000_000))
            .expect("two seconds is valid");
        let observation = base.observe().expect("observation is available");

        assert!((observation.pose().x_meters() - 1.0).abs() < 1.0e-12);
        assert!((observation.pose().y_meters() - 4.0).abs() < 1.0e-12);
        assert!((observation.pose().heading_radians() - (PI / 2.0 + 1.0)).abs() < 1.0e-12);
        assert_eq!(observation.observed_at(), time(2_000_000_000));
        assert_eq!(base.health().observed_at(), time(2_000_000_000));
    }

    #[test]
    fn test_stop_halts_future_motion() {
        let mut base = base();
        base.dispatch(dispatchable(
            velocity(BODY, 1.0, 0.0, 0.0),
            time(0),
            time(0),
        ))
        .expect("safe velocity is accepted");
        base.advance_to(time(1_000_000_000))
            .expect("one second is valid");
        base.dispatch(dispatchable(
            MotionAction::Stop,
            time(1_000_000_000),
            time(1_000_000_000),
        ))
        .expect("stop is accepted");
        base.advance_to(time(2_000_000_000))
            .expect("one more second is valid");
        let observation = base.observe().expect("observation is available");

        assert!((observation.pose().x_meters() - 1.0).abs() < 1.0e-12);
        assert!(observation.velocity().is_stationary());
    }

    #[test]
    fn test_non_finite_integration_fails_without_committing_state() {
        let mut base = base();
        base.dispatch(dispatchable(
            velocity(BODY, f64::MAX, 0.0, 0.0),
            time(0),
            time(0),
        ))
        .expect("finite command is accepted by the adapter");

        assert!(matches!(
            base.advance_to(time(u64::MAX)),
            Err(SimMobileBaseError::InvalidMotion(
                MotionValueError::NonFinite(_)
            ))
        ));
        assert_eq!(
            base.observe()
                .expect("prior state remains available")
                .observed_at(),
            time(0)
        );
    }
}
