//! Application-owned task lifetime, with no native handle on the client side.

use std::{
    sync::mpsc::{self, RecvTimeoutError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use kinetra_core::{
    ClockId, ModelResourceLeaseSet, MotionModelInput, MotionModelReceipt, RuntimeGenerationId,
};
use kinetra_platform::process::{
    ExchangeError, SingleFlightClient, SingleFlightWorker, single_flight,
};
use kinetra_runtime::ModelDeploymentManagerError;

use super::{BootstrapError, Configuration, ModelBootstrap};

#[cfg(test)]
#[path = "model_task_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "model_live_tests.rs"]
mod live_tests;

#[cfg(test)]
#[path = "model_worker_tests.rs"]
mod worker_tests;

type InferenceResult = Result<MotionModelReceipt, ModelDeploymentManagerError>;
pub(crate) type InferenceClient = SingleFlightClient<MotionModelInput, InferenceResult>;
type InferenceWorker = SingleFlightWorker<MotionModelInput, InferenceResult>;

pub(in crate::app) struct ModelTask {
    // Retained only until the application transfers the unique endpoint to its
    // control owner. Native lifecycle and the join handle stay on this side.
    client: Option<InferenceClient>,
    thread: JoinHandle<Result<(), BootstrapError>>,
}

impl ModelTask {
    /// Startup may wait on the application owner, before any control thread exists.
    /// The model thread alone loads, validates, runs and unloads its native backend.
    pub(in crate::app) fn start(
        config: &Configuration,
        generation: RuntimeGenerationId,
        origin: Instant,
        clock: ClockId,
    ) -> Result<Self, BootstrapError> {
        let config = config.clone();
        let (client, worker) = single_flight();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("kinetra-model".into())
            .spawn(move || {
                let owner = ModelBootstrap::start(&config, generation, origin, clock)?;
                if ready_tx.send(()).is_err() {
                    return owner.finish();
                }
                serve(owner, worker)
            })
            .map_err(BootstrapError::Io)?;
        match ready_rx.recv_timeout(super::LIFECYCLE_TIMEOUT + super::RECORDING_TIMEOUT) {
            Ok(()) => Ok(Self {
                client: Some(client),
                thread,
            }),
            Err(RecvTimeoutError::Disconnected) => {
                drop(client);
                thread
                    .join()
                    .map_err(|_| BootstrapError::ThreadPanicked)??;
                Err(BootstrapError::NotReady)
            }
            Err(RecvTimeoutError::Timeout) => {
                // Never report graceful cleanup here. Client loss requests exit
                // if native startup returns; a hung call needs process teardown.
                // The supervisor's startup deadline independently bounds that process.
                drop(client);
                Err(BootstrapError::StartupTimeout)
            }
        }
    }

    /// Transfers the sole preallocated endpoint exactly once, without cloning
    /// lanes or transferring any native backend/manager handle.
    pub(in crate::app) fn take_client(&mut self) -> Result<InferenceClient, BootstrapError> {
        self.client.take().ok_or(BootstrapError::ClientTransferred)
    }

    /// Only after control exit and the transferred endpoint has been dropped.
    /// An endpoint not transferred (e.g. startup failure) is dropped here.
    /// Dropping the client cannot be blocked by a full
    /// request/response lane. A native call already in flight is not preempted;
    /// the process supervisor remains the outer shutdown deadline authority.
    pub(in crate::app) fn finish(self) -> Result<(), BootstrapError> {
        drop(self.client);
        self.thread
            .join()
            .map_err(|_| BootstrapError::ThreadPanicked)?
    }
}

fn serve(mut owner: ModelBootstrap, mut worker: InferenceWorker) -> Result<(), BootstrapError> {
    let result = loop {
        let input = match worker.try_receive() {
            Ok(Some(input)) => input,
            Ok(None) => {
                // This is the non-control worker; no notification lock or sleep
                // is added to the control endpoint's bounded queue operations.
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            Err(ExchangeError::Disconnected) => break Ok(()),
            Err(error) => break Err(BootstrapError::Exchange(error)),
        };
        let inference =
            owner
                .manager
                .run_observed(&input, &ModelResourceLeaseSet::default(), || {
                    crate::app::control_timestamp(owner.origin, owner.clock)
                });
        // Clock/manager errors remain typed errors, not fabricated backend
        // failures. run_observed rejects queue-expired work before native entry.
        match worker.respond(&inference) {
            Ok(()) => {}
            Err(ExchangeError::Disconnected) => break Ok(()),
            Err(error) => break Err(BootstrapError::Exchange(error)),
        }
    };
    match (result, owner.finish()) {
        (Err(primary), Err(cleanup)) => Err(BootstrapError::Cleanup {
            primary: Box::new(primary),
            cleanup: Box::new(cleanup),
        }),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}
