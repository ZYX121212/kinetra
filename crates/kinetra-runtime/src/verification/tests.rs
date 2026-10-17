use super::*;
use kinetra_core::{
    ActionId, ClockDomain, ExecutionId, GripperAction, GripperForce, GripperObservation,
    GripperVelocity, GripperWidth, IntentId, PlanarVelocity,
};

const ACTION: ActionId = ActionId::from_u128(1);
const DEVICE: DeviceId = DeviceId::from_u128(2);
const EXECUTION: ExecutionId = ExecutionId::from_u128(3);
const INTENT: IntentId = IntentId::from_u128(4);
const MAP: FrameId = FrameId::from_u128(5);
const BODY: FrameId = FrameId::from_u128(6);

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn pose(frame: FrameId, x: f64, y: f64, heading: f64) -> PlanarPose {
    PlanarPose::new(frame, x, y, heading).expect("test pose is valid")
}

fn acknowledgement(device: DeviceId) -> DeviceDispatchAck {
    DeviceDispatchAck::new(device, EXECUTION, INTENT, ACTION, time(10), time(20))
        .expect("test acknowledgement is causally valid")
}

fn observation(device: DeviceId, pose: PlanarPose, observed_at: Timestamp) -> MotionObservation {
    MotionObservation::new(device, observed_at, pose, PlanarVelocity::stationary(BODY))
}

fn gripper_observation(
    device: DeviceId,
    observed_at: Timestamp,
    width: f64,
    force: f64,
    velocity: f64,
) -> GripperObservation {
    GripperObservation::new(
        device,
        observed_at,
        GripperWidth::new(width).expect("test width is valid"),
        GripperForce::new(force).expect("test force is valid"),
        GripperVelocity::new(velocity).expect("test velocity is valid"),
        false,
    )
}

fn gripper_verifier() -> GripperVerifier {
    GripperVerifier::new(
        GripperVerificationConfig::new(0.5, 0.25, 1.0)
            .expect("test gripper verification config is valid"),
    )
}

fn verifier(position_tolerance: f64, heading_tolerance: f64) -> MotionVerifier {
    let config = MotionVerificationConfig::new(position_tolerance, heading_tolerance, 0.0, 0.0)
        .expect("test verification config is valid");
    MotionVerifier::new(config)
}

#[test]
fn test_config_rejects_non_finite_and_negative_tolerances() {
    assert_eq!(
        MotionVerificationConfig::new(f64::NAN, 0.1, 0.0, 0.0),
        Err(MotionVerificationConfigError::NonFinite(
            MotionVerificationMetric::PositionTolerance
        ))
    );
    assert_eq!(
        MotionVerificationConfig::new(0.1, -0.1, 0.0, 0.0),
        Err(MotionVerificationConfigError::Negative(
            MotionVerificationMetric::HeadingTolerance
        ))
    );
}

#[test]
fn test_verify_accepts_errors_at_inclusive_tolerances() {
    let target = pose(MAP, 1.0, 0.0, 0.1);
    let observed = observation(DEVICE, pose(MAP, 0.0, 0.0, 0.0), time(30));
    let result = verifier(1.0, 0.1)
        .verify(target, acknowledgement(DEVICE), observed, time(40))
        .expect("coherent evidence can be compared");

    assert_eq!(result.conclusion(), VerificationConclusion::Verified);
    assert_eq!(result.mismatch(), None);
    assert!((result.position_error_meters() - 1.0).abs() < 1.0e-12);
    assert!((result.heading_error_radians() - 0.1).abs() < 1.0e-12);
    assert_eq!(result.verified_at(), time(40));
}

#[test]
fn test_verify_distinguishes_each_mismatch_category() {
    let observed = observation(DEVICE, pose(MAP, 0.0, 0.0, 0.0), time(30));

    let position = verifier(0.5, 0.2)
        .verify(
            pose(MAP, 1.0, 0.0, 0.1),
            acknowledgement(DEVICE),
            observed,
            time(40),
        )
        .expect("coherent evidence can be compared");
    let heading = verifier(0.5, 0.2)
        .verify(
            pose(MAP, 0.1, 0.0, 0.5),
            acknowledgement(DEVICE),
            observed,
            time(40),
        )
        .expect("coherent evidence can be compared");
    let both = verifier(0.5, 0.2)
        .verify(
            pose(MAP, 1.0, 0.0, 0.5),
            acknowledgement(DEVICE),
            observed,
            time(40),
        )
        .expect("coherent evidence can be compared");

    let position_mismatch = position.mismatch().expect("position must mismatch");
    let heading_mismatch = heading.mismatch().expect("heading must mismatch");
    let both_mismatch = both.mismatch().expect("both pose bounds must mismatch");
    assert_eq!(position_mismatch.position(), MotionBoundStatus::Exceeded);
    assert_eq!(
        position_mismatch.heading(),
        MotionBoundStatus::WithinTolerance
    );
    assert_eq!(heading_mismatch.heading(), MotionBoundStatus::Exceeded);
    assert_eq!(
        heading_mismatch.position(),
        MotionBoundStatus::WithinTolerance
    );
    assert_eq!(both_mismatch.position(), MotionBoundStatus::Exceeded);
    assert_eq!(both_mismatch.heading(), MotionBoundStatus::Exceeded);
    assert_eq!(both.conclusion(), VerificationConclusion::OutcomeMismatch);
}

#[test]
fn test_verify_rejects_arrival_while_still_moving() {
    let target = pose(MAP, 1.0, 0.0, 0.0);
    let moving = MotionObservation::new(
        DEVICE,
        time(30),
        target,
        PlanarVelocity::new(BODY, 0.2, 0.0, 0.0).expect("test velocity is finite"),
    );
    let result = verifier(0.01, 0.01)
        .verify(target, acknowledgement(DEVICE), moving, time(40))
        .expect("coherent evidence can be compared");
    let mismatch = result.mismatch().expect("moving arrival must mismatch");

    assert_eq!(result.conclusion(), VerificationConclusion::OutcomeMismatch);
    assert_eq!(mismatch.linear_speed(), MotionBoundStatus::Exceeded);
    assert_eq!(mismatch.position(), MotionBoundStatus::WithinTolerance);
}

#[test]
fn test_verify_uses_shortest_heading_distance_across_pi_boundary() {
    let target = pose(MAP, 0.0, 0.0, -3.1);
    let observed = observation(DEVICE, pose(MAP, 0.0, 0.0, 3.1), time(30));
    let result = verifier(0.0, 0.1)
        .verify(target, acknowledgement(DEVICE), observed, time(40))
        .expect("coherent evidence can be compared");

    assert_eq!(result.conclusion(), VerificationConclusion::Verified);
    assert!((result.heading_error_radians() - (TAU - 6.2)).abs() < 1.0e-12);
}

#[test]
fn test_verify_rejects_device_and_frame_mismatches() {
    let other_device = DeviceId::from_u128(99);
    let other_frame = FrameId::from_u128(99);
    let wrong_device = observation(other_device, pose(MAP, 0.0, 0.0, 0.0), time(30));
    let wrong_frame = observation(DEVICE, pose(other_frame, 0.0, 0.0, 0.0), time(30));

    assert_eq!(
        verifier(0.1, 0.1).verify(
            pose(MAP, 0.0, 0.0, 0.0),
            acknowledgement(DEVICE),
            wrong_device,
            time(40),
        ),
        Err(MotionVerificationError::DeviceMismatch {
            acknowledged_device: DEVICE,
            observed_device: other_device,
        })
    );
    assert_eq!(
        verifier(0.1, 0.1).verify(
            pose(MAP, 0.0, 0.0, 0.0),
            acknowledgement(DEVICE),
            wrong_frame,
            time(40),
        ),
        Err(MotionVerificationError::FrameMismatch {
            target_frame: MAP,
            observed_frame: other_frame,
        })
    );
}

#[test]
fn test_verify_rejects_observation_before_acknowledgement() {
    let observed = observation(DEVICE, pose(MAP, 0.0, 0.0, 0.0), time(19));

    assert!(matches!(
        verifier(0.1, 0.1).verify(
            pose(MAP, 0.0, 0.0, 0.0),
            acknowledgement(DEVICE),
            observed,
            time(40),
        ),
        Err(MotionVerificationError::InvalidObservationTime(
            TimeError::BeforeStart { .. }
        ))
    ));
}

#[test]
fn test_verify_fails_closed_when_finite_inputs_overflow_metric() {
    let target = pose(MAP, f64::MAX, 0.0, 0.0);
    let observed = observation(DEVICE, pose(MAP, -f64::MAX, 0.0, 0.0), time(30));

    assert_eq!(
        verifier(0.1, 0.1).verify(target, acknowledgement(DEVICE), observed, time(40)),
        Err(MotionVerificationError::InvalidComputation(
            MotionVerificationMetric::PositionError
        ))
    );
}

#[test]
fn gripper_verifier_proves_move_and_reports_bound_status() {
    let action = GripperAction::MoveTo {
        width: GripperWidth::new(20.0).expect("target width is valid"),
        force_limit: GripperForce::new(4.0).expect("force limit is valid"),
        velocity_limit: GripperVelocity::new(10.0).expect("velocity limit is valid"),
    };
    let observed = gripper_observation(DEVICE, time(30), 20.25, 4.1, 0.5);
    let result = gripper_verifier()
        .verify(action, acknowledgement(DEVICE), observed, time(40))
        .expect("coherent gripper evidence can be compared");

    assert_eq!(result.conclusion(), VerificationConclusion::Verified);
    assert_eq!(result.mismatch(), None);
    assert_eq!(result.target_width_millimetres(), Some(20.0));
    assert_eq!(result.width_error_millimetres(), Some(0.25));
    assert!((result.force_error_newtons().expect("force error") - 0.1).abs() < 1.0e-12);
}

#[test]
fn gripper_stop_verifies_only_terminal_velocity() {
    let action = GripperAction::Stop;
    let observed = gripper_observation(DEVICE, time(30), 20.0, 8.0, 0.0);
    let result = gripper_verifier()
        .verify(action, acknowledgement(DEVICE), observed, time(40))
        .expect("stop evidence is coherent");
    assert_eq!(result.conclusion(), VerificationConclusion::Verified);
    assert_eq!(result.target_width_millimetres(), None);
    assert_eq!(result.force_error_newtons(), None);
}

#[test]
fn gripper_verifier_rejects_wrong_device_and_reports_mismatch() {
    let action = GripperAction::MoveTo {
        width: GripperWidth::new(20.0).expect("target width is valid"),
        force_limit: GripperForce::new(4.0).expect("force limit is valid"),
        velocity_limit: GripperVelocity::new(10.0).expect("velocity limit is valid"),
    };
    let wrong_device = DeviceId::from_u128(99);
    assert!(matches!(
        gripper_verifier().verify(
            action,
            acknowledgement(DEVICE),
            gripper_observation(wrong_device, time(30), 20.0, 4.0, 0.0),
            time(40),
        ),
        Err(GripperVerificationError::DeviceMismatch { .. })
    ));

    let mismatch = gripper_verifier()
        .verify(
            action,
            acknowledgement(DEVICE),
            gripper_observation(DEVICE, time(30), 25.0, 8.0, 2.0),
            time(40),
        )
        .expect("coherent mismatch remains a typed verification result");
    let status = mismatch.mismatch().expect("bounds must be reported");
    assert_eq!(status.width(), Some(GripperBoundStatus::Exceeded));
    assert_eq!(status.force(), GripperBoundStatus::Exceeded);
    assert_eq!(status.velocity(), GripperBoundStatus::Exceeded);
    assert_eq!(
        mismatch.conclusion(),
        VerificationConclusion::OutcomeMismatch
    );
}
