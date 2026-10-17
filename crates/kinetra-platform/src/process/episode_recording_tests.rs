use super::*;
use kinetra_core::*;
use kinetra_protocol::{EpisodeStreamRecovery, EpisodeStreamStatus};
use std::{
    sync::{Condvar, Mutex},
    time::Instant,
};

fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::monotonic(1).expect("clock"), n)
}
fn event(index: u64) -> ExecutionEvent {
    ExecutionEvent::new(
        EventId::from_u128(u128::from(index) + 1),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
        EventSequence::new(index),
        time(index + 1),
        if index == 0 {
            ExecutionEventPayload::WatchdogArmed {
                session_id: SessionId::from_u128(1),
                heartbeat_at: time(1),
                valid_until: time(9),
                armed_at: time(1),
            }
        } else {
            ExecutionEventPayload::VerificationCompleted {
                conclusion: VerificationConclusion::Verified,
                verified_at: time(index + 1),
            }
        },
    )
    .expect("event")
}
fn collect(task: &mut EpisodeRecordingTask) -> Result<u64, EpisodeRecordingError> {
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
type Gated = (EpisodeRecorder, EpisodeRecordingTask, Sink, Arc<Gate>);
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
        RuntimeId::new(1).unwrap(),
        RuntimeGenerationId::new(2).unwrap(),
        EpisodeId::from_u128(3),
        ExecutionId::from_u128(4),
    )
    .unwrap();
    gate.wait_entered();
    (producer, task, sink, gate)
}

#[test]
fn full_queue_aborts_without_waiting_for_storage() {
    let (mut producer, mut task, sink, gate) = gated::<8>(1);
    producer.try_record(&event(0), 1).unwrap();
    assert_eq!(
        producer.try_record(&event(1), 2),
        Err(EpisodeRecordingSubmitError::Full)
    );
    assert!(producer.is_failed());
    assert_eq!(task.status(), EpisodeRecordingStatus::Failed);
    assert_eq!(task.persisted_events(), 0);
    assert_eq!(producer.finish(1), Err(EpisodeRecordingSubmitError::Closed));
    gate.release();
    assert!(matches!(
        collect(&mut task),
        Err(EpisodeRecordingError::Aborted)
    ));
    let bytes = sink.0.lock().unwrap();
    assert_eq!(
        EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice())
            .unwrap()
            .status(),
        EpisodeStreamStatus::Unfinished
    );
}
#[test]
fn finish_drains_full_queue_and_proves_footer_only_after_worker_result() {
    let (mut producer, mut task, sink, gate) = gated::<8>(2);
    producer.try_record(&event(0), 1).unwrap();
    producer.try_record(&event(1), 2).unwrap();
    producer.finish(2).unwrap();
    assert!(matches!(task.try_join(), Ok(None)));
    gate.release();
    assert_eq!(collect(&mut task).unwrap(), 2);
    assert_eq!(task.status(), EpisodeRecordingStatus::Complete);
    assert_eq!(task.persisted_events(), 2);
    assert!(matches!(
        task.try_join(),
        Err(EpisodeRecordingError::AlreadyCollected)
    ));
    let bytes = sink.0.lock().unwrap();
    assert_eq!(
        EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice())
            .unwrap()
            .into_archive()
            .unwrap()
            .events(),
        &[event(0), event(1)]
    );
}
#[test]
fn drop_count_identity_capacity_and_bad_finish_never_seal() {
    for mode in 0..6 {
        let (mut producer, mut task, _, gate) = gated::<1>(2);
        producer.try_record(&event(0), 1).unwrap();
        match mode {
            0 => drop(producer),
            1 => {
                assert_eq!(
                    producer.try_record(&event(1), 3),
                    Err(EpisodeRecordingSubmitError::SourceCount)
                );
                drop(producer);
            }
            2 => {
                assert_eq!(
                    producer.try_record(&event(1), 2),
                    Err(EpisodeRecordingSubmitError::Capacity)
                );
                drop(producer);
            }
            3 => {
                assert_eq!(
                    producer.finish(2),
                    Err(EpisodeRecordingSubmitError::SourceCount)
                );
            }
            4 => {
                let alien = ExecutionEvent::new(
                    EventId::from_u128(2),
                    EpisodeId::from_u128(9),
                    ExecutionId::from_u128(4),
                    EventSequence::new(1),
                    time(2),
                    event(1).payload(),
                )
                .unwrap();
                assert_eq!(
                    producer.try_record(&alien, 2),
                    Err(EpisodeRecordingSubmitError::Identity)
                );
                drop(producer);
            }
            _ => {
                drop(task);
                assert_eq!(
                    producer.try_record(&event(1), 2),
                    Err(EpisodeRecordingSubmitError::Closed)
                );
                drop(producer);
                gate.release();
                continue;
            }
        }
        gate.release();
        assert!(matches!(
            collect(&mut task),
            Err(EpisodeRecordingError::Aborted)
        ));
    }
}
#[test]
fn sync_failure_at_each_boundary_and_panic_are_observable() {
    for fail_at in 0..5 {
        let sink = Sink(Arc::new(Mutex::new(Vec::new())));
        let mut calls = 0;
        let (mut producer, mut task) = spawn_with_sync::<_, _, 8>(
            sink.clone(),
            move || {
                calls += 1;
                assert!(fail_at != 0, "injected worker panic");
                if calls == fail_at {
                    Err(io::Error::other("injected sync failure"))
                } else {
                    Ok(())
                }
            },
            LaneCapacity::new(2).unwrap(),
            RuntimeId::new(1).unwrap(),
            RuntimeGenerationId::new(2).unwrap(),
            EpisodeId::from_u128(3),
            ExecutionId::from_u128(4),
        )
        .unwrap();
        let _ = producer.try_record(&event(0), 1);
        let _ = producer.try_record(&event(1), 2);
        let _ = producer.finish(2);
        let result = collect(&mut task);
        assert!(if fail_at == 0 {
            matches!(result, Err(EpisodeRecordingError::Panicked))
        } else {
            matches!(result, Err(EpisodeRecordingError::Io(_)))
        });
        assert_eq!(task.status(), EpisodeRecordingStatus::Failed);
        assert_eq!(
            task.persisted_events(),
            if fail_at < 3 { 0 } else { fail_at - 2 }
        );
        let bytes = sink.0.lock().unwrap();
        // Readable footer does not prove its synchronization succeeded.
        assert_eq!(
            EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice())
                .unwrap()
                .status(),
            if fail_at == 4 {
                EpisodeStreamStatus::Complete
            } else {
                EpisodeStreamStatus::Unfinished
            }
        );
    }
}
#[test]
fn final_push_and_abandonment_race_retains_every_event() {
    for _ in 0..100 {
        let sink = Sink(Arc::new(Mutex::new(Vec::new())));
        let (mut producer, mut task) = spawn_with_sync::<_, _, 8>(
            sink.clone(),
            || Ok(()),
            LaneCapacity::new(2).unwrap(),
            RuntimeId::new(1).unwrap(),
            RuntimeGenerationId::new(2).unwrap(),
            EpisodeId::from_u128(3),
            ExecutionId::from_u128(4),
        )
        .unwrap();
        producer.try_record(&event(0), 1).unwrap();
        producer.try_record(&event(1), 2).unwrap();
        producer.finish(2).unwrap();
        assert_eq!(collect(&mut task).unwrap(), 2);
        let bytes = sink.0.lock().unwrap();
        assert_eq!(
            EpisodeStreamRecovery::<8>::read_from(&mut bytes.as_slice())
                .unwrap()
                .events(),
            &[event(0), event(1)]
        );
    }
}
#[test]
fn incomplete_terminal_and_invalid_capacity_are_rejected() {
    let (mut producer, mut task, _, gate) = gated::<8>(1);
    producer.try_record(&event(0), 1).unwrap();
    producer.finish(1).unwrap();
    gate.release();
    assert!(matches!(
        collect(&mut task),
        Err(EpisodeRecordingError::Stream(_))
    ));
    let sink = Sink(Arc::new(Mutex::new(Vec::new())));
    assert!(matches!(
        spawn_with_sync::<_, _, 0>(
            sink.clone(),
            || Ok(()),
            LaneCapacity::new(1).unwrap(),
            RuntimeId::new(1).unwrap(),
            RuntimeGenerationId::new(2).unwrap(),
            EpisodeId::from_u128(3),
            ExecutionId::from_u128(4)
        ),
        Err(EpisodeRecordingError::Capacity)
    ));
    assert!(sink.0.lock().unwrap().is_empty());
}
