//! Original per-child World/physical capture after control, before new admission.
//! This is mechanism evidence, not a complete task journal or replay permission.
use super::{AutonomousSim, EVENT_CAPACITY, OwnerError, SOURCE_CAPACITY, setup};
use kinetra_core::ClockId;
use kinetra_protocol::{
    EpisodeArchive, TaskOriginArchive, TaskTransitionArchive, WorldEpisodeArchive,
    WorldSourceArchive,
};
use kinetra_runtime::{
    WorldChildOutcome, WorldChildSettlementAdapter, WorldReplayConfig, WorldSourceHistory,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::PathBuf,
};

#[path = "context_receipt_sources.rs"]
mod context_receipts;
pub(super) use context_receipts::ContextReceipts;
use context_receipts::RecordedWorldChild;

type ChildArchive = WorldEpisodeArchive<EVENT_CAPACITY, SOURCE_CAPACITY, 1>;

pub(super) struct EvidenceCapture {
    directory: PathBuf,
    origin: TaskOriginArchive,
    written: usize,
    closed: bool,
    outcomes: Vec<WorldChildOutcome>,
    original_sources: Vec<RecordedWorldChild>,
    receipt_scope: Option<kinetra_core::MemoryScope>,
    checkpoints: usize,
    command_records: u16,
    command_inputs: u16,
    progress_repository: Option<PathBuf>,
    progress_record: Option<kinetra_core::MemoryRecord>,
    progress_events: usize,
    progress_prepared: Option<memory_export::PreparedTaskProgress>,
}
impl EvidenceCapture {
    pub(super) fn progress_prepared(&self) -> Option<&memory_export::PreparedTaskProgress> {
        self.progress_prepared.as_ref()
    }
    pub(super) fn progress_revision(&self) -> Option<kinetra_core::MemoryRevision> {
        self.progress_record
            .as_ref()
            .map(kinetra_core::MemoryRecord::revision)
    }
    pub(super) fn new(
        owner: &AutonomousSim,
        clock: ClockId,
        directory: PathBuf,
    ) -> Result<Self, OwnerError> {
        let capture = Self::new_session(owner, clock, directory)?;
        println!(
            "task_origin_archive=true original_home=true synced_closed_reopened=true task_journal=false"
        );
        Ok(capture)
    }
    pub(super) fn new_session(
        owner: &AutonomousSim,
        clock: ClockId,
        directory: PathBuf,
    ) -> Result<Self, OwnerError> {
        // Caller owns this local destination. An existing or partial directory is
        // never reused, including when an earlier qualification failed.
        setup::build(
            "exclusive evidence directory",
            fs::DirBuilder::new().mode(0o700).create(&directory),
        )?;
        let parent = directory
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        setup::build(
            "evidence parent sync",
            File::open(parent).and_then(|f| f.sync_all()),
        )?;
        let origin =
            super::qualification::persist_origin(owner, clock, &directory.join("origin.pb"))?;
        Ok(Self {
            directory,
            origin,
            receipt_scope: None,
            original_sources: Vec::with_capacity(usize::from(
                owner.task.declaration().limits().motion_attempts(),
            )),
            written: 0,
            closed: false,
            checkpoints: 0,
            command_records: 0,
            command_inputs: 0,
            progress_repository: None,
            progress_record: None,
            progress_events: 0,
            progress_prepared: None,
            outcomes: Vec::with_capacity(usize::from(
                owner.task.declaration().limits().motion_attempts(),
            )),
        })
    }
    pub(super) fn step(
        &mut self,
        owner: &AutonomousSim,
        expected: &WorldChildOutcome,
    ) -> Result<(), OwnerError> {
        // Never run with an active actuator step. Full original iterators and
        // producer sequences are retained; any recorder loss blocks publication.
        if owner.active.is_some() || owner.retained_steps != self.written + 1 {
            return Err(OwnerError::Scope);
        }
        let execution = &owner.steps[self.written];
        if execution.event_loss().is_some() || owner.source.loss().is_some() {
            return Err(OwnerError::Scope);
        }
        let physical = execution.events().copied().collect::<Vec<_>>();
        let physical_count = physical
            .last()
            .and_then(|e| e.sequence().get().checked_add(1))
            .ok_or(OwnerError::Scope)?;
        let source_count = owner.source.next_sequence().ok_or(OwnerError::Scope)?.get();
        let source = owner.source.events().copied().collect::<Vec<_>>();
        let archive = setup::build(
            "original child bundle",
            WorldEpisodeArchive::new(
                setup::build(
                    "complete physical archive",
                    EpisodeArchive::<EVENT_CAPACITY, 1>::new(
                        self.origin.runtime_id(),
                        self.origin.generation(),
                        physical,
                        physical_count,
                        None,
                    ),
                )?,
                setup::build(
                    "complete World source archive",
                    WorldSourceArchive::<SOURCE_CAPACITY>::new(
                        self.origin.runtime_id(),
                        self.origin.generation(),
                        source,
                        source_count,
                    ),
                )?,
            ),
        )?;
        let path = self.directory.join(format!("step-{}.pb", self.written));
        let mut file = setup::build(
            "exclusive child file",
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path),
        )?;
        setup::build("child archive write", archive.write_to(&mut file))?;
        setup::build("child archive sync", file.sync_all())?;
        setup::build(
            "child directory sync",
            File::open(&self.directory).and_then(|f| f.sync_all()),
        )?;
        drop(file);
        let (reopened, digest) = setup::build(
            "independent child reopen",
            ChildArchive::read_from_with_digest(&mut setup::build(
                "child reopen",
                File::open(path),
            )?),
        )?;
        let original_bytes = setup::build("original child bytes", archive.encode())?;
        if original_bytes != setup::build("reopened child bytes", reopened.encode())? {
            return Err(OwnerError::Scope);
        }
        let history = setup::build(
            "original reopened World history",
            WorldSourceHistory::new(reopened.source().events(), source_count, None),
        )?;
        let outcome = setup::build(
            "reopened original causal outcome",
            WorldChildSettlementAdapter::world_outcome::<3>(
                reopened.execution().execution_id(),
                reopened.execution().events(),
                None,
                history,
                WorldReplayConfig::new(owner.profile, setup::verifier()?),
            ),
        )?;
        if &outcome != expected
            || reopened.execution().runtime_id() != self.origin.runtime_id()
            || reopened.execution().generation() != self.origin.generation()
        {
            return Err(OwnerError::Scope);
        }
        if self.outcomes.len() == self.outcomes.capacity() {
            return Err(OwnerError::Scope);
        }
        let stamp =
            RecordedWorldChild::new(&reopened, digest, owner.profile, original_bytes.len())?;
        if self.original_sources.len() == self.original_sources.capacity() {
            return Err(OwnerError::Scope);
        }
        super::goal_sources::persist_slot(owner, self.written, &self.origin, &self.directory)?;
        self.original_sources.push(stamp);
        self.outcomes.push(outcome);
        self.transitions(owner, format!("task-prefix-{}.pb", self.written))?;
        self.written += 1;
        Ok(())
    }
    // A command prefix may contain no physical children. All original semantic
    // budgets and stop transitions are replayed against the retained root.
    pub(super) fn checkpoint(&mut self, owner: &AutonomousSim) -> Result<usize, OwnerError> {
        if owner.active.is_some() || owner.retained_steps != self.written || self.checkpoints >= 66
        {
            return Err(OwnerError::Scope);
        }
        let index = self.checkpoints;
        // Burn the filename before any fallible publication; never retry a torn prefix.
        self.checkpoints += 1;
        let count = owner.source.next_sequence().ok_or(OwnerError::Scope)?.get();
        if owner.source.loss().is_some() {
            return Err(OwnerError::Scope);
        }
        if count > 0 {
            self.world_checkpoint(owner, index, count)?;
        } else if owner.source.events().next().is_some() {
            return Err(OwnerError::Scope);
        }
        self.transitions(owner, format!("session-prefix-{index}.pb"))?;
        self.publish_task_progress(owner, index)?;
        Ok(index)
    }
    /// Publishes a complete original Context record only while the control owner is idle.
    /// Cold byte equality to the complete typed encoding proves persistence integrity;
    /// it never establishes current observations or source authentication.
    pub(super) fn context_record(
        &self,
        input: u16,
        archive: &kinetra_protocol::ContextQueryArchive,
        owner: &AutonomousSim,
    ) -> Result<(), OwnerError> {
        self.context_record_named(input, archive, owner, "context-query")
    }
    pub(super) fn context_expired_record(
        &self,
        input: u16,
        archive: &kinetra_protocol::ContextQueryArchive,
        owner: &AutonomousSim,
    ) -> Result<(), OwnerError> {
        self.context_record_named(input, archive, owner, "context-expired")
    }
    fn context_record_named(
        &self,
        input: u16,
        archive: &kinetra_protocol::ContextQueryArchive,
        owner: &AutonomousSim,
        name: &str,
    ) -> Result<(), OwnerError> {
        if owner.active.is_some()
            || archive.outcome().request().declaration() != owner.task.declaration()
        {
            return Err(OwnerError::Scope);
        }
        let bytes = setup::build("complete context query encoding", archive.encode())?;
        let path = self.directory.join(format!("{name}-{input}.pb"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = setup::build("exclusive context query", options.open(&path))?;
        setup::build("complete context query", file.write_all(&bytes))?;
        setup::build("flush context query", file.flush())?;
        setup::build("sync context query", file.sync_all())?;
        let directory = setup::build("open context directory", File::open(&self.directory))?;
        setup::build("sync context directory", directory.sync_all())?;
        drop(file);
        let mut cold = setup::build("cold context query", File::open(&path))?;
        verify_context_record_bytes(&mut cold, &bytes)
    }
    pub(super) fn memory_record(
        &self,
        input: u16,
        archive: &kinetra_protocol::MemoryQueryArchive,
        owner: &AutonomousSim,
    ) -> Result<(), OwnerError> {
        self.memory_record_named(input, archive, owner, "memory-query")
    }
    pub(super) fn memory_expired_record(
        &self,
        input: u16,
        archive: &kinetra_protocol::MemoryQueryArchive,
        owner: &AutonomousSim,
    ) -> Result<(), OwnerError> {
        self.memory_record_named(input, archive, owner, "memory-expired")
    }
    pub(super) fn memory_capacity_record(
        &self,
        input: u16,
        archive: &kinetra_protocol::MemoryQueryArchive,
        owner: &AutonomousSim,
    ) -> Result<(), OwnerError> {
        self.memory_record_named(input, archive, owner, "memory-capacity")
    }
    fn memory_record_named(
        &self,
        input: u16,
        archive: &kinetra_protocol::MemoryQueryArchive,
        owner: &AutonomousSim,
        name: &str,
    ) -> Result<(), OwnerError> {
        if owner.active.is_some()
            || archive.outcome().request().declaration() != owner.task.declaration()
        {
            return Err(OwnerError::Scope);
        }
        let path = self.directory.join(format!("{name}-{input}.pb"));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = setup::build("exclusive memory query", options.open(&path))?;
        setup::build("complete memory query", archive.write_to(&mut file))?;
        setup::build("sync memory query", file.sync_all())?;
        let directory = setup::build("open memory directory", File::open(&self.directory))?;
        setup::build("sync memory directory", directory.sync_all())?;
        drop(file);
        let mut cold = setup::build("cold memory query", File::open(&path))?;
        let checked = setup::build(
            "independent memory query decode",
            kinetra_protocol::MemoryQueryArchive::read_from(&mut cold),
        )?;
        if checked != *archive {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
    fn world_checkpoint(
        &self,
        owner: &AutonomousSim,
        index: usize,
        count: u64,
    ) -> Result<(), OwnerError> {
        let source = setup::build(
            "original session World source",
            WorldSourceArchive::<SOURCE_CAPACITY>::new(
                self.origin.runtime_id(),
                self.origin.generation(),
                owner.source.events().copied().collect(),
                count,
            ),
        )?;
        let path = self.directory.join(format!("world-prefix-{index}.pb"));
        let mut file = setup::build(
            "exclusive session World file",
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path),
        )?;
        setup::build("session World write", source.write_to(&mut file))?;
        setup::build("session World sync", file.sync_all())?;
        setup::build(
            "session World directory sync",
            File::open(&self.directory).and_then(|f| f.sync_all()),
        )?;
        drop(file);
        let reopened = setup::build(
            "session World reopen",
            WorldSourceArchive::<SOURCE_CAPACITY>::read_from(&mut setup::build(
                "session World open",
                File::open(path),
            )?),
        )?;
        if setup::build("session World bytes", source.encode())?
            != setup::build("reopened session World bytes", reopened.encode())?
        {
            return Err(OwnerError::Scope);
        }
        setup::build(
            "original session World validation",
            WorldSourceHistory::new(reopened.events(), count, None),
        )?;
        Ok(())
    }
    fn transitions(&self, owner: &AutonomousSim, name: String) -> Result<(), OwnerError> {
        let journal = owner.task.journal();
        setup::build("lossless original task journal", journal.require_lossless())?;
        let records = journal
            .records()
            .map(|record| {
                setup::build(
                    "original task record encode",
                    super::transition_codec::encode(record),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let archive = setup::build(
            "complete original task prefix",
            TaskTransitionArchive::new(
                self.origin.clone(),
                records,
                journal.produced_count(),
                journal.loss_detected(),
            ),
        )?;
        let path = self.directory.join(name);
        setup::build(
            "task prefix exclusive publication",
            archive.publish_new(&path),
        )?;
        let reopened = setup::build(
            "task prefix independent reopen",
            TaskTransitionArchive::read_from(&mut setup::build(
                "task prefix reopen",
                File::open(path),
            )?),
        )?;
        let goal_config = setup::build(
            "original task replay goal limits",
            kinetra_runtime::VisitGoalConfig::new(
                setup::build(
                    "goal verification limits",
                    kinetra_runtime::MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01),
                )?,
                std::time::Duration::from_millis(100),
            ),
        )?;
        let sources = super::goal_sources::read(&self.origin, &reopened, &self.directory)?;
        let observations = sources
            .iter()
            .map(|s| s.observation().clone())
            .collect::<Vec<_>>();
        if observations != super::goal_sources::accepted(owner) {
            return Err(OwnerError::Scope);
        }
        let summary = super::transition_replay::replay_observed(
            &reopened,
            &self.origin,
            &self.outcomes,
            &owner.capabilities,
            &owner.profile,
            goal_config,
            &observations,
        )?;
        if summary.phase() != owner.phase()
            || summary.completion() != owner.goal.completion()
            || summary.physical_outcomes_replayed() != self.outcomes.len()
        {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
    // Only called before admission or after physical settlement; never in tick.
    pub(super) fn command_record(
        &mut self,
        input: u16,
        received: kinetra_core::Timestamp,
        recorded: kinetra_core::Timestamp,
        event: kinetra_protocol::TaskCommandEvent,
    ) -> Result<(), OwnerError> {
        let identity = self.origin.declaration().identity();
        let scope = setup::build(
            "original command scope",
            kinetra_protocol::TaskCommandScope::new(
                identity.id(),
                identity.session(),
                identity.declared_at().domain().id(),
            ),
        )?;
        if matches!(&event, kinetra_protocol::TaskCommandEvent::Input { .. }) {
            if input != self.command_inputs {
                return Err(OwnerError::Scope);
            }
            self.command_inputs = self
                .command_inputs
                .checked_add(1)
                .ok_or(OwnerError::Scope)?;
        }
        let index = self.command_records;
        self.command_records = self
            .command_records
            .checked_add(1)
            .ok_or(OwnerError::Scope)?;
        let record = setup::build(
            "original command record",
            kinetra_protocol::TaskCommandRecord::new(
                scope, index, input, received, recorded, event,
            ),
        )?;
        setup::build(
            "original command exclusive publication",
            record.publish_new(&self.directory.join(format!("command-{index}.pb"))),
        )
    }
    pub(super) fn close(
        &mut self,
        owner: &AutonomousSim,
        ingress: Option<kinetra_protocol::TaskCommandIngressEnd>,
        at: kinetra_core::Timestamp,
    ) -> Result<(), OwnerError> {
        if owner.active.is_some() || owner.retained_steps != self.written {
            return Err(OwnerError::Scope);
        }
        let identity = self.origin.declaration().identity();
        let scope = setup::build(
            "original close scope",
            kinetra_protocol::TaskCommandScope::new(
                identity.id(),
                identity.session(),
                identity.declared_at().domain().id(),
            ),
        )?;
        let extent = setup::build(
            "original assigned command extent",
            kinetra_protocol::TaskCommandExtent::new(self.command_records, self.command_inputs),
        )?;
        let close = setup::build(
            "original command producer closure",
            kinetra_protocol::TaskCommandCloseRecord::new(scope, extent, at, ingress),
        )?;
        setup::build(
            "exclusive command close publication",
            close.publish_new(&self.directory.join("command-close.pb")),
        )?;
        // Capture the actual settled terminal state, not a directory-discovered older prefix.
        let index = self.checkpoint(owner)?;
        let task = setup::build(
            "final task prefix reopen",
            TaskTransitionArchive::read_from(&mut setup::build(
                "final task prefix open",
                File::open(self.directory.join(format!("session-prefix-{index}.pb"))),
            )?),
        )?;
        let count = owner.source.next_sequence().ok_or(OwnerError::Scope)?.get();
        let world = if count == 0 {
            None
        } else {
            Some(setup::build(
                "final World prefix reopen",
                WorldSourceArchive::<SOURCE_CAPACITY>::read_from(&mut setup::build(
                    "final World prefix open",
                    File::open(self.directory.join(format!("world-prefix-{index}.pb"))),
                )?),
            )?)
        };
        let mut children = Vec::with_capacity(self.written);
        for child in 0..self.written {
            children.push(setup::build(
                "original physical child reopen",
                ChildArchive::read_from(&mut setup::build(
                    "original physical child open",
                    File::open(self.directory.join(format!("step-{child}.pb"))),
                )?),
            )?);
        }
        let binding = setup::build(
            "original session component binding",
            kinetra_protocol::TaskSessionCloseRecord::new(
                &close,
                u16::try_from(index).map_err(|_| OwnerError::Scope)?,
                &self.origin,
                &task,
                world.as_ref(),
                &children,
            ),
        )?;
        setup::build(
            "exclusive session close publication",
            binding.publish_new(&self.directory.join("session-close.pb"), &self.origin),
        )?;
        self.closed = true;
        Ok(())
    }
    // Ordinary pre-admission or settled IO only. These original call objects are
    // evidence, never permissions or automatic task resumption records.
    pub(super) fn call_record(
        &self,
        index: usize,
        stage: &str,
        body: &str,
        at: kinetra_core::Timestamp,
    ) -> Result<(), OwnerError> {
        use std::io::{Read, Write};
        if index >= 24 || !matches!(stage, "request" | "result") || body.len() > 16384 {
            return Err(OwnerError::Scope);
        }
        let bytes = format!(
            "BCR1 {:032x} {}\n{body}",
            at.domain().id().get(),
            at.as_nanos()
        )
        .into_bytes();
        let path = self.directory.join(format!("call-{index}-{stage}.txt"));
        let mut file = setup::build(
            "exclusive call record",
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path),
        )?;
        setup::build("original call write", file.write_all(&bytes))?;
        setup::build("original call sync", file.sync_all())?;
        setup::build(
            "call directory sync",
            File::open(&self.directory).and_then(|f| f.sync_all()),
        )?;
        drop(file);
        let file = setup::build("original call reopen", File::open(path))?;
        let mut reopened = Vec::new();
        setup::build(
            "bounded call read",
            file.take(16513).read_to_end(&mut reopened),
        )?;
        if reopened != bytes {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
    pub(super) fn finish(self) -> Result<(), OwnerError> {
        if self.written != 3 {
            return Err(OwnerError::Scope);
        }
        println!(
            "task_transition_archive=true actual_accepted_records=true prefixes=3 full_bytes=true synced_closed_reopened=true independent_original_physics=true model=none full_task_journal=false task_acceptance=false"
        );
        println!(
            "task_physical_archives=true steps=3 original_sources=true synced_closed_reopened=true causal_replay=true model=none task_journal=false task_acceptance=false"
        );
        Ok(())
    }
}

/// Compares a cold record to this owner's complete typed encoding, with a sentinel
/// beyond the exact expected extent. External readers still perform strict decoding.
pub(super) fn verify_context_record_bytes(
    source: &mut impl Read,
    expected: &[u8],
) -> Result<(), OwnerError> {
    if expected.is_empty() || expected.len() > kinetra_protocol::MAX_CONTEXT_QUERY_ARCHIVE_BYTES {
        return Err(OwnerError::Scope);
    }
    let bound = u64::try_from(expected.len()).map_err(|_| OwnerError::Scope)? + 1;
    let mut bytes = Vec::with_capacity(expected.len());
    setup::build(
        "cold context query bounded read",
        source.take(bound).read_to_end(&mut bytes),
    )?;
    setup::build(
        "cold context query differs from prepared original",
        if bytes == expected {
            Ok(())
        } else {
            Err(kinetra_protocol::ContextQueryArchiveError::Invalid)
        },
    )
}

#[path = "world_memory_export.rs"]
mod memory_export;
pub(crate) use memory_export::collect_knowledge_sources;
pub(crate) use memory_export::correct_world_memory;
pub(crate) use memory_export::expire_memory;
pub(crate) use memory_export::remove_memory;
pub(super) use memory_export::{
    MemoryLookupError, MemoryLookupId, MemoryLookupPoll, MemoryLookupService, MemoryLookupValue,
    PreparedTaskProgress, retention_now,
};

pub(crate) use memory_export::publish_knowledge;

pub(crate) use memory_export::publish_stopped_memory;

pub(super) use memory_export::{MemoryEvidenceAccess, MemoryEvidenceReader, learning_repository};
