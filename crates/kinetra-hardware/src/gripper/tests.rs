use super::*;
use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CapabilityId, ClockDomain,
    CommandSafetyDecision, ExecutionId, ExecutionPermit, HealthStatus, IntentId,
    IntentSafetyDecision, OrphanBehavior, PermitStateEvidence, PermitUseLimit, PermitValidity,
    PrincipalId, SafetyEvaluation, StateSourceId, StateVersion,
};
use std::{convert::Infallible, rc::Rc};

const DEVICE: DeviceId = DeviceId::from_u128(1);
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), n)
}
fn limits(command_age: u64) -> GripperHardwareLimits {
    GripperHardwareLimits::new(
        GripperWidth::new(100.0).expect("width"),
        GripperForce::new(20.0).expect("force"),
        GripperVelocity::new(10.0).expect("velocity"),
        Duration::from_nanos(command_age),
        Duration::from_nanos(10),
    )
    .expect("limits")
}
fn movement() -> GripperAction {
    GripperAction::MoveTo {
        width: GripperWidth::new(20.0).expect("width"),
        force_limit: GripperForce::new(5.0).expect("force"),
        velocity_limit: GripperVelocity::new(5.0).expect("velocity"),
    }
}
fn token(device: DeviceId, action: GripperAction, at: u64) -> DispatchableAction<GripperAction> {
    let evaluation = AuthorityEvaluation::new(
        AuthorityId::from_u128(2),
        PrincipalId::from_u128(3),
        CapabilityId::from_u128(4),
        device,
        time(0),
        time(100),
    )
    .expect("authority");
    let grant = AuthorityDecision::Allow { evaluation }
        .into_grant()
        .expect("grant");
    let evaluation =
        SafetyEvaluation::new(time(0), StateSourceId::from_u128(5), StateVersion::new(1));
    let intent = PermitStateEvidence::from_intent_decision(&IntentSafetyDecision::Allow {
        evaluation,
        intent: (),
    })
    .expect("intent");
    let validity = PermitValidity::new(time(1), time(100), PermitUseLimit::new(1).expect("uses"))
        .expect("validity");
    let mut permit = ExecutionPermit::issue(
        ExecutionId::from_u128(6),
        IntentId::from_u128(7),
        grant,
        OrphanBehavior::ControlledStop,
        validity,
        intent,
    )
    .expect("permit");
    let action = CommandSafetyDecision::Allow {
        action,
        evaluation: SafetyEvaluation::new(
            time(2),
            StateSourceId::from_u128(5),
            StateVersion::new(2),
        ),
    }
    .into_approved(ActionId::from_u128(8))
    .expect("safety");
    permit
        .authorize(action, time(3))
        .expect("use")
        .authorize_dispatch(time(at))
        .expect("dispatch")
}

struct Probe {
    now: Cell<Timestamp>,
    writes: Cell<usize>,
    fail: Cell<bool>,
    wrong_ack: Cell<bool>,
    feedback: Cell<GripperObservation>,
}
struct Driver(Rc<Probe>);
impl Device for Driver {
    fn id(&self) -> DeviceId {
        DEVICE
    }
    fn health(&self) -> Health {
        Health::new(HealthStatus::Healthy, self.0.now.get())
    }
}
impl GripperDevice for Driver {
    type Error = std::io::Error;
    fn dispatch_timestamp(&self, _: Timestamp) -> Result<Timestamp, Self::Error> {
        Ok(self.0.now.get())
    }
    fn dispatch(
        &mut self,
        token: DispatchableAction<GripperAction>,
    ) -> Result<DeviceDispatchAck, Self::Error> {
        self.0.writes.set(self.0.writes.get() + 1);
        if self.0.fail.get() {
            return Err(std::io::Error::other("uncertain write"));
        }
        Ok(DeviceDispatchAck::new(
            if self.0.wrong_ack.get() {
                DeviceId::from_u128(99)
            } else {
                DEVICE
            },
            token.subject().execution_id(),
            token.subject().intent_id(),
            token.action_id(),
            token.dispatched_at(),
            self.0.now.get(),
        )
        .expect("ack"))
    }
    fn observe(&self) -> Result<GripperObservation, Self::Error> {
        Ok(self.0.feedback.get())
    }
}
fn observation(device: DeviceId, at: Timestamp) -> GripperObservation {
    GripperObservation::new(
        device,
        at,
        GripperWidth::new(7.0).expect("width"),
        GripperForce::ZERO,
        GripperVelocity::ZERO,
        false,
    )
}
fn hardware(command_age: u64) -> (GripperHardware<Driver>, Rc<Probe>) {
    let probe = Rc::new(Probe {
        now: Cell::new(time(5)),
        writes: Cell::new(0),
        fail: Cell::new(false),
        wrong_ack: Cell::new(false),
        feedback: Cell::new(observation(DEVICE, time(4))),
    });
    let device = GripperHardware::new(
        Driver(Rc::clone(&probe)),
        DEVICE,
        limits(command_age),
        time(0),
    )
    .expect("hardware");
    (device, probe)
}

#[test]
fn hardware_gate_checks_scope_limits_clock_age_and_permit_before_io() {
    let (mut device, probe) = hardware(10);
    assert!(matches!(
        device.dispatch(token(DeviceId::from_u128(99), movement(), 5)),
        Err(GripperHardwareError::DeviceMismatch)
    ));
    let too_wide = GripperAction::MoveTo {
        width: GripperWidth::new(101.0).expect("width"),
        force_limit: GripperForce::new(5.0).expect("force"),
        velocity_limit: GripperVelocity::new(5.0).expect("velocity"),
    };
    assert!(matches!(
        device.dispatch(token(DEVICE, too_wide, 5)),
        Err(GripperHardwareError::PhysicalLimit)
    ));
    probe.now.set(time(15));
    assert!(matches!(
        device.dispatch(token(DEVICE, movement(), 5)),
        Err(GripperHardwareError::CommandExpired)
    ));
    probe.now.set(time(14));
    assert!(matches!(
        device.dispatch(token(DEVICE, movement(), 5)),
        Err(GripperHardwareError::Clock(_))
    ));
    assert_eq!(probe.writes.get(), 0);
    // Permit expiry is checked independently from handoff age, including stops.
    for action in [movement(), GripperAction::Stop] {
        let (mut device, probe) = hardware(200);
        probe.now.set(time(100));
        assert!(matches!(
            device.dispatch(token(DEVICE, action, 5)),
            Err(GripperHardwareError::PermitExpired)
        ));
        assert_eq!(probe.writes.get(), 0);
    }
}

#[test]
fn valid_boundary_preserves_token_ack_and_measured_feedback() {
    let (mut device, probe) = hardware(10);
    probe.now.set(time(14));
    let ack = device
        .dispatch(token(DEVICE, movement(), 5))
        .expect("valid just before age deadline");
    assert_eq!(ack.dispatched_at(), time(5));
    assert_eq!(ack.acknowledged_at(), time(14));
    assert_eq!(probe.writes.get(), 1);
    probe.feedback.set(observation(DEVICE, time(13)));
    assert_eq!(device.observe().expect("feedback"), probe.feedback.get());
}

#[test]
fn uncertain_write_and_wrong_ack_latch_motion_but_allow_fresh_stop() {
    for bad_ack in [false, true] {
        let (mut device, probe) = hardware(10);
        probe.fail.set(!bad_ack);
        probe.wrong_ack.set(bad_ack);
        assert!(device.dispatch(token(DEVICE, movement(), 5)).is_err());
        assert_eq!(device.health().status(), HealthStatus::Unhealthy);
        probe.fail.set(false);
        probe.wrong_ack.set(false);
        probe.now.set(time(6));
        assert!(matches!(
            device.dispatch(token(DEVICE, movement(), 6)),
            Err(GripperHardwareError::WriteUncertain)
        ));
        assert_eq!(probe.writes.get(), 1);
        device
            .dispatch(token(DEVICE, GripperAction::Stop, 6))
            .expect("fresh stop remains permitted");
        assert_eq!(probe.writes.get(), 2);
        assert!(matches!(
            device.dispatch(token(DEVICE, movement(), 6)),
            Err(GripperHardwareError::WriteUncertain)
        ));
    }
}

#[test]
fn feedback_never_relabels_stale_foreign_future_or_wrong_device_measurements() {
    for (id, sampled_at) in [
        (DEVICE, time(0)),
        (DEVICE, time(11)),
        (DeviceId::from_u128(99), time(9)),
        (
            DEVICE,
            Timestamp::from_nanos(ClockDomain::external(1).expect("clock"), 9),
        ),
    ] {
        let (device, probe) = hardware(10);
        probe.now.set(time(10));
        probe.feedback.set(observation(id, sampled_at));
        assert!(device.observe().is_err());
        assert_eq!(probe.writes.get(), 0);
    }
}

#[test]
fn startup_requires_monotonic_identity_and_nonzero_limits() {
    let (_, probe) = hardware(10);
    assert!(matches!(
        GripperHardware::new(
            Driver(Rc::clone(&probe)),
            DeviceId::from_u128(99),
            limits(10),
            time(0)
        ),
        Err(GripperHardwareError::DeviceMismatch)
    ));
    let simulation = Timestamp::from_nanos(ClockDomain::simulation(1).expect("clock"), 0);
    assert!(matches!(
        GripperHardware::new(Driver(probe), DEVICE, limits(10), simulation),
        Err(GripperHardwareError::NonMonotonicClock)
    ));
    let result: Result<_, GripperHardwareError<Infallible>> = GripperHardwareLimits::new(
        GripperWidth::new(100.0).expect("width"),
        GripperForce::new(20.0).expect("force"),
        GripperVelocity::new(10.0).expect("velocity"),
        Duration::ZERO,
        Duration::from_nanos(1),
    );
    assert!(matches!(result, Err(GripperHardwareError::InvalidLimits)));
}

#[test]
fn command_prepared_before_stop_cannot_restart_movement() {
    for prepared_at in [5, 8] {
        let (mut device, probe) = hardware(50);
        let queued = token(DEVICE, movement(), prepared_at);
        probe.now.set(time(8));
        device
            .dispatch(token(DEVICE, GripperAction::Stop, 8))
            .expect("stop handoff");
        probe.now.set(time(9));
        assert!(device.dispatch(queued).is_err());
        assert_eq!(probe.writes.get(), 1);
    }
}
