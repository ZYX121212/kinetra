//! Version25 exact shared metadata, while every older request remains replayable.
use super::{ContentPart, Message, OpenAiError, Role, Value, json, query_contract};
use runifold::model::ModelRequest;
#[path = "brain_learning_shared_metadata_codec.rs"]
mod codec;
pub(super) fn project(
    mut output: Vec<Message>,
    mut manifest: Value,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let [ContentPart::Text { text }] = output
        .get_mut(2)
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    let original = super::exact_evidence_value(text)?;
    if original["decision_state"] != "bounded-exact-learning-state-v2" {
        return Err(OpenAiError::InvalidResponse);
    }
    let source = super::learning_window::digest(&original)?;
    let packed = codec::compact(&original)?;
    let applied = packed.is_some();
    if let Some(value) = packed {
        *text = serde_json::to_string(&value).map_err(OpenAiError::Json)?;
    }
    manifest["profile"] = super::learning_evidence_shared_metadata_profile();
    manifest["shared_literal_metadata"] = json!({"version":1,"applied":applied,"restored_frame_sha256":source,"original_journal_retained":true,"execution_authority":false,"source_time_refreshed":false});
    manifest["projected_messages_sha256"] = json!(super::learning_window::digest(&&output[..3])?);
    Ok((output, manifest))
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = query_contract::history(messages)?;
    project(out, m)
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    query_contract::attach(request, messages)?;
    request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?["profile"] =
        super::learning_evidence_shared_metadata_profile();
    Ok(())
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = query_contract::view(request, messages)?;
    project(out, m)
}
pub(super) fn contains(messages: &[Message], expected: &Message) -> bool {
    messages.iter().any(|m| {
        let [ContentPart::Text { text }] = m.content.as_slice() else {
            return false;
        };
        if m.role != Role::User {
            return false;
        }
        let Ok(v) = super::exact_evidence_value(text) else {
            return false;
        };
        if v["decision_state"] != "bounded-exact-learning-state-v3" {
            return super::compact_decision_state::contains(std::slice::from_ref(m), expected);
        }
        let Ok(restored) = codec::expand(&v) else {
            return false;
        };
        let Ok(text) = serde_json::to_string(&restored) else {
            return false;
        };
        super::compact_decision_state::contains(&[Message::user(text)], expected)
    })
}
#[cfg(test)]
#[path = "brain_learning_shared_metadata_tests.rs"]
mod tests;

pub(super) fn expand_frame(v: &Value) -> Result<Value, OpenAiError> {
    if v["decision_state"] == "bounded-exact-learning-state-v3" {
        codec::expand(v)
    } else {
        Ok(v.clone())
    }
}
