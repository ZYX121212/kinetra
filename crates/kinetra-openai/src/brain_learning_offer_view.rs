//! Compact current-only schema guidance and source-kind facts; never task execution authority.
use super::{ContentPart, Message, OpenAiError, Role, Value, json};
use runifold::model::ModelRequest;
fn known_source_stage(messages: &[Message]) -> Option<Value> {
    let result = messages
        .iter()
        .rev()
        .find_map(|message| match message.content.as_slice() {
            [ContentPart::ToolResult(result)] if result.name.as_deref() == Some("read_context") => {
                Some(result)
            }
            _ => None,
        })?;
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    let value = super::exact_evidence_value(text).ok()?;
    if value["context_projection"] != "learning-context-decision-view-v2" {
        return None;
    }
    let sources = value["source_read_references"]["sources"].as_array()?;
    let indexes = sources
        .iter()
        .filter(|s| s["kind"] == "Reference")
        .map(|s| s["source_index"].clone())
        .collect::<Vec<_>>();
    Some(
        json!({"historical_only":true,"context_id":value["context_id"],
        "phase_at_context":value["decision_view"]["phase"],"reference_source_indexes":indexes,
        "reference_in_recorded_context":!indexes.is_empty(),"source_documents_consumed":false,
        "execution_authority":false,"current_access_granted":false,
        "instruction":"TaskOrigin/MemoryReply are not external Reference. If absent, search when offered or refresh Context. Read listed Reference; avoid covered ranges."}),
    )
}
pub(super) fn source_stage(messages: &[Message]) -> Value {
    known_source_stage(messages).unwrap_or_else(||json!({"historical_only":true,
        "reference_in_recorded_context":null,"reference_source_indexes":[],"source_documents_consumed":false,
        "execution_authority":false,"current_access_granted":false}))
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = super::context_ledger::history(messages)?;
    manifest["profile"] = super::learning_evidence_source_stage_profile();
    if manifest["opaque_read_progress"] == true {
        return Ok((output, manifest));
    }
    for message in &mut output {
        if message.role != Role::User {
            continue;
        }
        let [ContentPart::Text { text }] = message.content.as_mut_slice() else {
            continue;
        };
        let Ok(mut value) = super::exact_evidence_value(text) else {
            continue;
        };
        if value["reading_progress"] != "recorded-reference-byte-ranges-v1" {
            continue;
        }
        value["instruction"] = json!(
            "Exact historical returned bytes, not understanding or access. Complete ranges include retained text; truncated sources remain truncated. Re-reading covered bytes cannot fetch missing external content."
        );
        manifest["recorded_reference_progress_sha256"] =
            json!(super::learning_window::digest(&value)?);
        *text = serde_json::to_string(&value).map_err(OpenAiError::Json)?;
    }
    manifest["projected_messages_sha256"] = json!(super::learning_window::digest(&output)?);
    Ok((output, manifest))
}
fn snapshot_for(
    request: &ModelRequest,
    messages: &[Message],
    projected: &[Message],
) -> Result<(Message, Value), OpenAiError> {
    let (message, mut manifest) = super::proposal_recovery::snapshot(request, messages)?;
    let [ContentPart::Text { text }] = message.content.as_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    let mut data: Value = serde_json::from_str(text).map_err(OpenAiError::Json)?;
    data["instruction"] =
        json!("Choose one exact currently offered schema; earlier offers are historical.");
    if data.get("reading_notes_guidance").is_some() {
        data["reading_notes_guidance"]["instruction"] =
            json!("Optional cumulative JSON notes before native call; not facts or permission.");
    }
    if let Some(tool) = request
        .tools
        .iter()
        .find(|t| t.name == "submit_dance_candidate")
    {
        let bounds = &tool.input_schema["properties"]["cues"];
        if let (Some(minimum), Some(maximum)) =
            (bounds["minItems"].as_u64(), bounds["maxItems"].as_u64())
        {
            data["candidate_schema_guidance"]["cue_count_minimum"] = json!(minimum);
            data["candidate_schema_guidance"]["cue_count_maximum"] = json!(maximum);
        }
        if data.get("candidate_schema_guidance").is_some() {
            data["candidate_schema_guidance"]["instruction"] = json!(
                "Every cue obeys these bounds, including the first; initial state is not an extra cue. Heading is milliradians. Rejection is not admission."
            );
        }
    }
    data["source_stage"] = source_stage(projected);
    let message = Message::user(serde_json::to_string(&data).map_err(OpenAiError::Json)?);
    manifest["offer_message_sha256"] = json!(super::learning_window::digest(&message)?);
    Ok((message, manifest))
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut projected, mut manifest) = history(messages)?;
    let (offer, proof) = snapshot_for(request, messages, &projected)?;
    projected.push(offer);
    manifest["current_request_offer"] = proof;
    Ok((projected, manifest))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let (projected, _) = history(messages)?;
    let (offer, manifest) = snapshot_for(request, messages, &projected)?;
    request.messages.push(offer);
    request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?["current_request_offer"] = manifest;
    Ok(())
}

#[cfg(test)]
#[path = "brain_learning_offer_view_tests.rs"]
mod tests;
