use super::*;
use kinetra_core::*;
use std::rc::Rc;
pub(super) const DEVICE: DeviceId = DeviceId::from_u128(1);
pub(super) fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), n)
}
fn physical() -> JointLimits {
    JointLimits::new(
        JointAngle::new(-1.0).unwrap(),
        JointAngle::new(1.0).unwrap(),
        JointVelocity::new(1.0).unwrap(),
        JointCurrent::new(1.0).unwrap(),
    )
    .unwrap()
}
pub(super) fn token(action_id: u128, action: JointAction) -> PermittedAction<JointAction> {
    token_at(action_id, action, 3)
}
fn token_at(action_id: u128, action: JointAction, used_at: u64) -> PermittedAction<JointAction> {
    let device = DEVICE;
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
    .into_approved(ActionId::from_u128(action_id))
    .expect("safety");
    permit.authorize(action, time(used_at)).expect("use")
}

struct Probe {
    now: Cell<Timestamp>,
    feedback: Cell<JointObservation>,
    accepted: Cell<usize>,
    cutoff: Cell<Option<Timestamp>>,
    completion: Cell<Option<JointDeviceCompletion>>,
    fail: Cell<bool>,
    poll_fail: Cell<bool>,
    health: Cell<HealthStatus>,
    advance_on_read: Cell<bool>,
}
struct Driver(Rc<Probe>);
impl Device for Driver {
    fn id(&self) -> DeviceId {
        DEVICE
    }
    fn health(&self) -> Health {
        Health::new(self.0.health.get(), self.0.now.get())
    }
}
impl JointDevice for Driver {
    type Error = std::io::Error;
    fn execution_timestamp(&self) -> Result<Timestamp, Self::Error> {
        Ok(self.0.now.get())
    }
    fn submit_before(
        &mut self,
        _: PermittedAction<JointAction>,
        cutoff: Timestamp,
    ) -> Result<(), Self::Error> {
        if self.0.fail.get() {
            return Err(std::io::Error::other("endpoint admission fault"));
        }
        self.0.accepted.set(self.0.accepted.get() + 1);
        self.0.cutoff.set(Some(cutoff));
        Ok(())
    }
    fn poll_completion(&mut self) -> Result<Option<JointDeviceCompletion>, Self::Error> {
        if self.0.poll_fail.get() {
            return Err(std::io::Error::other("completion polling fault"));
        }
        Ok(self.0.completion.take())
    }
    fn observe(&self) -> Result<JointObservation, Self::Error> {
        if self.0.advance_on_read.get() {
            self.0.now.set(time(9));
        }
        Ok(self.0.feedback.get())
    }
}
fn fixture() -> (Rc<Probe>, JointHardware<Driver>) {
    let probe = Rc::new(Probe {
        now: Cell::new(time(4)),
        feedback: Cell::new(JointObservation::new(
            DEVICE,
            time(4),
            JointAngle::ZERO,
            JointVelocity::ZERO,
            JointCurrent::ZERO,
        )),
        accepted: Cell::new(0),
        cutoff: Cell::new(None),
        completion: Cell::new(None),
        fail: Cell::new(false),
        poll_fail: Cell::new(false),
        health: Cell::new(HealthStatus::Healthy),
        advance_on_read: Cell::new(false),
    });
    let limits = JointHardwareLimits::new(
        physical(),
        Duration::from_nanos(10),
        Duration::from_nanos(5),
    )
    .unwrap();
    let owner = JointHardware::new(
        Driver(probe.clone()),
        DEVICE,
        StateSourceId::from_u128(22),
        limits,
        time(0),
    )
    .unwrap();
    (probe, owner)
}
fn movement() -> JointAction {
    JointAction::Velocity(JointVelocity::new(0.5).unwrap())
}
#[test]
fn shortens_physical_deadline_without_extending_an_earlier_cutoff() {
    let (probe, mut owner) = fixture();
    owner.submit_before(token(8, movement()), time(90)).unwrap();
    assert_eq!(probe.cutoff.get(), Some(time(13)));
    owner
        .submit_before(token(9, JointAction::Stop), time(7))
        .unwrap();
    assert_eq!(probe.cutoff.get(), Some(time(7)));
    let (probe, mut owner) = fixture();
    probe.now.set(time(13));
    probe.feedback.set(JointObservation::new(
        DEVICE,
        time(13),
        JointAngle::ZERO,
        JointVelocity::ZERO,
        JointCurrent::ZERO,
    ));
    assert!(matches!(
        owner.submit_before(token(10, movement()), time(90)),
        Err(JointHardwareError::CommandExpired)
    ));
    assert_eq!(probe.accepted.get(), 0);
}
#[test]
fn stale_feedback_inhibits_motion_but_preserves_stop_and_original_acquisition() {
    let (probe, mut owner) = fixture();
    probe.now.set(time(9));
    assert!(matches!(
        owner.submit_before(token(8, movement()), time(90)),
        Err(JointHardwareError::FeedbackExpired)
    ));
    assert_eq!(probe.accepted.get(), 0);
    probe.feedback.set(JointObservation::new(
        DEVICE,
        time(9),
        JointAngle::ZERO,
        JointVelocity::ZERO,
        JointCurrent::ZERO,
    ));
    assert!(matches!(
        owner.submit_before(token(9, movement()), time(90)),
        Err(JointHardwareError::MovementInhibited)
    ));
    owner
        .submit_before(token(10, JointAction::Stop), time(90))
        .unwrap();
    assert_eq!(owner.observe().unwrap().observed_at(), time(9));
    assert_eq!(owner.health().status(), HealthStatus::Unhealthy);
}
#[test]
fn rejects_signed_speed_current_and_outward_boundary_without_accepting_tokens() {
    for mode in 0..4 {
        let (probe, mut owner) = fixture();
        let action = if mode == 0 {
            JointAction::Velocity(JointVelocity::new(-1.1).unwrap())
        } else {
            movement()
        };
        if mode != 0 {
            probe.feedback.set(JointObservation::new(
                DEVICE,
                time(4),
                if mode == 1 {
                    JointAngle::new(1.1).unwrap()
                } else if mode == 3 {
                    JointAngle::new(1.0).unwrap()
                } else {
                    JointAngle::ZERO
                },
                JointVelocity::ZERO,
                if mode == 2 {
                    JointCurrent::new(-1.1).unwrap()
                } else {
                    JointCurrent::ZERO
                },
            ));
        }
        assert!(
            matches!(
                owner.submit_before(token(8, action), time(90)),
                Err(JointHardwareError::PhysicalLimit)
            ),
            "mode {mode}"
        );
        assert_eq!(probe.accepted.get(), 0);
        owner
            .submit_before(token(9, JointAction::Stop), time(90))
            .unwrap();
    }
}
#[test]
fn clock_regression_and_failed_completion_never_reset_after_a_stop() {
    let (probe, mut owner) = fixture();
    probe.now.set(time(3));
    assert!(owner.execution_timestamp().is_err());
    probe.now.set(time(4));
    assert!(matches!(
        owner.submit_before(token(8, movement()), time(90)),
        Err(JointHardwareError::MovementInhibited)
    ));
    let failure = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(8),
        detected_at: time(4),
        reason: JointDeviceFailure::Transport,
    };
    probe.completion.set(Some(failure));
    assert_eq!(owner.poll_completion().unwrap(), Some(failure));
    owner
        .submit_before(token(9, JointAction::Stop), time(90))
        .unwrap();
    assert!(matches!(
        owner.submit_before(token(10, movement()), time(90)),
        Err(JointHardwareError::MovementInhibited)
    ));
}
#[test]
fn rejects_bad_profile_identity_and_foreign_or_nonmonotonic_startup() {
    assert!(JointHardwareLimits::new(physical(), Duration::ZERO, Duration::from_nanos(1)).is_err());
    let (probe, _) = fixture();
    let limits = JointHardwareLimits::new(
        physical(),
        Duration::from_nanos(10),
        Duration::from_nanos(5),
    )
    .unwrap();
    assert!(
        JointHardware::new(
            Driver(probe.clone()),
            DeviceId::from_u128(2),
            StateSourceId::from_u128(22),
            limits,
            time(0)
        )
        .is_err()
    );
    assert!(
        JointHardware::new(
            Driver(probe.clone()),
            DEVICE,
            StateSourceId::from_u128(22),
            limits,
            Timestamp::from_nanos(ClockDomain::simulation(1).unwrap(), 0)
        )
        .is_err()
    );
    probe
        .now
        .set(Timestamp::from_nanos(ClockDomain::monotonic(2).unwrap(), 4));
    assert!(
        JointHardware::new(
            Driver(probe),
            DEVICE,
            StateSourceId::from_u128(22),
            limits,
            time(0)
        )
        .is_err()
    );
}
#[test]
fn endpoint_refusal_inhibits_followup_velocity_without_implicit_retry() {
    let (probe, mut owner) = fixture();
    probe.fail.set(true);
    assert!(matches!(
        owner.submit_before(token(8, movement()), time(90)),
        Err(JointHardwareError::Adapter(_))
    ));
    probe.fail.set(false);
    assert!(matches!(
        owner.submit_before(token(9, movement()), time(90)),
        Err(JointHardwareError::MovementInhibited)
    ));
    owner
        .submit_before(token(10, JointAction::Stop), time(90))
        .unwrap();
    assert_eq!(probe.accepted.get(), 1);
}

#[test]
fn rechecks_feedback_age_after_local_checks_and_rejects_unhealthy_owner() {
    let (probe, mut owner) = fixture();
    probe.advance_on_read.set(true);
    assert!(matches!(
        owner.submit_before(token(8, movement()), time(90)),
        Err(JointHardwareError::FeedbackExpired)
    ));
    assert_eq!(probe.accepted.get(), 0);
    let (probe, mut owner) = fixture();
    probe.health.set(HealthStatus::Unhealthy);
    assert!(matches!(
        owner.submit_before(token(8, movement()), time(90)),
        Err(JointHardwareError::MovementInhibited)
    ));
    owner
        .submit_before(token(9, JointAction::Stop), time(90))
        .unwrap();
}

#[test]
fn accepted_stop_prevents_old_or_equal_authorization_from_restarting_motion() {
    let (probe, mut owner) = fixture();
    owner
        .submit_before(token(8, JointAction::Stop), time(90))
        .unwrap();
    for used in [3, 4] {
        assert!(matches!(
            owner.submit_before(token_at(9, movement(), used), time(90)),
            Err(JointHardwareError::CommandExpired)
        ));
    }
    assert_eq!(probe.accepted.get(), 1);
    probe.now.set(time(5));
    owner
        .submit_before(token_at(10, movement(), 5), time(90))
        .unwrap();
    assert_eq!(probe.accepted.get(), 2);
}

#[test]
fn state_lineage_preserves_acquisition_validity_and_rejects_rewriting_the_same_frame() {
    let (probe, owner) = fixture();
    let first = owner.state().unwrap();
    assert_eq!(first.source(), StateSourceId::from_u128(22));
    assert_eq!(first.version(), StateVersion::new(1));
    assert_eq!(first.valid_until(), time(9));
    assert_eq!(owner.state().unwrap(), first);
    probe.now.set(time(5));
    probe.feedback.set(JointObservation::new(
        DEVICE,
        time(5),
        JointAngle::ZERO,
        JointVelocity::ZERO,
        JointCurrent::ZERO,
    ));
    let next = owner.state().unwrap();
    assert_eq!(next.version(), StateVersion::new(2));
    assert_eq!(next.valid_until(), time(10));
    probe.feedback.set(JointObservation::new(
        DEVICE,
        time(5),
        JointAngle::new(0.1).unwrap(),
        JointVelocity::ZERO,
        JointCurrent::ZERO,
    ));
    assert!(matches!(
        owner.state(),
        Err(JointHardwareError::FeedbackConflict)
    ));
}
#[test]
fn old_acquisitions_and_version_exhaustion_inhibit_motion_without_blocking_stop() {
    let (probe, mut owner) = fixture();
    owner.state().unwrap();
    probe.feedback.set(JointObservation::new(
        DEVICE,
        time(3),
        JointAngle::ZERO,
        JointVelocity::ZERO,
        JointCurrent::ZERO,
    ));
    assert!(matches!(owner.state(), Err(JointHardwareError::Clock(_))));
    owner
        .submit_before(token(8, JointAction::Stop), time(90))
        .unwrap();
    let (probe, mut owner) = fixture();
    let first = owner.state().unwrap();
    owner.last_state.set(Some(
        JointState::new(
            first.observation(),
            first.source(),
            StateVersion::new(u64::MAX),
            first.valid_until(),
        )
        .unwrap(),
    ));
    probe.now.set(time(5));
    probe.feedback.set(JointObservation::new(
        DEVICE,
        time(5),
        JointAngle::ZERO,
        JointVelocity::ZERO,
        JointCurrent::ZERO,
    ));
    assert!(matches!(owner.state(), Err(JointHardwareError::Version(_))));
    owner
        .submit_before(token(8, JointAction::Stop), time(90))
        .unwrap();
}

#[test]
fn feedback_cannot_be_future_foreign_or_relabelled_from_before_owner_startup() {
    for mode in 0..3 {
        let (probe, _) = fixture();
        let limits = JointHardwareLimits::new(
            physical(),
            Duration::from_nanos(10),
            Duration::from_nanos(5),
        )
        .unwrap();
        let mut owner = JointHardware::new(
            Driver(probe.clone()),
            DEVICE,
            StateSourceId::from_u128(99),
            limits,
            time(4),
        )
        .unwrap();
        let observed = match mode {
            0 => time(5),
            1 => Timestamp::from_nanos(ClockDomain::monotonic(2).unwrap(), 4),
            _ => time(3),
        };
        probe.feedback.set(JointObservation::new(
            DEVICE,
            observed,
            JointAngle::ZERO,
            JointVelocity::ZERO,
            JointCurrent::ZERO,
        ));
        assert!(
            matches!(owner.state(), Err(JointHardwareError::Clock(_))),
            "mode {mode}"
        );
        assert!(matches!(
            owner.submit_before(token(8, movement()), time(90)),
            Err(JointHardwareError::MovementInhibited)
        ));
        owner
            .submit_before(token(9, JointAction::Stop), time(90))
            .unwrap();
    }
}

#[test]
fn reserved_stop_ignores_preparation_age_without_extending_its_live_window() {
    let (probe, mut owner) = fixture();
    probe.now.set(time(50));
    owner
        .submit_before(token(8, JointAction::Stop), time(70))
        .unwrap();
    assert_eq!(probe.cutoff.get(), Some(time(70)));
    probe.now.set(time(70));
    assert!(matches!(
        owner.submit_before(token(9, JointAction::Stop), time(70)),
        Err(JointHardwareError::CommandExpired)
    ));
    probe.now.set(time(100));
    assert!(matches!(
        owner.submit_before(token(10, JointAction::Stop), time(100)),
        Err(JointHardwareError::CommandExpired)
    ));
    assert_eq!(probe.accepted.get(), 1);
}

#[test]
fn new_owner_rejects_velocity_authorized_before_startup_but_keeps_reserved_stop() {
    let (probe, _) = fixture();
    let limits = JointHardwareLimits::new(
        physical(),
        Duration::from_nanos(10),
        Duration::from_nanos(5),
    )
    .unwrap();
    let mut owner = JointHardware::new(
        Driver(probe.clone()),
        DEVICE,
        StateSourceId::from_u128(99),
        limits,
        time(4),
    )
    .unwrap();
    assert!(matches!(
        owner.submit_before(token(8, movement()), time(90)),
        Err(JointHardwareError::CommandExpired)
    ));
    assert_eq!(probe.accepted.get(), 0);
    owner
        .submit_before(token(9, JointAction::Stop), time(90))
        .unwrap();
    assert_eq!(probe.accepted.get(), 1);
}

#[test]
fn first_fault_anchor_is_immutable_and_health_requires_a_current_clock() {
    let (probe, mut owner) = fixture();
    assert_eq!(owner.fault(), None);
    probe.now.set(time(3));
    assert!(owner.execution_timestamp().is_err());
    let fault = owner.fault().expect("clock fault is retained");
    assert_eq!(fault.device_id(), DEVICE);
    assert_eq!(fault.source_id(), StateSourceId::from_u128(22));
    assert_eq!(fault.last_verified_at(), time(4));
    assert_eq!(fault.cause(), JointHardwareFaultCause::Clock);
    assert_eq!(owner.health().status(), HealthStatus::Unknown);
    assert_eq!(owner.health().observed_at(), time(4));
    probe.now.set(time(6));
    let health = owner.health();
    assert_eq!(health.status(), HealthStatus::Unhealthy);
    assert_eq!(health.observed_at(), time(6));
    owner
        .submit_before(token(9, JointAction::Stop), time(90))
        .unwrap();
    probe.completion.set(Some(JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(9),
        detected_at: time(7),
        reason: JointDeviceFailure::Transport,
    }));
    assert!(owner.poll_completion().unwrap().is_some());
    assert_eq!(owner.fault(), Some(fault));
}

#[test]
fn failed_completion_remains_raw_even_with_foreign_evidence_and_broken_clock() {
    let (probe, mut owner) = fixture();
    let failure = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(89),
        detected_at: Timestamp::from_nanos(ClockDomain::monotonic(2).unwrap(), 999),
        reason: JointDeviceFailure::Transport,
    };
    probe.now.set(time(1));
    probe.completion.set(Some(failure));
    assert_eq!(owner.poll_completion().unwrap(), Some(failure));
    let fault = owner.fault().unwrap();
    assert_eq!(
        fault.cause(),
        JointHardwareFaultCause::FailedCompletion(failure)
    );
    assert_eq!(fault.last_verified_at(), time(4));
    assert_eq!(owner.poll_completion().unwrap(), None);
    assert_eq!(owner.health().status(), HealthStatus::Unknown);
    assert_eq!(owner.fault(), Some(fault));
}

#[test]
fn rejection_stages_are_retained_without_latching_invalid_command_input() {
    let (probe, mut owner) = fixture();
    assert!(owner.submit_before(token(8, movement()), time(4)).is_err());
    assert_eq!(owner.fault(), None);
    probe.fail.set(true);
    assert!(
        owner
            .submit_before(token(9, JointAction::Stop), time(90))
            .is_err()
    );
    let JointHardwareFaultCause::Submission(action_id) = owner.fault().unwrap().cause() else {
        panic!("expected endpoint submission fault");
    };
    assert_eq!(action_id, ActionId::from_u128(9));
    assert_eq!(probe.accepted.get(), 0);

    let (probe, mut owner) = fixture();
    probe.poll_fail.set(true);
    assert!(owner.poll_completion().is_err());
    assert_eq!(
        owner.fault().unwrap().cause(),
        JointHardwareFaultCause::CompletionPoll
    );
    probe.poll_fail.set(false);
    owner
        .submit_before(token(9, JointAction::Stop), time(90))
        .unwrap();
    assert_eq!(
        owner.fault().unwrap().cause(),
        JointHardwareFaultCause::CompletionPoll
    );

    let (probe, mut owner) = fixture();
    probe.health.set(HealthStatus::Degraded);
    assert!(owner.submit_before(token(8, movement()), time(90)).is_err());
    assert_eq!(
        owner.fault().unwrap().cause(),
        JointHardwareFaultCause::EndpointHealth
    );

    let (probe, owner) = fixture();
    probe.now.set(time(9));
    assert!(owner.state().is_err());
    let fault = owner.fault().unwrap();
    assert_eq!(fault.cause(), JointHardwareFaultCause::Feedback);
    assert_eq!(fault.last_verified_at(), time(9));
}

#[path = "mailbox_tests.rs"]
mod owner_mailbox;

#[path = "session_tests.rs"]
mod owner_session;
