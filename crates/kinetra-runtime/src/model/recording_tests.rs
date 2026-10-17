use super::*;
use kinetra_core::{
    ModelDeploymentReceipt, ModelDeploymentReceiptSink,
    ModelDeploymentRecordingError as SubmitError, ModelDeploymentRecordingStatus as Status,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
struct Observed {
    receipts: [Option<ModelDeploymentReceipt>; 8],
    count: usize,
    final_count: Option<u64>,
}
struct Sink {
    observed: Arc<Mutex<Observed>>,
    failed: Arc<AtomicBool>,
    fail_at: Option<u64>,
    model: ModelId,
    resource: ModelResourceRequirement,
}
// Test-only instrumentation; the production adapter uses the bounded SPSC lane.
impl ModelDeploymentReceiptSink for Sink {
    fn model_id(&self) -> ModelId {
        self.model
    }
    fn operation_resource(&self) -> ModelResourceRequirement {
        self.resource
    }
    fn is_failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }
    fn try_record(
        &mut self,
        receipt: &ModelDeploymentReceipt,
        count: u64,
    ) -> Result<(), SubmitError> {
        if self.is_failed() {
            return Err(SubmitError::Closed);
        }
        if self.fail_at == Some(count) {
            self.failed.store(true, Ordering::Release);
            return Err(SubmitError::Full);
        }
        let mut seen = self.observed.lock().unwrap();
        assert_eq!(count, seen.count as u64 + 1);
        let index = seen.count;
        seen.receipts[index] = Some(*receipt);
        seen.count += 1;
        Ok(())
    }
    fn finish(self: Box<Self>, count: u64) -> Result<(), SubmitError> {
        if self.is_failed() {
            return Err(SubmitError::Closed);
        }
        if count == 0 {
            return Err(SubmitError::SourceCount);
        }
        self.observed.lock().unwrap().final_count = Some(count);
        Ok(())
    }
}
fn sink() -> Sink {
    Sink {
        observed: Arc::new(Mutex::new(Observed::default())),
        failed: Arc::new(AtomicBool::new(false)),
        fail_at: None,
        model: ModelId::from_u128(1),
        resource: deployment_requirement(),
    }
}
type Manager = ModelDeploymentManager<FakeBackend, 1, 1>;
fn recorded(sink: Sink) -> Manager {
    Manager::new_recorded(
        ModelId::from_u128(1),
        deployment_requirement(),
        Box::new(sink),
    )
    .unwrap()
}
fn load(
    manager: &mut Manager,
    registry: &mut crate::ResourceRegistry<1>,
    id: u64,
) -> Result<ModelDeploymentReceipt, ModelDeploymentManagerError> {
    manager.load_initial(
        registry,
        correlation(u128::from(id)),
        ExecutionId::from_u128(u128::from(id)),
        4,
        descriptor(),
        FakeBackend::new(FakeOutcome::OnTime),
        deployment_timing(id * 10),
    )
}
fn unload(manager: &mut Manager, registry: &mut crate::ResourceRegistry<1>, id: u64) {
    manager
        .unload_active(
            registry,
            correlation(u128::from(id)),
            ExecutionId::from_u128(u128::from(id)),
            4,
            ModelUnloadTiming::new(time(id * 10), time(id * 10 + 1)).unwrap(),
        )
        .unwrap();
}

#[test]
fn automatic_handoff_captures_success_and_rejection_before_ring_overwrite() {
    let sink = sink();
    let observed = Arc::clone(&sink.observed);
    let mut manager = recorded(sink);
    let mut registry = deployment_registry();
    assert_eq!(manager.recording_status(), Status::Recording);
    let first = load(&mut manager, &mut registry, 1).unwrap();
    let rejected = load(&mut manager, &mut registry, 2).unwrap();
    assert_eq!(first.outcome(), ModelDeploymentOutcome::Committed);
    assert!(matches!(
        rejected.outcome(),
        ModelDeploymentOutcome::Rejected(_)
    ));
    assert_eq!(
        manager.finish_recording(),
        Err(ModelDeploymentManagerError::RecordingModelsPresent)
    );
    assert_eq!(manager.recording_status(), Status::Recording);
    unload(&mut manager, &mut registry, 3);
    manager.finish_recording().unwrap();
    assert_eq!(manager.recording_status(), Status::FinishRequested);
    let seen = observed.lock().unwrap();
    assert_eq!(seen.count, 3);
    assert_eq!(seen.final_count, Some(3));
    assert_eq!(seen.receipts[0], Some(first));
    assert_eq!(seen.receipts[1], Some(rejected));
    assert_eq!(manager.receipt_count(), 1);
    assert_eq!(manager.emitted_receipt_count(), 3);
    assert_eq!(
        load(&mut manager, &mut registry, 4),
        Err(ModelDeploymentManagerError::Recording(SubmitError::Closed))
    );
    assert_eq!(manager.emitted_receipt_count(), 3);
    assert_eq!(
        manager.finish_recording(),
        Err(ModelDeploymentManagerError::Recording(SubmitError::Closed))
    );
}

#[test]
fn handoff_failure_does_not_rewrite_commit_or_block_cleanup_and_never_seals() {
    let mut sink = sink();
    sink.fail_at = Some(1);
    let observed = Arc::clone(&sink.observed);
    let mut manager = recorded(sink);
    let mut registry = deployment_registry();
    let committed = load(&mut manager, &mut registry, 1).unwrap();
    assert_eq!(committed.outcome(), ModelDeploymentOutcome::Committed);
    assert!(manager.active_descriptor().is_some());
    assert_eq!(
        manager.recording_status(),
        Status::Failed(SubmitError::Full)
    );
    unload(&mut manager, &mut registry, 2);
    assert_eq!(manager.emitted_receipt_count(), 2);
    assert_eq!(
        manager.finish_recording(),
        Err(ModelDeploymentManagerError::Recording(SubmitError::Full))
    );
    assert_eq!(
        load(&mut manager, &mut registry, 3),
        Err(ModelDeploymentManagerError::Recording(SubmitError::Closed))
    );
    assert_eq!(observed.lock().unwrap().final_count, None);
}

#[test]
fn asynchronous_failure_is_visible_without_another_model_operation() {
    let sink = sink();
    let failed = Arc::clone(&sink.failed);
    let mut manager = recorded(sink);
    failed.store(true, Ordering::Release);
    assert_eq!(
        manager.recording_status(),
        Status::Failed(SubmitError::Closed)
    );
    assert_eq!(
        manager.finish_recording(),
        Err(ModelDeploymentManagerError::Recording(SubmitError::Closed))
    );
    assert_eq!(
        manager.recording_status(),
        Status::Failed(SubmitError::Closed)
    );
}

#[test]
fn recording_binding_rejects_wrong_model_or_coordinator_before_any_operations() {
    for wrong_model in [true, false] {
        let mut sink = sink();
        if wrong_model {
            sink.model = ModelId::from_u128(900);
        } else {
            sink.resource = ModelResourceRequirement::new(
                ResourceId::from_u128(900),
                ResourceGeneration::new(1).unwrap(),
                ResourceCapacity::new(1).unwrap(),
            );
        }
        assert!(matches!(
            Manager::new_recorded(
                ModelId::from_u128(1),
                deployment_requirement(),
                Box::new(sink)
            ),
            Err(ModelDeploymentManagerError::RecordingIdentity)
        ));
    }
}

#[test]
fn unconfigured_manager_remains_usable_and_empty_recording_cannot_seal() {
    let mut plain = Manager::new(ModelId::from_u128(1), deployment_requirement()).unwrap();
    assert_eq!(plain.recording_status(), Status::Disabled);
    assert!(plain.finish_recording().is_err());
    load(&mut plain, &mut deployment_registry(), 1).unwrap();
    let mut empty = recorded(sink());
    assert_eq!(
        empty.finish_recording(),
        Err(ModelDeploymentManagerError::Recording(
            SubmitError::SourceCount
        ))
    );
    assert_eq!(
        empty.recording_status(),
        Status::Failed(SubmitError::SourceCount)
    );
    assert!(load(&mut empty, &mut deployment_registry(), 1).is_err());
}

#[test]
fn invalid_operation_evidence_does_not_emit_or_submit_a_receipt() {
    let sink = sink();
    let observed = Arc::clone(&sink.observed);
    let mut manager = recorded(sink);
    let mut registry = deployment_registry();
    load(&mut manager, &mut registry, 2).unwrap();
    assert!(load(&mut manager, &mut registry, 1).is_err());
    assert_eq!(manager.emitted_receipt_count(), 1);
    assert_eq!(observed.lock().unwrap().count, 1);
}
