//! Versioned reversible envelope elision; v22 remains byte-for-byte replayable.
use super::{ContentPart, Message, OpenAiError, Role, Value, decision_state, json};
use runifold::model::ModelRequest;
const FRAME: &str = "bounded-exact-learning-state-v2";
fn header(value: &Value) -> Value {
    json!({"role":"tool","metadata":{},"content":[{"type":"tool_result",
        "call_id":value["call_id"],"name":value["proposed_function"],
        "is_error":value["is_error"],"metadata":{}}]})
}
pub(super) fn compact(value: &mut Value) -> Result<Value, OpenAiError> {
    // Compare the entire serialized header, including unknown fields. No missing
    // source metadata is treated as an empty or healthy value.
    let original = decision_state::entry::unpack(value)?;
    let proof = json!({"turn":value["turn"],"call_id":value["call_id"],
        "projected_message_sha256":value["projected_message_sha256"]});
    let mut candidate = value.clone();
    candidate["is_error"] = value["message"]["content"][0]["is_error"].clone();
    if candidate["is_error"].is_boolean() && header(&candidate) == value["message"] {
        candidate["encoding"] = json!("tool-result-v1");
        let map = candidate
            .as_object_mut()
            .ok_or(OpenAiError::InvalidResponse)?;
        map.remove("message");
        map.remove("projected_message_sha256");
        // Only use elision when its exact inverse reproduces the complete Message.
        if restore(&candidate)? != original {
            return Err(OpenAiError::InvalidResponse);
        }
        *value = candidate;
    }
    Ok(proof)
}
fn legacy(value: &Value) -> Result<Value, OpenAiError> {
    if value.get("encoding").is_none() {
        return Ok(value.clone());
    }
    if value["encoding"] != "tool-result-v1"
        || value.get("message").is_some()
        || value.get("projected_message_sha256").is_some()
        || !value["call_id"].is_string()
        || !value["proposed_function"].is_string()
        || !value["is_error"].is_boolean()
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let text = match (value.get("result"), value.get("result_utf8")) {
        (Some(v), None) => serde_json::to_string(v).map_err(OpenAiError::Json)?,
        (None, Some(v)) => v.as_str().ok_or(OpenAiError::InvalidResponse)?.to_owned(),
        _ => return Err(OpenAiError::InvalidResponse),
    };
    let mut message = header(value);
    message["content"][0]["content"] = json!([{"type":"text","text":text}]);
    let message: Message = serde_json::from_value(message).map_err(OpenAiError::Json)?;
    let mut output = value.clone();
    output["message"] = header(value);
    output["projected_message_sha256"] = json!(super::learning_window::digest(&message)?);
    Ok(output)
}
pub(super) fn restore(value: &Value) -> Result<Message, OpenAiError> {
    decision_state::entry::unpack(&legacy(value)?)
}
fn project(
    mut output: Vec<Message>,
    mut manifest: Value,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let message = output.get_mut(2).ok_or(OpenAiError::InvalidResponse)?;
    let [ContentPart::Text { text }] = message.content.as_mut_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    let mut frame = super::exact_evidence_value(text)?;
    if frame["decision_state"] != "bounded-exact-learning-state-v1" {
        return Err(OpenAiError::InvalidResponse);
    }
    let mut proofs = Vec::new();
    for entry in frame["entries"]
        .as_array_mut()
        .ok_or(OpenAiError::InvalidResponse)?
    {
        proofs.push(compact(entry)?);
    }
    frame["decision_state"] = json!(FRAME);
    *text = serde_json::to_string(&frame).map_err(OpenAiError::Json)?;
    manifest["profile"] = super::learning_evidence_compact_decision_state_profile();
    manifest["decision_entry_integrity"] = json!(proofs);
    // Preserve the v22 manifest convention: this digest excludes the current offer.
    manifest["projected_messages_sha256"] = json!(super::learning_window::digest(&&output[..3])?);
    Ok((output, manifest))
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (output, manifest) = decision_state::history(messages)?;
    project(output, manifest)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (output, manifest) = decision_state::view(request, messages)?;
    project(output, manifest)
}
pub(super) fn contains(messages: &[Message], expected: &Message) -> bool {
    // Callers first validate the complete closed history and rederived request.
    // This is exact delivery matching, not independent authentication of a frame.
    messages.iter().any(|m| {
        let [ContentPart::Text { text }] = m.content.as_slice() else {
            return false;
        };
        if m.role != Role::User {
            return false;
        }
        let Ok(frame) = super::exact_evidence_value(text) else {
            return false;
        };
        frame["decision_state"] == FRAME
            && frame["entries"].as_array().is_some_and(|entries| {
                entries
                    .iter()
                    .filter(|e| e["call_id"] == frame["slots"]["last"])
                    .any(|e| legacy(e).is_ok_and(|v| decision_state::entry::matches(&v, expected)))
            })
    })
}
#[cfg(test)]
#[path = "brain_learning_compact_decision_state_tests.rs"]
mod tests;
