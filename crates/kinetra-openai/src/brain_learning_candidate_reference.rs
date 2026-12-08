//! Candidate reference identity from the newest typed historical Context, never cues.
use super::{ContentPart, Message, OpenAiError, Value, json};
use kinetra_core::{LearningContextPhase, LearningContextSourceKind};
use runifold::model::ModelRequest;
struct Snapshot {
    stage: Value,
    reference: Option<Value>,
    review: Option<Value>,
}
fn snapshot(messages: &[Message]) -> Option<Snapshot> {
    let raw = super::native_selections::original_context(messages)?;
    let archive = crate::learning_context_feedback::recorded_archive(raw).ok()?;
    let packet = archive.packet();
    let context = format!("{:032x}", packet.id().get());
    let references = packet
        .sources()
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind() == LearningContextSourceKind::Reference)
        .collect::<Vec<_>>();
    let indexes = references.iter().map(|(i, _)| *i).collect::<Vec<_>>();
    let mut stage = json!({"historical_only":true,"context_id":context,"phase_at_context":format!("{:?}",packet.phase()),"reference_source_indexes":indexes,"reference_in_recorded_context":!references.is_empty(),"source_documents_consumed":false,"execution_authority":false,"current_access_granted":false});
    let mut reference = None;
    let mut review = None;
    if packet.phase() == LearningContextPhase::Candidate
        && let [(index, source)] = references.as_slice()
    {
        let full = super::exact_evidence_value(raw).ok()?;
        let material = full["source_materials"].as_array()?.get(*index)?;
        let text = material["document_json"].as_str()?;
        let source_digest = source.record().digest();
        if u64::try_from(text.len()).ok()? != source.bytes()
            || kinetra_protocol::learning_content_digest(text)
                != crate::learning_context_feedback::hex(&source_digest)
        {
            return None;
        }
        let selected = crate::learning_context_feedback::recorded_reviewed_reference(text).ok()?;
        let record: Value = serde_json::from_str(text).ok()?;
        if record["reference_retained_at_nanos"] != source.recorded_at().as_nanos() {
            return None;
        }
        stage["reference_record_sha256"] =
            json!(crate::learning_context_feedback::hex(&source_digest));
        stage["reference_record_bytes"] = json!(source.bytes());
        stage["returned_record_bytes"] = Value::Null;
        stage["record_ranges_complete"] = Value::Null;
        stage["complete_external_document_selected"] = json!(selected.covers_complete_source());
        if let Ok(Some(progress)) = super::learning_window::reviewed_reference_progress(messages)
            && let Some(row) = progress["sources"].as_array()?.iter().find(|row| {
                row["source"]["context_id"] == context
                    && row["source"]["source_index"] == *index
                    && row["source"]["source_sha256"] == json!(source_digest)
            })
        {
            stage["returned_record_bytes"] = row["covered_bytes"].clone();
            stage["record_ranges_complete"] = row["retained_record_ranges_complete"].clone();
        }
        review = Some(record["model_review"].clone());
        reference = Some(
            json!({"reference_id":selected.digest(),"reference_id_role":"reviewed_excerpt_content_sha256"}),
        );
    }
    Some(Snapshot {
        stage,
        reference,
        review,
    })
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let candidate = request
        .tools
        .iter()
        .any(|t| t.name == "submit_dance_candidate");
    let snapshot = snapshot(messages);
    let [ContentPart::Text { text }] = request
        .messages
        .last_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    let mut offer = super::exact_evidence_value(text)?;
    // Always derive the source stage from the latest original Context, not a
    // collapsed historical frame or an older still-valid capture.
    offer["source_stage"]=snapshot.as_ref().map_or_else(||json!({"historical_only":true,"reference_in_recorded_context":null,"reference_source_indexes":[],"source_documents_consumed":false,"execution_authority":false,"current_access_granted":false}),|s|s.stage.clone());
    if candidate && let Some(reference) = snapshot.and_then(|s| s.reference) {
        // Research-document selectors are irrelevant to this Candidate-only
        // offer; its Context read uses the separate exact native selector.
        offer
            .as_object_mut()
            .ok_or(OpenAiError::InvalidResponse)?
            .remove("source_selection");
        for (k, v) in reference.as_object().ok_or(OpenAiError::InvalidResponse)? {
            offer["candidate_schema_guidance"][k] = v.clone();
        }
        offer["argument_contract"] = json!("Use declared native fields only; no notes argument.");
        offer["candidate_schema_guidance"]["instruction"] = json!(
            "Per-cue bounds include the first cue. Heading: milliradians. Identity/coverage grants no admission."
        );
        offer["native_reference_read_arguments"]["instruction"] = json!(
            "Use listed selectors for Context artifact reads; use candidate_schema_guidance.reference_id for candidates. Coverage is not understanding, freshness or a new allowance."
        );
    }
    *text = offer.to_string();
    let digest = super::learning_window::digest(
        request
            .messages
            .last()
            .ok_or(OpenAiError::InvalidResponse)?,
    )?;
    let m = request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    m["profile"] = super::learning_candidate_reference_profile();
    m["current_request_offer"]["offer_message_sha256"] = json!(digest);
    Ok(())
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_candidate_reference_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, mut m) = super::evidence_pairs::history(messages)?;
    m["profile"] = super::learning_candidate_reference_profile();
    Ok((out, m))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::evidence_pairs::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    let (out, m) = super::evidence_pairs::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), m);
    super::evidence_pairs::attach(&mut legacy, messages)?;
    let (out, m) = super::evidence_pairs::view(&legacy, messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), m);
    current(&mut legacy, messages)?;
    if legacy.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok((
        legacy.messages,
        legacy
            .metadata
            .remove(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?,
    ))
}

/// Returns original model text only when the current typed source and native call agree.
pub(super) fn working_review(messages: &[Message]) -> Option<Value> {
    let snapshot = snapshot(messages)?;
    let expected = snapshot.review?;
    let reference = snapshot.reference?;
    let groups = super::groups(messages, true);
    let group = groups.iter().rev().find(|g| {
        g.call.name == "review_research_reference"
            && g.result["reference_retained"] == true
            && g.result["selected_reference"]["digest"] == reference["reference_id"]
    })?;
    let arguments = if let Some(raw) = group.call.raw_arguments.as_deref() {
        crate::json::decode(raw.as_bytes()).ok()?
    } else {
        group.call.arguments.clone()
    };
    if arguments != group.call.arguments {
        return None;
    }
    crate::learning_context_feedback::keys(
        &arguments,
        &[
            "selection",
            "quoted_text",
            "movement_idea",
            "body_adaptation",
        ],
    )
    .ok()?;
    if ["quoted_text", "movement_idea", "body_adaptation"]
        .iter()
        .any(|k| arguments[*k] != expected[*k])
    {
        return None;
    }
    let selection = arguments["selection"].as_object()?;
    let names: &[&str] = match selection.len() {
        3 => &["document_handle", "offset", "maximum_bytes"],
        6 => &[
            "document_handle",
            "offset",
            "maximum_bytes",
            "candidate_index",
            "source_attempt",
            "pin_sha256",
        ],
        _ => return None,
    };
    crate::learning_context_feedback::keys(&arguments["selection"], names).ok()?;
    if !matches!(selection.len(), 3 | 6)
        || selection
            .iter()
            .any(|(k, v)| expected["selection"].get(k) != Some(v))
    {
        return None;
    }
    Some(
        json!({"movement_idea":expected["movement_idea"],"body_adaptation":expected["body_adaptation"],"interpretation_only":true,"source":"source_stage"}),
    )
}
