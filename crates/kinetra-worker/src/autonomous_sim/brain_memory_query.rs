//! Original-owner nonblocking Memory query composition in the local Sim session.
use super::super::{
    AutonomousSim, OwnerError,
    evidence::{
        self, EvidenceCapture, MemoryLookupError, MemoryLookupId, MemoryLookupPoll,
        MemoryLookupService, MemoryLookupValue,
    },
    setup,
};
use super::{Input, emit_checkpoint};
use kinetra_agent::{
    AgentMemoryQueries, AgentMemoryReadAdmission, AgentMemorySnapshot, AgentMemoryUnavailable,
    AgentMemoryView, AgentMemoryWireRead,
};
use kinetra_core::{
    CorrelationId, MemoryConditions, MemoryQuery, MemoryScope, StateVersion, Timestamp,
};
use kinetra_platform::process::{MEMORY_IO_SLOTS, MemoryIoBudget};
use kinetra_protocol::{
    AgentMemoryQueryRequest, AgentMemoryRejectionCode, MemoryQueryArchive, MemoryQueryOutcome,
};
use std::fmt::Write as _;
const LOCAL_MEMORY_ARCHIVE_BYTES: usize = 7500;
#[derive(Clone, Copy)]
pub(super) struct DeliveryWindow {
    started: std::time::Instant,
    deadline: std::time::Instant,
}
impl DeliveryWindow {
    fn original(read: &AgentMemoryWireRead) -> Self {
        Self {
            started: read.wall_started_at(),
            deadline: read.wall_deadline(),
        }
    }
}
struct Pending {
    input: Input,
    read: AgentMemoryWireRead,
    id: MemoryLookupId,
}
pub(super) struct Queries {
    facade: AgentMemoryQueries,
    service: MemoryLookupService,
    scope: MemoryScope,
    pending: Option<Pending>,
    delivered: Option<MemoryQueryArchive>,
    retired: [Option<MemoryLookupId>; MEMORY_IO_SLOTS],
}
impl Queries {
    pub(super) fn prewarm(
        &mut self,
        hint: &super::super::evidence::PreparedTaskProgress,
    ) -> Result<bool, OwnerError> {
        setup::build(
            "bounded progress preparation enqueue",
            self.service.prewarm(hint),
        )
    }
    pub(super) fn bind(
        owner: &AutonomousSim,
        scope: MemoryScope,
        directory: std::path::PathBuf,
    ) -> Result<Self, OwnerError> {
        Ok(Self {
            facade: setup::build(
                "original Memory facade",
                AgentMemoryQueries::new(scope, owner.task.declaration().clone()),
            )?,
            service: setup::build(
                "ordinary Memory query worker",
                MemoryLookupService::spawn_notifying_owner(
                    directory,
                    scope,
                    std::thread::current(),
                ),
            )?,
            scope,
            pending: None,
            delivered: None,
            retired: std::array::from_fn(|_| None),
        })
    }
    /// Only called after an actual successful local response write; never prepared-only history.
    pub(super) fn delivered(&mut self, archive: &MemoryQueryArchive) {
        if matches!(archive.outcome(), MemoryQueryOutcome::Response(_)) {
            self.delivered = Some(archive.clone());
        }
    }
    pub(super) fn original(&self) -> Option<&MemoryQueryArchive> {
        self.delivered.as_ref()
    }
    /// Shares the existing finite ordinary service; no new query credit or deadline renewal.
    pub(super) fn recapture(
        &mut self,
        query: MemoryQuery,
        budget: MemoryIoBudget,
    ) -> Result<MemoryLookupId, MemoryLookupError> {
        if self.pending.is_some() {
            return Err(MemoryLookupError::Capacity);
        }
        let expected = self
            .delivered
            .as_ref()
            .and_then(|archive| match archive.outcome() {
                MemoryQueryOutcome::Response(response) => {
                    response.hits().map(kinetra_core::MemorySnapshot::records)
                }
                MemoryQueryOutcome::Rejected(_) => None,
            })
            .unwrap_or(&[]);
        self.service.submit_context(query, budget, expected)
    }
    pub(super) fn poll_context(
        &mut self,
        id: &MemoryLookupId,
    ) -> Result<MemoryLookupPoll, MemoryLookupError> {
        let result = self.service.poll(id)?;
        if matches!(result, MemoryLookupPoll::Expired) {
            let retired = self
                .retired
                .iter_mut()
                .find(|r| r.is_none())
                .ok_or(MemoryLookupError::Capacity)?;
            *retired = Some(id.clone());
        }
        Ok(result)
    }
    pub(super) fn begin(
        &mut self,
        owner: &mut AutonomousSim,
        input: Input,
        text: &str,
        now: impl Fn() -> Timestamp,
    ) -> Result<Option<(Input, MemoryQueryArchive, Option<DeliveryWindow>)>, OwnerError> {
        let requested = now();
        let request = setup::build(
            "original Memory request",
            AgentMemoryQueryRequest::new(
                CorrelationId::new(u128::from(input.index) + 1).ok_or(OwnerError::Scope)?,
                owner.task.declaration().clone(),
                requested,
                text,
            ),
        )?;
        // Independently commissioned fixed Sim body/profile; never model-selected conditions.
        let conditions = current_conditions(owner)?;
        let read = match setup::build(
            "original Memory admission",
            self.facade
                .begin_request(&mut owner.task, request, Some(conditions), now()),
        )? {
            AgentMemoryReadAdmission::Rejected(rejected) => {
                return Ok(Some((
                    input,
                    MemoryQueryArchive::new(MemoryQueryOutcome::Rejected(rejected)),
                    None,
                )));
            }
            AgentMemoryReadAdmission::Admitted(read) => *read,
        };
        if self.pending.is_some() {
            return Ok(Some(self.unavailable(
                owner,
                input,
                read,
                AgentMemoryUnavailable::Capacity,
                now(),
            )?));
        }
        let Ok(budget) = MemoryIoBudget::within_query(
            owner.task.declaration().identity(),
            now(),
            read.deadline(),
            read.wall_deadline(),
        ) else {
            return Ok(Some(self.unavailable(
                owner,
                input,
                read,
                AgentMemoryUnavailable::Storage,
                now(),
            )?));
        };
        let query = setup::build(
            "trusted current Memory capture",
            MemoryQuery::new(
                self.scope,
                owner.task.declaration().identity(),
                read.request().terms(),
                Some(conditions),
                Some(evidence::retention_now()?.anchor()),
            ),
        )?;
        match self.service.submit_query(query, budget) {
            Ok(id) => {
                self.pending = Some(Pending { input, read, id });
                Ok(None)
            }
            Err(error) => {
                let reason = if matches!(error, MemoryLookupError::Capacity) {
                    AgentMemoryUnavailable::Capacity
                } else {
                    AgentMemoryUnavailable::Storage
                };
                Ok(Some(self.unavailable(owner, input, read, reason, now())?))
            }
        }
    }
    fn unavailable(
        &self,
        owner: &AutonomousSim,
        input: Input,
        read: AgentMemoryWireRead,
        reason: AgentMemoryUnavailable,
        now: Timestamp,
    ) -> Result<(Input, MemoryQueryArchive, Option<DeliveryWindow>), OwnerError> {
        let deadline = DeliveryWindow::original(&read);
        let outcome = setup::build(
            "original unavailable Memory completion",
            self.facade.finish_request(
                read,
                &owner.task,
                AgentMemoryView::Unavailable(reason),
                now,
            ),
        )?;
        Ok((input, MemoryQueryArchive::new(outcome), Some(deadline)))
    }
    /// Runs bounded non-IO polls; ordinary worker owns all file/replay work.
    pub(super) fn poll(
        &mut self,
        owner: &AutonomousSim,
        now: impl Fn() -> Timestamp,
    ) -> Result<Option<(Input, MemoryQueryArchive, Option<DeliveryWindow>)>, OwnerError> {
        for retired in &mut self.retired {
            if let Some(id) = retired {
                if matches!(
                    self.service.poll(id),
                    Ok(MemoryLookupPoll::Complete(_)) | Err(_)
                ) {
                    *retired = None;
                }
            }
        }
        let Some(pending) = &self.pending else {
            return Ok(None);
        };
        let result = match self.service.poll(&pending.id) {
            Ok(MemoryLookupPoll::Pending) => return Ok(None),
            Ok(MemoryLookupPoll::Expired) => {
                let retired = self
                    .retired
                    .iter_mut()
                    .find(|r| r.is_none())
                    .ok_or(OwnerError::Scope)?;
                *retired = Some(pending.id.clone());
                Err(MemoryLookupError::Expired)
            }
            Ok(MemoryLookupPoll::Complete(result)) => *result,
            Err(error) => Err(error),
        };
        let pending = self.pending.take().ok_or(OwnerError::Scope)?;
        let wall_deadline = DeliveryWindow::original(&pending.read);
        let outcome = match result {
            Ok(MemoryLookupValue::Query(captured)) => {
                let snapshot = AgentMemorySnapshot::new(&captured.snapshot);
                setup::build(
                    "original Memory final delivery check",
                    self.facade.finish_request(
                        pending.read,
                        &owner.task,
                        AgentMemoryView::Ready {
                            snapshot: &snapshot,
                            sources: captured.as_ref(),
                            conditions: Some(current_conditions(owner)?),
                            retention_now: Some(evidence::retention_now()?.anchor()),
                        },
                        now(),
                    ),
                )?
            }
            Ok(MemoryLookupValue::Source(_) | MemoryLookupValue::Prepared) => {
                return Err(OwnerError::Scope);
            }
            Err(_) => setup::build(
                "original unavailable Memory completion",
                self.facade.finish_request(
                    pending.read,
                    &owner.task,
                    AgentMemoryView::Unavailable(AgentMemoryUnavailable::Storage),
                    now(),
                ),
            )?,
        };
        Ok(Some((
            pending.input,
            MemoryQueryArchive::new(outcome),
            Some(wall_deadline),
        )))
    }
    /// Records explicit original completion/refusal after task closure without waiting for IO.
    pub(super) fn close(
        &mut self,
        owner: &AutonomousSim,
        now: Timestamp,
    ) -> Result<Option<(Input, MemoryQueryArchive)>, OwnerError> {
        self.service.close();
        let Some(pending) = self.pending.take() else {
            return Ok(None);
        };
        let outcome = setup::build(
            "closed original Memory query",
            self.facade.finish_request(
                pending.read,
                &owner.task,
                AgentMemoryView::Unavailable(AgentMemoryUnavailable::Storage),
                now,
            ),
        )?;
        Ok(Some((pending.input, MemoryQueryArchive::new(outcome))))
    }
}
pub(super) fn deliver(
    evidence: &mut Option<EvidenceCapture>,
    owner: &AutonomousSim,
    input: &Input,
    archive: &MemoryQueryArchive,
    window: Option<DeliveryWindow>,
    now: &impl Fn() -> Timestamp,
) -> Result<MemoryQueryArchive, OwnerError> {
    if let Some(recording) = evidence.as_mut() {
        recording.memory_record(input.index, archive, owner)?;
    }
    let prepared = setup::build("complete prepared Memory response", archive.encode())?;
    let refusal = match (archive.outcome(), window) {
        (MemoryQueryOutcome::Response(_), Some(window))
            if std::time::Instant::now() >= window.deadline =>
        {
            Some(AgentMemoryRejectionCode::Expired)
        }
        (MemoryQueryOutcome::Response(_), Some(_))
            if prepared.len() > LOCAL_MEMORY_ARCHIVE_BYTES =>
        {
            Some(AgentMemoryRejectionCode::Capacity)
        }
        _ => None,
    };
    let delivered = if let Some(code) = refusal {
        let MemoryQueryOutcome::Response(response) = archive.outcome() else {
            return Err(OwnerError::Scope);
        };
        let window = window.ok_or(OwnerError::Scope)?;
        let rejected = setup::build(
            "original Memory delivery refusal",
            kinetra_protocol::AgentMemoryQueryRejected::new(
                response.request().clone(),
                now(),
                code,
                Some((response.ordinal(), response.query_ordinal())),
            )
            .and_then(|rejected| rejected.with_wall_elapsed(window.started.elapsed())),
        )?;
        let refused = MemoryQueryArchive::new(MemoryQueryOutcome::Rejected(Box::new(rejected)));
        if let Some(recording) = evidence.as_mut() {
            match code {
                AgentMemoryRejectionCode::Expired => {
                    recording.memory_expired_record(input.index, &refused, owner)?;
                }
                AgentMemoryRejectionCode::Capacity => {
                    recording.memory_capacity_record(input.index, &refused, owner)?;
                }
                _ => return Err(OwnerError::Scope),
            }
        }
        refused
    } else {
        archive.clone()
    };
    let feedback = if refusal.is_none() {
        encoded_feedback(&prepared)?
    } else {
        encoded_feedback(&setup::build(
            "complete Memory refusal",
            delivered.encode(),
        )?)?
    };
    emit_checkpoint(&feedback, owner, evidence, input, now)?;
    Ok(delivered)
}
fn encoded_feedback(bytes: &[u8]) -> Result<String, OwnerError> {
    if bytes.len() > LOCAL_MEMORY_ARCHIVE_BYTES {
        return Err(OwnerError::Scope);
    }
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut hex, "{byte:02x}").map_err(|_| OwnerError::Scope)?;
    }
    Ok(format!(
        "{{\"memory_query_archive_hex\":\"{hex}\",\"historical_record\":true,\"execution_authority\":false}}"
    ))
}

pub(super) fn current_conditions(owner: &AutonomousSim) -> Result<MemoryConditions, OwnerError> {
    setup::build(
        "current commissioned Sim Memory profile",
        MemoryConditions::new(StateVersion::new(1), owner.descriptor.revision()),
    )
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::{at, owner};
    use super::super::{context_capture, context_memory};
    use super::*;
    use kinetra_core::RobotId;
    use kinetra_protocol::{AgentContextRejectionCode, ContextQueryOutcome};
    use std::os::unix::fs::DirBuilderExt;
    #[test]
    fn late_prepared_memory_is_retained_but_only_charged_expiry_is_delivered() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-memory-delivery-{}-{nonce}",
            std::process::id()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .expect("explicit private repository");
        let directory = directory.canonicalize().expect("canonical repository");
        let mut owner = delivery_owner();
        let at = delivery_at;
        let scope = MemoryScope::new(
            owner.task.declaration().identity().principal(),
            kinetra_core::RobotId::new(77).expect("operator robot"),
        )
        .expect("scope");
        let snapshot =
            kinetra_core::MemorySnapshot::new(scope, kinetra_core::MemoryRevision::FIRST, &[], &[])
                .expect("explicit initial snapshot");
        drop(
            kinetra_platform::process::MemoryArchiveStore::create(&directory, &snapshot)
                .expect("closed original writer"),
        );
        let evidence_directory = directory.join("query-evidence");
        let mut capture =
            EvidenceCapture::new_session(&owner, at(0).domain().id(), evidence_directory.clone())
                .expect("original query evidence");
        capture
            .bind_context_scope(scope)
            .expect("original robot scope");
        let mut queries =
            Queries::bind(&owner, scope, directory.clone()).expect("actual ordinary query worker");
        let input = Input {
            index: 1,
            received: at(0),
            bytes: b"memory World".to_vec(),
            complete: true,
            fault: None,
        };
        assert!(
            queries
                .begin(&mut owner, input, "World", || at(0))
                .expect("original admission")
                .is_none()
        );
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let (input, archive, _) = loop {
            if let Some(result) = queries
                .poll(&owner, || at(0))
                .expect("actual ordinary completion")
            {
                break result;
            }
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(std::time::Duration::from_millis(1));
        };
        assert!(matches!(archive.outcome(), MemoryQueryOutcome::Response(_)));
        record_delivery_inputs(&mut capture, &input);
        let mut evidence = Some(capture);
        let end = std::time::Instant::now();
        let delivered = deliver(
            &mut evidence,
            &owner,
            &input,
            &archive,
            Some(DeliveryWindow {
                started: end
                    .checked_sub(std::time::Duration::from_millis(100))
                    .expect("controlled elapsed wait"),
                deadline: end,
            }),
            &|| at(0),
        )
        .expect("explicit late refusal, session remains usable");
        assert_expired_delivery(&evidence_directory, &archive, &delivered);
        queries.delivered(&delivered);
        assert!(queries.original().is_none());
        assert_eq!(owner.task.memory_queries_used(), 1);
        println!(
            "memory_delivery_expiry prepared_retained=true expired_cold_reopened=true original_charge=1 no_renewal=true no_context_authority=true session_preserved=true provider=none"
        );
        assert_eq!(
            owner
                .task
                .used(kinetra_runtime::TaskWorkKind::MotionAttempt),
            0
        );
        queries
            .close(&owner, at(0))
            .expect("nonblocking original shutdown");
        reap_query_worker(&mut queries);
        drop(queries);
        drop(evidence);
        std::fs::remove_dir_all(directory).expect("own closed repository/evidence");
    }
    fn delivery_at(n: u64) -> Timestamp {
        Timestamp::from_nanos(
            kinetra_core::ClockDomain::monotonic(1).expect("local clock"),
            n,
        )
    }
    fn delivery_owner() -> AutonomousSim {
        let original = owner().task.declaration().clone();
        let identity = original.identity();
        let declaration = kinetra_core::TaskDeclaration::new(
            kinetra_core::TaskIdentity::new(
                identity.id(),
                identity.session(),
                identity.principal(),
                delivery_at(0),
                delivery_at(180_000_000_000),
            )
            .expect("local task identity"),
            original.goal().clone(),
            original.limits(),
        )
        .expect("same task with actual local clock kind");
        AutonomousSim::new(declaration).expect("original Sim owner")
    }
    fn reap_query_worker(queries: &mut Queries) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !queries
            .service
            .try_join()
            .expect("actual ordinary worker exit")
        {
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    fn record_delivery_inputs(capture: &mut EvidenceCapture, input: &Input) {
        capture
            .command_record(
                0,
                delivery_at(0),
                delivery_at(0),
                kinetra_protocol::TaskCommandEvent::Input {
                    bytes: b"record".to_vec(),
                    complete: true,
                },
            )
            .expect("recording causal input");
        capture
            .command_record(
                input.index,
                delivery_at(0),
                delivery_at(0),
                kinetra_protocol::TaskCommandEvent::Input {
                    bytes: input.bytes.clone(),
                    complete: true,
                },
            )
            .expect("original causal input");
    }
    fn assert_expired_delivery(
        directory: &std::path::Path,
        archive: &MemoryQueryArchive,
        delivered: &MemoryQueryArchive,
    ) {
        let MemoryQueryOutcome::Rejected(rejected) = delivered.outcome() else {
            panic!("late history cannot be delivered");
        };
        assert_eq!(
            rejected.code(),
            kinetra_protocol::AgentMemoryRejectionCode::Expired
        );
        assert_eq!(rejected.request(), archive.outcome().request());
        assert_eq!(rejected.charge(), Some((1, 1)));
        assert!(
            rejected.wall_elapsed().expect("actual original wait")
                >= std::time::Duration::from_millis(100)
        );
        let delivered_cold = MemoryQueryArchive::read_from(
            &mut std::fs::File::open(directory.join("memory-expired-1.pb"))
                .expect("original refusal retained"),
        )
        .expect("strict refusal");
        assert_eq!(&delivered_cold, delivered);
        let cold = MemoryQueryArchive::read_from(
            &mut std::fs::File::open(directory.join("memory-query-1.pb"))
                .expect("original prepared query retained"),
        )
        .expect("strict original prepared record");
        assert_eq!(&cold, archive);
    }
    struct NoSources;
    impl kinetra_core::MemorySource for NoSources {
        fn inspect(
            &self,
            _: &kinetra_core::MemorySourceReference,
            _: &kinetra_core::MemoryRecord,
        ) -> kinetra_core::MemorySourceStatus {
            panic!("empty original query must not inspect sources");
        }
    }
    fn controlled_original_query(
        owner: &mut AutonomousSim,
        scope: MemoryScope,
    ) -> (AgentMemoryQueries, MemoryQueryArchive) {
        use kinetra_core::{MemoryRevision, MemorySnapshot};
        let facade = AgentMemoryQueries::new(scope, owner.task.declaration().clone())
            .expect("original memory binding");
        let request = AgentMemoryQueryRequest::new(
            CorrelationId::new(1).expect("cause"),
            owner.task.declaration().clone(),
            at(0),
            "",
        )
        .expect("original request");
        let conditions = current_conditions(owner).expect("profile");
        let AgentMemoryReadAdmission::Admitted(read) = facade
            .begin_request(&mut owner.task, request, Some(conditions), at(0))
            .expect("original admission")
        else {
            panic!("original memory admission");
        };
        let snapshot = AgentMemorySnapshot::new(
            &MemorySnapshot::new(scope, MemoryRevision::FIRST, &[], &[]).expect("bounded fixture"),
        );
        let archive = MemoryQueryArchive::new(
            facade
                .finish_request(
                    *read,
                    &owner.task,
                    AgentMemoryView::Ready {
                        snapshot: &snapshot,
                        sources: &NoSources,
                        conditions: Some(conditions),
                        retention_now: Some(
                            evidence::retention_now().expect("wall anchor").anchor(),
                        ),
                    },
                    at(0),
                )
                .expect("controlled original response"),
        );
        (facade, archive)
    }
    fn held_service(
        owner: &AutonomousSim,
        scope: MemoryScope,
        directory: &std::path::Path,
    ) -> (MemoryLookupService, std::sync::mpsc::SyncSender<()>) {
        use kinetra_core::{MemorySourceKind, MemorySourceReference};
        let (started_tx, started_rx) = std::sync::mpsc::sync_channel(1);
        let (release_tx, release_rx) = std::sync::mpsc::sync_channel(1);
        let mut service =
            MemoryLookupService::spawn_held(directory.to_path_buf(), scope, started_tx, release_rx)
                .expect("ordinary paused source worker");
        let reference = MemorySourceReference::new(
            scope,
            owner.task.declaration().identity(),
            MemorySourceKind::Task,
            [1; 32],
            StateVersion::new(1),
            at(0),
        )
        .expect("independent test gate identity");
        let _held = service
            .submit(&reference, None)
            .expect("one ordinary source slot");
        started_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("specific IO worker confirmed blocked");
        (service, release_tx)
    }
    fn held_directory() -> std::path::PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "kinetra-context-held-{}-{nonce}",
            std::process::id()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .expect("private ordinary IO fixture");
        directory
    }
    fn held_context(stop: bool) {
        let directory = held_directory();
        let mut owner = owner();
        owner
            .refresh_world(at(0), std::time::Duration::from_secs(30))
            .expect("current actual Sim");
        let scope = MemoryScope::new(
            owner.task.declaration().identity().principal(),
            RobotId::new(77).expect("robot"),
        )
        .expect("scope");
        let (facade, archive) = controlled_original_query(&mut owner, scope);
        let (service, release_tx) = held_service(&owner, scope, &directory);
        let mut memory = Queries {
            facade,
            service,
            scope,
            pending: None,
            delivered: None,
            retired: std::array::from_fn(|_| None),
        };
        memory.delivered(&archive); // Controlled local-delivery fixture, not a real process claim.
        let queries =
            context_capture::bind(&owner, scope.robot(), at(0)).expect("original Context scope");
        let input = Input {
            index: 2,
            received: at(0),
            bytes: b"context".to_vec(),
            complete: true,
            fault: None,
        };
        let context_memory::Started::Pending(pending) =
            context_memory::begin(&queries, &mut memory, &mut owner, input, &|| at(0), None)
                .expect("original Context reservation")
        else {
            panic!("queued behind specific held source");
        };
        let mut pending = Some(pending);
        assert!(
            context_memory::poll(
                &mut pending,
                &queries,
                &mut memory,
                &mut owner,
                &|| at(0),
                None
            )
            .expect("nonblocking poll")
            .is_none()
        );
        let archive = if stop {
            owner
                .cancel(at(0))
                .expect("actual Sim stop independent of IO");
            context_memory::close(&mut pending, &queries, &mut owner, &|| at(0), None)
                .expect("nonblocking charged closure")
                .expect("original pending record")
                .1
        } else {
            std::thread::sleep(std::time::Duration::from_millis(120));
            context_memory::poll(
                &mut pending,
                &queries,
                &mut memory,
                &mut owner,
                &|| at(0),
                None,
            )
            .expect("unchanged original deadline")
            .expect("late original refusal")
            .1
        };
        let ContextQueryOutcome::Rejected(rejected) = archive.outcome() else {
            panic!("held IO cannot produce available context");
        };
        assert_eq!(
            rejected.code(),
            if stop {
                AgentContextRejectionCode::Closed
            } else {
                AgentContextRejectionCode::Expired
            }
        );
        assert_eq!(rejected.ordinal(), Some(3));
        assert_eq!(owner.task.memory_queries_used(), 1);
        assert_eq!(owner.retained_steps, 0);
        assert!(pending.is_none());
        assert_eq!(
            memory.service.outstanding(),
            2,
            "expired/cancelled work retains credits until actual IO completion"
        );
        release_service(&mut memory, &release_tx, directory);
    }
    fn release_service(
        memory: &mut Queries,
        release_tx: &std::sync::mpsc::SyncSender<()>,
        directory: std::path::PathBuf,
    ) {
        memory.service.close();
        release_tx
            .send(())
            .expect("release specific original IO worker");
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !memory
            .service
            .try_join()
            .expect("reap same ordinary worker")
        {
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        std::fs::remove_dir_all(directory).expect("closed own test directory");
    }
    #[test]
    fn context_stop_closes_original_charged_reservation_while_same_ordinary_source_worker_is_held()
    {
        held_context(true);
    }
    #[test]
    fn context_io_inherits_original_wall_deadline_even_when_simulation_clock_is_paused() {
        held_context(false);
    }
    #[test]
    fn context_current_capture_capacity_is_explicit_and_does_not_recharge_original_memory() {
        use kinetra_core::{
            ContextMemoryHealth, ContextMemoryUnavailable, MemorySourceKind, MemorySourceReference,
        };
        let directory = held_directory();
        let mut owner = owner();
        owner
            .refresh_world(at(0), std::time::Duration::from_secs(30))
            .expect("current actual Sim");
        let scope = MemoryScope::new(
            owner.task.declaration().identity().principal(),
            RobotId::new(77).expect("robot"),
        )
        .expect("scope");
        let (facade, archive) = controlled_original_query(&mut owner, scope);
        let (service, release_tx) = held_service(&owner, scope, &directory);
        let mut memory = Queries {
            facade,
            service,
            scope,
            pending: None,
            delivered: None,
            retired: std::array::from_fn(|_| None),
        };
        memory.delivered(&archive);
        let reference = MemorySourceReference::new(
            scope,
            owner.task.declaration().identity(),
            MemorySourceKind::Task,
            [1; 32],
            StateVersion::new(1),
            at(0),
        )
        .expect("ordinary gate");
        for _ in 1..MEMORY_IO_SLOTS {
            memory
                .service
                .submit(&reference, None)
                .expect("finite original credit");
        }
        let queries =
            context_capture::bind(&owner, scope.robot(), at(0)).expect("original Context scope");
        let input = Input {
            index: 2,
            received: at(0),
            bytes: b"context".to_vec(),
            complete: true,
            fault: None,
        };
        let context_memory::Started::Ready(_, context, _) =
            context_memory::begin(&queries, &mut memory, &mut owner, input, &|| at(0), None)
                .expect("charged capacity response")
        else {
            panic!("no unbounded overflow work");
        };
        let ContextQueryOutcome::Response(response) = context.outcome() else {
            panic!("explicit unavailable context");
        };
        assert_eq!(
            response.archive().recorded_packet().memory().health(),
            ContextMemoryHealth::Unavailable(ContextMemoryUnavailable::Capacity)
        );
        assert_eq!(response.ordinal(), 3);
        assert_eq!(owner.task.memory_queries_used(), 1);
        assert_eq!(memory.service.outstanding(), MEMORY_IO_SLOTS);
        owner.cancel(at(0)).expect("stop independent of full queue");
        release_service(&mut memory, &release_tx, directory);
    }
}
