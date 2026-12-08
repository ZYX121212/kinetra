//! Selected historical Memory access through a fresh repository/source capture.
use super::{LookupError, QueryCache, check_deadline, read_context};
use crate::autonomous_sim::evidence::retention_now;
use kinetra_core::{
    MemoryConditions, MemoryQuery, MemoryScope, SkillRevision, StateVersion, TaskIdentity,
};
use kinetra_protocol::MemoryArchive;
use kinetra_runtime::MemoryIndex;
use serde_json::{Value, json};
use std::{path::PathBuf, time::Instant};

/// Operator-selected immutable scope/path; no store writer, device or access lease.
#[derive(Clone)]
pub(in crate::autonomous_sim) struct MemoryEvidenceAccess {
    directory: PathBuf,
    scope: MemoryScope,
}
impl MemoryEvidenceAccess {
    pub(in crate::autonomous_sim) const fn new(directory: PathBuf, scope: MemoryScope) -> Self {
        Self { directory, scope }
    }
    pub(in crate::autonomous_sim) fn reader(self) -> MemoryEvidenceReader {
        MemoryEvidenceReader {
            binding: self,
            cache: QueryCache::new(),
        }
    }
}
/// Confined to the ordinary source thread. Cached facts never substitute current reads.
pub(in crate::autonomous_sim) struct MemoryEvidenceReader {
    binding: MemoryEvidenceAccess,
    cache: QueryCache,
}
impl MemoryEvidenceReader {
    /// Verifies every original hit under current scope, compatibility, retention and sources.
    /// This is a bounded capture, not continuing authorization or a current observation.
    pub(in crate::autonomous_sim) fn verify(
        &mut self,
        original: &str,
        task: TaskIdentity,
        until: Instant,
    ) -> Result<Value, LookupError> {
        check_deadline(Some(until))?;
        let payload = decode_receipt(original, self.binding.scope, task)?;
        let bytes = decode_hex(
            payload["memory_archive_hex"]
                .as_str()
                .ok_or(LookupError::Association)?,
        )?;
        let archive = MemoryArchive::decode(&bytes).map_err(|_| LookupError::Association)?;
        let original = archive.snapshot();
        if original.scope() != self.binding.scope
            || original.records().len() > kinetra_core::MAX_MEMORY_HITS
            || !original.tombstones().is_empty()
        {
            return Err(LookupError::Association);
        }
        let retention = retention_now().map_err(LookupError::Decode)?.anchor();
        let conditions = MemoryConditions::new(
            StateVersion::new(1),
            SkillRevision::new(1).map_err(|_| LookupError::Association)?,
        )
        .map_err(|_| LookupError::Association)?;
        let query = MemoryQuery::new(
            self.binding.scope,
            task,
            payload["query"].as_str().ok_or(LookupError::Association)?,
            Some(conditions),
            Some(retention),
        )
        .map_err(|_| LookupError::Association)?;
        let captured = read_context(
            &self.binding.directory,
            &query,
            until,
            &mut self.cache,
            original.records(),
        )?;
        if captured.snapshot.generation().get() < original.generation().get() {
            return Err(LookupError::Association);
        }
        // Source replay may cross a retention boundary; sample again after capture.
        let retention = retention_now().map_err(LookupError::Decode)?.anchor();
        let query = MemoryQuery::new(
            self.binding.scope,
            task,
            query.text(),
            Some(conditions),
            Some(retention),
        )
        .map_err(|_| LookupError::Association)?;
        let index = MemoryIndex::from_snapshot(&captured.snapshot);
        let current = index
            .query(&query, &captured)
            .map_err(|_| LookupError::Association)?;
        if !original
            .records()
            .iter()
            .all(|old| current.hits().contains(&old))
        {
            return Err(LookupError::Association);
        }
        check_deadline(Some(until))?;
        Ok(
            json!({"profile":"selected-memory-evidence-access-v1","all_original_records_current":true,
            "historical_record_count":original.records().len(),"current_selected_hit_count":current.hits().len(),
            "original_generation":original.generation().get(),"current_generation":captured.snapshot.generation().get(),
            "current_snapshot_sha256":captured.original_snapshot_sha256,
            "principal_id":format!("{:032x}",self.binding.scope.principal().as_u128()),
            "robot_id":format!("{:032x}",self.binding.scope.robot().get()),
            "retention_checked_at_nanos":retention.as_nanos(),"retention_clock_kind":"realtime",
            "retention_clock_id":format!("{:032x}",retention.domain().id().get()),
            "execution_authority":false,"producer_authenticated":false,"physical_truth_authenticated":false,
            "observation_refreshed":false,"continuing_access_lease":false}),
        )
    }
}
fn decode_receipt(
    original: &str,
    scope: MemoryScope,
    task: TaskIdentity,
) -> Result<Value, LookupError> {
    if original.len() > 32_768 {
        return Err(LookupError::Association);
    }
    let envelope: Value = serde_json::from_str(original).map_err(|_| LookupError::Association)?;
    let fields = envelope.as_object().ok_or(LookupError::Association)?;
    let payload_text = envelope["payload"]
        .as_str()
        .ok_or(LookupError::Association)?;
    let digest: [u8; 32] =
        serde_json::from_value(envelope["sha256"].clone()).map_err(|_| LookupError::Association)?;
    if fields.len() != 3
        || envelope["version"] != 1
        || payload_text.len() > 24_000
        || super::super::digest(payload_text.as_bytes())? != digest
        || scope.principal() != task.principal()
    {
        return Err(LookupError::Association);
    }
    let payload: Value =
        serde_json::from_str(payload_text).map_err(|_| LookupError::Association)?;
    let identity = |name: &str, value: u128| payload[name] == format!("{value:032x}");
    if payload["profile"] != "learning-memory-v1"
        || payload["health"] != "Available"
        || payload["historical_only"] != true
        || payload["execution_authority"] != false
        || payload["caller_delivery_verified"] != false
        || payload["new_execution"] != false
        || !identity("task_id", task.id().as_u128())
        || !identity("session_id", task.session().as_u128())
        || !identity("principal_id", scope.principal().as_u128())
        || !identity("robot_id", scope.robot().get())
        || payload["body_version"] != 1
        || payload["skill_revision"] != 1
        || payload["clock_kind"] != "simulation"
        || !identity("clock_id", task.declared_at().domain().id().get())
        || payload["declared_at_nanos"] != task.declared_at().as_nanos()
        || payload["task_deadline_nanos"] != task.deadline().as_nanos()
    {
        return Err(LookupError::Association);
    }
    Ok(payload)
}
fn decode_hex(text: &str) -> Result<Vec<u8>, LookupError> {
    if text.is_empty()
        || text.len() > 10_000
        || text.len() % 2 != 0
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(LookupError::Association);
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| LookupError::Association))
        .collect()
}

#[cfg(test)]
#[path = "world_memory_evidence_access_tests.rs"]
mod tests;
