use std::{fs, path::PathBuf};

use kinetra_core::{
    ClockDomain, ExecutionId, InferenceId, IntentId, ModelInferenceOutcome, MotionAction,
    MotionIntent, PlanarPose, StateSnapshot, StateVersion, Timestamp,
};
use kinetra_protocol::{DeploymentStreamRecovery, DeploymentStreamStatus};

use super::*;

fn input(id: u128, at: Timestamp, budget: Duration) -> MotionModelInput {
    let pose = |x| PlanarPose::new(crate::motion::MAP, x, 0.0, 0.0).expect("fixture pose");
    let snapshot = StateSnapshot::with_ttl(
        pose(0.0),
        StateVersion::new(1),
        crate::motion::SOURCE,
        at,
        Duration::from_secs(2),
    )
    .expect("fixture snapshot");
    MotionModelInput::new(
        InferenceId::from_u128(id),
        super::super::descriptor().expect("bootstrap descriptor"),
        ExecutionId::from_u128(20),
        IntentId::from_u128(21),
        MotionIntent::MoveTo { target: pose(1.0) },
        &snapshot,
        at,
        at.checked_add(budget).expect("fixture deadline"),
    )
    .expect("fixture request")
}

pub(super) fn receive(client: &mut InferenceClient) -> (MotionModelInput, InferenceResult) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(result) = client.try_take_response().expect("model task lives") {
            return result;
        }
        assert!(
            Instant::now() < deadline,
            "bounded test response wait expired"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

fn recording(path: &std::path::Path) -> DeploymentStreamRecovery<4> {
    DeploymentStreamRecovery::read_from(&mut fs::File::open(path).expect("recording file"))
        .expect("coherent deployment stream")
}

#[test]
fn native_task_returns_exact_results_rejects_foreign_clocks_and_seals_after_exit() {
    let Ok(library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
        eprintln!("native model task skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
        return;
    };
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("fixture name clock")
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("kinetra-model-task-{}-{nonce}", std::process::id()));
    fs::create_dir(&root).expect("fresh fixture root; never reuse an existing directory");
    let config = Configuration {
        runtime_library: PathBuf::from(library),
        artifact: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../kinetra-onnx/resources/motion_delta_v1.onnx"),
        recording: root.join("model.stream"),
    };
    let clock = ClockId::new(501).expect("clock identity");
    let generation = RuntimeGenerationId::new(502).expect("generation identity");
    let origin = Instant::now();
    let now = || crate::app::control_timestamp(origin, clock);
    let mut task = ModelTask::start(&config, generation, origin, clock).expect("native task ready");
    let mut client = task.take_client().expect("unique control endpoint");
    assert!(matches!(
        task.take_client(),
        Err(BootstrapError::ClientTransferred)
    ));
    let prefix = recording(&config.recording);
    assert_eq!(prefix.status(), DeploymentStreamStatus::Unfinished);
    assert_eq!(prefix.history().receipts().len(), 1);
    assert_eq!(prefix.generation(), generation);

    // Even the same clock ID with a different clock kind is not interchangeable.
    let foreign = input(
        1,
        Timestamp::from_nanos(ClockDomain::simulation(clock.get()).expect("domain"), 1),
        Duration::from_secs(1),
    );
    client
        .try_submit(&foreign)
        .expect("transport accepts typed request");
    let (bound, result) = receive(&mut client);
    assert_eq!(bound, foreign);
    assert!(matches!(
        result,
        Err(ModelDeploymentManagerError::Runner(
            kinetra_runtime::ModelRunnerError::InvalidTime(_)
        ))
    ));

    let expired = input(2, now(), Duration::from_nanos(1));
    client.try_submit(&expired).expect("expired queued request");
    let (bound, result) = receive(&mut client);
    assert_eq!(bound, expired);
    let receipt = result.expect("deadline receipt, not a manager failure");
    assert_eq!(receipt.input(), expired);
    let ModelInferenceOutcome::DeadlineMissed { detected_at } = receipt.outcome() else {
        panic!("expired request must produce a deadline receipt: {receipt:?}");
    };
    assert!(
        detected_at
            .checked_duration_since(expired.deadline())
            .is_ok()
    );

    let request = input(3, now(), Duration::from_secs(1));
    client.try_submit(&request).expect("fresh request");
    let (bound, result) = receive(&mut client);
    assert_eq!(bound, request);
    let receipt = result.expect("native inference receipt");
    assert_eq!(receipt.input(), request);
    let ModelInferenceOutcome::Completed(output) = receipt.outcome() else {
        panic!("expected actual native output: {receipt:?}");
    };
    assert!(
        output
            .completed_at()
            .checked_duration_since(request.requested_at())
            .is_ok()
    );
    assert!(now().checked_duration_since(output.completed_at()).is_ok());
    let MotionAction::ApplyVelocity { velocity } = output.action() else {
        panic!("expected native velocity candidate");
    };
    assert_eq!(velocity.frame(), crate::motion::BODY);
    assert!((velocity.x_meters_per_second() - 1.0).abs() < 1.0e-6);
    assert!(receipt.eligibility().is_some());

    drop(client); // Control endpoint must exit before the non-control join.
    task.finish()
        .expect("native unload and durable seal on owner thread");
    let final_recording = recording(&config.recording);
    assert_eq!(final_recording.status(), DeploymentStreamStatus::Complete);
    assert_eq!(final_recording.history().receipts().len(), 2);
    assert_eq!(final_recording.history().snapshot().active(), None);
    assert_eq!(
        final_recording.history().receipts()[0],
        prefix.history().receipts()[0]
    );
    fs::remove_file(config.recording).expect("remove this test's recording");
    fs::remove_dir(root).expect("remove this test's empty root");
}
