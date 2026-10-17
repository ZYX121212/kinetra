//! Eight-credit nonblocking handoff to exactly one ordinary storage worker.
#[path = "memory_io_types.rs"]
mod types;
pub use types::{
    MEMORY_IO_MAX_WAIT, MEMORY_IO_SLOTS, MEMORY_IO_SOURCE_SLOTS, MemoryIoBudget, MemoryIoConfig,
    MemoryIoError, MemoryIoId, MemoryIoOpen, MemoryIoOperation, MemoryIoPoll, MemoryIoReceipt,
    MemoryIoSource, MemoryIoValue,
};
#[path = "memory_io_worker.rs"]
mod worker;
use crate::process::{LaneCapacity, LaneConsumer, LaneProducer, bounded_lane};
use kinetra_core::MemoryScope;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

struct Request {
    id: MemoryIoId,
    budget: MemoryIoBudget,
    operation: MemoryIoOperation,
}
struct Slot {
    id: MemoryIoId,
    budget: MemoryIoBudget,
    write: bool,
    result: Option<Box<MemoryIoReceipt>>,
}

/// Rejected admission returns the original operation, including its snapshot.
#[derive(Debug)]
pub struct MemoryIoSubmitError {
    /// Exact bounded admission failure; no IO was requested.
    pub reason: MemoryIoError,
    /// Original value retained for explicit policy/reconciliation, not automatic retries.
    pub operation: Box<MemoryIoOperation>,
}

impl std::fmt::Display for MemoryIoSubmitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.reason, f)
    }
}
impl std::error::Error for MemoryIoSubmitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.reason)
    }
}

/// Single-owner, non-cloneable ordinary-task handle. No method performs file IO,
/// waits for a worker, or joins it. Eight credits bound queued, active and completed
/// operations together. Expiration never frees an active operation's credit.
/// Use on a non-control task; loading/releasing bounded data is not a real-time API.
/// Dropping requests shutdown but does not wait or certify pending publication.
pub struct MemoryIoService {
    input: LaneProducer<Request>,
    output: LaneConsumer<Box<MemoryIoReceipt>>,
    slots: [Option<Slot>; MEMORY_IO_SLOTS],
    scope: MemoryScope,
    generation: u128,
    sequence: u64,
    stop: Arc<AtomicBool>,
}
impl MemoryIoService {
    /// Attempts exactly one admission. Deadline/task scope are checked before queuing.
    /// # Errors
    /// Returns original operation on expiry, scope, eight-credit saturation or closure.
    pub fn try_submit(
        &mut self,
        budget: MemoryIoBudget,
        operation: MemoryIoOperation,
    ) -> Result<MemoryIoId, MemoryIoSubmitError> {
        let reason = if self.stop.load(Ordering::Acquire) || self.input.is_abandoned() {
            Some(MemoryIoError::Closed)
        } else if budget.task().principal() != self.scope.principal()
            || match &operation {
                MemoryIoOperation::Publish { snapshot, .. } => snapshot.scope() != self.scope,
                MemoryIoOperation::Source(source) | MemoryIoOperation::ForgetSource(source) => {
                    source.scope() != self.scope
                }
                MemoryIoOperation::RegisterSource(source) => source.reference.scope() != self.scope,
                MemoryIoOperation::Load => false,
            }
        {
            Some(MemoryIoError::Scope)
        } else if budget.is_expired() {
            Some(MemoryIoError::Expired)
        } else if self.slots.iter().all(Option::is_some) {
            Some(MemoryIoError::Capacity)
        } else if self.sequence == u64::MAX {
            Some(MemoryIoError::Identity)
        } else {
            None
        };
        if let Some(reason) = reason {
            return Err(MemoryIoSubmitError {
                reason,
                operation: Box::new(operation),
            });
        }
        let Some(index) = self.slots.iter().position(Option::is_none) else {
            return Err(MemoryIoSubmitError {
                reason: MemoryIoError::Capacity,
                operation: Box::new(operation),
            });
        };
        let id = MemoryIoId {
            generation: self.generation,
            sequence: self.sequence + 1,
        };
        let write = operation.is_write();
        let request = Request {
            id,
            budget,
            operation,
        };
        if let Err(error) = self.input.push(request) {
            let (reason, request) = match error {
                crate::process::LanePushError::Full(request) => (MemoryIoError::Capacity, request),
                crate::process::LanePushError::Abandoned(request) => {
                    (MemoryIoError::Closed, request)
                }
            };
            return Err(MemoryIoSubmitError {
                reason,
                operation: Box::new(request.operation),
            });
        }
        self.slots[index] = Some(Slot {
            id,
            budget,
            write,
            result: None,
        });
        self.sequence = id.sequence;
        Ok(id)
    }
    /// Polls one original request, draining at most eight worker messages.
    /// # Errors
    /// Refuses foreign/consumed IDs. Lost workers yield Closed/MutationUnknown;
    /// those are not fabricated actual completion receipts. Expired reads cannot
    /// deliver bytes even if the worker completed before the caller polled.
    pub fn try_poll(&mut self, id: MemoryIoId) -> Result<MemoryIoPoll, MemoryIoError> {
        let index = self
            .slots
            .iter()
            .position(|s| s.as_ref().is_some_and(|s| s.id == id))
            .ok_or(MemoryIoError::Identity)?;
        for _ in 0..MEMORY_IO_SLOTS {
            let Some(receipt) = self.output.pop() else {
                break;
            };
            let slot = self
                .slots
                .iter_mut()
                .flatten()
                .find(|s| s.id == receipt.id)
                .ok_or(MemoryIoError::Identity)?;
            if slot.result.is_some() {
                return Err(MemoryIoError::Identity);
            }
            slot.result = Some(receipt);
        }
        let slot = self.slots[index].as_mut().ok_or(MemoryIoError::Identity)?;
        if let Some(mut receipt) = slot.result.take() {
            receipt.delivered = Instant::now();
            if !slot.write && !receipt.within_budget() && receipt.result.is_ok() {
                receipt.result = Err(MemoryIoError::Expired);
            }
            self.slots[index] = None;
            return Ok(MemoryIoPoll::Complete(receipt));
        }
        if self.output.is_abandoned() {
            let write = slot.write;
            self.slots[index] = None;
            return Err(if write {
                MemoryIoError::MutationUnknown
            } else {
                MemoryIoError::Closed
            });
        }
        if slot.budget.is_expired() {
            Ok(if slot.write {
                MemoryIoPoll::MutationPending
            } else {
                MemoryIoPoll::ReadExpired
            })
        } else {
            Ok(MemoryIoPoll::Pending)
        }
    }
    /// Returns all outstanding credits, including timed-out operations and unread results.
    #[must_use]
    pub fn outstanding(&self) -> usize {
        self.slots.iter().flatten().count()
    }
    /// Requests shutdown without joining or deleting any writer lock on this thread.
    /// Pending mutations remain unresolved until actual completion/reconciliation.
    pub fn close(&self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Drop for MemoryIoService {
    fn drop(&mut self) {
        self.close();
    }
}

/// Dedicated ordinary-thread lifecycle. Drop requests shutdown and detaches;
/// a blocked kernel call cannot be forcibly cancelled or certified as finished.
/// Never start replacement writers merely because a request or join poll timed out.
pub struct MemoryIoTask {
    handle: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
    failed: bool,
}
impl MemoryIoTask {
    /// Collects only a thread already confirmed finished; never waits for active IO.
    /// # Errors
    /// Reports an actual worker panic. Run outside actuator/async control paths.
    pub fn try_join(&mut self) -> Result<bool, MemoryIoError> {
        if self.failed {
            return Err(MemoryIoError::Worker);
        }
        if self.handle.as_ref().is_some_and(|h| !h.is_finished()) {
            return Ok(false);
        }
        if let Some(handle) = self.handle.take() {
            if handle.join().is_err() {
                self.failed = true;
                return Err(MemoryIoError::Worker);
            }
        }
        Ok(true)
    }
    /// Requests shutdown; the caller still must verify actual termination.
    pub fn close(&self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Drop for MemoryIoTask {
    fn drop(&mut self) {
        self.close();
    }
}

/// Starts one ordinary worker and tracks opening/creation as the first of eight requests.
/// Paths, entropy and thread creation are trusted entry setup, never a control API.
/// Opening/creation, all source reads, file synchronization and lock Drop occur
/// only on this worker. No default store is created and no failed startup is retried.
/// # Errors
/// Rejects scope/deadline, entropy, zero identity and actual thread creation failure.
/// On success, startup still needs its original receipt; spawn is not readiness.
pub fn spawn_memory_io(
    config: MemoryIoConfig,
    budget: MemoryIoBudget,
) -> Result<(MemoryIoService, MemoryIoId, MemoryIoTask), MemoryIoError> {
    if budget.task().principal() != config.scope.principal() {
        return Err(MemoryIoError::Scope);
    }
    if budget.is_expired() {
        return Err(MemoryIoError::Expired);
    }
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| MemoryIoError::Worker)?;
    let generation = u128::from_be_bytes(bytes);
    if generation == 0 {
        return Err(MemoryIoError::Worker);
    }
    spawn_inner(config, budget, generation, |_, _| {})
}
fn spawn_inner(
    config: MemoryIoConfig,
    budget: MemoryIoBudget,
    generation: u128,
    mut hook: impl FnMut(MemoryIoId, Hook) + Send + 'static,
) -> Result<(MemoryIoService, MemoryIoId, MemoryIoTask), MemoryIoError> {
    let capacity = LaneCapacity::new(MEMORY_IO_SLOTS).map_err(|_| MemoryIoError::Configuration)?;
    let (input, mut receive) = bounded_lane(capacity);
    let (mut send, output) = bounded_lane(capacity);
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let scope = config.scope;
    let write = matches!(config.open, MemoryIoOpen::Create(_));
    let id = MemoryIoId {
        generation,
        sequence: 1,
    };
    let handle = thread::Builder::new()
        .name("kinetra-memory-io".into())
        .spawn(move || {
            worker::run(
                config,
                id,
                budget,
                &worker_stop,
                &mut receive,
                &mut send,
                &mut hook,
            );
        })
        .map_err(|_| MemoryIoError::Worker)?;
    let mut slots = std::array::from_fn(|_| None);
    slots[0] = Some(Slot {
        id,
        budget,
        write,
        result: None,
    });
    Ok((
        MemoryIoService {
            input,
            output,
            slots,
            scope,
            generation,
            sequence: 1,
            stop: Arc::clone(&stop),
        },
        id,
        MemoryIoTask {
            handle: Some(handle),
            stop,
            failed: false,
        },
    ))
}
#[derive(Clone, Copy)]
enum Hook {
    BeforeOperation,
    BeforeRename,
    AfterRename,
}
#[cfg(test)]
#[path = "memory_io_tests.rs"]
mod tests;
