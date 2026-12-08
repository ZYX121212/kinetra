//! One ordinary source-replay thread with eight total outstanding credits.
use super::{CapturedMemory, LookupError, inspect};
use kinetra_agent::MemoryEpisodeProjection;
use kinetra_core::{MemoryScope, MemorySourceReference};
use kinetra_platform::process::{MEMORY_IO_SLOTS, MemoryIoBudget};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    },
    thread::{self, JoinHandle},
};

#[derive(Debug)]
pub(in crate::autonomous_sim) enum ServiceError {
    Scope,
    Capacity,
    Expired,
    Closed,
    Identity,
    Worker,
    Spawn(std::io::Error),
    Source(LookupError),
}
impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "World source worker rejected: {self:?}")
    }
}
impl std::error::Error for ServiceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Spawn(e) => Some(e),
            Self::Source(e) => Some(e),
            _ => None,
        }
    }
}
#[derive(Debug, Clone)]
pub(in crate::autonomous_sim) struct ReadId {
    owner: Arc<()>,
    sequence: u64,
}
impl PartialEq for ReadId {
    fn eq(&self, other: &Self) -> bool {
        self.sequence == other.sequence && Arc::ptr_eq(&self.owner, &other.owner)
    }
}
impl Eq for ReadId {}
enum Operation {
    Prepare,
    Warm(Box<super::PreparedTaskProgress>),
    Source(Box<MemorySourceReference>),
    Query(Box<kinetra_core::MemoryQuery>),
    Context(
        Box<kinetra_core::MemoryQuery>,
        Box<[kinetra_core::MemoryRecord]>,
    ),
}
pub(in crate::autonomous_sim) enum Value {
    Prepared,
    Source(Box<MemoryEpisodeProjection>),
    Query(Box<CapturedMemory>),
}
type Preparation = dyn FnOnce(
        &mut super::query::QueryCache,
        &std::path::Path,
        MemoryScope,
        &AtomicBool,
    ) -> Result<(), LookupError>
    + Send;
struct Request {
    id: ReadId,
    deadline: Option<std::time::Instant>,
    operation: Operation,
}
struct Reply {
    id: ReadId,
    result: Result<Value, ServiceError>,
}
// A completion hint carries no operation, result or execution authority. The
// bounded reply queue remains the only source of results; a stored park token
// prevents losing a completion between the owner's poll and its idle park.
struct ReplySender {
    channel: SyncSender<Box<Reply>>,
    wake_owner: Option<thread::Thread>,
}
impl ReplySender {
    fn try_send(&self, reply: Box<Reply>) -> Result<(), TrySendError<Box<Reply>>> {
        self.channel.try_send(reply)?;
        if let Some(owner) = &self.wake_owner {
            owner.unpark();
        }
        Ok(())
    }
}
struct Slot {
    id: ReadId,
    deadline: Option<std::time::Instant>,
    result: Option<Box<Reply>>,
}
pub(in crate::autonomous_sim) enum Poll {
    Pending,
    /// Still occupies its credit; never proves an active kernel call stopped.
    Expired,
    Complete(Box<Result<Value, ServiceError>>),
}
/// Single-owner ordinary composition; admission/poll never do file IO or join active work.
/// Results and queued/active work share eight credits. No global identity or replacement thread.
pub(in crate::autonomous_sim) struct Service {
    input: SyncSender<Request>,
    output: Receiver<Box<Reply>>,
    slots: [Option<Slot>; MEMORY_IO_SLOTS],
    scope: MemoryScope,
    identity: Arc<()>,
    sequence: u64,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    failed: bool,
    preparation: Option<ReadId>,
}
impl Service {
    pub(in crate::autonomous_sim) fn spawn(
        directory: PathBuf,
        scope: MemoryScope,
    ) -> Result<Self, ServiceError> {
        Self::spawn_preparing(directory, scope, None)
    }
    /// Opt-in hint for a known idle composition thread, never a device handle.
    /// Moving the service does not move this hint; bounded polling remains valid.
    pub(in crate::autonomous_sim) fn spawn_notifying_owner(
        directory: PathBuf,
        scope: MemoryScope,
        owner: thread::Thread,
    ) -> Result<Self, ServiceError> {
        Self::spawn_preparing(directory, scope, Some(owner))
    }
    fn spawn_preparing(
        directory: PathBuf,
        scope: MemoryScope,
        wake_owner: Option<thread::Thread>,
    ) -> Result<Self, ServiceError> {
        let mut service = Self::spawn_configured(
            directory,
            scope,
            inspect,
            Box::new(super::query::QueryCache::prepare),
            wake_owner,
        )?;
        service.preparation = Some(service.enqueue(Operation::Prepare, None)?);
        Ok(service)
    }
    #[cfg(test)]
    pub(in crate::autonomous_sim) fn spawn_held(
        directory: PathBuf,
        scope: MemoryScope,
        started: SyncSender<()>,
        release: Receiver<()>,
    ) -> Result<Self, ServiceError> {
        Self::spawn_with(directory, scope, move |_, _, _, _| {
            started.send(()).expect("bounded ordinary test gate");
            release
                .recv_timeout(std::time::Duration::from_secs(5))
                .expect("release ordinary test gate");
            Err(LookupError::Missing)
        })
    }
    #[cfg(test)]
    pub(in crate::autonomous_sim) fn spawn_preparation_held(
        directory: PathBuf,
        scope: MemoryScope,
        started: SyncSender<()>,
        release: Receiver<()>,
    ) -> Result<Self, ServiceError> {
        let mut service = Self::spawn_configured(
            directory,
            scope,
            inspect,
            Box::new(move |cache, directory, scope, stop| {
                started.send(()).expect("bounded preparation test gate");
                release
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .expect("release preparation test gate");
                cache.prepare(directory, scope, stop)
            }),
            None,
        )?;
        service.preparation = Some(service.enqueue(Operation::Prepare, None)?);
        Ok(service)
    }
    #[cfg(test)]
    pub(in crate::autonomous_sim) fn spawn_with(
        directory: PathBuf,
        scope: MemoryScope,
        reader: impl Fn(
            &std::path::Path,
            MemoryScope,
            &MemorySourceReference,
            Option<std::time::Instant>,
        ) -> Result<MemoryEpisodeProjection, LookupError>
        + Send
        + 'static,
    ) -> Result<Self, ServiceError> {
        Self::spawn_configured(
            directory,
            scope,
            reader,
            Box::new(super::query::QueryCache::prepare),
            None,
        )
    }
    fn spawn_configured(
        directory: PathBuf,
        scope: MemoryScope,
        reader: impl Fn(
            &std::path::Path,
            MemoryScope,
            &MemorySourceReference,
            Option<std::time::Instant>,
        ) -> Result<MemoryEpisodeProjection, LookupError>
        + Send
        + 'static,
        preparer: Box<Preparation>,
        wake_owner: Option<thread::Thread>,
    ) -> Result<Self, ServiceError> {
        let (input, requests) = mpsc::sync_channel::<Request>(MEMORY_IO_SLOTS);
        let (replies, output) = mpsc::sync_channel(MEMORY_IO_SLOTS);
        let replies = ReplySender {
            channel: replies,
            wake_owner,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("kinetra-world-source".into())
            .spawn(move || {
                worker_loop(
                    &directory,
                    scope,
                    reader,
                    &requests,
                    &replies,
                    &worker_stop,
                    preparer,
                );
            })
            .map_err(ServiceError::Spawn)?;
        Ok(Self {
            input,
            output,
            slots: std::array::from_fn(|_| None),
            scope,
            identity: Arc::new(()),
            sequence: 0,
            stop,
            worker: Some(worker),
            failed: false,
            preparation: None,
        })
    }
    /// Some is the original inherited query budget; None is ONLY post-session cold publication.
    /// Query callers still retain Agent reservation/owner/task-clock/final delivery checks.
    pub(in crate::autonomous_sim) fn submit(
        &mut self,
        reference: &MemorySourceReference,
        budget: Option<MemoryIoBudget>,
    ) -> Result<ReadId, ServiceError> {
        self.enqueue(Operation::Source(Box::new(*reference)), budget)
    }
    pub(in crate::autonomous_sim) fn submit_query(
        &mut self,
        query: kinetra_core::MemoryQuery,
        budget: MemoryIoBudget,
    ) -> Result<ReadId, ServiceError> {
        if query.task() != budget.task() {
            return Err(ServiceError::Scope);
        }
        self.enqueue(Operation::Query(Box::new(query)), Some(budget))
    }
    /// Current Context rechecks only exact original delivered records; changed revisions withdraw.
    pub(in crate::autonomous_sim) fn submit_context(
        &mut self,
        query: kinetra_core::MemoryQuery,
        budget: MemoryIoBudget,
        records: &[kinetra_core::MemoryRecord],
    ) -> Result<ReadId, ServiceError> {
        if query.task() != budget.task()
            || records.len() > kinetra_core::MAX_MEMORY_HITS
            || records.iter().any(|r| r.scope() != query.scope())
        {
            return Err(ServiceError::Scope);
        }
        self.enqueue(
            Operation::Context(Box::new(query), records.into()),
            Some(budget),
        )
    }
    fn enqueue(
        &mut self,
        operation: Operation,
        budget: Option<MemoryIoBudget>,
    ) -> Result<ReadId, ServiceError> {
        self.retire_preparation()?;
        if self.stop.load(Ordering::Acquire)
            || self.failed
            || self
                .worker
                .as_ref()
                .is_some_and(std::thread::JoinHandle::is_finished)
        {
            return Err(ServiceError::Closed);
        }
        let scope = match &operation {
            Operation::Prepare => self.scope,
            Operation::Warm(hint) => hint.reference().scope(),
            Operation::Source(reference) => reference.scope(),
            Operation::Query(query) | Operation::Context(query, _) => query.scope(),
        };
        if scope != self.scope
            || budget.is_some_and(|b| b.task().principal() != self.scope.principal())
        {
            return Err(ServiceError::Scope);
        }
        if budget.is_some_and(MemoryIoBudget::is_expired) {
            return Err(ServiceError::Expired);
        }
        let index = self
            .slots
            .iter()
            .position(Option::is_none)
            .ok_or(ServiceError::Capacity)?;
        let sequence = self.sequence.checked_add(1).ok_or(ServiceError::Identity)?;
        let id = ReadId {
            owner: Arc::clone(&self.identity),
            sequence,
        };
        let deadline = budget.map(MemoryIoBudget::deadline);
        let request = Request {
            id: id.clone(),
            operation,
            deadline,
        };
        self.input.try_send(request).map_err(|e| match e {
            TrySendError::Full(_) => ServiceError::Capacity,
            TrySendError::Disconnected(_) => ServiceError::Closed,
        })?;
        self.sequence = sequence;
        self.slots[index] = Some(Slot {
            id: id.clone(),
            deadline,
            result: None,
        });
        Ok(id)
    }
    /// Finite drain of at most eight replies; expiry never frees pending work.
    pub(in crate::autonomous_sim) fn poll(&mut self, id: &ReadId) -> Result<Poll, ServiceError> {
        self.retire_preparation()?;
        self.poll_once(id)
    }
    /// Preparation consumes an ordinary credit, never a query reservation or delivery.
    fn retire_preparation(&mut self) -> Result<(), ServiceError> {
        if let Some(id) = self.preparation.clone() {
            if let Poll::Complete(result) = self.poll_once(&id)? {
                self.preparation = None;
                match *result {
                    Ok(Value::Prepared) | Err(ServiceError::Source(_)) => {}
                    _ => return Err(ServiceError::Identity),
                }
            }
        }
        Ok(())
    }
    /// Trusted idle publication hint only; shares credits and never waits or extends a query.
    pub(in crate::autonomous_sim) fn prewarm(
        &mut self,
        hint: &super::PreparedTaskProgress,
    ) -> Result<bool, ServiceError> {
        self.retire_preparation()?;
        if self.preparation.is_some() {
            return Ok(false);
        }
        match self.enqueue(Operation::Warm(Box::new(hint.clone())), None) {
            Ok(id) => {
                self.preparation = Some(id);
                Ok(true)
            }
            Err(ServiceError::Capacity) => Ok(false),
            Err(error) => Err(error),
        }
    }
    #[cfg(test)]
    pub(in crate::autonomous_sim) fn preparation_pending(&mut self) -> Result<bool, ServiceError> {
        self.retire_preparation()?;
        Ok(self.preparation.is_some())
    }
    fn poll_once(&mut self, id: &ReadId) -> Result<Poll, ServiceError> {
        let index = self
            .slots
            .iter()
            .position(|s| s.as_ref().is_some_and(|s| s.id == *id))
            .ok_or(ServiceError::Identity)?;
        let mut disconnected = false;
        for _ in 0..MEMORY_IO_SLOTS {
            match self.output.try_recv() {
                Ok(reply) => {
                    let slot = self
                        .slots
                        .iter_mut()
                        .flatten()
                        .find(|s| s.id == reply.id)
                        .ok_or(ServiceError::Identity)?;
                    if slot.result.is_some() {
                        return Err(ServiceError::Identity);
                    }
                    slot.result = Some(reply);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        let slot = self.slots[index].as_mut().ok_or(ServiceError::Identity)?;
        if let Some(reply) = slot.result.take() {
            let expired = slot
                .deadline
                .is_some_and(|d| std::time::Instant::now() >= d);
            self.slots[index] = None;
            return Ok(Poll::Complete(Box::new(
                if self.stop.load(Ordering::Acquire) {
                    Err(ServiceError::Closed)
                } else if expired {
                    Err(ServiceError::Expired)
                } else {
                    reply.result
                },
            )));
        }
        if disconnected {
            self.slots[index] = None;
            return Err(ServiceError::Closed);
        }
        Ok(
            if slot
                .deadline
                .is_some_and(|d| std::time::Instant::now() >= d)
            {
                Poll::Expired
            } else {
                Poll::Pending
            },
        )
    }
    /// Post-session caller only: ordinary publication may wait, never control or query code.
    pub(in crate::autonomous_sim) fn cold_read(
        &mut self,
        reference: &MemorySourceReference,
    ) -> Result<MemoryEpisodeProjection, ServiceError> {
        let id = self.submit(reference, None)?;
        loop {
            match self.poll(&id)? {
                Poll::Complete(result) => {
                    return match *result {
                        Ok(Value::Source(facts)) => Ok(*facts),
                        Ok(Value::Query(_) | Value::Prepared) => Err(ServiceError::Identity),
                        Err(error) => Err(error),
                    };
                }
                Poll::Pending => thread::sleep(std::time::Duration::from_millis(1)),
                Poll::Expired => return Err(ServiceError::Expired),
            }
        }
    }
    /// Only joins an already finished ordinary thread; shutdown never waits on active IO.
    pub(in crate::autonomous_sim) fn try_join(&mut self) -> Result<bool, ServiceError> {
        if self.failed {
            return Err(ServiceError::Worker);
        }
        if self.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            return Ok(false);
        }
        if let Some(worker) = self.worker.take() {
            if worker.join().is_err() {
                self.failed = true;
                return Err(ServiceError::Worker);
            }
        }
        Ok(true)
    }
    #[cfg(test)]
    pub(in crate::autonomous_sim) fn outstanding(&self) -> usize {
        self.slots.iter().flatten().count()
    }
    pub(in crate::autonomous_sim) fn close(&self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        self.close();
        // An active thread remains detached, with no device/store writer handle.
        let _ = self.try_join();
    }
}

fn worker_loop(
    directory: &std::path::Path,
    scope: MemoryScope,
    reader: impl Fn(
        &std::path::Path,
        MemoryScope,
        &MemorySourceReference,
        Option<std::time::Instant>,
    ) -> Result<MemoryEpisodeProjection, LookupError>,
    requests: &Receiver<Request>,
    replies: &ReplySender,
    stop: &AtomicBool,
    preparer: Box<Preparation>,
) {
    let mut query_cache = super::query::QueryCache::new();
    let mut preparer = Some(preparer);
    while !stop.load(Ordering::Acquire) {
        let request = match requests.recv_timeout(std::time::Duration::from_millis(2)) {
            Ok(request) => request,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if stop.load(Ordering::Acquire) {
            break;
        }
        let result = match &request.operation {
            Operation::Warm(hint) => {
                query_cache.prewarm(hint);
                Ok(Value::Prepared)
            }
            Operation::Prepare => preparer
                .take()
                .ok_or(LookupError::Association)
                .and_then(|prepare| prepare(&mut query_cache, directory, scope, stop))
                .map(|()| Value::Prepared),
            Operation::Source(reference) => reader(directory, scope, reference, request.deadline)
                .map(|facts| Value::Source(Box::new(facts))),
            Operation::Context(query, expected) => match request.deadline {
                Some(deadline) => super::query::read_context(
                    directory,
                    query,
                    deadline,
                    &mut query_cache,
                    expected,
                )
                .map(|capture| Value::Query(Box::new(capture))),
                None => Err(LookupError::Association),
            },
            Operation::Query(query) => match request.deadline {
                Some(deadline) => super::query::read(directory, query, deadline, &mut query_cache)
                    .map(|capture| Value::Query(Box::new(capture))),
                None => Err(LookupError::Association),
            },
        }
        .map_err(ServiceError::Source);
        // Preparation, requests and replies occupy the same eight credits.
        if stop.load(Ordering::Acquire)
            || replies
                .try_send(Box::new(Reply {
                    id: request.id,
                    result,
                }))
                .is_err()
        {
            break;
        }
    }
}

#[cfg(test)]
mod wake_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn queued_completion_wakes_an_owner_even_when_it_has_not_parked_yet() {
        let (ready, target) = mpsc::sync_channel(1);
        let gate = Arc::new(AtomicBool::new(false));
        let owner_gate = Arc::clone(&gate);
        let (observed, result) = mpsc::sync_channel(1);
        let owner = thread::spawn(move || {
            ready.send(thread::current()).expect("owner identity");
            let limit = Instant::now() + Duration::from_secs(5);
            while !owner_gate.load(Ordering::Acquire) {
                assert!(Instant::now() < limit, "bounded nonblocking gate");
                thread::yield_now();
            }
            let started = Instant::now();
            thread::park_timeout(Duration::from_secs(5));
            observed.send(started.elapsed()).expect("wake observation");
        });
        let wake_owner = target
            .recv_timeout(Duration::from_secs(5))
            .expect("owner thread");
        let (channel, queued) = mpsc::sync_channel(1);
        let replies = ReplySender {
            channel,
            wake_owner: Some(wake_owner),
        };
        let id = ReadId {
            owner: Arc::new(()),
            sequence: 1,
        };
        replies
            .try_send(Box::new(Reply {
                id: id.clone(),
                result: Ok(Value::Prepared),
            }))
            .expect("bounded queued completion");
        // Notify first, park second: the token must be retained. No result is
        // invented by waking; the original bounded queue still contains it.
        assert_eq!(
            queued.try_recv().expect("original reply before wake").id,
            id
        );
        gate.store(true, Ordering::Release);
        assert!(
            result
                .recv_timeout(Duration::from_secs(1))
                .expect("stored completion wake")
                < Duration::from_secs(1)
        );
        owner.join().expect("bounded owner exits");
    }

    #[test]
    fn completion_wake_never_renews_an_expired_original_credit_or_result() {
        let fixture = super::super::tests::Fixture::new();
        let (started, arrival) = mpsc::sync_channel(1);
        let (release, gate) = mpsc::sync_channel(1);
        let mut service = Service::spawn_configured(
            fixture.directory.clone(),
            fixture.scope,
            move |_, _, _, _| {
                started.send(()).expect("original operation started");
                gate.recv_timeout(Duration::from_secs(5))
                    .expect("release original operation");
                Err(LookupError::Missing)
            },
            Box::new(super::super::query::QueryCache::prepare),
            Some(thread::current()),
        )
        .expect("ordinary notification service");
        let budget = MemoryIoBudget::new(
            fixture.reference.task(),
            crate::autonomous_sim::tests::at(0),
        )
        .expect("original finite budget");
        let id = service
            .submit(&fixture.reference, Some(budget))
            .expect("one original credit");
        arrival
            .recv_timeout(Duration::from_secs(5))
            .expect("actual active work");
        thread::sleep(Duration::from_millis(110));
        assert!(matches!(service.poll(&id), Ok(Poll::Expired)));
        assert_eq!(service.outstanding(), 1);
        release.send(()).expect("complete same original work");
        let limit = Instant::now() + Duration::from_secs(5);
        loop {
            match service.poll(&id).expect("same original identity") {
                Poll::Complete(result) => {
                    assert!(matches!(*result, Err(ServiceError::Expired)));
                    break;
                }
                Poll::Pending | Poll::Expired => {
                    assert!(Instant::now() < limit);
                    thread::park_timeout(Duration::from_millis(10));
                }
            }
        }
        assert_eq!(service.outstanding(), 0);
        service.close();
    }
}
