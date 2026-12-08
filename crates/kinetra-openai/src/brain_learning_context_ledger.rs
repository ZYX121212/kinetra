//! Bounded table of already superseded Context references; latest outcomes stay native.
use super::{ContentPart, Message, OpenAiError, Role, Value, json};
use runifold::model::ModelRequest;
const COLUMNS: [&str; 5] = [
    "call_id",
    "raw_arguments",
    "context_turn",
    "newest_decision_turn",
    "original_wire_sha256",
];
fn retired(pair: &[Message]) -> Option<Value> {
    let [assistant, tool] = pair else { return None };
    let [ContentPart::ToolCall(call)] = assistant.content.as_slice() else {
        return None;
    };
    let [ContentPart::ToolResult(result)] = tool.content.as_slice() else {
        return None;
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    if assistant.role != Role::Assistant
        || tool.role != Role::Tool
        || !assistant.metadata.is_empty()
        || !tool.metadata.is_empty()
        || call.name != "read_context"
        || call.arguments != json!({})
        || !call.metadata.is_empty()
        || call.id != result.call_id
        || result.name.as_deref() != Some("read_context")
        || result.is_error
        || result.structured_content.is_some()
        || !result.metadata.is_empty()
    {
        return None;
    }
    let value = super::exact_evidence_value(text).ok()?;
    crate::learning_context_feedback::keys(
        &value,
        &[
            "context_projection",
            "historical_only",
            "execution_authority",
            "original_turn",
            "newest_decision_turn",
            "original_wire_sha256",
            "complete_source_consumption_verified",
        ],
    )
    .ok()?;
    if value["context_projection"] != "learning-decision-journal-reference-v1"
        || value["historical_only"] != true
        || value["execution_authority"] != false
        || value["complete_source_consumption_verified"] != false
    {
        return None;
    }
    Some(json!([
        call.id,
        call.raw_arguments,
        value["original_turn"],
        value["newest_decision_turn"],
        value["original_wire_sha256"]
    ]))
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (base, mut manifest) = super::learning_window::evidence_read_view_project(messages)?;
    manifest["profile"] = super::learning_evidence_context_ledger_profile();
    if manifest["opaque_read_progress"] == true {
        return Ok((base, manifest));
    }
    let originals = super::groups(messages, true);
    let mut output = Vec::with_capacity(base.len());
    let mut rows = Vec::new();
    let mut proofs = Vec::new();
    let mut index = 0;
    while index < base.len() {
        let pair = base.get(index..index + 2);
        let row = pair.and_then(retired).filter(|row| {
            originals.iter().any(|group| {
                group.call.id == row[0]
                    && group.index + 1 < messages.len().saturating_sub(2) / 2
                    && json!(group.index) == row[2]
            })
        });
        if let Some(row) = row {
            let original = originals
                .iter()
                .find(|group| group.call.id == row[0])
                .expect("row was checked against original group");
            proofs.push(json!({"original_turn":original.index,"original_pair_sha256":super::learning_window::digest(&original.pair)?,
                "projected_pair_sha256":super::learning_window::digest(&pair.expect("checked pair"))?,"row":rows.len()}));
            rows.push(row);
            index += 2;
        } else {
            output.push(base[index].clone());
            index += 1;
        }
    }
    if !rows.is_empty() {
        output.insert(2, Message::user(serde_json::to_string(&json!({
            "context_history":"superseded-context-reference-table-v1", "historical_only":true,
            "execution_authority":false,"current_access_granted":false,"source_documents_included":false,
            "complete_source_consumption_verified":false,"reference_projection":"learning-decision-journal-reference-v1",
            "columns":COLUMNS,"rows":rows
        })).map_err(OpenAiError::Json)?));
    }
    manifest["superseded_context_pairs"] = json!(proofs);
    manifest["projected_messages_sha256"] = json!(super::learning_window::digest(&output)?);
    Ok((output, manifest))
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = history(messages)?;
    let (offer, offer_manifest) = super::proposal_recovery::snapshot(request, messages)?;
    output.push(offer);
    manifest["current_request_offer"] = offer_manifest;
    Ok((output, manifest))
}

#[cfg(test)]
#[path = "brain_learning_context_ledger_tests.rs"]
mod tests;
