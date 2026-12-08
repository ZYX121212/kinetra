//! Per-request tool snapshots; old correction schemas never become lasting permissions.
use super::{ContentPart, KEY, Message, OpenAiError, Role, Value, json};
use runifold::model::{ModelRequest, ToolChoice};
fn hash(value: &impl serde::Serialize) -> Result<String, OpenAiError> {
    let raw = serde_json::to_string(value).map_err(OpenAiError::Json)?;
    if raw.len() > crate::MAX_CONTEXT_BYTES {
        return Err(OpenAiError::Capacity);
    }
    Ok(kinetra_protocol::learning_content_digest(&raw))
}
fn name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
pub(super) fn correction(
    pair: &[Message],
) -> Option<(&runifold::model::ToolCall, &str, Vec<String>)> {
    if pair.len() != 2 || pair[0].role != Role::Assistant || pair[1].role != Role::Tool {
        return None;
    }
    let mut calls = pair[0].content.iter().filter_map(|p| {
        if let ContentPart::ToolCall(c) = p {
            Some(c)
        } else {
            None
        }
    });
    let call = calls.next()?;
    if calls.next().is_some()
        || pair[0]
            .content
            .iter()
            .any(|p| !matches!(p, ContentPart::ToolCall(_) | ContentPart::Text { .. }))
    {
        return None;
    }
    let [ContentPart::ToolResult(result)] = pair[1].content.as_slice() else {
        return None;
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    if !result.is_error || result.call_id != call.id || result.name.as_deref() != Some(&call.name) {
        return None;
    }
    let value = crate::json::decode(text.as_bytes()).ok()?;
    crate::learning_context_feedback::keys(
        &value,
        &[
            "executed",
            "expected_tools",
            "proposal_rejected",
            "proposed_tool",
            "reason",
        ],
    )
    .ok()?;
    if value["executed"] != false
        || value["proposal_rejected"] != true
        || value["proposed_tool"] != call.name
        || !value["reason"].is_string()
    {
        return None;
    }
    let schemas = value["expected_tools"].as_array()?;
    if schemas.is_empty() || schemas.len() > 3 {
        return None;
    }
    let mut names = Vec::new();
    for schema in schemas {
        crate::learning_context_feedback::keys(schema, &["name", "parameters", "strict", "type"])
            .ok()?;
        let tool = schema["name"].as_str()?;
        if !name(tool)
            || schema["strict"] != true
            || schema["type"] != "function"
            || !schema["parameters"].is_object()
            || names.iter().any(|n| n == tool)
        {
            return None;
        }
        names.push(tool.to_owned());
    }
    Some((call, text, names))
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = super::learning_window::evidence_notes_project(messages)?;
    manifest["profile"] = super::learning_evidence_offers_profile();
    let pairs = messages.len().saturating_sub(2) / 2;
    let mut references = Vec::new();
    for (turn, pair) in messages[2..]
        .chunks_exact(2)
        .enumerate()
        .filter(|(i, _)| i + 1 < pairs)
    {
        let Some((call, raw, names)) = correction(pair) else {
            continue;
        };
        let positions = output
            .iter()
            .enumerate()
            .filter_map(|(i, m)| match m.content.as_slice() {
                [ContentPart::ToolResult(r)] if r.call_id == call.id => Some(i),
                _ => None,
            })
            .collect::<Vec<_>>();
        let [index] = positions.as_slice() else {
            continue;
        };
        let [ContentPart::ToolResult(result)] = output[*index].content.as_mut_slice() else {
            continue;
        };
        let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
            continue;
        };
        if text != raw {
            continue;
        }
        let original = kinetra_protocol::learning_content_digest(raw);
        *text=serde_json::to_string(&json!({"proposal_rejected":true,"executed":false,"historical_schema_correction":true,"offer_scope":"original_request_only","original_turn":turn,"original_proposed_tool":call.name,"original_result_sha256":original,"current_offer":"Use the current request tool schemas and final current_tool_offer snapshot.","execution_authority":false})).map_err(OpenAiError::Json)?;
        references.push(json!({"original_turn":turn,"following_confirmed_turn":turn+1,"original_result_sha256":original,"original_pair_sha256":hash(&pair)?,"original_offered_tools":names}));
    }
    manifest["historical_schema_corrections"] = json!(references);
    Ok((output, manifest))
}
pub(super) fn snapshot(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Message, Value), OpenAiError> {
    if request.tools.is_empty() || request.tools.len() > 9 {
        return Err(OpenAiError::InvalidTool);
    }
    let mut names = Vec::new();
    for tool in &request.tools {
        if !name(&tool.name) || names.contains(&tool.name) {
            return Err(OpenAiError::InvalidTool);
        }
        names.push(tool.name.clone());
    }
    match &request.tool_choice {
        ToolChoice::Auto | ToolChoice::Required => {}
        ToolChoice::Named { name } if names.contains(name) => {}
        _ => return Err(OpenAiError::InvalidTool),
    }
    let mut data = json!({"current_tool_offer":"kinetra-current-offer-v1","scope":"this_request_only","offered_tools":names,"tool_choice":request.tool_choice,"exactly_one_tool":true,"historical_corrections_are_not_current_offers":true,"execution_authority":false,"instruction":"Choose one exact currently offered function/schema. Earlier offers and correction schemas apply only to their original request."});
    let note_tools = names
        .iter()
        .filter(|n| matches!(n.as_str(), "read_evidence" | "submit_dance_candidate"))
        .cloned()
        .collect::<Vec<_>>();
    if !note_tools.is_empty() {
        data["reading_notes_guidance"] = json!({"when":note_tools,"maximum_note_utf8_bytes":1024,"working_notes_profile":"learning-working-notes-v1","through_evidence_query":super::learning_window::latest_evidence_query(messages),"text_fields":["working_notes_profile","through_evidence_query","notes"],"instruction":"Emit one text JSON object before the function call, not an extra function argument. Supply your own cumulative findings, uncertainty and constraints in notes; do not copy guidance text. Notes remain unverified and grant no permission.","source_documents_consumed":false});
    }
    let message = Message::user(serde_json::to_string(&data).map_err(OpenAiError::Json)?);
    let manifest = json!({"profile":"kinetra-current-offer-v1","scope":"this_request_only","original_tool_specs_sha256":hash(&request.tools)?,"original_tool_choice_sha256":hash(&request.tool_choice)?,"offer_message_sha256":hash(&message)?,"offered_tools":names,"execution_authority":false});
    Ok((message, manifest))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    if request.metadata.get(KEY).is_none_or(|m| {
        m["profile"] != super::learning_evidence_offers_profile()
            && m["profile"] != super::learning_evidence_thin_profile()
    }) {
        return Err(OpenAiError::InvalidResponse);
    }
    let (message, manifest) = snapshot(request, messages)?;
    request.messages.push(message);
    request
        .metadata
        .get_mut(KEY)
        .ok_or(OpenAiError::InvalidResponse)?["current_request_offer"] = manifest;
    Ok(())
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut projected, mut manifest) = history(messages)?;
    let (offer, offer_manifest) = snapshot(request, messages)?;
    projected.push(offer);
    manifest["current_request_offer"] = offer_manifest;
    Ok((projected, manifest))
}

#[cfg(test)]
#[path = "brain_learning_offer_tests.rs"]
mod tests;
