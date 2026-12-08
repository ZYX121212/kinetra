//! Reversible data-only tool outcome, not a native tool reply or execution grant.
use super::{ContentPart, Message, OpenAiError, Value, json};
pub(in super::super) fn pack(message: &Message) -> Result<Value, OpenAiError> {
    let [ContentPart::ToolResult(result)] = message.content.as_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    let mut header = serde_json::to_value(message).map_err(OpenAiError::Json)?;
    header["content"][0]
        .as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove("content");
    let mut value = json!({"message":header,"projected_message_sha256":super::super::learning_window::digest(message)?});
    let canonical = super::super::exact_evidence_value(text)
        .ok()
        .filter(|v| serde_json::to_string(v).ok().as_deref() == Some(text));
    if let Some(parsed) = canonical {
        value["result"] = parsed;
    } else {
        value["result_utf8"] = json!(text);
    }
    Ok(value)
}
pub(in super::super) fn unpack(value: &Value) -> Result<Message, OpenAiError> {
    let mut message = value["message"].clone();
    if message["content"][0].get("content").is_some() {
        return Err(OpenAiError::InvalidResponse);
    }
    let text = match (value.get("result"), value.get("result_utf8")) {
        (Some(parsed), None) => serde_json::to_string(parsed).map_err(OpenAiError::Json)?,
        (None, Some(raw)) => raw.as_str().ok_or(OpenAiError::InvalidResponse)?.into(),
        _ => return Err(OpenAiError::InvalidResponse),
    };
    message["content"][0]["content"] = json!([{"type":"text","text":text}]);
    let message: Message = serde_json::from_value(message).map_err(OpenAiError::Json)?;
    if super::super::learning_window::digest(&message)? != value["projected_message_sha256"] {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(message)
}

/// Match a selected view or its reviewed reversible dictionary against the original reply.
pub(in super::super) fn matches(value: &Value, expected: &Message) -> bool {
    let Ok(mut message) = unpack(value) else {
        return false;
    };
    if message == *expected {
        return true;
    }
    let [ContentPart::ToolResult(result)] = message.content.as_mut_slice() else {
        return false;
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        return false;
    };
    let Ok(value) = super::super::exact_evidence_value(text) else {
        return false;
    };
    let Ok(expanded) = super::super::expand_learning_result(&value) else {
        return false;
    };
    let Ok(original) = serde_json::to_string(&expanded) else {
        return false;
    };
    *text = original;
    message == *expected
}
