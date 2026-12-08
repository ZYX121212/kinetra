//! Closed historical Worker refusals; no healthy empty, expiry proof or permission.
use crate::learning_context_feedback::{decode, equal, keys, number};
use crate::{LearningContextFeedbackError as E, learning_context_tool_feedback};
use kinetra_core::{DanceTaskDeclaration, TaskBudgetContract};
use serde_json::{Value, json};
type Result<T> = std::result::Result<T, E>;

/// Projects a complete prepared learning Context or an explicit original Worker refusal.
/// Prepared data uses the unchanged complete-v1 projection. Refusals retain the exact
/// original text and its digest, original task/cause/charges and unavailability; they
/// never become healthy empty data. Producer assertions do not authenticate sources,
/// prove wall-clock expiry, acknowledge delivery or establish physical outcomes.
/// This pure function opens no files and cannot reserve, refund or renew Worker work.
/// # Errors
/// Rejects ambiguous/extra fields, unrecognized health, foreign scope, changed charges,
/// impossible original windows, positive authority/current claims and excessive input.
pub fn learning_context_result_feedback(
    raw: &str,
    original: &DanceTaskDeclaration,
) -> Result<String> {
    if raw.len() > kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES {
        return Err(E::Capacity);
    }
    let wire = decode(raw.as_bytes())?;
    if wire["health"] == "Prepared" {
        return learning_context_tool_feedback(raw, original);
    }
    if raw.len() > 16_384 {
        return Err(E::Capacity);
    }
    validate(&wire, original)?;
    let output = json!({"context_projection":"learning-context-refusal-v1",
        "available":false,"historical_only":true,"execution_authority":false,
        "current_freshness_verified":false,"model_delivery_verified":false,
        "producer_authenticated":false,"physical_truth_authenticated":false,
        "memory_current_repository_verified":false,"wall_expiry_independently_verified":false,
        "original_wire_sha256":kinetra_protocol::learning_content_digest(raw),
        "original_reply_utf8":raw,"worker_refusal":wire["health"],
        "task_id":wire["task_id"],"session_id":wire["session_id"],
        "context_id":wire["context_id"],"query_ordinal":wire["query_ordinal"],
        "original_status":wire["status"]});
    let text = serde_json::to_string(&output).map_err(|_| E::Shape)?;
    if text.len() > crate::MAX_CONTEXT_BYTES {
        return Err(E::Capacity);
    }
    Ok(text)
}
fn validate(wire: &Value, original: &DanceTaskDeclaration) -> Result<()> {
    let mut fields = vec![
        "context_profile",
        "task_id",
        "session_id",
        "context_id",
        "query_ordinal",
        "requested_at_nanos",
        "deadline_nanos",
        "completed_at_nanos",
        "clock_kind",
        "clock_id",
        "health",
        "memory_configured",
        "original_memory_queries",
        "execution_authority",
        "producer_authenticated",
        "result_delivered",
        "current_freshness_verified",
        "memory_current_repository_verified",
        "status",
        "context_archive_hex",
        "source_manifest",
        "source_contents_verified",
    ];
    if let Some(reason) = wire.get("reason") {
        if wire["health"] != "SourceUnavailable"
            || reason.as_str().is_none_or(|s| s.chars().count() > 256)
        {
            return Err(E::Shape);
        }
        fields.push("reason");
    }
    keys(wire, &fields)?;
    if !matches!(
        wire["health"].as_str(),
        Some("Expired" | "Capacity" | "SourceUnavailable")
    ) {
        return Err(E::Shape);
    }
    equal(&wire["context_profile"], &json!("learning-context-v1"))?;
    for field in ["context_archive_hex", "source_manifest"] {
        equal(&wire[field], &Value::Null)?;
    }
    for field in [
        "execution_authority",
        "producer_authenticated",
        "result_delivered",
        "current_freshness_verified",
        "memory_current_repository_verified",
        "source_contents_verified",
    ] {
        equal(&wire[field], &json!(false))?;
    }
    let task = original.identity();
    if task.declared_at().domain().kind() != kinetra_core::ClockKind::Simulation
        || task.declared_at().domain().id().get() != task.session().as_u128()
    {
        return Err(E::Binding);
    }
    for (field, id) in [
        ("task_id", task.id().as_u128()),
        ("session_id", task.session().as_u128()),
        ("clock_id", task.session().as_u128()),
    ] {
        equal(&wire[field], &json!(format!("{id:032x}")))?;
    }
    equal(&wire["clock_kind"], &json!("simulation"))?;
    let ordinal = number(&wire["query_ordinal"])?;
    if ordinal == 0 || ordinal > u64::from(original.limits().queries()) {
        return Err(E::Binding);
    }
    let cause = task
        .session()
        .as_u128()
        .checked_add(u128::from(ordinal))
        .ok_or(E::Binding)?;
    equal(&wire["context_id"], &json!(format!("{cause:032x}")))?;
    let requested = number(&wire["requested_at_nanos"])?;
    let completed = number(&wire["completed_at_nanos"])?;
    let deadline = requested
        .saturating_add(100_000_000)
        .min(task.deadline().as_nanos());
    if requested < task.declared_at().as_nanos()
        || requested >= task.deadline().as_nanos()
        || number(&wire["deadline_nanos"])? != deadline
        || completed < requested
        || (wire["health"] != "Expired" && completed >= deadline)
    {
        return Err(E::Binding);
    }
    status(wire, original, ordinal, completed)
}

#[cfg(test)]
#[path = "learning_context_refusal_tests.rs"]
mod tests;
fn status(
    wire: &Value,
    original: &DanceTaskDeclaration,
    ordinal: u64,
    completed: u64,
) -> Result<()> {
    let s = &wire["status"];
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
    if !matches!(
        s["phase"].as_str(),
        Some("Reference" | "Candidate" | "Trial" | "Execute")
    ) || !(s["continuation_blocked_by"].is_null()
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
        || s["task_completed"] != false
        || number(&s["queries"])? != ordinal
        || number(&s["simulation_time_nanos"])? != completed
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
        if number(&s[field])? > u64::from(maximum) {
            return Err(E::Binding);
        }
    }
    if number(&s["candidate_revision"])? > number(&s["candidates"])? {
        return Err(E::Binding);
    }
    let memory = number(&wire["original_memory_queries"])?;
    let configured = wire["memory_configured"].as_bool().ok_or(E::Shape)?;
    if memory > ordinal
        || memory > u64::from(kinetra_core::MAX_MEMORY_QUERIES_PER_TASK)
        || (!configured && memory != 0)
    {
        return Err(E::Binding);
    }
    Ok(())
}
