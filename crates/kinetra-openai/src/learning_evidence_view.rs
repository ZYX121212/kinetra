//! Compact presentation of an already validated charged Reference outcome; no new access.
use super::{LearningContextFeedbackError as E, bounded_json, decode, hex, keys};
use kinetra_protocol::LearningEvidenceRequest;
use serde_json::{Value, json};

/// Only used after original source/selection validation or exact recorded-range checks.
/// The full reply and metadata stay in the original journal and retain their digests.
fn checked_result(raw: &str) -> Result<Value, E> {
    if raw.len() > crate::MAX_CONTEXT_BYTES {
        return Err(E::Capacity);
    }
    let value = decode(raw.as_bytes())?;
    keys(
        &value,
        &[
            "available",
            "current_freshness_verified",
            "evidence_projection",
            "execution_authority",
            "historical_only",
            "memory_current_repository_verified",
            "model_delivery_verified",
            "observation_refreshed",
            "original_context_archive_sha256",
            "original_context_wire_sha256",
            "original_read_wire_sha256",
            "physical_truth_authenticated",
            "producer_authenticated",
            "worker_reply",
        ],
    )?;
    if value["evidence_projection"] != "learning-context-evidence-result-v1"
        || value["available"] != true
        || value["historical_only"] != true
    {
        return Err(E::Shape);
    }
    let wire = &value["worker_reply"];
    keys(
        wire,
        &[
            "cause",
            "clock_id",
            "clock_kind",
            "completed_at_nanos",
            "context_profile",
            "current_freshness_verified",
            "deadline_nanos",
            "evidence",
            "execution_authority",
            "health",
            "historical_only",
            "memory_current_repository_verified",
            "observation_refreshed",
            "physical_truth_authenticated",
            "producer_authenticated",
            "query_ordinal",
            "requested_at_nanos",
            "result_delivered",
            "selection",
            "session_id",
            "source_pins_checked",
            "status",
            "task_id",
        ],
    )?;
    for flag in [
        "execution_authority",
        "current_freshness_verified",
        "memory_current_repository_verified",
        "model_delivery_verified",
        "observation_refreshed",
        "physical_truth_authenticated",
        "producer_authenticated",
    ] {
        if value[flag] != false || (flag != "model_delivery_verified" && wire[flag] != false) {
            return Err(E::Binding);
        }
    }
    if wire["health"] != "Prepared"
        || wire["historical_only"] != true
        || wire["result_delivered"] != false
        || wire["source_pins_checked"] != true
        || wire["context_profile"] != "learning-context-evidence-read-v1"
    {
        return Err(E::Shape);
    }
    check_source(wire)?;
    Ok(value)
}
fn check_source(wire: &Value) -> Result<(), E> {
    let _: LearningEvidenceRequest =
        serde_json::from_value(wire["selection"].clone()).map_err(|_| E::Shape)?;
    let e = &wire["evidence"];
    keys(
        e,
        &[
            "complete_document_included",
            "content_utf8",
            "kind",
            "next_offset",
            "offset",
            "original_manifest_record",
            "original_record",
            "reaches_end",
            "returned_bytes",
            "source_bytes",
            "source_index",
            "source_sha256",
        ],
    )?;
    keys(
        &wire["status"],
        &[
            "candidate_revision",
            "candidates",
            "continuation_blocked_by",
            "model_calls",
            "motions",
            "phase",
            "queries",
            "simulation_time_nanos",
            "task_completed",
            "trials",
        ],
    )?;
    keys(
        &e["original_record"],
        &[
            "cause",
            "clock_id",
            "clock_kind",
            "declared_at_nanos",
            "principal_id",
            "recorded_at_nanos",
            "revision",
            "session_id",
            "task_deadline_nanos",
            "task_id",
            "version",
        ],
    )?;
    let manifest = &e["original_manifest_record"];
    keys(
        manifest,
        &[
            "artifact",
            "cause",
            "children",
            "kind",
            "recorded_at_nanos",
            "revision",
        ],
    )?;
    keys(
        &manifest["artifact"],
        &["bytes", "episode", "file", "sha256"],
    )?;
    if e["kind"] != "Reference" || !e["content_utf8"].is_string() {
        return Err(E::Shape);
    }
    Ok(())
}
pub(crate) fn project_recorded_reference_read(raw: &str) -> Result<String, E> {
    let value = checked_result(raw)?;
    let wire = &value["worker_reply"];
    let e = &wire["evidence"];
    let manifest = &e["original_manifest_record"];
    let archive: [u8; 32] =
        serde_json::from_value(value["original_context_archive_sha256"].clone())
            .map_err(|_| E::Shape)?;
    bounded_json(&json!({
        "evidence_projection":"recorded-reference-read-view-v1","available":true,"historical_only":true,
        "complete_original_reply_included":false,"original_metadata_in_journal":true,
        "execution_authority":false,"current_access_granted":false,"current_freshness_verified":false,
        "model_delivery_verified":false,"observation_refreshed":false,"memory_current_repository_verified":false,
        "physical_truth_authenticated":false,"producer_authenticated":false,
        "original_result_sha256":kinetra_protocol::learning_content_digest(raw),
        "original_read_wire_sha256":value["original_read_wire_sha256"],
        "original_context_wire_sha256":value["original_context_wire_sha256"],
        "original_context_archive_sha256":hex(&archive),
        "scope":{"task_id":wire["task_id"],"session_id":wire["session_id"],
            "principal_id":e["original_record"]["principal_id"],"clock_kind":wire["clock_kind"],"clock_id":wire["clock_id"]},
        "query":{"cause":wire["cause"],"ordinal":wire["query_ordinal"],"requested_at_nanos":wire["requested_at_nanos"],
            "deadline_nanos":wire["deadline_nanos"],"completed_at_nanos":wire["completed_at_nanos"]},
        "selection":wire["selection"],"original_status":wire["status"],
        "source":{"kind":"Reference","source_bytes":e["source_bytes"],"version":e["original_record"]["version"],
            "recorded_at_nanos":manifest["recorded_at_nanos"],"revision":manifest["revision"]},
        "returned":{"offset":e["offset"],"next_offset":e["next_offset"],"returned_bytes":e["returned_bytes"],
            "reaches_end":e["reaches_end"],"complete_document_included":e["complete_document_included"]},
        "content_utf8":e["content_utf8"]
    }))
}
