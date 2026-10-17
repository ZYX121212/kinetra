//! Cross-process acceptance tests for the fixed-model native worker.

use std::{fs, path::PathBuf, time::Duration};

#[cfg(not(feature = "qualification-fault-injection"))]
use std::thread;

#[cfg(not(feature = "qualification-fault-injection"))]
use kinetra_core::{CancellationReason, ExecutionTermination, VerificationConclusion};
use kinetra_core::{
    CancellationSupport, CapabilityDescriptor, CapabilityId, DeviceId, ExecutionEventKind, FrameId,
    LifecycleState, OperatingMode, PlanarPose, RuntimeId, SkillDescriptor, SkillId,
    SkillRequirementLimit, SkillRevision,
};
#[cfg(not(feature = "qualification-fault-injection"))]
use kinetra_platform::process::{CancellationRequestError, SupervisedInvocationOutcome};
use kinetra_platform::process::{
    DiagnosticMode, ExitClass, IdentityError, IdentitySource, ProcessConfig, Supervisor,
};
use kinetra_protocol::{CapabilityDigest, CapabilityManifest, HandshakeManifest};
#[cfg(not(feature = "qualification-fault-injection"))]
use kinetra_runtime::CausalReplay;

struct FixedIdentity([u8; 64]);

impl IdentitySource for FixedIdentity {
    fn fill(&mut self, destination: &mut [u8]) -> Result<(), IdentityError> {
        destination.copy_from_slice(&self.0[..destination.len()]);
        Ok(())
    }
}

fn identities(generation: u128) -> FixedIdentity {
    let mut bytes = [7; 64];
    bytes[0..16].copy_from_slice(&generation.to_be_bytes());
    bytes[16..32].copy_from_slice(&3_u128.to_be_bytes());
    FixedIdentity(bytes)
}

fn runtime_root(label: &str) -> PathBuf {
    let root = PathBuf::from("/tmp").join(format!(
        "kinetra-v041-mujoco-{label}-{}",
        std::process::id()
    ));
    if root.exists() {
        fs::remove_dir_all(&root).expect("remove prior exact native test root");
    }
    fs::create_dir(&root).expect("create native test root");
    root
}

fn expected_capability_digest() -> CapabilityDigest {
    let capability = CapabilityDescriptor::new(
        CapabilityId::from_u128(4),
        DeviceId::from_u128(3),
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    );
    let skill = SkillDescriptor::new(
        SkillId::from_u128(5),
        SkillRevision::new(1).expect("skill revision is non-zero"),
        &[capability.capability_id()],
        SkillRequirementLimit::new(1).expect("requirement limit is non-zero"),
        CancellationSupport::Supported,
    )
    .expect("fixed native worker skill is bounded");
    CapabilityManifest::new(&[capability], &[skill])
        .expect("fixed native capability manifest is bounded")
        .digest()
}

fn config(root: PathBuf) -> ProcessConfig {
    ProcessConfig {
        executable: PathBuf::from(env!("CARGO_BIN_EXE_kinetra-mujoco-worker")),
        working_directory: root.clone(),
        runtime_root: root,
        runtime_id: RuntimeId::new(1).expect("runtime identity is non-zero"),
        manifest: HandshakeManifest::new(
            "fixed-mujoco-worker",
            env!("CARGO_PKG_VERSION"),
            1,
            64,
            64,
        )
        .expect("native worker manifest is bounded"),
        expected_capability_digest: expected_capability_digest(),
        handshake_timeout: Duration::from_secs(2),
        shutdown_timeout: Duration::from_secs(5),
        diagnostics: DiagnosticMode::Bounded {
            bytes_per_stream: 4_096,
        },
    }
}

fn target(x_meters: f64) -> PlanarPose {
    PlanarPose::new(FrameId::from_u128(2), x_meters, 0.0, 0.0)
        .expect("native test target is finite")
}

#[cfg(not(feature = "qualification-fault-injection"))]
#[test]
fn supervised_native_worker_reaches_a_verified_receipt_and_reaps_cleanly() {
    let root = runtime_root("verified");
    let session = Supervisor::spawn(config(root.clone()), &mut identities(2))
        .expect("native worker becomes ready only after MuJoCo preflight");
    let requested = target(0.1);
    let execution = session
        .invoke_move(requested, 2_000_000_000)
        .expect("supervised native execution completes");

    assert!(execution.stream_complete);
    assert_eq!(
        execution.receipt.conclusion(),
        VerificationConclusion::Verified
    );
    assert!(execution.receipt.observation().velocity().is_stationary());
    assert!(
        (execution.receipt.observation().pose().x_meters() - requested.x_meters()).abs() <= 0.02
    );
    let kinds: Vec<_> = execution
        .events
        .iter()
        .map(|retained| retained.event.kind())
        .collect();
    for required in [
        ExecutionEventKind::SkillInvoked,
        ExecutionEventKind::AuthorityAllowed,
        ExecutionEventKind::IntentAllowed,
        ExecutionEventKind::PolicyProduced,
        ExecutionEventKind::CommandAllowed,
        ExecutionEventKind::PermitUsed,
        ExecutionEventKind::Dispatched,
        ExecutionEventKind::Acknowledged,
        ExecutionEventKind::Observed,
        ExecutionEventKind::VerificationCompleted,
    ] {
        assert!(
            kinds.contains(&required),
            "missing native stage {required:?}"
        );
    }
    CausalReplay::replay(
        execution.execution_id,
        execution.events.iter().map(|retained| &retained.event),
        None,
    )
    .expect("native execution evidence replays");

    let receipt = session.shutdown().expect("native generation is reaped");
    assert_eq!(receipt.exit_class, ExitClass::Clean);
    assert!(receipt.reaped);
    assert!(receipt.event_stream_complete);
    assert_eq!(fs::read_dir(&root).expect("runtime root exists").count(), 0);
    fs::remove_dir(root).expect("remove empty native test root");
}

#[cfg(not(feature = "qualification-fault-injection"))]
#[test]
fn supervised_native_cancellation_verifies_stop_without_retry() {
    let root = runtime_root("cancelled");
    let session = Supervisor::spawn(config(root.clone()), &mut identities(9))
        .expect("native worker passes pre-ready validation");
    let pending = session
        .start_move(target(0.5), 2_000_000_000)
        .expect("native invocation is accepted");
    let cancellation = pending.cancellation_handle();
    let duplicate = cancellation.clone();
    let waiter = thread::spawn(move || pending.wait());
    cancellation
        .cancel()
        .expect("caller cancellation is queued once");
    assert_eq!(
        duplicate.cancel(),
        Err(CancellationRequestError::AlreadyRequested)
    );
    let SupervisedInvocationOutcome::Terminated(termination) = waiter
        .join()
        .expect("native waiter thread does not panic")
        .expect("native cancellation retains terminal evidence")
    else {
        panic!("cancelled native invocation unexpectedly verified");
    };
    assert!(matches!(
        termination.receipt.termination(),
        ExecutionTermination::Cancelled {
            reason: CancellationReason::CallerRequested,
            ..
        }
    ));
    assert!(termination.stream_complete);
    CausalReplay::replay(
        termination.execution_id,
        termination.events.iter().map(|retained| &retained.event),
        None,
    )
    .expect("native cancellation evidence replays");

    let receipt = session
        .shutdown()
        .expect("cancelled native generation is reaped");
    assert_eq!(receipt.exit_class, ExitClass::Clean);
    assert!(receipt.reaped);
    assert_eq!(fs::read_dir(&root).expect("runtime root exists").count(), 0);
    fs::remove_dir(root).expect("remove empty native test root");
}

#[cfg(feature = "qualification-fault-injection")]
#[test]
fn actual_native_fatal_is_reaped_without_fabricating_terminal_evidence() {
    let root = runtime_root("native-fatal");
    let session = Supervisor::spawn(config(root.clone()), &mut identities(15))
        .expect("fault-qualified worker becomes ready before injected native failure");
    let error = session
        .invoke_move(target(0.5), 2_000_000_000)
        .expect_err("native fatal cannot produce a verified receipt");
    assert!(matches!(
        error,
        kinetra_platform::process::InvocationError::Protocol(_)
            | kinetra_platform::process::InvocationError::EvidenceInterrupted
            | kinetra_platform::process::InvocationError::MonitorDisconnected
    ));

    let receipt = session.shutdown().expect("fatal native worker is reaped");
    assert_eq!(receipt.exit_class, ExitClass::ExitCode(1));
    assert!(receipt.reaped);
    assert!(!receipt.event_stream_complete);
    assert!(receipt.active_execution_id.is_some());
    assert!(
        receipt
            .retained_events
            .iter()
            .all(|event| event.event.kind() != ExecutionEventKind::Terminal)
    );
    let native_log = root.join("MUJOCO_LOG.TXT");
    assert!(native_log.is_file());
    fs::remove_file(native_log).expect("remove qualification-only native fatal log");
    assert_eq!(fs::read_dir(&root).expect("runtime root exists").count(), 0);
    fs::remove_dir(root).expect("remove empty native fatal test root");
}
