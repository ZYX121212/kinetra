//! Qualified composition of runtime ownership and platform file recording.

use kinetra_core::*;
use kinetra_platform::process::{
    DeploymentRecordingError, DeploymentRecordingTask, LaneCapacity, spawn_deployment_recorder,
};
use kinetra_protocol::{DeploymentStreamRecovery, DeploymentStreamStatus};
use kinetra_runtime::{
    ModelDeploymentManager, ModelLoadTiming, ModelUnloadTiming, ResourceRegistry,
};
use std::{
    fs::{File, OpenOptions},
    num::NonZeroU16,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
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
fn resource() -> ModelResourceRequirement {
    ModelResourceRequirement::new(
        ResourceId::from_u128(6),
        ResourceGeneration::new(1).unwrap(),
        ResourceCapacity::new(1).unwrap(),
    )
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
#[derive(Debug)]
struct Backend;
impl ModelInferenceBackend for Backend {
    fn load(&mut self, _: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        Ok(())
    }
    fn validate(
        &mut self,
        _: ModelDescriptor,
        _: Timestamp,
        _: Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure> {
        Ok(ModelValidationEvidence::new(
            ModelArtifactDigest::from_bytes([3; 32]),
            64,
            16,
            1,
            true,
        ))
    }
    fn infer(&mut self, _: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure> {
        Ok(MotionAction::Stop)
    }
    fn cancel(&mut self, _: InferenceId) -> Result<(), ModelBackendFailure> {
        Ok(())
    }
    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        Ok(())
    }
    fn health(&self) -> ModelHealth {
        ModelHealth::new(
            1,
            HealthStatus::Healthy,
            StateSourceId::from_u128(7),
            StateVersion::new(1),
            time(0),
            time(1000),
        )
        .unwrap()
    }
}

#[derive(Debug)]
struct FailedCandidate {
    cleanup_failures: u8,
}

impl ModelInferenceBackend for FailedCandidate {
    fn load(&mut self, descriptor: ModelDescriptor) -> Result<(), ModelBackendFailure> {
        Backend.load(descriptor)
    }
    fn validate(
        &mut self,
        _: ModelDescriptor,
        _: Timestamp,
        _: Timestamp,
    ) -> Result<ModelValidationEvidence, ModelBackendFailure> {
        Err(ModelBackendFailure::new(
            ModelBackendFailureCode::KnownAnswerMismatch,
        ))
    }
    fn infer(&mut self, _: &MotionModelInput) -> Result<MotionAction, ModelBackendFailure> {
        panic!("rejected candidate must never infer")
    }
    fn cancel(&mut self, id: InferenceId) -> Result<(), ModelBackendFailure> {
        Backend.cancel(id)
    }
    fn unload(&mut self) -> Result<(), ModelBackendFailure> {
        if self.cleanup_failures > 0 {
            self.cleanup_failures -= 1;
            Err(ModelBackendFailure::new(
                ModelBackendFailureCode::Cancellation,
            ))
        } else {
            Ok(())
        }
    }
    fn health(&self) -> ModelHealth {
        Backend.health()
    }
}

#[test]
fn retained_candidate_cleanup_survives_receipt_ring_and_file_recovery() {
    recorded_candidate_cleanup(false);
}

#[test]
fn observed_cleanup_clock_recovery_and_equal_samples_survive_file_recording() {
    recorded_candidate_cleanup(true);
}

fn recorded_candidate_cleanup(observed: bool) {
    let (artifact, file) = Artifact::create();
    let (recorder, mut task) = spawn_deployment_recorder::<8>(
        file,
        LaneCapacity::new(8).unwrap(),
        EpisodeId::from_u128(60),
        RuntimeGenerationId::new(61).unwrap(),
        ModelId::from_u128(1),
        resource(),
    )
    .unwrap();
    let mut manager = ModelDeploymentManager::<FailedCandidate, 1, 1>::new_recorded(
        ModelId::from_u128(1),
        resource(),
        Box::new(recorder),
    )
    .unwrap();
    let mut registry = ResourceRegistry::<1>::new().unwrap();
    registry
        .register(ResourceDescriptor::new(
            resource().resource_id(),
            ResourceOwnerId::from_u128(8),
            ResourceKind::Compute,
            resource().units(),
            resource().generation(),
            ResourceShareMode::Exclusive,
        ))
        .unwrap();
    let first = if observed {
        let mut clock = (1..=6).map(time);
        manager
            .load_initial_observed(
                &mut registry,
                CorrelationId::new(1).unwrap(),
                ExecutionId::from_u128(1),
                4,
                descriptor(1),
                FailedCandidate {
                    cleanup_failures: 2,
                },
                time(20),
                time(1000),
                || clock.next().unwrap(),
            )
            .unwrap()
    } else {
        manager
            .load_initial(
                &mut registry,
                CorrelationId::new(1).unwrap(),
                ExecutionId::from_u128(1),
                4,
                descriptor(1),
                FailedCandidate {
                    cleanup_failures: 2,
                },
                timing(1),
            )
            .unwrap()
    };
    assert_eq!(
        manager.finish_recording(),
        Err(kinetra_runtime::ModelDeploymentManagerError::RecordingModelsPresent)
    );
    let (second, third) = recorded_cleanup_retries(&mut manager, &mut registry, observed);
    assert_eq!(third.outcome(), ModelDeploymentOutcome::Committed);
    assert!(manager.pending_candidate_descriptor().is_none());
    assert_eq!(manager.receipt_count(), 1);
    assert_eq!(manager.emitted_receipt_count(), 3);
    manager.finish_recording().unwrap();
    assert_eq!(collect(&mut task).unwrap(), 3);
    let recovered = artifact.recover();
    assert_eq!(recovered.status(), DeploymentStreamStatus::Complete);
    let journal = recovered.into_journal().unwrap();
    assert_eq!(journal.history().receipts(), &[first, second, third]);
    assert!(journal.history().pending_candidate_revision().is_none());
    let sealed = journal.encode().unwrap();
    let reopened =
        kinetra_protocol::ModelDeploymentJournal::<8>::read_from(&mut sealed.as_slice()).unwrap();
    assert_eq!(reopened.history().receipts(), &[first, second, third]);
    assert!(reopened.history().pending_candidate_revision().is_none());
}

fn recorded_cleanup_retries(
    manager: &mut ModelDeploymentManager<FailedCandidate, 1, 1>,
    registry: &mut ResourceRegistry<1>,
    observed: bool,
) -> (ModelDeploymentReceipt, ModelDeploymentReceipt) {
    if observed {
        let mut clock = [time(7), time(6)].into_iter();
        assert!(
            manager
                .retry_candidate_cleanup_observed(
                    registry,
                    CorrelationId::new(2).unwrap(),
                    ExecutionId::from_u128(2),
                    4,
                    time(20),
                    || clock.next().unwrap()
                )
                .is_err()
        );
        assert_eq!(manager.emitted_receipt_count(), 1);
        let second = manager
            .complete_candidate_cleanup_observed(registry, || time(8))
            .unwrap();
        assert_eq!(second.started_at(), time(7));
        assert_eq!(second.completed_at(), time(8));
        let third = manager
            .retry_candidate_cleanup_observed(
                registry,
                CorrelationId::new(3).unwrap(),
                ExecutionId::from_u128(3),
                4,
                time(20),
                || time(9),
            )
            .unwrap();
        assert_eq!(third.started_at(), third.completed_at());
        return (second, third);
    }
    let second = manager
        .retry_candidate_cleanup(
            registry,
            CorrelationId::new(2).unwrap(),
            ExecutionId::from_u128(2),
            4,
            ModelUnloadTiming::new(time(5), time(6)).unwrap(),
        )
        .unwrap();
    assert!(manager.pending_candidate_descriptor().is_some());
    let third = manager
        .retry_candidate_cleanup(
            registry,
            CorrelationId::new(3).unwrap(),
            ExecutionId::from_u128(3),
            4,
            ModelUnloadTiming::new(time(7), time(8)).unwrap(),
        )
        .unwrap();
    (second, third)
}
struct Artifact(PathBuf);
impl Artifact {
    fn create() -> (Self, File) {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self::create_for_nonce(nonce)
    }

    fn create_for_nonce(nonce: u128) -> (Self, File) {
        // Wall-clock resolution is not a uniqueness guarantee across parallel
        // tests. Keep exclusive creation and retry collisions without deleting
        // or overwriting a file owned by another fixture.
        for attempt in 0..64 {
            let path = std::env::temp_dir().join(format!(
                "kinetra-managed-recording-{}-{nonce}-{attempt}.pb",
                std::process::id()
            ));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return (Self(path), file),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("cannot create deployment recording fixture: {error}"),
            }
        }
        panic!("deployment recording fixture exhausted bounded collision retries");
    }
    fn recover(&self) -> DeploymentStreamRecovery<8> {
        DeploymentStreamRecovery::read_from(&mut File::open(&self.0).unwrap()).unwrap()
    }
}

#[test]
fn recording_fixture_does_not_overwrite_an_identical_timestamp() {
    use std::io::Write;

    let (first, mut file) = Artifact::create_for_nonce(0);
    file.write_all(b"first fixture remains owned")
        .expect("fixture write");
    let (second, _file) = Artifact::create_for_nonce(0);
    assert_ne!(first.0, second.0);
    assert_eq!(
        std::fs::read(&first.0).expect("fixture read"),
        b"first fixture remains owned"
    );
}
impl Drop for Artifact {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
type Manager = ModelDeploymentManager<Backend, 1, 1>;
fn setup<const C: usize>() -> (
    Artifact,
    Manager,
    ResourceRegistry<1>,
    DeploymentRecordingTask,
) {
    let (artifact, file) = Artifact::create();
    let (recorder, task) = spawn_deployment_recorder::<C>(
        file,
        LaneCapacity::new(8).unwrap(),
        EpisodeId::from_u128(60),
        RuntimeGenerationId::new(61).unwrap(),
        ModelId::from_u128(1),
        resource(),
    )
    .unwrap();
    let manager =
        Manager::new_recorded(ModelId::from_u128(1), resource(), Box::new(recorder)).unwrap();
    let mut registry = ResourceRegistry::new().unwrap();
    registry
        .register(ResourceDescriptor::new(
            resource().resource_id(),
            ResourceOwnerId::from_u128(8),
            ResourceKind::Compute,
            resource().units(),
            resource().generation(),
            ResourceShareMode::Exclusive,
        ))
        .unwrap();
    (artifact, manager, registry, task)
}
fn collect(task: &mut DeploymentRecordingTask) -> Result<u64, DeploymentRecordingError> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(count) = task.try_join()? {
            return Ok(count);
        }
        assert!(Instant::now() < deadline, "recorder did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn load(manager: &mut Manager, registry: &mut ResourceRegistry<1>) -> ModelDeploymentReceipt {
    manager
        .load_initial(
            registry,
            CorrelationId::new(10).unwrap(),
            ExecutionId::from_u128(11),
            4,
            descriptor(1),
            Backend,
            timing(1),
        )
        .unwrap()
}
fn upgrade(manager: &mut Manager, registry: &mut ResourceRegistry<1>) -> ModelDeploymentReceipt {
    manager
        .upgrade(
            registry,
            CorrelationId::new(20).unwrap(),
            ExecutionId::from_u128(21),
            4,
            descriptor(2),
            Backend,
            timing(10),
        )
        .unwrap()
}

#[test]
fn managed_lifecycle_automatically_records_and_reopens_complete_history() {
    let (artifact, mut manager, mut registry, mut task) = setup::<8>();
    let first = load(&mut manager, &mut registry);
    let second = upgrade(&mut manager, &mut registry);
    manager.mark_active_failed(time(20)).unwrap();
    let rollback = manager
        .rollback(
            &mut registry,
            CorrelationId::new(30).unwrap(),
            ExecutionId::from_u128(31),
            4,
            time(21),
            time(22),
        )
        .unwrap();
    let rollback_unload = manager
        .unload_rollback(
            &mut registry,
            CorrelationId::new(40).unwrap(),
            ExecutionId::from_u128(41),
            4,
            ModelUnloadTiming::new(time(30), time(31)).unwrap(),
        )
        .unwrap();
    let active_unload = manager
        .unload_active(
            &mut registry,
            CorrelationId::new(50).unwrap(),
            ExecutionId::from_u128(51),
            4,
            ModelUnloadTiming::new(time(40), time(41)).unwrap(),
        )
        .unwrap();
    assert_eq!(manager.receipt_count(), 1);
    assert_eq!(manager.emitted_receipt_count(), 5);
    manager.finish_recording().unwrap();
    assert_eq!(
        manager.recording_status(),
        ModelDeploymentRecordingStatus::FinishRequested
    );
    assert_eq!(collect(&mut task).unwrap(), 5);
    let recovered = artifact.recover();
    assert_eq!(recovered.status(), DeploymentStreamStatus::Complete);
    let journal = recovered.into_journal().unwrap();
    assert_eq!(journal.episode_id(), EpisodeId::from_u128(60));
    assert_eq!(journal.generation(), RuntimeGenerationId::new(61).unwrap());
    assert_eq!(
        journal.history().receipts(),
        &[first, second, rollback, rollback_unload, active_unload]
    );
    assert_eq!(journal.history().snapshot(), manager.snapshot().unwrap());
    let activation = journal
        .history()
        .validate_active_interval(
            ModelId::from_u128(1),
            ModelRevision::new(1).unwrap(),
            time(32),
            time(39),
        )
        .unwrap();
    assert_eq!(activation.execution_id(), rollback.execution_id());
    assert!(registry.active_lease(resource().resource_id()).is_none());
}

#[test]
fn observed_full_deployment_lifecycle_survives_bounded_file_recording() {
    let (artifact, mut manager, mut registry, mut task) = setup::<8>();
    let mut clock = (1..=6).map(time);
    let first = manager
        .load_initial_observed(
            &mut registry,
            CorrelationId::new(1).unwrap(),
            ExecutionId::from_u128(1),
            4,
            descriptor(1),
            Backend,
            time(30),
            time(1000),
            || clock.next().unwrap(),
        )
        .unwrap();
    let mut clock = (7..=12).map(time);
    let second = manager
        .upgrade_observed(
            &mut registry,
            CorrelationId::new(2).unwrap(),
            ExecutionId::from_u128(2),
            4,
            descriptor(2),
            Backend,
            time(30),
            time(1000),
            || clock.next().unwrap(),
        )
        .unwrap();
    assert_eq!(first.completed_at(), time(6));
    assert_eq!(second.completed_at(), time(12));
    let mut clock = (13..=15).map(time);
    let third = manager
        .rollback_observed(
            &mut registry,
            CorrelationId::new(3).unwrap(),
            ExecutionId::from_u128(3),
            4,
            time(30),
            || clock.next().unwrap(),
        )
        .unwrap();
    let mut clock = (16..=18).map(time);
    let fourth = manager
        .unload_rollback_observed(
            &mut registry,
            CorrelationId::new(4).unwrap(),
            ExecutionId::from_u128(4),
            4,
            time(30),
            || clock.next().unwrap(),
        )
        .unwrap();
    let mut clock = (19..=21).map(time);
    let fifth = manager
        .unload_active_observed(
            &mut registry,
            CorrelationId::new(5).unwrap(),
            ExecutionId::from_u128(5),
            4,
            time(30),
            || clock.next().unwrap(),
        )
        .unwrap();
    assert_eq!(third.completed_at(), time(15));
    assert_eq!(fourth.completed_at(), time(18));
    assert_eq!(fifth.completed_at(), time(21));
    assert_eq!(manager.receipt_count(), 1);
    manager.finish_recording().unwrap();
    assert_eq!(collect(&mut task).unwrap(), 5);
    let journal = artifact.recover().into_journal().unwrap();
    assert_eq!(
        journal.history().receipts(),
        &[first, second, third, fourth, fifth]
    );
    assert_eq!(
        journal.history().snapshot(),
        ModelDeploymentSnapshot::default()
    );
    assert!(journal.history().pending_candidate_revision().is_none());
}

#[test]
fn recorder_exhaustion_does_not_misreport_successful_model_upgrade() {
    let (_artifact, mut manager, mut registry, mut task) = setup::<1>();
    load(&mut manager, &mut registry);
    let upgraded = upgrade(&mut manager, &mut registry);
    assert_eq!(upgraded.outcome(), ModelDeploymentOutcome::Committed);
    assert_eq!(
        manager.snapshot().unwrap().active(),
        Some(ModelRevision::new(2).unwrap())
    );
    assert_eq!(
        manager.recording_status(),
        ModelDeploymentRecordingStatus::Failed(ModelDeploymentRecordingError::Capacity)
    );
    assert!(collect(&mut task).is_err());
    assert_eq!(manager.receipts().next(), Some(&upgraded));
}

#[test]
fn selected_clock_recovery_records_original_identity_and_late_closed_owner() {
    let (artifact, mut manager, mut registry, mut task) = setup::<8>();
    let first = load(&mut manager, &mut registry);
    let mut clock = [time(10), time(11), time(0)].into_iter();
    assert!(
        manager
            .unload_active_observed(
                &mut registry,
                CorrelationId::new(20).unwrap(),
                ExecutionId::from_u128(21),
                4,
                time(12),
                || clock.next().unwrap(),
            )
            .is_err()
    );
    assert_eq!(manager.emitted_receipt_count(), 1);
    let late = manager
        .complete_selected_operation_observed(&mut registry, || time(13))
        .unwrap();
    assert_eq!(late.correlation_id(), CorrelationId::new(20).unwrap());
    assert_eq!(late.execution_id(), ExecutionId::from_u128(21));
    assert_eq!(late.started_at(), time(10));
    assert_eq!(late.completed_at(), time(13));
    assert_eq!(
        late.outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::OperationDeadlineExceeded)
    );
    assert_eq!(
        manager.active_lifecycle(),
        Some(ModelLifecycleState::Unloaded)
    );
    assert!(manager.finish_recording().is_err());
    let finalization = manager
        .unload_active_observed(
            &mut registry,
            CorrelationId::new(22).unwrap(),
            ExecutionId::from_u128(23),
            4,
            time(30),
            || time(14),
        )
        .unwrap();
    manager.finish_recording().unwrap();
    assert_eq!(collect(&mut task).unwrap(), 3);
    let journal = artifact.recover().into_journal().unwrap();
    assert_eq!(journal.history().receipts(), &[first, late, finalization]);
    assert_eq!(
        journal.history().snapshot(),
        ModelDeploymentSnapshot::default()
    );
}

#[test]
fn dropping_manager_aborts_an_unsealed_recording() {
    let (artifact, mut manager, mut registry, mut task) = setup::<8>();
    load(&mut manager, &mut registry);
    let deadline = Instant::now() + Duration::from_secs(5);
    while task.persisted_receipts() < 1 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(manager);
    assert!(collect(&mut task).is_err());
    let recovered = artifact.recover();
    assert_eq!(recovered.status(), DeploymentStreamStatus::Unfinished);
    assert!(recovered.into_journal().is_err());
}

#[test]
fn abandoned_worker_is_visible_without_another_receipt() {
    let (_artifact, manager, _registry, task) = setup::<8>();
    drop(task);
    assert_eq!(
        manager.recording_status(),
        ModelDeploymentRecordingStatus::Failed(ModelDeploymentRecordingError::Closed)
    );
}
