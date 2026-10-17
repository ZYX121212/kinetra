//! Bounded nonblocking visual requests; native state remains on its model thread.
use super::{
    BootstrapError, Configuration, STARTUP_TIMEOUT, VisionSession,
    recording::{VisionHandoff, VisionJournal, VisionResponse},
    start_on_model_thread,
};
use kinetra_core::{
    BoundModelStateInput, ClockId, ModelResourceLeaseSet, ModelStateInput, ModelStateInputError,
};
use kinetra_onnx::{OnnxVisionPayload, OnnxVisionReader};
use kinetra_platform::process::{
    ExchangeError, SingleFlightClient, SingleFlightWorker, single_flight,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Fixed metadata only: no RGB, tensor, probability map or native handle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct VisionRequest {
    envelope: ModelStateInput<2>,
    payload: OnnxVisionPayload,
    leases: ModelResourceLeaseSet,
}
impl VisionRequest {
    pub(super) fn bound(
        self,
    ) -> Result<BoundModelStateInput<OnnxVisionPayload, 2>, ModelStateInputError> {
        BoundModelStateInput::new(self.envelope, self.payload)
    }
    pub(super) fn attempt(
        self,
        configured: &kinetra_protocol::VisualReplayTrustData,
        attempted_at: kinetra_core::Timestamp,
    ) -> Result<kinetra_protocol::VisualAttemptSpec, super::BootstrapError> {
        Ok(kinetra_protocol::VisualAttemptSpec {
            configured: *configured,
            request: kinetra_core::ModelStateTransportInput::from_input(self.envelope)
                .map_err(super::BootstrapError::contract)?,
            preparation: self.payload.preparation(),
            requested_calibration: self.payload.calibration(),
            fields: [
                self.payload.roles().image_field(),
                self.payload.roles().calibration_field(),
            ],
            leases: self.leases,
            attempted_at,
            captured_at: None,
            native_completed_at: None,
            output_digest: None,
            outcome: kinetra_protocol::VisualAttemptOutcome::Pending,
            diagnostic: String::new(),
        })
    }
    pub(super) fn metadata(
        self,
    ) -> Result<kinetra_core::ModelStateTransportInput, kinetra_core::ModelStateTransportInputError>
    {
        kinetra_core::ModelStateTransportInput::from_input(self.envelope)
    }
    pub(super) fn envelope_id(self) -> kinetra_core::InferenceId {
        self.envelope.inference_id()
    }
    pub(super) const fn leases(self) -> ModelResourceLeaseSet {
        self.leases
    }
}
impl
    From<(
        &BoundModelStateInput<OnnxVisionPayload, 2>,
        ModelResourceLeaseSet,
    )> for VisionRequest
{
    fn from(
        (input, leases): (
            &BoundModelStateInput<OnnxVisionPayload, 2>,
            ModelResourceLeaseSet,
        ),
    ) -> Self {
        Self {
            envelope: input.input(),
            payload: *input.payload(),
            leases,
        }
    }
}
#[path = "vision_file.rs"]
pub(super) mod file;

pub(super) type VisionClient = SingleFlightClient<VisionRequest, VisionResponse>;
type VisionWorker = SingleFlightWorker<VisionRequest, VisionResponse>;

/// Application lifetime owner; neither this owner nor its client receives Session.
pub(super) struct VisionTask {
    client: Option<VisionClient>,
    cancelled: Arc<AtomicBool>,
    thread: JoinHandle<Result<VisionJournal, BootstrapError>>,
}
impl VisionTask {
    pub(super) fn start<R: OnnxVisionReader + Send + 'static>(
        config: Configuration,
        reader: R,
        origin: Instant,
        clock: ClockId,
    ) -> Result<Self, BootstrapError> {
        Self::start_prepared(config, reader, origin, clock, |_| Ok(())).map(|(task, ())| task)
    }

    /// Initializes owned input after native validation, on the same model thread.
    /// Only fixed preparation metadata may cross readiness; no reader or Session.
    fn start_prepared<R, M, F>(
        config: Configuration,
        reader: R,
        origin: Instant,
        clock: ClockId,
        prepare: F,
    ) -> Result<(Self, M), BootstrapError>
    where
        R: OnnxVisionReader + Send + 'static,
        M: Copy + Send + 'static,
        F: FnOnce(&mut VisionSession<R>) -> Result<M, BootstrapError> + Send + 'static,
    {
        let (client, worker) = single_flight();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("kinetra-vision".into())
            .spawn(move || {
                let mut owner = start_on_model_thread(config, reader, origin, clock)?;
                let metadata = match prepare(&mut owner) {
                    Ok(metadata) => metadata,
                    Err(primary) => {
                        return match owner.finish() {
                            Ok(()) => Err(primary),
                            Err(cleanup) => Err(BootstrapError::Cleanup {
                                primary: Box::new(primary),
                                cleanup: Box::new(cleanup),
                            }),
                        };
                    }
                };
                let journal = VisionJournal::new();
                if ready_tx.send(metadata).is_err() {
                    owner.finish()?;
                    return Ok(journal);
                }
                serve(owner, worker, &worker_cancelled, journal)
            })
            .map_err(BootstrapError::Io)?;
        match ready_rx.recv_timeout(STARTUP_TIMEOUT) {
            Ok(metadata) => Ok((
                Self {
                    client: Some(client),
                    cancelled,
                    thread,
                },
                metadata,
            )),
            Err(RecvTimeoutError::Disconnected) => {
                drop(client);
                thread
                    .join()
                    .map_err(|_| BootstrapError::ThreadPanicked)??;
                Err(BootstrapError::Disconnected)
            }
            Err(RecvTimeoutError::Timeout) => {
                drop(client);
                // Unpreemptible native startup needs containing-process teardown.
                Err(BootstrapError::Deadline)
            }
        }
    }
    pub(super) fn take_client(&mut self) -> Result<VisionClient, BootstrapError> {
        self.client.take().ok_or(BootstrapError::ClientTransferred)
    }
    /// Latches cancellation without invoking native APIs or waiting on inference.
    /// This generation cannot produce a newly accepted candidate after observation.
    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Call outside control after dropping the transferred client. Never joins a
    /// still-live native thread past its bound; caller must tear down the process.
    pub(super) fn finish(self) -> Result<VisionJournal, BootstrapError> {
        self.finish_with_timeout(STARTUP_TIMEOUT)
    }
    fn finish_with_timeout(self, timeout: Duration) -> Result<VisionJournal, BootstrapError> {
        drop(self.client);
        let deadline = Instant::now() + timeout;
        while !self.thread.is_finished() {
            if Instant::now() >= deadline {
                return Err(BootstrapError::ShutdownTimeout);
            }
            thread::sleep(Duration::from_millis(1));
        }
        self.thread
            .join()
            .map_err(|_| BootstrapError::ThreadPanicked)?
    }
}

pub(super) fn check(config: Configuration) -> Result<(), BootstrapError> {
    let origin = Instant::now();
    let clock = ClockId::new(1).expect("check-only fixed monotonic clock is nonzero");
    let mut task = VisionTask::start(config, UnavailableReader, origin, clock)?;
    // Check-only mode shares the actual serving task lifetime, but sends no work.
    drop(task.take_client()?);
    task.cancel();
    let journal = task.finish()?;
    debug_assert!(journal.records().is_empty());
    Ok(())
}
struct UnavailableReader;
impl OnnxVisionReader for UnavailableReader {
    fn read_into(
        &mut self,
        _: kinetra_core::BulkDataTransportReference,
        _: &mut [u8],
    ) -> Result<usize, kinetra_core::ModelBackendFailure> {
        Err(kinetra_core::ModelBackendFailure::new(
            kinetra_core::ModelBackendFailureCode::InvalidOutput,
        ))
    }
}

fn serve<R: OnnxVisionReader>(
    mut owner: VisionSession<R>,
    mut worker: VisionWorker,
    cancelled: &AtomicBool,
    mut journal: VisionJournal,
) -> Result<VisionJournal, BootstrapError> {
    let result = loop {
        let request = match worker.try_receive() {
            Ok(Some(request)) => request,
            Ok(None) if cancelled.load(Ordering::Acquire) => break Ok(()),
            Ok(None) => {
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            Err(ExchangeError::Disconnected) => break Ok(()),
            Err(error) => break Err(BootstrapError::Exchange(error)),
        };
        let response = match journal.run(&mut owner, &request, cancelled) {
            Ok(response) => response,
            Err(error) => break Err(error),
        };
        match worker.respond(&response) {
            Ok(()) => {
                if let Err(error) = journal.mark_handoff(VisionHandoff::Queued) {
                    break Err(error);
                }
            }
            Err(ExchangeError::Disconnected) => {
                if let Err(error) = journal.mark_handoff(VisionHandoff::ClientLost) {
                    break Err(error);
                }
                break Ok(());
            }
            Err(error) => {
                if let Err(error) = journal.mark_handoff(VisionHandoff::Failed) {
                    break Err(error);
                }
                break Err(BootstrapError::Exchange(error));
            }
        }
        if journal.exhausted() || journal.persistence_failed() || cancelled.load(Ordering::Acquire)
        {
            break Ok(());
        }
    };
    match (result, owner.finish()) {
        (Err(primary), Err(cleanup)) => Err(BootstrapError::Cleanup {
            primary: Box::new(primary),
            cleanup: Box::new(cleanup),
        }),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(journal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parked_inference_leaves_client_nonblocking_and_does_not_retire_late_work() {
        let (mut client, mut worker) = single_flight::<u8, u8>();
        let (started, seen) = mpsc::sync_channel(1);
        let (release, held) = mpsc::sync_channel(1);
        let task = thread::spawn(move || {
            while worker.try_receive().expect("live client").is_none() {
                thread::yield_now();
            }
            started.send(()).expect("parked native stand-in");
            held.recv().expect("release native stand-in");
            worker.respond(&2).expect("late result");
        });
        client.try_submit(&1).expect("submit");
        seen.recv_timeout(STARTUP_TIMEOUT)
            .expect("worker owns request");
        assert_eq!(client.try_take_response(), Ok(None));
        assert_eq!(client.try_submit(&3), Err(ExchangeError::Busy));
        release.send(()).expect("control was not blocked");
        task.join().expect("worker exits");
        assert_eq!(client.try_take_response(), Ok(Some((1, 2))));
        assert_eq!(client.try_submit(&3), Err(ExchangeError::Disconnected));
    }
    #[test]
    fn shutdown_timeout_never_waits_for_a_parked_model_or_claims_clean_unload() {
        let (client, worker) = single_flight();
        let (started, observed) = mpsc::sync_channel(1);
        let (release, held) = mpsc::sync_channel(1);
        let (done, finished) = mpsc::sync_channel(1);
        let thread = thread::spawn(move || {
            started.send(()).expect("parked task");
            held.recv().expect("release parked task");
            drop(worker);
            done.send(()).expect("observe task completion");
            Ok(VisionJournal::new())
        });
        observed
            .recv_timeout(STARTUP_TIMEOUT)
            .expect("task is live");
        let task = VisionTask {
            client: Some(client),
            cancelled: Arc::new(AtomicBool::new(false)),
            thread,
        };
        assert!(matches!(
            task.finish_with_timeout(Duration::ZERO),
            Err(BootstrapError::ShutdownTimeout)
        ));
        release.send(()).expect("cleanup caller stayed responsive");
        finished
            .recv_timeout(STARTUP_TIMEOUT)
            .expect("fixture eventually exited");
    }
    #[test]
    fn serving_task_panic_is_a_failed_shutdown() {
        let (client, worker) = single_flight();
        let thread = thread::spawn(move || {
            drop(worker);
            panic!("injected serving panic");
        });
        let task = VisionTask {
            client: Some(client),
            cancelled: Arc::new(AtomicBool::new(false)),
            thread,
        };
        assert!(matches!(task.finish(), Err(BootstrapError::ThreadPanicked)));
    }
}
