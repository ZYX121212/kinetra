//! Pure historical receipt binding; no file, transport, model, runtime or actuator operation.
#[path = "learning_memory_dto.rs"]
mod dto;
use dto::{Health, Receipt};
use kinetra_core::{
    ClockDomain, DanceTaskDeclaration, MemoryConditions, MemoryKind, MemoryRetentionStatus,
    MemoryScope, MemorySearchTerms, PrincipalId, RobotId, SessionId, SkillRevision, StateVersion,
    TaskBudgetContract, TaskId, TaskIdentity, Timestamp,
};
use kinetra_protocol::MemoryArchive;
use serde_json::{Value, json};
use std::{error::Error, fmt, time::Duration};
/// A rejected learning-memory bridge, never a physical outcome or empty healthy history.
#[derive(Debug)]
pub enum LearningMemoryFeedbackError {
    /// Input, result or nested snapshot exceeded its fixed limit.
    Capacity,
    /// Original task, scope, charge, clocks, terms or result claims did not match.
    Binding,
    /// Closed JSON, checksum, canonical representation or hexadecimal bytes failed.
    Shape,
    /// A validated historical Memory archive could not be decoded.
    Archive(kinetra_protocol::MemoryArchiveError),
}
impl fmt::Display for LearningMemoryFeedbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "learning Memory feedback rejected: {self:?}")
    }
}
impl Error for LearningMemoryFeedbackError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Archive(e) => Some(e),
            _ => None,
        }
    }
}
type Result<T> = std::result::Result<T, LearningMemoryFeedbackError>;
/// Independently bound original dance goal and live projection counters.
/// It never reserves Worker work or grants execution permission. Reconstructing
/// this pure checker cannot reset the actual Worker's original budget.
#[derive(Debug)]
pub struct LearningMemoryBinding {
    original: DanceTaskDeclaration,
    scope: MemoryScope,
    reads: u16,
    total: u16,
    completed: Timestamp,
}
impl LearningMemoryBinding {
    /// Binds an independently selected simulation declaration and user/robot scope.
    /// # Errors
    /// Rejects non-simulation/mismatched clock epochs and a foreign principal.
    pub fn new(original: DanceTaskDeclaration, scope: MemoryScope) -> Result<Self> {
        let identity = original.identity();
        if identity.principal() != scope.principal()
            || identity.declared_at().domain().kind() != kinetra_core::ClockKind::Simulation
            || identity.declared_at().domain().id().get() != identity.session().as_u128()
        {
            return Err(LearningMemoryFeedbackError::Binding);
        }
        let completed = identity.declared_at();
        Ok(Self {
            original,
            scope,
            reads: 0,
            total: 0,
            completed,
        })
    }
    /// Decodes an explicitly configured local Worker bootstrap, without opening its paths.
    /// Operator-selected robot and local process provenance remain external bindings;
    /// parsing and SHA equality do not authenticate the producer or its body.
    /// # Errors
    /// Rejects old/incomplete, ambiguous, foreign or disabled Memory bootstraps.
    pub fn from_bootstrap(raw: &str, robot: RobotId) -> Result<Self> {
        let original = bootstrap_declaration(raw, true)?;
        let principal = original.identity().principal();
        Self::new(
            original,
            MemoryScope::new(principal, robot).map_err(|_| LearningMemoryFeedbackError::Binding)?,
        )
    }
    /// Borrows the immutable goal, including all original limits and its exclusive window.
    #[must_use]
    pub const fn original(&self) -> &DanceTaskDeclaration {
        &self.original
    }
    /// Returns independently selected user/robot scope; it is not an authentication proof.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Verifies a complete prepared Worker receipt and returns deterministic model history.
    /// Counters advance only after every check succeeds; failures never become healthy empties.
    /// This validates IO preparation times, not actual model delivery or observation freshness.
    /// # Errors
    /// Rejects ambiguity, wrong task/scope/terms, repeated/gapped read IDs, counter rollback,
    /// late Available results, invalid hits, unknown claims and substituted canonical archives.
    pub fn project(&mut self, raw: &str, terms: &MemorySearchTerms) -> Result<String> {
        self.project_version(raw, terms, Projection::Original)
    }
    /// Produces the explicit compact-v2 model view after the same complete source checks.
    /// Only the duplicate encoded snapshot is omitted from the model view. The decoded
    /// snapshot, receipt metadata and digest of the complete original query archive remain.
    /// The caller must retain the original Worker wire and record a v2 conversation root.
    /// This is historical information, never source authentication or execution authority.
    /// # Errors
    /// Returns the same binding, shape and capacity failures as [`Self::project`].
    /// A failed validation does not advance any projection counters.
    pub fn project_compact(&mut self, raw: &str, terms: &MemorySearchTerms) -> Result<String> {
        self.project_version(raw, terms, Projection::Compact)
    }
    fn project_version(
        &mut self,
        raw: &str,
        terms: &MemorySearchTerms,
        version: Projection,
    ) -> Result<String> {
        let mut wire = decode(raw.as_bytes())?
            .as_object()
            .cloned()
            .ok_or(LearningMemoryFeedbackError::Shape)?;
        let archive = wire
            .remove("memory_query_archive")
            .ok_or(LearningMemoryFeedbackError::Shape)?;
        let status: dto::Status = typed(
            wire.remove("status")
                .ok_or(LearningMemoryFeedbackError::Shape)?,
        )?;
        if wire.contains_key("memory_archive_hex") {
            return Err(LearningMemoryFeedbackError::Binding);
        }
        let envelope: dto::Envelope = typed(archive.clone())?;
        if envelope.version != 1
            || envelope.payload.len() > 24000
            || digest(envelope.payload.as_bytes())? != envelope.sha256
        {
            return Err(LearningMemoryFeedbackError::Shape);
        }
        let mut payload = decode(envelope.payload.as_bytes())?;
        if serde_json::to_string(&payload).map_err(|_| LearningMemoryFeedbackError::Shape)?
            != envelope.payload
        {
            return Err(LearningMemoryFeedbackError::Shape);
        }
        let receipt: Receipt = typed(payload.clone())?;
        let mut expected = payload
            .as_object()
            .cloned()
            .ok_or(LearningMemoryFeedbackError::Shape)?;
        expected.remove("memory_archive_hex");
        if wire != expected {
            return Err(LearningMemoryFeedbackError::Binding);
        }
        self.check(&receipt, terms, &status)?;
        let snapshot = self.snapshot(&receipt)?;
        if version == Projection::Compact {
            payload
                .as_object_mut()
                .ok_or(LearningMemoryFeedbackError::Shape)?
                .remove("memory_archive_hex");
        }
        let mut projected = json!({"learning_memory":{"receipt":payload,"snapshot":snapshot},"query_archive_digest":hex(&digest(&serde_json::to_vec(&archive).map_err(|_|LearningMemoryFeedbackError::Shape)?)?),"historical_record":true,"execution_authority":false,"current_observation":false,"fresh_state_required":true,"producer_authenticated":false,"worker_result_prepared":true,"model_delivery":"submit separately under original conversation deadline"});
        if version == Projection::Compact {
            projected["projection_profile"] = json!("learning-memory-compact-v2");
        }
        let result =
            serde_json::to_string(&projected).map_err(|_| LearningMemoryFeedbackError::Shape)?;
        if result.len() > crate::MAX_CONTEXT_BYTES {
            return Err(LearningMemoryFeedbackError::Capacity);
        }
        self.reads = receipt.memory_ordinal;
        self.total = receipt.query_ordinal;
        self.completed = Timestamp::from_nanos(
            self.original.identity().declared_at().domain(),
            receipt.completed_at_nanos,
        );
        Ok(result)
    }
    fn check(&self, r: &Receipt, terms: &MemorySearchTerms, s: &dto::Status) -> Result<()> {
        let task = self.original.identity();
        let window = task.declared_at().domain();
        let conditions = MemoryConditions::new(
            StateVersion::new(r.body_version),
            SkillRevision::new(r.skill_revision)
                .map_err(|_| LearningMemoryFeedbackError::Binding)?,
        )
        .map_err(|_| LearningMemoryFeedbackError::Binding)?;
        if r.profile != "learning-memory-v1"
            || !r.historical_only.get()
            || r.caller_delivery_verified.get()
            || r.execution_authority.get()
            || r.new_execution.get()
            || id(&r.task_id)? != task.id().as_u128()
            || id(&r.session_id)? != task.session().as_u128()
            || id(&r.principal_id)? != self.scope.principal().as_u128()
            || id(&r.clock_id)? != window.id().get()
            || r.clock_kind != "simulation"
            || r.declared_at_nanos != task.declared_at().as_nanos()
            || r.task_deadline_nanos != task.deadline().as_nanos()
            || Duration::from_millis(r.duration_ms) != self.original.duration()
            || r.minimum_cues != self.original.minimum_cues()
            || limits(&r.original_limits)? != self.original.limits()
            || r.query != terms.as_str()
            || r.memory_ordinal != self.reads + 1
            || r.memory_ordinal > kinetra_core::MAX_MEMORY_QUERIES_PER_TASK
            || r.query_ordinal <= self.total
            || r.query_ordinal < r.memory_ordinal
            || r.query_ordinal > self.original.limits().queries()
            || id(&r.query_id)?
                != task
                    .session()
                    .as_u128()
                    .checked_add(u128::from(r.query_ordinal))
                    .ok_or(LearningMemoryFeedbackError::Binding)?
            || conditions.body().get() != 1
            || conditions.skill().get() != 1
        {
            return Err(LearningMemoryFeedbackError::Binding);
        }
        let requested = Timestamp::from_nanos(window, r.requested_at_nanos);
        let completed = Timestamp::from_nanos(window, r.completed_at_nanos);
        if task.require_live_at(requested).is_err()
            || task.require_live_at(completed).is_err()
            || requested.checked_duration_since(self.completed).is_err()
            || completed.checked_duration_since(requested).is_err()
            || r.health == Health::Disabled
        {
            return Err(LearningMemoryFeedbackError::Binding);
        }
        let expected = requested
            .checked_add(
                task.deadline()
                    .checked_duration_since(requested)
                    .map_err(|_| LearningMemoryFeedbackError::Binding)?
                    .min(Duration::from_millis(100)),
            )
            .map_err(|_| LearningMemoryFeedbackError::Binding)?;
        if r.deadline_nanos != Some(expected.as_nanos())
            || r.robot_id.as_deref().map(id).transpose()? != Some(self.scope.robot().get())
            || r.retention_clock_kind.as_deref() != Some("realtime")
            || r.retention_clock_id.as_deref().map(id).transpose()? != Some(1)
            || r.retention_now_nanos.is_none()
            || (r.health == Health::Available && completed.as_nanos() >= expected.as_nanos())
        {
            return Err(LearningMemoryFeedbackError::Binding);
        }
        if s.task_completed
            || !matches!(
                s.phase.as_str(),
                "Reference" | "Candidate" | "Trial" | "Execute"
            )
            || s.queries != r.query_ordinal
            || s.simulation_time_nanos != r.completed_at_nanos
            || s.model_calls > self.original.limits().model_calls()
            || s.candidates > self.original.limits().candidates()
            || s.trials > self.original.limits().trials()
            || s.motions > self.original.limits().motion_attempts()
            || s.candidate_revision > u64::from(s.candidates)
            || s.continuation_blocked_by.is_some()
            || r.reason.as_ref().is_some_and(|s| s.len() > 2048)
        {
            return Err(LearningMemoryFeedbackError::Binding);
        }
        Ok(())
    }
    fn snapshot(&self, r: &Receipt) -> Result<Option<Value>> {
        if r.health != Health::Available {
            if r.memory_archive_hex.is_some() || r.omitted_count.is_some() || r.exclusions.is_some()
            {
                return Err(LearningMemoryFeedbackError::Binding);
            }
            return Ok(None);
        }
        if r.reason.is_some() {
            return Err(LearningMemoryFeedbackError::Binding);
        }
        let bytes = unhex(
            r.memory_archive_hex
                .as_deref()
                .ok_or(LearningMemoryFeedbackError::Shape)?,
        )?;
        let archive =
            MemoryArchive::decode(&bytes).map_err(LearningMemoryFeedbackError::Archive)?;
        let snapshot = archive.snapshot();
        let omitted = r.omitted_count.ok_or(LearningMemoryFeedbackError::Shape)?;
        let excluded = r
            .exclusions
            .as_ref()
            .and_then(dto::Exclusions::total)
            .ok_or(LearningMemoryFeedbackError::Shape)?;
        if snapshot.scope() != self.scope
            || !snapshot.tombstones().is_empty()
            || snapshot.records().len() > kinetra_core::MAX_MEMORY_HITS
            || snapshot
                .records()
                .len()
                .checked_add(omitted)
                .and_then(|n| n.checked_add(excluded))
                .is_none_or(|n| n > kinetra_core::MAX_MEMORY_RECORDS)
        {
            return Err(LearningMemoryFeedbackError::Binding);
        }
        let retention = Timestamp::from_nanos(
            ClockDomain::realtime(1).ok_or(LearningMemoryFeedbackError::Binding)?,
            r.retention_now_nanos
                .ok_or(LearningMemoryFeedbackError::Binding)?,
        );
        for record in snapshot.records() {
            if record.conditions().is_some_and(|c| {
                c.body().get() != r.body_version || c.skill().get() != r.skill_revision
            }) || matches!(record.kind(),MemoryKind::Task(task) if task!=self.original.identity())
                || record.retention().status(Some(retention)) != MemoryRetentionStatus::Retained
                || (!r.query.is_empty()
                    && !record.body().contains(&r.query)
                    && !record.tags().iter().any(|t| t.contains(&r.query)))
            {
                return Err(LearningMemoryFeedbackError::Binding);
            }
        }
        let envelope: Value =
            serde_json::from_slice(&bytes).map_err(|_| LearningMemoryFeedbackError::Shape)?;
        Ok(Some(decode(
            envelope["payload"]
                .as_str()
                .ok_or(LearningMemoryFeedbackError::Shape)?
                .as_bytes(),
        )?))
    }
}
pub(crate) fn bootstrap_declaration(
    raw: &str,
    require_memory: bool,
) -> Result<DanceTaskDeclaration> {
    let value = decode(raw.as_bytes())?;
    let b: dto::Bootstrap = typed(value)?;
    if b.session != "learning_simulation_v1"
        || b.learning_memory_profile != "learning-memory-v1"
        || (require_memory && !b.memory_enabled)
        || b.memory_maximum_queries != kinetra_core::MAX_MEMORY_QUERIES_PER_TASK
        || b.clock_kind != "simulation"
        || b.clock_id != b.session_id
        || b.video_learning
        || b.evidence_directory.len() > 4096
        || !b.evidence_directory.starts_with('/')
        || b.goal != "reference-driven planar dance, then return to original home and stop"
        || b.host_deadline_seconds != 150
        || b.deadline_nanos.checked_sub(b.declared_at_nanos)
            != b.simulation_deadline_seconds.checked_mul(1_000_000_000)
    {
        return Err(LearningMemoryFeedbackError::Binding);
    }
    let clock =
        ClockDomain::simulation(id(&b.clock_id)?).ok_or(LearningMemoryFeedbackError::Binding)?;
    let task = TaskIdentity::new(
        TaskId::from_u128(id(&b.task_id)?),
        SessionId::from_u128(id(&b.session_id)?),
        PrincipalId::from_u128(id(&b.principal_id)?),
        Timestamp::from_nanos(clock, b.declared_at_nanos),
        Timestamp::from_nanos(clock, b.deadline_nanos),
    )
    .map_err(|_| LearningMemoryFeedbackError::Binding)?;
    DanceTaskDeclaration::new(
        task,
        limits(&b.original_limits)?,
        Duration::from_millis(b.duration_ms),
        b.minimum_cues,
    )
    .map_err(|_| LearningMemoryFeedbackError::Binding)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Projection {
    Original,
    Compact,
}
fn limits(d: &dto::Limits) -> Result<kinetra_core::TaskLimits> {
    kinetra_core::TaskLimits::new(d.motions, d.recoveries, d.model_calls, d.queries)
        .and_then(|l| l.with_learning(d.searches, d.candidates, d.trials))
        .map_err(|_| LearningMemoryFeedbackError::Binding)
}
fn id(text: &str) -> Result<u128> {
    if text.len() != 32
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(LearningMemoryFeedbackError::Shape);
    }
    u128::from_str_radix(text, 16)
        .ok()
        .filter(|n| *n != 0)
        .ok_or(LearningMemoryFeedbackError::Shape)
}
fn typed<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| LearningMemoryFeedbackError::Shape)
}
fn decode(bytes: &[u8]) -> Result<Value> {
    if bytes.len() > 16384 {
        return Err(LearningMemoryFeedbackError::Capacity);
    }
    crate::json::decode(bytes).map_err(|_| LearningMemoryFeedbackError::Shape)
}
fn digest(mut bytes: &[u8]) -> Result<[u8; 32]> {
    kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::original_bytes_digest(&mut bytes)
        .map_err(|_| LearningMemoryFeedbackError::Shape)
}
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|b| {
            let t = b"0123456789abcdef";
            [
                char::from(t[usize::from(b >> 4)]),
                char::from(t[usize::from(b & 15)]),
            ]
        })
        .collect()
}
fn unhex(text: &str) -> Result<Vec<u8>> {
    if text.len() > 10000
        || !text.len().is_multiple_of(2)
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(LearningMemoryFeedbackError::Shape);
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| LearningMemoryFeedbackError::Shape)
        })
        .collect()
}

#[cfg(test)]
#[path = "learning_memory_feedback_tests.rs"]
mod tests;
