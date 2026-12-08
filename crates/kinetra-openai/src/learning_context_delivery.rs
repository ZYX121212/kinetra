//! Caller-observed late delivery, distinct from Worker health and source availability.
use crate::{LearningContextFeedbackError as E, learning_context_tool_feedback};
use kinetra_core::{DanceTaskDeclaration, TaskBudgetContract};
use serde_json::{Value, json};
use std::time::Duration;
const WINDOW_NANOS: u64 = 100_000_000;

/// Formats an explicit caller refusal of a complete Context received too late.
/// Validates the unchanged original prepared reply, retains its hash/scope/charges,
/// and excludes its packet, source handles and body from model feedback. The elapsed
/// time is a caller observation, not an authenticated or independently measured clock.
/// It never changes Worker health, refreshes a source, acknowledges prepared delivery,
/// reserves/refunds work, permits a retry, or grants execution authority.
/// A new query requires another original charged admission; the caller enforces the
/// retry bound and original session deadline. This pure function performs no I/O.
/// # Errors
/// Rejects malformed/foreign/non-prepared data, elapsed time below the original100ms
/// window or beyond the original task duration, and excessive projection capacity.
pub fn learning_context_delivery_refusal_feedback(
    raw: &str,
    original: &DanceTaskDeclaration,
    elapsed: Duration,
) -> Result<String, E> {
    learning_context_tool_feedback(raw, original)?;
    let wire = crate::json::decode(raw.as_bytes()).map_err(|_| E::Shape)?;
    let elapsed = u64::try_from(elapsed.as_nanos()).map_err(|_| E::Capacity)?;
    let task = original.identity();
    let maximum = task
        .deadline()
        .as_nanos()
        .checked_sub(task.declared_at().as_nanos())
        .ok_or(E::Binding)?;
    if elapsed < WINDOW_NANOS || elapsed > maximum {
        return Err(E::Binding);
    }
    let value = json!({
        "context_projection":"learning-context-delivery-refusal-v1",
        "caller_refusal":"OriginalRoundtripExpired","original_worker_health":"Prepared",
        "available":false,"historical_only":true,"execution_authority":false,
        "current_freshness_verified":false,"model_delivery_verified":false,
        "producer_authenticated":false,"physical_truth_authenticated":false,
        "memory_current_repository_verified":false,"wall_expiry_independently_verified":false,
        "observation_refreshed":false,"prepared_sources_usable":false,
        "original_wire_sha256":kinetra_protocol::learning_content_digest(raw),
        "task_id":wire["task_id"],"session_id":wire["session_id"],
        "context_id":wire["context_id"],"query_ordinal":wire["query_ordinal"],
        "original_status":wire["status"],"original_roundtrip_limit_nanos":WINDOW_NANOS,
        "caller_observed_roundtrip_nanos":elapsed,
        "retry_policy":"NewChargedAdmissionWithinOriginalTaskOnly",
        "instruction":"The original caller roundtrip expired. No prepared Context or source access was delivered. Follow the current offered tool: a new Context read spends another original query/model admission; cancel when offered. This does not renew the old read, source time, authority or task budget."
    });
    let text = serde_json::to_string(&value).map_err(|_| E::Shape)?;
    if text.len() > crate::MAX_CONTEXT_BYTES {
        return Err(E::Capacity);
    }
    Ok(text)
}

/// Only a new explicitly versioned result can select this path. Legacy complete
/// results still use the unchanged formatter; an old missing result stays missing.
pub(crate) fn recorded(
    raw: &str,
    original: &DanceTaskDeclaration,
    result: &str,
) -> Result<Option<(String, u64)>, E> {
    if result.len() > crate::MAX_CONTEXT_BYTES {
        return Ok(None);
    }
    let value: Value = crate::json::decode(result.as_bytes()).map_err(|_| E::Shape)?;
    if value["context_projection"] != "learning-context-delivery-refusal-v1" {
        return Ok(None);
    }
    let elapsed = value["caller_observed_roundtrip_nanos"]
        .as_u64()
        .ok_or(E::Shape)?;
    let expected =
        learning_context_delivery_refusal_feedback(raw, original, Duration::from_nanos(elapsed))?;
    if result != expected {
        return Err(E::Binding);
    }
    Ok(Some((expected, elapsed)))
}

#[cfg(test)]
#[path = "learning_context_delivery_tests.rs"]
mod tests;
