use super::tests::*;
use super::*;
use kinetra_core::ClockDomain;

fn clocked(
    clock: &Cell<Result<Timestamp, TimeError>>,
) -> ClockedSimMobileBase<impl Fn() -> Result<Timestamp, TimeError> + '_> {
    ClockedSimMobileBase::new(DEVICE, MAP, BODY, initial_pose(), || clock.get())
        .expect("sampled fixture clock")
}

#[test]
fn observation_integrates_sampled_elapsed_time_and_stop_preserves_pose() {
    let clock = Cell::new(Ok(time(0)));
    let mut device = clocked(&clock);
    clock.set(Ok(time(10)));
    let at = device.dispatch_timestamp(time(5)).expect("actual sample");
    assert_eq!(at, time(10));
    assert_eq!(device.health().observed_at(), time(0));
    device
        .dispatch(dispatchable(velocity(BODY, 1.0, 0.0, 0.0), time(5), at))
        .expect("sampled dispatch");
    clock.set(Ok(time(1_000_000_010)));
    let observation = device.observe().expect("clock-paced observation");
    assert_eq!(observation.observed_at(), time(1_000_000_010));
    assert!((observation.pose().x_meters() - 1.0).abs() < 1.0e-12);
    let at = device
        .dispatch_timestamp(time(1_000_000_010))
        .expect("stop sample");
    device
        .dispatch(dispatchable(MotionAction::Stop, at, at))
        .expect("stop");
    clock.set(Ok(time(2_000_000_010)));
    let stopped = device.observe().expect("later stopped observation");
    assert_eq!(stopped.pose(), observation.pose());
    assert!(stopped.velocity().is_stationary());
}

#[test]
fn dispatch_requires_exact_unused_sample_and_never_samples_during_actuation() {
    let clock = Cell::new(Ok(time(0)));
    let mut device = clocked(&clock);
    let action = || dispatchable(MotionAction::Stop, time(0), time(0));
    assert!(matches!(
        device.dispatch(action()),
        Err(ClockedSimMobileBaseError::DispatchBoundaryMismatch {
            sampled_at: None,
            ..
        })
    ));
    device.dispatch_timestamp(time(0)).expect("sample");
    clock.set(Err(TimeError::Overflow));
    device
        .dispatch(action())
        .expect("dispatch consumes sample without another clock read");
    assert!(matches!(
        device.dispatch(action()),
        Err(ClockedSimMobileBaseError::DispatchBoundaryMismatch {
            sampled_at: None,
            ..
        })
    ));
    clock.set(Ok(time(1)));
    device.dispatch_timestamp(time(0)).expect("new sample");
    assert!(
        matches!(device.dispatch(action()), Err(ClockedSimMobileBaseError::DispatchBoundaryMismatch { sampled_at: Some(at), .. }) if at == time(1))
    );
    assert_eq!(device.health().observed_at(), time(0));
}

#[test]
fn lower_bound_is_validated_not_clamped_and_prior_sample_is_invalidated() {
    let clock = Cell::new(Ok(time(10)));
    let mut device = clocked(&clock);
    device.dispatch_timestamp(time(10)).expect("initial sample");
    assert!(matches!(
        device.dispatch_timestamp(time(11)),
        Err(ClockedSimMobileBaseError::Clock(
            TimeError::BeforeStart { .. }
        ))
    ));
    assert!(matches!(
        device.dispatch(dispatchable(MotionAction::Stop, time(10), time(10))),
        Err(ClockedSimMobileBaseError::DispatchBoundaryMismatch {
            sampled_at: None,
            ..
        })
    ));
    assert_eq!(device.health().observed_at(), time(10));
}

#[test]
fn regression_foreign_domain_and_clock_failure_never_commit_state() {
    for bad in [
        Ok(time(9)),
        Ok(Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("foreign domain"),
            11,
        )),
        Err(TimeError::Overflow),
    ] {
        let clock = Cell::new(Ok(time(10)));
        let device = clocked(&clock);
        clock.set(bad);
        assert!(matches!(
            device.observe(),
            Err(ClockedSimMobileBaseError::Clock(_))
        ));
        assert_eq!(device.health().observed_at(), time(10));
        clock.set(Ok(time(12)));
        let observation = device.observe().expect("coherent clock recovery");
        assert_eq!(observation.pose(), initial_pose());
        assert_eq!(observation.observed_at(), time(12));
    }
}

#[test]
fn unused_dispatch_sample_is_also_a_clock_high_water_mark() {
    let clock = Cell::new(Ok(time(0)));
    let device = clocked(&clock);
    clock.set(Ok(time(20)));
    device
        .dispatch_timestamp(time(0))
        .expect("sample without actuation");
    clock.set(Ok(time(19)));
    assert!(matches!(
        device.observe(),
        Err(ClockedSimMobileBaseError::Clock(TimeError::BeforeStart {
            start_nanos: 20,
            end_nanos: 19
        }))
    ));
    assert_eq!(device.health().observed_at(), time(0));
}

#[test]
fn observation_invalidates_a_dispatch_sample_even_at_the_same_time() {
    let clock = Cell::new(Ok(time(0)));
    let mut device = clocked(&clock);
    device.dispatch_timestamp(time(0)).expect("sample");
    device.observe().expect("intervening observation");
    assert!(matches!(
        device.dispatch(dispatchable(MotionAction::Stop, time(0), time(0))),
        Err(ClockedSimMobileBaseError::DispatchBoundaryMismatch {
            sampled_at: None,
            ..
        })
    ));
}

#[test]
fn rejected_command_and_integration_are_atomic() {
    let clock = Cell::new(Ok(time(0)));
    let mut device = clocked(&clock);
    device.dispatch_timestamp(time(0)).expect("sample");
    assert!(matches!(
        device.dispatch(dispatchable(
            velocity(OTHER_FRAME, 1.0, 0.0, 0.0),
            time(0),
            time(0)
        )),
        Err(ClockedSimMobileBaseError::Simulation(
            SimMobileBaseError::FrameMismatch { .. }
        ))
    ));
    device.dispatch_timestamp(time(0)).expect("new sample");
    device
        .dispatch(dispatchable(
            velocity(BODY, f64::MAX, 0.0, 0.0),
            time(0),
            time(0),
        ))
        .expect("finite command");
    clock.set(Ok(time(u64::MAX)));
    assert!(matches!(
        device.observe(),
        Err(ClockedSimMobileBaseError::Simulation(
            SimMobileBaseError::InvalidMotion(_)
        ))
    ));
    assert_eq!(device.health().observed_at(), time(0));
    clock.set(Ok(time(1)));
    assert!(
        matches!(device.observe(), Err(ClockedSimMobileBaseError::Clock(_))),
        "failed integration cannot rewind sampled time"
    );
}

#[test]
fn constructor_propagates_clock_and_frame_errors() {
    let result = ClockedSimMobileBase::new(DEVICE, MAP, BODY, initial_pose(), || {
        Err(TimeError::Overflow)
    });
    assert!(matches!(
        result,
        Err(ClockedSimMobileBaseError::Clock(TimeError::Overflow))
    ));
    let wrong_pose = PlanarPose::new(OTHER_FRAME, 0.0, 0.0, 0.0).expect("pose");
    let result = ClockedSimMobileBase::new(DEVICE, MAP, BODY, wrong_pose, || Ok(time(0)));
    assert!(matches!(
        result,
        Err(ClockedSimMobileBaseError::Simulation(
            SimMobileBaseError::FrameMismatch { .. }
        ))
    ));
}
