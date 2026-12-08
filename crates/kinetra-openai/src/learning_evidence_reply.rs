//! Bind owner read outcomes to an independent original Context, task and selection.
use super::{
    LearningContextFeedbackError as E, bounded_json, decode, equal, full_value, keys, number,
};
use kinetra_core::{DanceTaskDeclaration, TaskBudgetContract};
use kinetra_protocol::LearningEvidenceRequest;
use serde_json::{Value, json};
type Result<T> = std::result::Result<T, E>;

/// Validates a separately charged Worker evidence outcome and formats model feedback.
/// The caller independently retains the original prepared Context, selects the task,
/// dispatches the exact request, and records the original reply and later delivery.
/// Prepared source slices must equal the original UTF-8 bytes and complete source
/// metadata. Memory requires a scoped current-access assertion; that assertion is
/// not independent repository verification, authentication, a lease or authority.
/// Refusals remain explicit unavailable results and never become empty healthy data.
///
/// This pure function does no IO, reserves no work and installs no model dispatcher.
/// It cannot prove wall-clock delivery or actual producer/model consumption; callers
/// enforce those independently. All original times, versions and counters remain.
/// # Errors
/// Rejects unknown/ambiguous fields, mismatched task/selection/source/charges,
/// impossible windows, promoted trust, altered source text and excessive capacities.
pub fn learning_context_evidence_result_feedback(
    raw: &str,
    original_context: &str,
    original: &DanceTaskDeclaration,
    selection: &LearningEvidenceRequest,
) -> Result<String> {
    if raw.len() > 16_385 || (raw.len() == 16_385 && !raw.ends_with('\n')) {
        return Err(E::Capacity);
    }
    let full = full_value(original_context, original)?;
    let context = decode(original_context.as_bytes())?;
    let wire = decode(raw.as_bytes())?;
    header(&wire, &context, original, selection)?;
    let prepared = wire["health"] == "Prepared";
    if prepared {
        prepared_source(&wire["evidence"], &full, original, selection)?;
    } else {
        equal(&wire["evidence"], &Value::Null)?;
    }
    bounded_json(
        &json!({"evidence_projection":"learning-context-evidence-result-v1",
        "available":prepared,"historical_only":true,"execution_authority":false,
        "current_freshness_verified":false,"model_delivery_verified":false,
        "producer_authenticated":false,"physical_truth_authenticated":false,
        "memory_current_repository_verified":false,"observation_refreshed":false,
        "original_context_wire_sha256":full["original_wire_sha256"],
        "original_context_archive_sha256":full["original_archive_sha256"],
        "original_read_wire_sha256":kinetra_protocol::learning_content_digest(raw),
        "worker_reply":wire}),
    )
}
fn header(
    w: &Value,
    context: &Value,
    original: &DanceTaskDeclaration,
    selection: &LearningEvidenceRequest,
) -> Result<()> {
    keys(
        w,
        &[
            "context_profile",
            "historical_only",
            "task_id",
            "session_id",
            "cause",
            "selection",
            "query_ordinal",
            "requested_at_nanos",
            "deadline_nanos",
            "completed_at_nanos",
            "clock_kind",
            "clock_id",
            "health",
            "execution_authority",
            "result_delivered",
            "current_freshness_verified",
            "memory_current_repository_verified",
            "producer_authenticated",
            "physical_truth_authenticated",
            "observation_refreshed",
            "source_pins_checked",
            "evidence",
            "status",
        ],
    )?;
    equal(
        &w["context_profile"],
        &json!("learning-context-evidence-read-v1"),
    )?;
    equal(&w["historical_only"], &json!(true))?;
    for field in [
        "execution_authority",
        "result_delivered",
        "current_freshness_verified",
        "memory_current_repository_verified",
        "producer_authenticated",
        "physical_truth_authenticated",
        "observation_refreshed",
    ] {
        equal(&w[field], &json!(false))?;
    }
    let prepared = w["health"] == "Prepared";
    if !matches!(
        w["health"].as_str(),
        Some("Prepared" | "Binding" | "Capacity" | "Expired" | "SourceUnavailable" | "Cancelled")
    ) {
        return Err(E::Shape);
    }
    equal(&w["source_pins_checked"], &json!(prepared))?;
    equal(
        &w["selection"],
        &serde_json::to_value(selection).map_err(|_| E::Shape)?,
    )?;
    for field in ["task_id", "session_id", "clock_kind", "clock_id"] {
        equal(&w[field], &context[field])?;
    }
    let query = number(&w["query_ordinal"])?;
    if query <= number(&context["query_ordinal"])? || query > u64::from(original.limits().queries())
    {
        return Err(E::Binding);
    }
    let cause = original
        .identity()
        .session()
        .as_u128()
        .checked_add(u128::from(query))
        .ok_or(E::Binding)?;
    equal(&w["cause"], &json!(format!("{cause:032x}")))?;
    let requested = number(&w["requested_at_nanos"])?;
    let completed = number(&w["completed_at_nanos"])?;
    let deadline = requested
        .saturating_add(100_000_000)
        .min(original.identity().deadline().as_nanos());
    if requested < number(&context["completed_at_nanos"])?
        || requested >= original.identity().deadline().as_nanos()
        || number(&w["deadline_nanos"])? != deadline
        || completed < requested
        || (!matches!(w["health"].as_str(), Some("Expired" | "Cancelled")) && completed >= deadline)
    {
        return Err(E::Binding);
    }
    status(w, context, original, query, completed)
}
fn status(
    w: &Value,
    context: &Value,
    original: &DanceTaskDeclaration,
    query: u64,
    completed: u64,
) -> Result<()> {
    let s = &w["status"];
    keys(
        s,
        &[
            "phase",
            "candidate_revision",
            "task_completed",
            "continuation_blocked_by",
            "model_calls",
            "candidates",
            "trials",
            "queries",
            "motions",
            "simulation_time_nanos",
        ],
    )?;
    let stopped = s["phase"] == "Stopped";
    if !matches!(
        s["phase"].as_str(),
        Some("Reference" | "Candidate" | "Trial" | "Execute" | "Stopped")
    ) || stopped != (w["health"] == "Cancelled")
        || s["task_completed"] != false
        || number(&s["queries"])? != query
        || number(&s["simulation_time_nanos"])? != completed
        || number(&s["candidate_revision"])? < number(&context["status"]["candidate_revision"])?
        || number(&s["candidate_revision"])? > number(&s["candidates"])?
    {
        return Err(E::Binding);
    }
    if !(s["continuation_blocked_by"].is_null()
        || matches!(
            s["continuation_blocked_by"].as_str(),
            Some(
                "candidate_budget"
                    | "trial_budget"
                    | "motion_budget"
                    | "model_budget"
                    | "original_deadline"
                    | "missing_candidate"
            )
        ))
    {
        return Err(E::Binding);
    }
    let limits = original.limits();
    for (field, maximum) in [
        ("model_calls", limits.model_calls()),
        ("candidates", limits.candidates()),
        ("trials", limits.trials()),
        ("motions", limits.motion_attempts()),
    ] {
        let used = number(&s[field])?;
        if used < number(&context["status"][field])? || used > u64::from(maximum) {
            return Err(E::Binding);
        }
    }
    Ok(())
}
fn prepared_source(
    e: &Value,
    full: &Value,
    original: &DanceTaskDeclaration,
    selection: &LearningEvidenceRequest,
) -> Result<()> {
    let selected = super::LearningEvidenceSelection::new(
        selection.context(),
        selection.source_index(),
        selection.source_sha256(),
        selection.offset(),
        selection.maximum_bytes(),
    )?;
    let expected = super::decision::evidence_value(full, selected)?;
    let memory = expected["kind"] == "MemoryReply";
    let mut fields = vec![
        "source_index",
        "source_sha256",
        "source_bytes",
        "kind",
        "original_record",
        "original_manifest_record",
        "offset",
        "next_offset",
        "returned_bytes",
        "reaches_end",
        "complete_document_included",
        "content_utf8",
    ];
    if memory {
        fields.push("selected_memory_access");
    }
    keys(e, &fields)?;
    for field in [
        "source_index",
        "source_sha256",
        "source_bytes",
        "kind",
        "original_manifest_record",
        "offset",
        "next_offset",
        "returned_bytes",
        "reaches_end",
        "complete_document_included",
        "content_utf8",
    ] {
        equal(&e[field], &expected[field])?;
    }
    let manifest = &expected["original_manifest_record"];
    let task = original.identity();
    equal(
        &e["original_record"],
        &json!({"task_id":format!("{:032x}",task.id().as_u128()),
        "session_id":format!("{:032x}",task.session().as_u128()),"cause":manifest["cause"],"version":1,
        "recorded_at_nanos":manifest["recorded_at_nanos"],"clock_kind":"simulation",
        "clock_id":format!("{:032x}",task.declared_at().domain().id().get()),
        "declared_at_nanos":task.declared_at().as_nanos(),"task_deadline_nanos":task.deadline().as_nanos(),
        "principal_id":format!("{:032x}",task.principal().as_u128()),"revision":manifest["revision"]}),
    )?;
    if memory {
        memory_access(&e["selected_memory_access"], full, selection, original)?;
    }
    Ok(())
}
fn memory_access(
    p: &Value,
    full: &Value,
    selection: &LearningEvidenceRequest,
    original: &DanceTaskDeclaration,
) -> Result<()> {
    keys(
        p,
        &[
            "profile",
            "all_original_records_current",
            "historical_record_count",
            "current_selected_hit_count",
            "original_generation",
            "current_generation",
            "current_snapshot_sha256",
            "principal_id",
            "robot_id",
            "retention_checked_at_nanos",
            "retention_clock_kind",
            "retention_clock_id",
            "execution_authority",
            "producer_authenticated",
            "physical_truth_authenticated",
            "observation_refreshed",
            "continuing_access_lease",
        ],
    )?;
    equal(&p["profile"], &json!("selected-memory-evidence-access-v1"))?;
    equal(&p["all_original_records_current"], &json!(true))?;
    for name in [
        "execution_authority",
        "producer_authenticated",
        "physical_truth_authenticated",
        "observation_refreshed",
        "continuing_access_lease",
    ] {
        equal(&p[name], &json!(false))?;
    }
    let (receipt, snapshot) = memory_origin(full, selection, original)?;
    equal(
        &p["historical_record_count"],
        &json!(snapshot.records().len()),
    )?;
    equal(
        &p["current_selected_hit_count"],
        &p["historical_record_count"],
    )?;
    equal(
        &p["original_generation"],
        &json!(snapshot.generation().get()),
    )?;
    if number(&p["current_generation"])? < snapshot.generation().get() {
        return Err(E::Binding);
    }
    for name in [
        "principal_id",
        "robot_id",
        "retention_clock_kind",
        "retention_clock_id",
    ] {
        equal(&p[name], &receipt[name])?;
    }
    equal(&p["retention_clock_kind"], &json!("realtime"))?;
    if number(&p["retention_checked_at_nanos"])? < number(&receipt["retention_now_nanos"])? {
        return Err(E::Binding);
    }
    let checked = number(&p["retention_checked_at_nanos"])?;
    for record in snapshot.records() {
        let domain = record.retention().anchor().domain();
        if domain.kind() != kinetra_core::ClockKind::Realtime
            || p["retention_clock_id"] != format!("{:032x}", domain.id().get())
            || record
                .retention()
                .status(Some(kinetra_core::Timestamp::from_nanos(domain, checked)))
                != kinetra_core::MemoryRetentionStatus::Retained
        {
            return Err(E::Binding);
        }
    }
    let hash: [u8; 32] =
        serde_json::from_value(p["current_snapshot_sha256"].clone()).map_err(|_| E::Shape)?;
    if hash == [0; 32] {
        return Err(E::Binding);
    }
    Ok(())
}

fn memory_origin(
    full: &Value,
    selection: &LearningEvidenceRequest,
    original: &DanceTaskDeclaration,
) -> Result<(Value, kinetra_core::MemorySnapshot)> {
    let material = &full["source_materials"][usize::from(selection.source_index())];
    let envelope = decode(
        material["document_json"]
            .as_str()
            .ok_or(E::Shape)?
            .as_bytes(),
    )?;
    keys(&envelope, &["version", "payload", "sha256"])?;
    let payload = envelope["payload"].as_str().ok_or(E::Shape)?;
    let mut bytes = payload.as_bytes();
    let digest =
        kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::original_bytes_digest(&mut bytes)
            .map_err(|_| E::Binding)?;
    equal(&envelope["version"], &json!(1))?;
    equal(&envelope["sha256"], &json!(digest))?;
    let receipt = decode(payload.as_bytes())?;
    for (field, value) in [
        ("health", json!("Available")),
        ("profile", json!("learning-memory-v1")),
        ("historical_only", json!(true)),
        ("body_version", json!(1)),
        ("skill_revision", json!(1)),
    ] {
        equal(&receipt[field], &value)?;
    }
    for field in [
        "execution_authority",
        "caller_delivery_verified",
        "new_execution",
    ] {
        equal(&receipt[field], &json!(false))?;
    }
    let task = original.identity();
    for (field, value) in [
        ("task_id", task.id().as_u128()),
        ("session_id", task.session().as_u128()),
        ("principal_id", task.principal().as_u128()),
    ] {
        equal(&receipt[field], &json!(format!("{value:032x}")))?;
    }
    let bytes = super::unhex(receipt["memory_archive_hex"].as_str().ok_or(E::Shape)?)?;
    let archive = kinetra_protocol::MemoryArchive::decode(&bytes).map_err(|_| E::Binding)?;
    let snapshot = archive.snapshot().clone();
    if snapshot.scope().principal() != task.principal()
        || !snapshot.tombstones().is_empty()
        || snapshot.records().len() > kinetra_core::MAX_MEMORY_HITS
    {
        return Err(E::Binding);
    }
    equal(
        &receipt["robot_id"],
        &json!(format!("{:032x}", snapshot.scope().robot().get())),
    )?;
    Ok((receipt, snapshot))
}

#[cfg(test)]
#[path = "learning_evidence_reply_tests.rs"]
mod tests;
