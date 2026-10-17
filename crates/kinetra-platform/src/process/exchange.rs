//! Single-flight handoff over the existing preallocated SPSC lanes.

use std::{error::Error, fmt};

use super::{LaneCapacity, LaneConsumer, LaneProducer, LanePushError, bounded_lane};

/// Non-cloneable control endpoint with at most one outstanding request.
///
/// Taking a response retires the request; deciding not to use a result does not
/// retire it. Callers must drain a late response before submitting another
/// request. Methods perform bounded queue operations and never wait for a worker.
/// Message types must be fixed, copyable values (bulk data belongs in handles).
pub struct SingleFlightClient<Q: Copy, R: Copy> {
    requests: LaneProducer<Q>,
    responses: LaneConsumer<(Q, R)>,
    outstanding: bool,
}

/// Non-cloneable worker endpoint; only this owner can complete a taken request.
pub struct SingleFlightWorker<Q: Copy, R: Copy> {
    requests: LaneConsumer<Q>,
    responses: LaneProducer<(Q, R)>,
    pending: Option<Q>,
}

/// Allocates exactly one request slot and one paired-response slot at startup.
///
/// No backend, device, thread, clock conversion, cancellation, or timeout policy
/// is hidden in this transport. The consumer validates domain receipts separately.
///
/// # Panics
///
/// Panics only if the compile-time lane bound is changed to exclude one slot.
#[must_use]
pub fn single_flight<Q: Copy, R: Copy>() -> (SingleFlightClient<Q, R>, SingleFlightWorker<Q, R>) {
    let capacity = LaneCapacity::new(1).expect("one slot is within the reviewed lane bound");
    let (request_tx, request_rx) = bounded_lane(capacity);
    let (response_tx, response_rx) = bounded_lane(capacity);
    (
        SingleFlightClient {
            requests: request_tx,
            responses: response_rx,
            outstanding: false,
        },
        SingleFlightWorker {
            requests: request_rx,
            responses: response_tx,
            pending: None,
        },
    )
}

impl<Q: Copy, R: Copy> SingleFlightClient<Q, R> {
    /// Submits one request without waiting or replacing prior work.
    ///
    /// # Errors
    /// Returns `Busy` until the previous response is taken, or `Disconnected`
    /// when worker loss is observed. Rejection leaves the request unsubmitted.
    pub fn try_submit(&mut self, request: &Q) -> Result<(), ExchangeError> {
        if self.outstanding {
            return Err(ExchangeError::Busy);
        }
        self.requests
            .push(*request)
            .map_err(|error| push_error(&error))?;
        self.outstanding = true;
        Ok(())
    }

    /// Takes the exact request and response pair, retiring that one flight.
    ///
    /// `None` means no response is ready, not a model deadline or cancellation.
    /// A final queued response remains readable after worker exit.
    ///
    /// # Errors
    /// Returns `Disconnected` if no response is queued and the worker exited.
    /// No replacement inference is silently admitted after that loss.
    pub fn try_take_response(&mut self) -> Result<Option<(Q, R)>, ExchangeError> {
        // Observe producer exit before reading its final slot. Otherwise a
        // publish+exit between an empty pop and the exit check could hide the
        // last response behind a premature Disconnected result.
        let disconnected = self.responses.is_abandoned();
        if let Some(response) = self.responses.pop() {
            self.outstanding = false;
            return Ok(Some(response));
        }
        if disconnected {
            return Err(ExchangeError::Disconnected);
        }
        Ok(None)
    }
}

impl<Q: Copy, R: Copy> SingleFlightWorker<Q, R> {
    /// Takes one request, retaining its identity until `respond` succeeds.
    ///
    /// # Errors
    /// Returns `Busy` if the prior request has not been completed, or
    /// `Disconnected` when client loss is observed. Queued work is not taken
    /// after observed client loss; loss racing a native call cannot preempt it.
    pub fn try_receive(&mut self) -> Result<Option<Q>, ExchangeError> {
        if self.is_abandoned() {
            return Err(ExchangeError::Disconnected);
        }
        if self.pending.is_some() {
            return Err(ExchangeError::Busy);
        }
        self.pending = self.requests.pop();
        Ok(self.pending)
    }

    /// Pairs a result with the request actually taken, without caller-supplied IDs.
    ///
    /// # Errors
    /// Returns `NoRequest` if none was taken, `Disconnected` on observed client
    /// loss, or `Busy` on saturation. A failed push retains the pending request.
    pub fn respond(&mut self, response: &R) -> Result<(), ExchangeError> {
        let request = self.pending.ok_or(ExchangeError::NoRequest)?;
        self.responses
            .push((request, *response))
            .map_err(|error| push_error(&error))?;
        self.pending = None;
        Ok(())
    }

    /// Observes control endpoint loss; it does not interrupt running inference.
    #[must_use]
    pub fn is_abandoned(&self) -> bool {
        self.requests.is_abandoned()
    }
}

/// Bounded exchange admission/lifetime failure, never a model outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeError {
    /// Prior work has not been retired, or the fixed lane is full.
    Busy,
    /// The peer endpoint no longer exists.
    Disconnected,
    /// A worker attempted completion without taking a request.
    NoRequest,
}

fn push_error<T>(error: &LanePushError<T>) -> ExchangeError {
    match error {
        LanePushError::Full(_) => ExchangeError::Busy,
        LanePushError::Abandoned(_) => ExchangeError::Disconnected,
    }
}

impl fmt::Display for ExchangeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "single-flight exchange: {self:?}")
    }
}
impl Error for ExchangeError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_response_must_be_retired_before_another_request() {
        let (mut client, mut worker) = single_flight::<u64, u64>();
        assert_eq!(client.try_take_response(), Ok(None));
        assert_eq!(worker.respond(&9), Err(ExchangeError::NoRequest));
        client.try_submit(&1).expect("first request");
        assert_eq!(client.try_submit(&2), Err(ExchangeError::Busy));
        assert_eq!(worker.try_receive(), Ok(Some(1)));
        assert_eq!(worker.try_receive(), Err(ExchangeError::Busy));
        // Local fallback does not make the still-running native call disappear.
        assert_eq!(client.try_take_response(), Ok(None));
        assert_eq!(client.try_submit(&2), Err(ExchangeError::Busy));
        worker.respond(&10).expect("late response");
        assert_eq!(client.try_submit(&2), Err(ExchangeError::Busy));
        assert_eq!(client.try_take_response(), Ok(Some((1, 10))));
        client.try_submit(&2).expect("retired prior work");
        assert_eq!(worker.try_receive(), Ok(Some(2)));
        worker.respond(&20).expect("second response");
        assert_eq!(client.try_take_response(), Ok(Some((2, 20))));
    }

    #[test]
    fn worker_exit_keeps_final_response_but_never_admits_new_work() {
        let (mut client, mut worker) = single_flight::<u8, u8>();
        client.try_submit(&1).expect("request");
        worker.try_receive().expect("receive");
        worker.respond(&2).expect("response");
        drop(worker);
        assert_eq!(client.try_take_response(), Ok(Some((1, 2))));
        assert_eq!(client.try_submit(&3), Err(ExchangeError::Disconnected));
        assert_eq!(client.try_take_response(), Err(ExchangeError::Disconnected));
    }

    #[test]
    fn worker_loss_with_outstanding_work_is_not_an_invented_response() {
        let (mut client, mut worker) = single_flight::<u8, u8>();
        client.try_submit(&1).expect("request");
        assert_eq!(worker.try_receive(), Ok(Some(1)));
        drop(worker);
        assert_eq!(client.try_take_response(), Err(ExchangeError::Disconnected));
        assert_eq!(client.try_submit(&2), Err(ExchangeError::Busy));
    }

    #[test]
    fn abandoned_client_prevents_queued_work_and_rejects_completion() {
        let (mut client, mut worker) = single_flight::<u8, u8>();
        client.try_submit(&1).expect("request");
        drop(client);
        assert_eq!(worker.try_receive(), Err(ExchangeError::Disconnected));
        let (mut client, mut worker) = single_flight::<u8, u8>();
        client.try_submit(&1).expect("request");
        worker.try_receive().expect("receive");
        drop(client);
        assert!(worker.is_abandoned());
        assert_eq!(worker.respond(&2), Err(ExchangeError::Disconnected));
    }

    #[test]
    fn parked_worker_does_not_block_control_or_endpoint_drop() {
        let (mut client, mut worker) = single_flight::<u8, u8>();
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(1);
        let (release_tx, release_rx) = std::sync::mpsc::sync_channel(1);
        client.try_submit(&7).expect("request");
        let task = std::thread::spawn(move || {
            assert_eq!(worker.try_receive(), Ok(Some(7)));
            started_tx
                .send(())
                .expect("announce parked native stand-in");
            release_rx.recv().expect("release from test owner");
            assert_eq!(worker.respond(&8), Err(ExchangeError::Disconnected));
        });
        started_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker started");
        assert_eq!(client.try_take_response(), Ok(None));
        assert_eq!(client.try_submit(&9), Err(ExchangeError::Busy));
        drop(client);
        release_tx.send(()).expect("control remained responsive");
        task.join().expect("worker exits");
    }
}
