//! Bounded nonblocking episode handoff to a single file-writing thread.

use super::{LaneCapacity, LaneConsumer, LaneProducer, LanePushError, bounded_lane};
pub use kinetra_core::ExecutionEventRecordingError as EpisodeRecordingSubmitError;
use kinetra_core::{
    EpisodeId, ExecutionEvent, ExecutionEventSink, ExecutionId, RuntimeGenerationId, RuntimeId,
};
use kinetra_protocol::{EpisodeStreamError, EpisodeStreamWriter, MAX_EPISODE_ARCHIVE_EVENTS};
use std::{
    error::Error,
    fmt,
    fs::File,
    io::{self, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const POLL_INTERVAL: Duration = Duration::from_millis(1);

/// Progress of the file worker, not a physical execution or live model status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EpisodeRecordingStatus {
    /// Header creation/synchronization has not completed.
    Starting,
    /// Worker can receive events; queued events may not yet be durable.
    Recording,
    /// Footer and file synchronization completed successfully.
    Complete,
    /// Loss, abandonment, invalid evidence, I/O failure, or panic prevented completion.
    Failed,
}

struct Shared {
    abort: AtomicBool,
    finish: AtomicBool,
    expected: AtomicU64,
    persisted: AtomicU64,
    status: AtomicU8,
}

#[derive(Clone, Copy)]
struct PendingEvent {
    event: ExecutionEvent,
    count: u64,
}

/// Non-cloneable, single-owner event submission handle.
///
/// `try_record` performs one bounded queue push, with no file I/O, waiting,
/// retry, allocation, or worker wake-up syscall. Admission is not durability.
/// Loss latches abort: the segment can never be sealed after a rejected submit.
/// Dropping without explicit finish aborts; it never joins the worker.
pub struct EpisodeRecorder {
    producer: LaneProducer<PendingEvent>,
    shared: Arc<Shared>,
    submitted: u64,
    limit: u64,
    episode: EpisodeId,
    execution: ExecutionId,
}

impl fmt::Debug for EpisodeRecorder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EpisodeRecorder")
            .field("submitted", &self.submitted)
            .field("limit", &self.limit)
            .finish_non_exhaustive()
    }
}
impl ExecutionEventSink for EpisodeRecorder {
    fn episode_id(&self) -> EpisodeId {
        self.episode
    }
    fn execution_id(&self) -> ExecutionId {
        self.execution
    }
    fn is_failed(&self) -> bool {
        self.shared.abort.load(Ordering::Acquire)
    }
    fn try_record(
        &mut self,
        event: &ExecutionEvent,
        source_count: u64,
    ) -> Result<(), EpisodeRecordingSubmitError> {
        Self::try_record(self, event, source_count)
    }
    fn finish(self: Box<Self>, source_count: u64) -> Result<(), EpisodeRecordingSubmitError> {
        (*self).finish(source_count)
    }
}

impl EpisodeRecorder {
    /// Attempts to hand off the next source-produced event exactly once.
    ///
    /// # Errors
    /// Rejects source-count gaps, segment capacity, full queue, or failed worker.
    /// The caller retains its event and must not claim complete recording.
    pub fn try_record(
        &mut self,
        event: &ExecutionEvent,
        source_count: u64,
    ) -> Result<(), EpisodeRecordingSubmitError> {
        let result = if self.shared.abort.load(Ordering::Acquire) {
            Err(EpisodeRecordingSubmitError::Closed)
        } else if event.episode_id() != self.episode || event.execution_id() != self.execution {
            Err(EpisodeRecordingSubmitError::Identity)
        } else if source_count != self.submitted + 1 || event.sequence().get() != self.submitted {
            Err(EpisodeRecordingSubmitError::SourceCount)
        } else if self.submitted == self.limit {
            Err(EpisodeRecordingSubmitError::Capacity)
        } else {
            self.producer
                .push(PendingEvent {
                    event: *event,
                    count: source_count,
                })
                .map_err(|error| match error {
                    LanePushError::Full(_) => EpisodeRecordingSubmitError::Full,
                    LanePushError::Abandoned(_) => EpisodeRecordingSubmitError::Closed,
                })
        };
        if result.is_ok() {
            self.submitted = source_count;
        } else {
            self.shared.abort.store(true, Ordering::Release);
        }
        result
    }

    /// Closes admission and requests a seal after every queued event is persisted.
    ///
    /// This consumes the producer and returns immediately; only the separate
    /// task's successful result proves completion. No footer competes for queue
    /// capacity. The count must be the source recorder's current cumulative count.
    ///
    /// # Errors
    /// Rejects prior loss, zero events, or a mismatching final source count.
    pub fn finish(self, source_count: u64) -> Result<(), EpisodeRecordingSubmitError> {
        if self.shared.abort.load(Ordering::Acquire) {
            return Err(EpisodeRecordingSubmitError::Closed);
        }
        if source_count == 0 || source_count != self.submitted {
            return Err(EpisodeRecordingSubmitError::SourceCount);
        }
        self.shared.expected.store(source_count, Ordering::Relaxed);
        self.shared.finish.store(true, Ordering::Release);
        Ok(())
    }
}
impl Drop for EpisodeRecorder {
    fn drop(&mut self) {
        if !self.shared.finish.load(Ordering::Acquire) {
            self.shared.abort.store(true, Ordering::Release);
        }
    }
}

/// Owner of a background worker's bounded progress and eventual result.
///
/// Poll and collect outside actuator control. Dropping requests abort and detaches
/// without waiting: ordinary blocking file I/O cannot be forcibly cancelled by
/// Rust threads. A blocked sink can retain one bounded worker until I/O returns.
pub struct EpisodeRecordingTask {
    worker: Option<JoinHandle<Result<u64, EpisodeRecordingError>>>,
    shared: Arc<Shared>,
}
impl EpisodeRecordingTask {
    /// Returns the latest worker status; local submission loss is immediately failed.
    #[must_use]
    pub fn status(&self) -> EpisodeRecordingStatus {
        if self.shared.abort.load(Ordering::Acquire) {
            return EpisodeRecordingStatus::Failed;
        }
        match self.shared.status.load(Ordering::Acquire) {
            0 => EpisodeRecordingStatus::Starting,
            1 => EpisodeRecordingStatus::Recording,
            2 => EpisodeRecordingStatus::Complete,
            _ => EpisodeRecordingStatus::Failed,
        }
    }
    /// Returns the last cumulative event count acknowledged by file synchronization.
    ///
    /// This lower bound can lag a write in progress and does not prove a footer.
    #[must_use]
    pub fn persisted_events(&self) -> u64 {
        self.shared.persisted.load(Ordering::Acquire)
    }

    /// Collects a terminated worker without waiting for a running worker's I/O.
    ///
    /// Returns `Ok(None)` while running; `Ok(Some(count))` proves a synchronized
    /// footer. A result is consumed once. Keep this task to observe final failures.
    ///
    /// # Errors
    /// Returns the worker failure or `AlreadyCollected` after prior collection.
    pub fn try_join(&mut self) -> Result<Option<u64>, EpisodeRecordingError> {
        let worker = self
            .worker
            .as_ref()
            .ok_or(EpisodeRecordingError::AlreadyCollected)?;
        if !worker.is_finished() {
            return Ok(None);
        }
        let worker = self
            .worker
            .take()
            .ok_or(EpisodeRecordingError::AlreadyCollected)?;
        worker
            .join()
            .map_err(|_| EpisodeRecordingError::Panicked)?
            .map(Some)
    }
}
impl Drop for EpisodeRecordingTask {
    fn drop(&mut self) {
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
        {
            self.shared.abort.store(true, Ordering::Release);
        }
    }
}

/// Starts one bounded recorder on an already-created, empty file.
///
/// Call during non-control setup with `create_new(true)`. File cloning and thread
/// creation happen here; header/event/footer I/O and `sync_all` happen only on
/// the worker. The cloned descriptor is private and used solely for synchronization;
/// the worker remains the single writer. No runtime or actuator handle is accepted.
///
/// # Errors
/// Rejects invalid history capacity, descriptor cloning, or thread creation.
/// Header errors are asynchronous and appear in the task result.
pub fn spawn_episode_recorder<const CAPACITY: usize>(
    file: File,
    queue: LaneCapacity,
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    episode: EpisodeId,
    execution: ExecutionId,
) -> Result<(EpisodeRecorder, EpisodeRecordingTask), EpisodeRecordingError> {
    let sync_file = file.try_clone().map_err(EpisodeRecordingError::Io)?;
    spawn_with_sync::<_, _, CAPACITY>(
        file,
        move || sync_file.sync_all(),
        queue,
        runtime,
        generation,
        episode,
        execution,
    )
}

fn spawn_with_sync<
    W: Write + Send + 'static,
    S: FnMut() -> io::Result<()> + Send + 'static,
    const C: usize,
>(
    sink: W,
    mut sync: S,
    queue: LaneCapacity,
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    episode: EpisodeId,
    execution: ExecutionId,
) -> Result<(EpisodeRecorder, EpisodeRecordingTask), EpisodeRecordingError> {
    if C == 0 || C > MAX_EPISODE_ARCHIVE_EVENTS {
        return Err(EpisodeRecordingError::Capacity);
    }
    let (producer, consumer) = bounded_lane(queue);
    let shared = Arc::new(Shared {
        abort: AtomicBool::new(false),
        finish: AtomicBool::new(false),
        expected: AtomicU64::new(0),
        persisted: AtomicU64::new(0),
        status: AtomicU8::new(0),
    });
    let worker_shared = Arc::clone(&shared);
    let worker = thread::Builder::new()
        .name("kinetra-episode-recorder".into())
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let writer =
                    EpisodeStreamWriter::<_, C>::new(sink, runtime, generation, episode, execution)
                        .map_err(EpisodeRecordingError::Stream)?;
                sync().map_err(EpisodeRecordingError::Io)?;
                worker_shared.status.store(1, Ordering::Release);
                record_loop(writer, &mut sync, consumer, &worker_shared)
            }))
            .unwrap_or(Err(EpisodeRecordingError::Panicked));
            if result.is_err() {
                worker_shared.abort.store(true, Ordering::Release);
            }
            worker_shared
                .status
                .store(if result.is_ok() { 2 } else { 3 }, Ordering::Release);
            result
        })
        .map_err(EpisodeRecordingError::Io)?;
    Ok((
        EpisodeRecorder {
            producer,
            shared: Arc::clone(&shared),
            submitted: 0,
            limit: C as u64,
            episode,
            execution,
        },
        EpisodeRecordingTask {
            worker: Some(worker),
            shared,
        },
    ))
}

fn record_loop<W: Write, const C: usize>(
    mut writer: EpisodeStreamWriter<W, C>,
    sync: &mut impl FnMut() -> io::Result<()>,
    mut consumer: LaneConsumer<PendingEvent>,
    shared: &Shared,
) -> Result<u64, EpisodeRecordingError> {
    loop {
        if shared.abort.load(Ordering::Acquire) {
            return Err(EpisodeRecordingError::Aborted);
        }
        let mut next = consumer.pop();
        if next.is_none() && consumer.is_abandoned() {
            // Recheck after observing producer abandonment: its final push may
            // have occurred between the first empty pop and the abandonment load.
            next = consumer.pop();
            if next.is_none() {
                if !shared.finish.load(Ordering::Acquire) {
                    return Err(EpisodeRecordingError::Aborted);
                }
                let count = shared.expected.load(Ordering::Relaxed);
                writer
                    .finish(count)
                    .map_err(EpisodeRecordingError::Stream)?;
                sync().map_err(EpisodeRecordingError::Io)?;
                return Ok(count);
            }
        }
        if let Some(pending) = next {
            writer
                .append(&pending.event, pending.count)
                .map_err(EpisodeRecordingError::Stream)?;
            sync().map_err(EpisodeRecordingError::Io)?;
            shared.persisted.store(pending.count, Ordering::Release);
        } else {
            thread::sleep(POLL_INTERVAL);
        }
    }
}

/// Background recording setup or final completion failed.
#[derive(Debug)]
pub enum EpisodeRecordingError {
    /// Configured history capacity is zero or exceeds the protocol maximum.
    Capacity,
    /// Stream evidence, bounds, or encoding/I/O failed.
    Stream(EpisodeStreamError),
    /// File synchronization, descriptor cloning, or thread creation failed.
    Io(io::Error),
    /// Receipt loss or owner abandonment prohibits sealing.
    Aborted,
    /// Worker panicked; its stream and durability must not be assumed complete.
    Panicked,
    /// The completion result was already taken.
    AlreadyCollected,
}
impl fmt::Display for EpisodeRecordingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "episode recording failed: {self:?}")
    }
}
impl Error for EpisodeRecordingError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Stream(error) => Some(error),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "episode_recording_tests.rs"]
mod tests;
