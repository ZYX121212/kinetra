//! Pure externally selected source/read commitments; no IO, authentication or activation.
use crate::{ResearchDocument, ResearchDocumentError};
use kinetra_core::{DanceTaskDeclaration, TaskBudgetContract};
use kinetra_protocol::LearningResearchRead;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{error::Error, fmt, time::Duration};
/// Failure to bind an external-document read to its original query and immutable source.
#[derive(Debug)]
pub enum LearningResearchReadError {
    /// Bounded input/output or declared original work was exceeded.
    Capacity,
    /// Original scope, selection, time, query ordinal or declared flags differ.
    Binding,
    /// Closed JSON fields or numeric representations are invalid.
    Shape,
    /// Exact immutable source or UTF-8 selection failed validation.
    Source(ResearchDocumentError),
}
impl fmt::Display for LearningResearchReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "learning research read rejected: {self:?}")
    }
}
impl Error for LearningResearchReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Source(e) => Some(e),
            _ => None,
        }
    }
}
/// Explicit paid historical-read refusal. None of these renews the query or source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LearningResearchReadRefusal {
    /// The complete original file/pin cannot currently be reopened.
    SourceUnavailable,
    /// The original source, scope, digest, pin or selection no longer matches.
    SourceChanged,
    /// The original100ms-or-task-remainder caller window elapsed.
    OriginalRoundtripExpired,
}
type Result<T> = std::result::Result<T, LearningResearchReadError>;
use LearningResearchReadError as E;
fn number(v: &Value) -> Result<u64> {
    v.as_u64().ok_or(E::Shape)
}
fn equal(a: &Value, b: &Value) -> Result<()> {
    if a == b { Ok(()) } else { Err(E::Binding) }
}
fn keys(v: &Value, fields: &[&str]) -> Result<()> {
    crate::learning_context_feedback::keys(v, fields).map_err(|_| E::Shape)
}
fn decode(raw: &str) -> Result<Value> {
    if raw.len() > 4096 {
        return Err(E::Capacity);
    }
    crate::json::decode(raw.as_bytes()).map_err(|_| E::Shape)
}
fn reservation(
    raw: &str,
    original: &DanceTaskDeclaration,
    selection: &LearningResearchRead,
) -> Result<Value> {
    let v = decode(raw)?;
    keys(
        &v,
        &[
            "research_read_profile",
            "selection",
            "task_id",
            "session_id",
            "principal_id",
            "clock_id",
            "clock_kind",
            "cause",
            "query_ordinal",
            "requested_at_nanos",
            "deadline_nanos",
            "status",
            "reserved",
            "historical_only",
            "document_read",
            "execution_authority",
            "source_authenticated",
            "reference_activated",
            "observation_refreshed",
        ],
    )?;
    equal(
        &v["research_read_profile"],
        &json!("learning-research-query-reservation-v1"),
    )?;
    equal(&v["reserved"], &json!("research_document_query"))?;
    equal(
        &v["selection"],
        &serde_json::to_value(selection).map_err(|_| E::Shape)?,
    )?;
    equal(&v["historical_only"], &json!(true))?;
    for key in [
        "document_read",
        "execution_authority",
        "source_authenticated",
        "reference_activated",
        "observation_refreshed",
    ] {
        equal(&v[key], &json!(false))?;
    }
    let task = original.identity();
    if task.declared_at().domain().kind() != kinetra_core::ClockKind::Simulation
        || task.declared_at().domain().id().get() != task.session().as_u128()
    {
        return Err(E::Binding);
    }
    for (key, id) in [
        ("task_id", task.id().as_u128()),
        ("session_id", task.session().as_u128()),
        ("principal_id", task.principal().as_u128()),
        ("clock_id", task.declared_at().domain().id().get()),
    ] {
        equal(&v[key], &json!(format!("{id:032x}")))?;
    }
    equal(&v["clock_kind"], &json!("simulation"))?;
    let ordinal = number(&v["query_ordinal"])?;
    if ordinal == 0 || ordinal > u64::from(original.limits().queries()) {
        return Err(E::Capacity);
    }
    let cause = task
        .session()
        .as_u128()
        .checked_add(u128::from(ordinal))
        .ok_or(E::Binding)?;
    equal(&v["cause"], &json!(format!("{cause:032x}")))?;
    let requested = number(&v["requested_at_nanos"])?;
    let deadline = number(&v["deadline_nanos"])?;
    if requested < task.declared_at().as_nanos()
        || requested >= task.deadline().as_nanos()
        || deadline
            != requested
                .saturating_add(100_000_000)
                .min(task.deadline().as_nanos())
    {
        return Err(E::Binding);
    }
    status(&v["status"], original, selection, ordinal, requested)?;
    Ok(v)
}
fn status(
    v: &Value,
    original: &DanceTaskDeclaration,
    selection: &LearningResearchRead,
    ordinal: u64,
    at: u64,
) -> Result<()> {
    keys(
        v,
        &[
            "phase",
            "candidate_revision",
            "candidates",
            "continuation_blocked_by",
            "model_calls",
            "motions",
            "queries",
            "simulation_time_nanos",
            "task_completed",
            "trials",
        ],
    )?;
    if !matches!(
        v["phase"].as_str(),
        Some("Reference" | "Candidate" | "Trial" | "Execute")
    ) {
        return Err(E::Binding);
    }
    equal(&v["queries"], &json!(ordinal))?;
    equal(&v["simulation_time_nanos"], &json!(at))?;
    equal(&v["task_completed"], &json!(false))?;
    equal(&v["continuation_blocked_by"], &Value::Null)?;
    let calls = number(&v["model_calls"])?;
    if calls <= u64::from(selection.source_attempt())
        || calls > u64::from(original.limits().model_calls())
        || number(&v["candidate_revision"])? > number(&v["candidates"])?
    {
        return Err(E::Binding);
    }
    for (key, limit) in [
        ("candidates", original.limits().candidates()),
        ("trials", original.limits().trials()),
        ("motions", original.limits().motion_attempts()),
    ] {
        if number(&v[key])? > u64::from(limit) {
            return Err(E::Capacity);
        }
    }
    Ok(())
}
fn base(
    raw: &str,
    original: &DanceTaskDeclaration,
    selection: &LearningResearchRead,
    elapsed: Duration,
) -> Result<Value> {
    let wire = reservation(raw, original, selection)?;
    let nanos = u64::try_from(elapsed.as_nanos()).map_err(|_| E::Capacity)?;
    if nanos
        > original.identity().deadline().as_nanos() - original.identity().declared_at().as_nanos()
    {
        return Err(E::Capacity);
    }
    Ok(
        json!({"research_read_projection":"learning-research-document-read-v1","selection":selection,
        "original_reservation_utf8":raw,"original_reservation_sha256":kinetra_protocol::learning_content_digest(raw),
        "query_ordinal":wire["query_ordinal"],"status":wire["status"],"caller_observed_roundtrip_nanos":nanos,
        "available":false,"refusal":null,"document_metadata":null,"slice":null,"historical_only":true,
        "source_authenticated":false,"selected_task_association_only":true,"reference_activated":false,"semantic_relevance_verified":false,"execution_authority":false,"observation_refreshed":false,"model_delivery_verified":false,"wall_expiry_independently_verified":false}),
    )
}
fn bounded(v: &Value) -> Result<String> {
    let s = serde_json::to_string(v).map_err(|_| E::Shape)?;
    if s.len() > 16384 {
        Err(E::Capacity)
    } else {
        Ok(s)
    }
}
/// Returns an exact paid source window from an independently selected complete owner.
/// This pure function opens no files, charges no work and proves no relevance or authority.
/// # Errors
/// Rejects foreign/tampered reservations, source identities, invalid UTF-8 offsets and expiry.
pub fn learning_research_document_feedback(
    raw: &str,
    original: &DanceTaskDeclaration,
    selection: &LearningResearchRead,
    document: &ResearchDocument,
    elapsed: Duration,
) -> Result<String> {
    let mut v = base(raw, original, selection, elapsed)?;
    let wire = decode(raw)?;
    if elapsed.as_nanos()
        >= u128::from(number(&wire["deadline_nanos"])? - number(&wire["requested_at_nanos"])?)
    {
        return Err(E::Binding);
    }
    if document.metadata().handle().as_str() != selection.handle() {
        return Err(E::Binding);
    }
    let slice = document
        .read_slice(
            document.metadata().handle(),
            usize::try_from(selection.offset()).map_err(|_| E::Capacity)?,
            usize::from(selection.maximum_bytes()),
        )
        .map_err(E::Source)?;
    v["available"] = json!(true);
    v["document_metadata"] = serde_json::to_value(document.metadata()).map_err(|_| E::Shape)?;
    v["slice"] = serde_json::to_value(slice).map_err(|_| E::Shape)?;
    bounded(&v)
}
/// Records a paid unavailable/changed/expired source without any usable bytes or refund.
/// Caller elapsed is an assertion bounded by the original task, not an authenticated clock.
/// # Errors
/// Rejects foreign/tampered reservation and an expiry claim before the original window.
pub fn learning_research_document_refusal(
    raw: &str,
    original: &DanceTaskDeclaration,
    selection: &LearningResearchRead,
    reason: LearningResearchReadRefusal,
    elapsed: Duration,
) -> Result<String> {
    let mut v = base(raw, original, selection, elapsed)?;
    if reason == LearningResearchReadRefusal::OriginalRoundtripExpired {
        let w = decode(raw)?;
        if elapsed.as_nanos()
            < u128::from(number(&w["deadline_nanos"])? - number(&w["requested_at_nanos"])?)
        {
            return Err(E::Binding);
        }
    }
    v["refusal"] = serde_json::to_value(reason).map_err(|_| E::Shape)?;
    bounded(&v)
}
#[cfg(test)]
#[path = "learning_research_feedback_tests.rs"]
mod tests;
