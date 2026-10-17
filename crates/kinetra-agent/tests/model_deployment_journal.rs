//! Cross-layer deployment -> durable file -> domain replay qualification.

use kinetra_core::*;
use kinetra_protocol::{
    DeploymentJournalError, DeploymentStreamRecovery, DeploymentStreamStatus,
    DeploymentStreamWriter, ModelDeploymentJournal,
};
use kinetra_runtime::{
    ModelDeploymentManager, ModelLoadTiming, ModelUnloadTiming, ResourceRegistry,
};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    num::NonZeroU16,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), nanos)
}
fn timing(start: u64) -> ModelLoadTiming {
    ModelLoadTiming::new(
        time(start),
        time(start + 1),
        time(start + 2),
        time(start + 3),
        time(1000),
    )
    .unwrap()
}
fn descriptor(revision: u64) -> ModelDescriptor {
    ModelDescriptor::new(
        ModelId::from_u128(1),
        ModelRevision::new(revision).unwrap(),
        ModelArtifactDigest::from_bytes([3; 32]),
        ModelBackendId::from_u128(2),
        PolicyId::from_u128(3),
        64,
        16,
        1,
        ModelLatencyContract::new(Duration::from_nanos(10)).unwrap(),
        ModelRuntimeRequirements::new(
            NonZeroU16::new(1).unwrap(),
            1024,
            ModelExecutionTargetId::from_u128(4),
        )
        .unwrap(),
        ModelFallback::new(PolicyId::from_u128(5)),
    )
    .unwrap()
}
fn requirement() -> ModelResourceRequirement {
    ModelResourceRequirement::new(
        ResourceId::from_u128(6),
        ResourceGeneration::new(1).unwrap(),
        ResourceCapacity::new(1).unwrap(),
    )
}
#[derive(Debug)]
struct Backend {
    health: ModelHealth,
    reject_load: bool,
}
impl Backend {
    fn new(reject_load: bool) -> Self {
        Self {
            reject_load,
            health: ModelHealth::new(
                1,
                HealthStatus::Unknown,
                StateSourceId::from_u128(7),
                StateVersion::new(0),
                time(0),
                time(1),
            )
            .unwrap(),
        }
    }
}
impl ModelInferenceBackend for Backend {
    fn load(&mut self, _descriptor: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        if self.reject_load {
            Err(ModelBackendFailure::new(
                ModelBackendFailureCode::ArtifactLoad,
            ))
        } else {
            Ok(())
        }
    }
    fn validate(
        &mut self,
        descriptor: ModelDescriptor,
        at: Timestamp,
        until: Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure> {
        self.health = ModelHealth::new(
            1,
            HealthStatus::Healthy,
            StateSourceId::from_u128(7),
            StateVersion::new(1),
            at,
            until,
        )
        .unwrap();
        Ok(ModelValidationEvidence::new(
            descriptor.artifact_digest(),
            64,
            16,
            1,
            true,
        ))
    }
    fn infer(&mut self, _input: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure> {
        Ok(MotionAction::Stop)
    }
    fn cancel(&mut self, _id: InferenceId) -> Result<(), ModelBackendFailure> {
        Ok(())
    }
    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        Ok(())
    }
    fn health(&self) -> ModelHealth {
        self.health
    }
}
fn manager<const CAPACITY: usize>() -> (
    ModelDeploymentManager<Backend, 1, CAPACITY>,
    ResourceRegistry<1>,
) {
    let mut resources = ResourceRegistry::new().unwrap();
    let required = requirement();
    resources
        .register(ResourceDescriptor::new(
            required.resource_id(),
            ResourceOwnerId::from_u128(8),
            ResourceKind::Compute,
            required.units(),
            required.generation(),
            ResourceShareMode::Exclusive,
        ))
        .unwrap();
    (
        ModelDeploymentManager::new(ModelId::from_u128(1), required).unwrap(),
        resources,
    )
}
struct TempFile {
    path: PathBuf,
}
impl TempFile {
    fn create() -> (Self, File) {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self::reserve(nonce)
    }

    fn reserve(nonce: u128) -> (Self, File) {
        // SystemTime is not a unique identifier, even when formatted in nanos.
        // Reserve atomically without overwriting another concurrent fixture.
        for attempt in 0..16 {
            let path = std::env::temp_dir().join(format!(
                "kinetra-deployment-{}-{nonce}-{attempt}.pb",
                std::process::id()
            ));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return (Self { path }, file),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("fixture reservation failed: {error}"),
            }
        }
        panic!("bounded fixture reservation exhausted");
    }
}

#[test]
fn equal_timestamp_fixture_reservations_do_not_overwrite_each_other() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let (first, mut file) = TempFile::reserve(nonce);
    file.write_all(b"retained evidence").unwrap();
    let (second, _) = TempFile::reserve(nonce);
    assert_ne!(first.path, second.path);
    assert_eq!(std::fs::read(&first.path).unwrap(), b"retained evidence");
}
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn inference_after_rollback(
    deployment: &mut ModelDeploymentManager<Backend, 1, 8>,
) -> MotionModelReceipt {
    let inference = MotionModelInput::new(
        InferenceId::from_u128(71),
        descriptor(1),
        ExecutionId::from_u128(72),
        IntentId::from_u128(73),
        MotionIntent::Stop,
        &StateSnapshot::new(
            PlanarPose::new(FrameId::from_u128(74), 0.0, 0.0, 0.0).unwrap(),
            StateVersion::new(1),
            StateSourceId::from_u128(75),
            time(42),
            time(1000),
        )
        .unwrap(),
        time(43),
        time(53),
    )
    .unwrap();
    let inferred = deployment
        .run_with_resources(&inference, time(44), &ModelResourceLeaseSet::default())
        .unwrap();
    assert!(matches!(
        inferred.outcome(),
        ModelInferenceOutcome::Completed(_)
    ));
    inferred
}

fn assert_rollback_attribution(history: &ModelDeploymentHistory<8>, inferred: &MotionModelReceipt) {
    let activation = history
        .validate_active_interval(
            inferred.input().model_id(),
            inferred.input().model_revision(),
            inferred.input().requested_at(),
            inferred.occurred_at(),
        )
        .unwrap();
    assert_eq!(activation.execution_id(), ExecutionId::from_u128(41));
    assert!(matches!(
        activation.action(),
        ModelDeploymentAction::Rollback { .. }
    ));
}

#[test]
fn deployment_failure_upgrade_rollback_and_unload_survive_file_reopen() {
    let (mut deployment, mut resources) = manager::<8>();
    deployment
        .load_initial(
            &mut resources,
            CorrelationId::new(10).unwrap(),
            ExecutionId::from_u128(11),
            4,
            descriptor(1),
            Backend::new(false),
            timing(1),
        )
        .unwrap();
    let failed = deployment
        .upgrade(
            &mut resources,
            CorrelationId::new(20).unwrap(),
            ExecutionId::from_u128(21),
            4,
            descriptor(2),
            Backend::new(true),
            timing(10),
        )
        .unwrap();
    assert_eq!(
        failed.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateBackend(
            ModelBackendFailureCode::ArtifactLoad
        ))
    );
    deployment
        .upgrade(
            &mut resources,
            CorrelationId::new(30).unwrap(),
            ExecutionId::from_u128(31),
            4,
            descriptor(2),
            Backend::new(false),
            timing(20),
        )
        .unwrap();
    deployment.mark_active_failed(time(30)).unwrap();
    deployment
        .rollback(
            &mut resources,
            CorrelationId::new(40).unwrap(),
            ExecutionId::from_u128(41),
            4,
            time(31),
            time(32),
        )
        .unwrap();
    deployment
        .unload_rollback(
            &mut resources,
            CorrelationId::new(50).unwrap(),
            ExecutionId::from_u128(51),
            4,
            ModelUnloadTiming::new(time(40), time(41)).unwrap(),
        )
        .unwrap();
    assert_eq!(deployment.emitted_receipt_count(), 5);

    let inferred = inference_after_rollback(&mut deployment);

    let mut history =
        ModelDeploymentHistory::<8>::new(deployment.model_id(), deployment.operation_resource())
            .unwrap();
    for receipt in deployment.receipts() {
        history.push(*receipt).unwrap();
    }
    let journal = ModelDeploymentJournal::new(
        EpisodeId::from_u128(60),
        RuntimeGenerationId::new(61).unwrap(),
        history,
        deployment.emitted_receipt_count(),
    )
    .unwrap();
    let (artifact, mut file) = TempFile::create();
    journal.write_to(&mut file).unwrap();
    file.sync_all().unwrap();
    drop(file);

    let decoded =
        ModelDeploymentJournal::<8>::read_from(&mut File::open(&artifact.path).unwrap()).unwrap();
    assert_eq!(decoded.history().receipts(), journal.history().receipts());
    assert_rollback_attribution(decoded.history(), &inferred);
    assert_eq!(decoded.history().snapshot(), deployment.snapshot().unwrap());
    assert_eq!(
        decoded.history().snapshot().active(),
        Some(ModelRevision::new(1).unwrap())
    );
    assert_eq!(decoded.episode_id(), journal.episode_id());
    assert_eq!(decoded.generation(), journal.generation());
    assert!(
        resources
            .active_lease(requirement().resource_id())
            .is_none()
    );
}

#[test]
fn overwritten_noop_receipts_cannot_be_sealed_as_a_complete_history() {
    let (mut deployment, mut resources) = manager::<1>();
    for n in 1..=3_u64 {
        deployment
            .load_initial(
                &mut resources,
                CorrelationId::new(u128::from(n)).unwrap(),
                ExecutionId::from_u128(u128::from(n)),
                4,
                descriptor(1),
                Backend::new(true),
                timing(n * 10),
            )
            .unwrap();
    }
    assert_eq!(deployment.receipt_count(), 1);
    assert_eq!(deployment.emitted_receipt_count(), 3);
    let mut history =
        ModelDeploymentHistory::<1>::new(deployment.model_id(), deployment.operation_resource())
            .unwrap();
    for receipt in deployment.receipts() {
        history.push(*receipt).unwrap();
    }
    assert!(matches!(
        ModelDeploymentJournal::new(
            EpisodeId::from_u128(60),
            RuntimeGenerationId::new(61).unwrap(),
            history,
            deployment.emitted_receipt_count()
        ),
        Err(DeploymentJournalError::Incomplete)
    ));
}

#[test]
fn incremental_file_preserves_receipts_before_the_manager_ring_overwrites() {
    let (mut deployment, mut resources) = manager::<1>();
    let (artifact, file) = TempFile::create();
    let mut writer = DeploymentStreamWriter::<_, 8>::new(
        file,
        EpisodeId::from_u128(60),
        RuntimeGenerationId::new(61).unwrap(),
        deployment.model_id(),
        deployment.operation_resource(),
    )
    .unwrap();
    let initial = deployment
        .load_initial(
            &mut resources,
            CorrelationId::new(10).unwrap(),
            ExecutionId::from_u128(11),
            4,
            descriptor(1),
            Backend::new(false),
            timing(1),
        )
        .unwrap();
    writer
        .append(&initial, deployment.emitted_receipt_count())
        .unwrap();
    writer.sync_all().unwrap();
    let prefix =
        DeploymentStreamRecovery::<8>::read_from(&mut File::open(&artifact.path).unwrap()).unwrap();
    assert_eq!(prefix.status(), DeploymentStreamStatus::Unfinished);
    assert_eq!(prefix.history().receipts(), &[initial]);
    assert!(prefix.into_journal().is_err());
    let failed = deployment
        .upgrade(
            &mut resources,
            CorrelationId::new(20).unwrap(),
            ExecutionId::from_u128(21),
            4,
            descriptor(2),
            Backend::new(true),
            timing(10),
        )
        .unwrap();
    writer
        .append(&failed, deployment.emitted_receipt_count())
        .unwrap();
    let file = writer.finish(deployment.emitted_receipt_count()).unwrap();
    file.sync_all().unwrap();
    drop(file);
    assert_eq!(deployment.receipt_count(), 1);
    let journal =
        DeploymentStreamRecovery::<8>::read_from(&mut File::open(&artifact.path).unwrap())
            .unwrap()
            .into_journal()
            .unwrap();
    assert_eq!(journal.history().receipts(), &[initial, failed]);
    assert_eq!(journal.history().snapshot(), deployment.snapshot().unwrap());
}

#[test]
fn deployment_stream_crash_child() {
    let Some(path) = std::env::var_os("KINETRA_DEPLOYMENT_STREAM_CRASH_FILE") else {
        return;
    };
    let file = OpenOptions::new().write(true).open(path).unwrap();
    let (mut deployment, mut resources) = manager::<1>();
    let mut writer = DeploymentStreamWriter::<_, 8>::new(
        file,
        EpisodeId::from_u128(60),
        RuntimeGenerationId::new(61).unwrap(),
        deployment.model_id(),
        deployment.operation_resource(),
    )
    .unwrap();
    let initial = deployment
        .load_initial(
            &mut resources,
            CorrelationId::new(10).unwrap(),
            ExecutionId::from_u128(11),
            4,
            descriptor(1),
            Backend::new(false),
            timing(1),
        )
        .unwrap();
    writer
        .append(&initial, deployment.emitted_receipt_count())
        .unwrap();
    let upgraded = deployment
        .upgrade(
            &mut resources,
            CorrelationId::new(20).unwrap(),
            ExecutionId::from_u128(21),
            4,
            descriptor(2),
            Backend::new(false),
            timing(10),
        )
        .unwrap();
    writer
        .append(&upgraded, deployment.emitted_receipt_count())
        .unwrap();
    writer.sync_all().unwrap();
    // Deliberately bypass all Rust destructors and the footer path. The parent
    // owns this unique temporary file and checks the exact exit code.
    std::process::exit(17);
}

#[test]
fn synchronized_prefix_survives_process_exit_without_destructors_or_footer() {
    let (artifact, file) = TempFile::create();
    drop(file);
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "deployment_stream_crash_child", "--nocapture"])
        .env("KINETRA_DEPLOYMENT_STREAM_CRASH_FILE", &artifact.path)
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(17), "child output: {result:?}");
    let recovered =
        DeploymentStreamRecovery::<8>::read_from(&mut File::open(&artifact.path).unwrap()).unwrap();
    assert_eq!(recovered.status(), DeploymentStreamStatus::Unfinished);
    assert_eq!(recovered.history().receipts().len(), 2);
    assert_eq!(
        recovered.history().snapshot().active(),
        Some(ModelRevision::new(2).unwrap())
    );
    assert_eq!(
        recovered.history().snapshot().rollback(),
        Some(ModelRevision::new(1).unwrap())
    );
    assert_eq!(
        recovered.valid_bytes(),
        std::fs::metadata(&artifact.path).unwrap().len()
    );
    assert!(matches!(
        recovered.into_journal(),
        Err(DeploymentJournalError::Incomplete)
    ));
}
