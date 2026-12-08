//! Pure learning Context binding; no files, provider, renewed observation or authority.
use kinetra_core::{DanceTaskDeclaration, LearningContextPacket, TaskBudgetContract};
use kinetra_protocol::LearningContextArchive;
use serde_json::{Value, json};
use std::{error::Error, fmt};

/// Failure to bind a complete historical learning Context to an independent task.
#[derive(Debug)]
pub enum LearningContextFeedbackError {
    /// Input or complete projection exceeds its bounded byte capacity.
    Capacity,
    /// The original task, source commitment, timing or declared flags differ.
    Binding,
    /// Closed JSON, canonical hexadecimal or source metadata is malformed.
    Shape,
    /// The complete historical archive failed its domain or checksum validation.
    Archive(kinetra_protocol::ContextArchiveError),
}
impl fmt::Display for LearningContextFeedbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "learning Context feedback rejected: {self:?}")
    }
}
impl Error for LearningContextFeedbackError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Archive(error) => Some(error),
            _ => None,
        }
    }
}
type Result<T> = std::result::Result<T, LearningContextFeedbackError>;

/// Decodes the original local learning bootstrap without requiring configured Memory.
/// This returns immutable task data, not authenticated provenance or execution authority.
/// It opens no paths and reserves no work; the caller independently selects the process.
/// # Errors
/// Rejects ambiguous/unknown fields, incompatible goals, limits, clocks or capacities.
pub fn learning_context_declaration(raw: &str) -> Result<DanceTaskDeclaration> {
    use crate::LearningMemoryFeedbackError as E;
    crate::learning_memory_feedback::bootstrap_declaration(raw, false).map_err(
        |error| match error {
            E::Capacity => LearningContextFeedbackError::Capacity,
            E::Shape => LearningContextFeedbackError::Shape,
            E::Binding | E::Archive(_) => LearningContextFeedbackError::Binding,
        },
    )
}

/// Projects a complete prepared Worker Context, retaining every original source text.
/// The independently selected declaration must include the original task, clock and limits.
/// Original-owner source checks remain producer assertions: this function does not open
/// children, authenticate the producer, prove physical truth or acknowledge model delivery.
/// It reserves no work and cannot reset the actual Worker's cumulative ledger. Reopened
/// observation data is historical even when its original assembly assessment was Current.
/// # Errors
/// Rejects unavailable replies, unknown fields, foreign tasks, altered original materials,
/// unsupported schema, contradictory status/authority claims or an oversized projection.
pub fn learning_context_tool_feedback(
    raw: &str,
    original: &DanceTaskDeclaration,
) -> Result<String> {
    bounded_json(&full_value(raw, original)?)
}
fn full_value(raw: &str, original: &DanceTaskDeclaration) -> Result<Value> {
    if raw.len() > kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES {
        return Err(LearningContextFeedbackError::Capacity);
    }
    let wire = decode(raw.as_bytes())?;
    keys(
        &wire,
        &[
            "clock_id",
            "clock_kind",
            "completed_at_nanos",
            "context_archive_hex",
            "context_archive_sha256",
            "context_id",
            "context_profile",
            "current_freshness_verified",
            "deadline_nanos",
            "execution_authority",
            "health",
            "historical_record",
            "memory_configured",
            "memory_current_repository_verified",
            "original_memory_queries",
            "physical_children_cold_replayed",
            "physical_truth_authenticated",
            "producer_authenticated",
            "query_ordinal",
            "requested_at_nanos",
            "result_delivered",
            "session_id",
            "source_contents_verified",
            "source_manifest",
            "source_materials",
            "source_verification_is_original_owner_pin_check",
            "status",
            "task_id",
        ],
    )?;
    for name in [
        "execution_authority",
        "producer_authenticated",
        "result_delivered",
        "current_freshness_verified",
        "memory_current_repository_verified",
        "physical_truth_authenticated",
    ] {
        equal(&wire[name], &json!(false))?;
    }
    for name in [
        "historical_record",
        "source_contents_verified",
        "source_verification_is_original_owner_pin_check",
    ] {
        equal(&wire[name], &json!(true))?;
    }
    equal(&wire["context_profile"], &json!("learning-context-v1"))?;
    equal(&wire["health"], &json!("Prepared"))?;
    let bytes = unhex(
        wire["context_archive_hex"]
            .as_str()
            .ok_or(LearningContextFeedbackError::Shape)?,
    )?;
    let (archive, digest) = LearningContextArchive::decode_with_digest(&bytes)
        .map_err(LearningContextFeedbackError::Archive)?;
    let packet = archive.packet();
    if packet.original() != original {
        return Err(LearningContextFeedbackError::Binding);
    }
    equal(&wire["context_archive_sha256"], &json!(digest))?;
    binding(&wire, packet)?;
    sources(&wire, packet)?;
    let body = decode(&bytes[48..])?;
    let snapshot = packet.observation();
    let pose = snapshot.state().pose();
    let velocity = snapshot.state().velocity();
    let projected = json!({"context_projection":"learning-context-complete-v1",
        "historical_only":true,"execution_authority":false,"current_freshness_verified":false,
        "model_delivery_verified":false,"producer_authenticated":false,"physical_truth_authenticated":false,
        "memory_current_repository_verified":false,"original_archive_sha256":digest,
        "original_wire_sha256":kinetra_protocol::learning_content_digest(raw),
        "original_packet":body,"source_manifest":wire["source_manifest"],"source_materials":wire["source_materials"],
        "decision_view":{"phase":format!("{:?}",packet.phase()),"memory":format!("{:?}",packet.memory()),
            "assessment_at_original_assembly":format!("{:?}",packet.temporal()),
            "pose":{"x_meters":pose.x_meters(),"y_meters":pose.y_meters(),"heading_radians":pose.heading_radians()},
            "velocity":{"x_meters_per_second":velocity.x_meters_per_second(),"y_meters_per_second":velocity.y_meters_per_second(),"yaw_radians_per_second":velocity.yaw_radians_per_second()},
            "complete_observation":"/original_packet/observation"}});
    Ok(projected)
}
fn bounded_json(value: &Value) -> Result<String> {
    let result = serde_json::to_string(value).map_err(|_| LearningContextFeedbackError::Shape)?;
    if result.len() > crate::MAX_CONTEXT_BYTES {
        return Err(LearningContextFeedbackError::Capacity);
    }
    Ok(result)
}

#[path = "learning_context_decision.rs"]
mod decision;
pub use decision::{
    LearningEvidenceSelection, MAX_LEARNING_EVIDENCE_BYTES, learning_context_decision_feedback,
    learning_context_evidence_feedback,
};
fn binding(wire: &Value, packet: &LearningContextPacket) -> Result<()> {
    let task = packet.original().identity();
    for (name, value) in [
        ("task_id", task.id().as_u128()),
        ("session_id", task.session().as_u128()),
        ("clock_id", task.session().as_u128()),
        ("context_id", packet.id().get()),
    ] {
        equal(&wire[name], &json!(format!("{value:032x}")))?;
    }
    equal(&wire["clock_kind"], &json!("simulation"))?;
    if task.declared_at().domain().kind() != kinetra_core::ClockKind::Simulation
        || task.declared_at().domain().id().get() != task.session().as_u128()
        || task
            .session()
            .as_u128()
            .checked_add(u128::from(packet.usage().queries))
            != Some(packet.id().get())
    {
        return Err(LearningContextFeedbackError::Binding);
    }
    let requested = number(&wire["requested_at_nanos"])?;
    let deadline = number(&wire["deadline_nanos"])?;
    let completed = number(&wire["completed_at_nanos"])?;
    if requested < task.declared_at().as_nanos()
        || deadline
            != requested
                .saturating_add(100_000_000)
                .min(task.deadline().as_nanos())
        || completed < requested
        || completed >= deadline
        || completed != packet.assembled_at().as_nanos()
    {
        return Err(LearningContextFeedbackError::Binding);
    }
    let u = packet.usage();
    equal(&wire["query_ordinal"], &json!(u.queries))?;
    equal(&wire["original_memory_queries"], &json!(u.memory_queries))?;
    let configured = wire["memory_configured"]
        .as_bool()
        .ok_or(LearningContextFeedbackError::Shape)?;
    let memory = if u.memory_queries > 0 {
        kinetra_core::LearningContextMemory::PreparedHistory
    } else if configured {
        kinetra_core::LearningContextMemory::NotQueried
    } else {
        kinetra_core::LearningContextMemory::NotConfigured
    };
    if memory != packet.memory() || (u.memory_queries > 0 && !configured) {
        return Err(LearningContextFeedbackError::Binding);
    }
    // The Worker revision advances for reference-bound typed attempts, including
    // candidates later rejected by body compilation. Schema/reference failures can
    // burn candidate credit without advancing it. Accepted/current revisions stay
    // independently represented by the packet and its complete source history.
    let accepted_revision = packet
        .sources()
        .iter()
        .filter(|source| source.kind() == kinetra_core::LearningContextSourceKind::Candidate)
        .filter_map(|source| source.revision())
        .map(kinetra_core::SkillRevision::get)
        .max()
        .unwrap_or(0);
    let reported_revision = number(&wire["status"]["candidate_revision"])?;
    if reported_revision < accepted_revision || reported_revision > u64::from(u.candidates) {
        return Err(LearningContextFeedbackError::Binding);
    }
    equal(
        &wire["status"],
        &json!({"phase":format!("{:?}",packet.phase()),"candidate_revision":reported_revision,"candidates":u.candidates,"continuation_blocked_by":null,"model_calls":u.model_calls,"motions":u.motions,"queries":u.queries,"simulation_time_nanos":completed,"task_completed":false,"trials":u.trials}),
    )
}
fn sources(wire: &Value, packet: &LearningContextPacket) -> Result<()> {
    let manifest = &wire["source_manifest"];
    keys(
        manifest,
        &[
            "version",
            "task_id",
            "session_id",
            "sources",
            "producer_authenticated",
            "current_repository_verified",
        ],
    )?;
    equal(&manifest["version"], &json!(1))?;
    for name in ["task_id", "session_id"] {
        equal(&manifest[name], &wire[name])?;
    }
    for name in ["producer_authenticated", "current_repository_verified"] {
        equal(&manifest[name], &json!(false))?;
    }
    let records = manifest["sources"]
        .as_array()
        .ok_or(LearningContextFeedbackError::Shape)?;
    let materials = wire["source_materials"]
        .as_array()
        .ok_or(LearningContextFeedbackError::Shape)?;
    if records.len() != packet.sources().len() || materials.len() != records.len() {
        return Err(LearningContextFeedbackError::Binding);
    }
    let mut physical_children = 0_u64;
    for ((record, material), source) in records.iter().zip(materials).zip(packet.sources()) {
        keys(
            record,
            &[
                "kind",
                "cause",
                "recorded_at_nanos",
                "revision",
                "artifact",
                "children",
            ],
        )?;
        keys(
            material,
            &["kind", "cause", "sha256", "encoding", "document_json"],
        )?;
        let cause = json!(format!("{:032x}", source.record().cause().as_u128()));
        let kind = json!(format!("{:?}", source.kind()));
        for v in [record, material] {
            equal(&v["kind"], &kind)?;
            equal(&v["cause"], &cause)?;
        }
        if source.record().version() != 1 {
            return Err(LearningContextFeedbackError::Binding);
        }
        equal(
            &record["recorded_at_nanos"],
            &json!(source.recorded_at().as_nanos()),
        )?;
        equal(
            &record["revision"],
            &json!(source.revision().map(kinetra_core::SkillRevision::get)),
        )?;
        let artifact = &record["artifact"];
        pin(artifact)?;
        equal(&artifact["episode"], &Value::Null)?;
        equal(&artifact["bytes"], &json!(source.bytes()))?;
        equal(&artifact["sha256"], &json!(source.record().digest()))?;
        equal(&material["sha256"], &artifact["sha256"])?;
        equal(&material["encoding"], &json!("original-json-utf8-v1"))?;
        let text = material["document_json"]
            .as_str()
            .ok_or(LearningContextFeedbackError::Shape)?;
        let document = decode(text.as_bytes())?;
        if u64::try_from(text.len()).ok() != Some(source.bytes())
            || kinetra_protocol::learning_content_digest(text) != hex(&source.record().digest())
        {
            return Err(LearningContextFeedbackError::Binding);
        }
        physical_children += verified_children(&document, record, manifest, source.bytes())?;
    }
    equal(
        &wire["physical_children_cold_replayed"],
        &json!(physical_children),
    )
}
fn verified_children(
    document: &Value,
    record: &Value,
    manifest: &Value,
    source_bytes: u64,
) -> Result<u64> {
    let mut physical_children = 0_u64;
    let children = record["children"]
        .as_array()
        .ok_or(LearningContextFeedbackError::Shape)?;
    if let Some(original_children) = document.get("children") {
        keys(
            document,
            &[
                "children",
                "kind",
                "recorded_at_nanos",
                "reported_result",
                "revision",
                "session_id",
                "task_id",
                "version",
            ],
        )?;
        equal(original_children, &record["children"])?;
        for name in ["kind", "recorded_at_nanos", "revision"] {
            equal(&document[name], &record[name])?;
        }
        for name in ["task_id", "session_id"] {
            equal(&document[name], &manifest[name])?;
        }
        equal(&document["version"], &json!(1))?;
    } else if !children.is_empty() {
        return Err(LearningContextFeedbackError::Binding);
    }
    if children.len() > 10 {
        return Err(LearningContextFeedbackError::Capacity);
    }
    let mut extent = source_bytes;
    for child in children {
        pin(child)?;
        extent = extent
            .checked_add(number(&child["bytes"])?)
            .ok_or(LearningContextFeedbackError::Capacity)?;
        physical_children += u64::from(!child["episode"].is_null());
    }
    if extent > kinetra_core::MAX_LEARNING_CONTEXT_SOURCE_BYTES {
        return Err(LearningContextFeedbackError::Capacity);
    }
    Ok(physical_children)
}

fn pin(value: &Value) -> Result<()> {
    keys(value, &["file", "bytes", "sha256", "episode"])?;
    let name = value["file"]
        .as_str()
        .ok_or(LearningContextFeedbackError::Shape)?;
    if name.is_empty()
        || name.len() > 128
        || matches!(name, "." | "..")
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        || !(1..=kinetra_core::MAX_LEARNING_CONTEXT_SOURCE_BYTES)
            .contains(&number(&value["bytes"])?)
    {
        return Err(LearningContextFeedbackError::Shape);
    }
    let digest: [u8; 32] = serde_json::from_value(value["sha256"].clone())
        .map_err(|_| LearningContextFeedbackError::Shape)?;
    if digest == [0; 32] {
        return Err(LearningContextFeedbackError::Shape);
    }
    if !value["episode"].is_null() {
        let episode = &value["episode"];
        keys(
            episode,
            &["episode", "execution", "generation", "phase", "runtime"],
        )?;
        for name in ["episode", "execution", "generation", "runtime"] {
            let id = episode[name]
                .as_str()
                .ok_or(LearningContextFeedbackError::Shape)?;
            if id.len() != 32 || unhex(id)?.iter().all(|byte| *byte == 0) {
                return Err(LearningContextFeedbackError::Shape);
            }
        }
        if !matches!(episode["phase"].as_str(), Some("Completed" | "Terminal")) {
            return Err(LearningContextFeedbackError::Shape);
        }
    }
    Ok(())
}
pub(super) fn keys(value: &Value, expected: &[&str]) -> Result<()> {
    let object = value
        .as_object()
        .ok_or(LearningContextFeedbackError::Shape)?;
    if object.len() != expected.len() || expected.iter().any(|k| !object.contains_key(*k)) {
        return Err(LearningContextFeedbackError::Shape);
    }
    Ok(())
}
pub(super) fn equal(left: &Value, right: &Value) -> Result<()> {
    if left != right {
        return Err(LearningContextFeedbackError::Binding);
    }
    Ok(())
}
pub(super) fn number(value: &Value) -> Result<u64> {
    value.as_u64().ok_or(LearningContextFeedbackError::Shape)
}
pub(super) fn decode(bytes: &[u8]) -> Result<Value> {
    crate::json::decode(bytes).map_err(|_| LearningContextFeedbackError::Shape)
}
fn unhex(text: &str) -> Result<Vec<u8>> {
    if text.len() > 2 * 65_536 {
        return Err(LearningContextFeedbackError::Capacity);
    }
    if !text.len().is_multiple_of(2)
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(LearningContextFeedbackError::Shape);
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| LearningContextFeedbackError::Shape)
        })
        .collect()
}
pub(crate) fn hex(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut result, "{b:02x}");
    }
    result
}

#[cfg(test)]
#[path = "learning_context_feedback_tests.rs"]
mod tests;

#[path = "learning_evidence_reply.rs"]
mod evidence_reply;
pub use evidence_reply::learning_context_evidence_result_feedback;

pub(crate) use decision::{project_recorded_decision, project_thin_decision, recorded_archive};

#[path = "learning_evidence_view.rs"]
mod evidence_view;
pub(crate) use evidence_view::project_recorded_reference_read;

#[path = "learning_context_reviewed_reference.rs"]
mod reviewed_reference;
pub(crate) use reviewed_reference::recorded_reviewed_reference;
