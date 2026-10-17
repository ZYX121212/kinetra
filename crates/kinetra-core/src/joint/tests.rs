use super::*;
use crate::ClockDomain;
fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), n)
}
#[test]
fn quantities_reject_nonfinite_values_and_preserve_signed_units() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(JointAngle::new(value), Err(JointValueError::NonFinite));
        assert_eq!(JointVelocity::new(value), Err(JointValueError::NonFinite));
        assert_eq!(JointCurrent::new(value), Err(JointValueError::NonFinite));
    }
    assert_eq!(
        JointAngle::new(-0.0).expect("finite").radians().to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        JointVelocity::new(-2.0)
            .expect("finite")
            .radians_per_second()
            .to_bits(),
        (-2.0_f64).to_bits()
    );
    assert_eq!(
        JointCurrent::new(-0.1).expect("finite").amperes().to_bits(),
        (-0.1_f64).to_bits()
    );
}
#[test]
fn limits_require_an_ordered_interval_and_positive_magnitude_ceilings() {
    let a = JointAngle::new(-1.0).expect("angle");
    let b = JointAngle::new(1.0).expect("angle");
    let speed = JointVelocity::new(1.0).expect("speed");
    let current = JointCurrent::new(0.1).expect("current");
    assert!(JointLimits::new(a, b, speed, current).is_ok());
    for (lo, hi) in [(a, a), (b, a)] {
        assert_eq!(
            JointLimits::new(lo, hi, speed, current),
            Err(JointValueError::PositionRange)
        );
    }
    assert_eq!(
        JointLimits::new(a, b, JointVelocity::ZERO, current),
        Err(JointValueError::NonPositiveLimit)
    );
    assert_eq!(
        JointLimits::new(a, b, speed, JointCurrent::new(-0.1).expect("signed")),
        Err(JointValueError::NonPositiveLimit)
    );
}
#[test]
fn state_preserves_measurement_lineage_and_half_open_freshness() {
    let observation = JointObservation::new(
        DeviceId::from_u128(1),
        time(2),
        JointAngle::ZERO,
        JointVelocity::ZERO,
        JointCurrent::ZERO,
    );
    let source = StateSourceId::from_u128(2);
    let version = StateVersion::new(3);
    let state = JointState::new(observation, source, version, time(5)).expect("state");
    assert!(!state.is_fresh_at(time(1)));
    assert!(state.is_fresh_at(time(2)));
    assert!(state.is_fresh_at(time(4)));
    assert!(!state.is_fresh_at(time(5)));
    let other = Timestamp::from_nanos(ClockDomain::monotonic(9).expect("clock"), 3);
    assert!(!state.is_fresh_at(other));
    let snapshot = state.snapshot().expect("shared snapshot");
    assert_eq!(snapshot.state(), &observation);
    assert_eq!(snapshot.source(), source);
    assert_eq!(snapshot.version(), version);
    assert_eq!(
        JointState::new(observation, source, version, time(2)),
        Err(JointValueError::EmptyValidity)
    );
}
