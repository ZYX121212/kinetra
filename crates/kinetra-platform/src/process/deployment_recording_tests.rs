use super::*;
use kinetra_core::*;
use kinetra_protocol::{DeploymentStreamRecovery, DeploymentStreamStatus};
use std::{
    sync::{Condvar, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

fn resource() -> ModelResourceRequirement {
    ModelResourceRequirement::new(
        ResourceId::from_u128(1),
        ResourceGeneration::new(1).unwrap(),
        ResourceCapacity::new(1).unwrap(),
    )
}
fn receipt(n: u64) -> ModelDeploymentReceipt {
    let time = |value| Timestamp::from_nanos(ClockDomain::monotonic(1).unwrap(), value);
    ModelDeploymentReceipt::new(
        CorrelationId::new(u128::from(n)).unwrap(),
        ExecutionId::from_u128(u128::from(n)),
        ModelId::from_u128(2),
        ModelDeploymentAction::InitialLoad {
            target: ModelRevision::new(1).unwrap(),
        },
        ModelDeploymentSnapshot::default(),
        ModelDeploymentSnapshot::default(),
        time(n * 10),
        time(n * 10 + 1),
        None,
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::ResourceUnavailable),
    )
    .unwrap()
}
fn collect(task: &mut DeploymentRecordingTask) -> Result<u64, DeploymentRecordingError> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(count) = task.try_join()? {
            return Ok(count);
        }
        assert!(Instant::now() < until, "recording worker did not terminate");
        thread::sleep(Duration::from_millis(1));
    }
}

#[derive(Clone)]
struct Sink(Arc<Mutex<Vec<u8>>>);
impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

// Gate the header synchronization, not the producer. This makes saturation
// deterministic without a timing-based guess about whether the worker is slow.
#[derive(Default)]
struct Gate {
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}
impl Gate {
    fn block(&self) {
        let mut state = self.state.lock().unwrap();
        state.0 = true;
        self.changed.notify_all();
        let result = self
            .changed
            .wait_timeout_while(state, Duration::from_secs(5), |s| !s.1)
            .unwrap();
        assert!(result.0.1, "test did not release storage gate");
    }
    fn wait_entered(&self) {
        let state = self.state.lock().unwrap();
        let result = self
            .changed
            .wait_timeout_while(state, Duration::from_secs(5), |s| !s.0)
            .unwrap();
        assert!(result.0.0, "worker did not enter synchronization");
    }
    fn release(&self) {
        self.state.lock().unwrap().1 = true;
        self.changed.notify_all();
    }
}
type Gated = (DeploymentRecorder, DeploymentRecordingTask, Sink, Arc<Gate>);
fn gated<const C: usize>(queue: usize) -> Gated {
    let sink = Sink(Arc::new(Mutex::new(Vec::new())));
    let gate = Arc::new(Gate::default());
    let worker_gate = Arc::clone(&gate);
    let mut first = true;
    let (producer, task) = spawn_with_sync::<_, _, C>(
        sink.clone(),
        move || {
            if first {
                first = false;
                worker_gate.block();
            }
            Ok(())
        },
        LaneCapacity::new(queue).unwrap(),
        EpisodeId::from_u128(3),
        RuntimeGenerationId::new(4).unwrap(),
        ModelId::from_u128(2),
        resource(),
    )
    .unwrap();
    gate.wait_entered();
    (producer, task, sink, gate)
}

#[test]
fn full_queue_never_blocks_overwrites_or_seals_after_loss() {
    let (mut producer, mut task, sink, gate) = gated::<8>(1);
    producer.try_record(&receipt(1), 1).unwrap();
    assert_eq!(task.persisted_receipts(), 0);
    assert_eq!(
        producer.try_record(&receipt(2), 2),
        Err(DeploymentRecordingSubmitError::Full)
    );
    assert_eq!(task.status(), DeploymentRecordingStatus::Failed);
    assert_eq!(
        producer.try_record(&receipt(3), 3),
        Err(DeploymentRecordingSubmitError::Closed)
    );
    assert!(producer.finish(1).is_err());
    gate.release();
    assert!(matches!(
        collect(&mut task),
        Err(DeploymentRecordingError::Aborted)
    ));
    let bytes = sink.0.lock().unwrap();
    let recovered = DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice()).unwrap();
    assert_eq!(recovered.status(), DeploymentStreamStatus::Unfinished);
    assert!(recovered.into_journal().is_err());
}

#[test]
fn finish_does_not_need_a_queue_slot_and_drains_all_admitted_receipts() {
    let (mut producer, mut task, sink, gate) = gated::<8>(2);
    producer.try_record(&receipt(1), 1).unwrap();
    producer.try_record(&receipt(2), 2).unwrap();
    producer.finish(2).unwrap();
    assert!(matches!(task.try_join(), Ok(None)));
    gate.release();
    assert_eq!(collect(&mut task).unwrap(), 2);
    assert_eq!(task.persisted_receipts(), 2);
    assert_eq!(task.status(), DeploymentRecordingStatus::Complete);
    assert!(matches!(
        task.try_join(),
        Err(DeploymentRecordingError::AlreadyCollected)
    ));
    let bytes = sink.0.lock().unwrap();
    assert_eq!(
        DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice())
            .unwrap()
            .into_journal()
            .unwrap()
            .history()
            .receipts(),
        &[receipt(1), receipt(2)]
    );
}

#[test]
fn producer_drop_count_gap_capacity_and_bad_finish_all_abandon_the_segment() {
    for mode in 0..4 {
        let (mut producer, mut task, sink, gate) = gated::<1>(2);
        producer.try_record(&receipt(1), 1).unwrap();
        match mode {
            0 => drop(producer),
            1 => {
                assert_eq!(
                    producer.try_record(&receipt(2), 3),
                    Err(DeploymentRecordingSubmitError::SourceCount)
                );
                drop(producer);
            }
            2 => {
                assert_eq!(
                    producer.try_record(&receipt(2), 2),
                    Err(DeploymentRecordingSubmitError::Capacity)
                );
                drop(producer);
            }
            _ => {
                assert_eq!(
                    producer.finish(2),
                    Err(DeploymentRecordingSubmitError::SourceCount)
                );
            }
        }
        gate.release();
        assert!(matches!(
            collect(&mut task),
            Err(DeploymentRecordingError::Aborted)
        ));
        let bytes = sink.0.lock().unwrap();
        assert_eq!(
            DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice())
                .unwrap()
                .status(),
            DeploymentStreamStatus::Unfinished
        );
    }
}

#[test]
fn dropping_task_requests_abort_without_waiting_for_blocked_storage() {
    let (mut producer, task, _, gate) = gated::<8>(1);
    drop(task);
    assert_eq!(
        producer.try_record(&receipt(1), 1),
        Err(DeploymentRecordingSubmitError::Closed)
    );
    drop(producer);
    gate.release();
}

#[test]
fn sync_failure_and_panic_are_observable_and_cannot_acknowledge_receipts() {
    for panic in [false, true] {
        let sink = Sink(Arc::new(Mutex::new(Vec::new())));
        let (mut producer, mut task) = spawn_with_sync::<_, _, 8>(
            sink,
            move || {
                assert!(!panic, "injected worker failure");
                Err(io::Error::other("injected synchronization failure"))
            },
            LaneCapacity::new(1).unwrap(),
            EpisodeId::from_u128(3),
            RuntimeGenerationId::new(4).unwrap(),
            ModelId::from_u128(2),
            resource(),
        )
        .unwrap();
        let error = collect(&mut task).unwrap_err();
        assert!(if panic {
            matches!(error, DeploymentRecordingError::Panicked)
        } else {
            matches!(error, DeploymentRecordingError::Io(_))
        });
        assert_eq!(task.status(), DeploymentRecordingStatus::Failed);
        assert_eq!(task.persisted_receipts(), 0);
        assert_eq!(
            producer.try_record(&receipt(1), 1),
            Err(DeploymentRecordingSubmitError::Closed)
        );
    }
}

#[test]
fn final_push_and_abandonment_race_never_omit_the_last_receipt() {
    for _ in 0..100 {
        let sink = Sink(Arc::new(Mutex::new(Vec::new())));
        let (mut producer, mut task) = spawn_with_sync::<_, _, 1>(
            sink.clone(),
            || Ok(()),
            LaneCapacity::new(1).unwrap(),
            EpisodeId::from_u128(3),
            RuntimeGenerationId::new(4).unwrap(),
            ModelId::from_u128(2),
            resource(),
        )
        .unwrap();
        producer.try_record(&receipt(1), 1).unwrap();
        producer.finish(1).unwrap();
        assert_eq!(collect(&mut task).unwrap(), 1);
        let bytes = sink.0.lock().unwrap();
        assert_eq!(
            DeploymentStreamRecovery::<1>::read_from(&mut bytes.as_slice())
                .unwrap()
                .into_journal()
                .unwrap()
                .history()
                .receipts(),
            &[receipt(1)]
        );
    }
}

#[test]
fn real_file_worker_syncs_and_reopens_a_complete_stream() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "kinetra-background-{}-{nonce}.pb",
        std::process::id()
    ));
    let file = File::options()
        .create_new(true)
        .write(true)
        .open(&path)
        .unwrap();
    let (mut producer, mut task) = spawn_deployment_recorder::<8>(
        file,
        LaneCapacity::new(2).unwrap(),
        EpisodeId::from_u128(3),
        RuntimeGenerationId::new(4).unwrap(),
        ModelId::from_u128(2),
        resource(),
    )
    .unwrap();
    producer.try_record(&receipt(1), 1).unwrap();
    producer.try_record(&receipt(2), 2).unwrap();
    producer.finish(2).unwrap();
    assert_eq!(collect(&mut task).unwrap(), 2);
    let journal = DeploymentStreamRecovery::<8>::read_from(&mut File::open(&path).unwrap())
        .unwrap()
        .into_journal()
        .unwrap();
    assert_eq!(journal.history().receipts(), &[receipt(1), receipt(2)]);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn receipt_and_footer_sync_failures_never_report_successful_completion() {
    for fail_at in [2, 3] {
        let sink = Sink(Arc::new(Mutex::new(Vec::new())));
        let mut calls = 0;
        let (mut producer, mut task) = spawn_with_sync::<_, _, 8>(
            sink.clone(),
            move || {
                calls += 1;
                if calls == fail_at {
                    Err(io::Error::other("checkpoint failure"))
                } else {
                    Ok(())
                }
            },
            LaneCapacity::new(1).unwrap(),
            EpisodeId::from_u128(3),
            RuntimeGenerationId::new(4).unwrap(),
            ModelId::from_u128(2),
            resource(),
        )
        .unwrap();
        producer.try_record(&receipt(1), 1).unwrap();
        let finish = producer.finish(1);
        if fail_at == 3 {
            finish.unwrap();
        }
        assert!(matches!(
            collect(&mut task),
            Err(DeploymentRecordingError::Io(_))
        ));
        assert_eq!(task.status(), DeploymentRecordingStatus::Failed);
        assert_eq!(task.persisted_receipts(), u64::from(fail_at != 2));
        let bytes = sink.0.lock().unwrap();
        let recovered = DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice()).unwrap();
        // A footer can be present in readable bytes even when its final fsync
        // failed. Structural recovery is not proof of the writer's durability ACK.
        assert_eq!(
            recovered.status(),
            if fail_at == 2 {
                DeploymentStreamStatus::Unfinished
            } else {
                DeploymentStreamStatus::Complete
            }
        );
    }
}

#[test]
fn invalid_queued_evidence_fails_asynchronously_without_a_footer() {
    let (mut producer, mut task, sink, gate) = gated::<8>(2);
    producer.try_record(&receipt(1), 1).unwrap();
    producer.try_record(&receipt(1), 2).unwrap();
    producer.finish(2).unwrap();
    gate.release();
    assert!(matches!(
        collect(&mut task),
        Err(DeploymentRecordingError::Stream(_))
    ));
    assert_eq!(task.persisted_receipts(), 1);
    let bytes = sink.0.lock().unwrap();
    assert_eq!(
        DeploymentStreamRecovery::<8>::read_from(&mut bytes.as_slice())
            .unwrap()
            .status(),
        DeploymentStreamStatus::Unfinished
    );
}

#[test]
fn invalid_capacity_rejects_before_header_io() {
    let sink = Sink(Arc::new(Mutex::new(Vec::new())));
    let result = spawn_with_sync::<_, _, 0>(
        sink.clone(),
        || Ok(()),
        LaneCapacity::new(1).unwrap(),
        EpisodeId::from_u128(3),
        RuntimeGenerationId::new(4).unwrap(),
        ModelId::from_u128(2),
        resource(),
    );
    assert!(matches!(result, Err(DeploymentRecordingError::Capacity)));
    assert!(sink.0.lock().unwrap().is_empty());
}
