//! Reversible references to equal review arguments and literal source text.
use super::{ContentPart, Message, OpenAiError, Value, json};
use runifold::model::ModelRequest;
const KEY: &str = "review_duplicates";
fn frame(messages: &[Message]) -> Result<Value, OpenAiError> {
    let [ContentPart::Text { text }] = messages
        .get(2)
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    super::exact_evidence_value(text)
}
fn put(messages: &mut [Message], frame: &Value) -> Result<(), OpenAiError> {
    let [ContentPart::Text { text }] = messages
        .get_mut(2)
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    *text = frame.to_string();
    Ok(())
}
fn source(messages: &[Message], frame: &Value) -> Option<String> {
    if frame["literal_source_message"]["index"] != 3 {
        return None;
    }
    let [ContentPart::Text { text }] = messages.get(3)?.content.as_slice() else {
        return None;
    };
    (!text.is_empty() && text.len() <= 2048).then(|| text.clone())
}
fn arguments_marker() -> Value {
    json!({"encoding":"same-entry-proposed-arguments-v1"})
}
fn text_marker(text: &str) -> Value {
    json!({"encoding":"same-literal-source-message-v1","index":3,"bytes":text.len(),"sha256":kinetra_protocol::learning_content_digest(text)})
}
fn entry(entries: &mut [Value], turn: &Value) -> Result<usize, OpenAiError> {
    let matching = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e["turn"] == *turn)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let [i] = matching.as_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    let e = &entries[*i];
    if e["proposed_function"] != "review_research_reference"
        || e["result"]["reference_retained"] != true
    {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(*i)
}
pub(super) fn restore(messages: &[Message]) -> Result<Vec<Message>, OpenAiError> {
    let restored = super::evidence_pairs::restore(messages)?;
    let restored = super::review_correction::restore(&restored)?;
    let messages = restored.as_slice();
    if messages.len() < 3 {
        return Ok(messages.to_vec());
    }
    let mut data = frame(messages)?;
    let Some(marker) = data.get(KEY).cloned() else {
        return Ok(messages.to_vec());
    };
    crate::learning_context_feedback::keys(
        &marker,
        &["version", "original_frame_sha256", "reviews"],
    )
    .map_err(|_| OpenAiError::InvalidResponse)?;
    if marker["version"] != 1 {
        return Err(OpenAiError::InvalidResponse);
    }
    let rows = marker["reviews"]
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= crate::MAX_MODEL_ATTEMPTS)
        .ok_or(OpenAiError::InvalidResponse)?;
    let text = source(messages, &data);
    let entries = data["entries"]
        .as_array_mut()
        .ok_or(OpenAiError::InvalidResponse)?;
    if entries.len() > crate::MAX_MODEL_ATTEMPTS {
        return Err(OpenAiError::Capacity);
    }
    let mut seen = Vec::new();
    for row in rows {
        crate::learning_context_feedback::keys(row, &["turn", "source"])
            .map_err(|_| OpenAiError::InvalidResponse)?;
        let turn = row["turn"]
            .as_u64()
            .filter(|n| *n < crate::MAX_MODEL_ATTEMPTS as u64)
            .ok_or(OpenAiError::InvalidResponse)?;
        if seen.contains(&turn) {
            return Err(OpenAiError::InvalidResponse);
        }
        seen.push(turn);
        let i = entry(entries, &row["turn"])?;
        let e = &mut entries[i];
        if e["result"]["model_review"] != arguments_marker() {
            return Err(OpenAiError::InvalidResponse);
        }
        e["result"]["model_review"] = e["proposed_arguments"].clone();
        match row["source"].as_bool() {
            Some(true) => {
                let text = text.as_deref().ok_or(OpenAiError::InvalidResponse)?;
                if e["result"]["selected_reference"]["content"] != text_marker(text) {
                    return Err(OpenAiError::InvalidResponse);
                }
                e["result"]["selected_reference"]["content"] = json!(text);
            }
            Some(false) => {}
            None => return Err(OpenAiError::InvalidResponse),
        }
    }
    data.as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove(KEY);
    if json!(super::learning_window::digest(&data)?) != marker["original_frame_sha256"] {
        return Err(OpenAiError::InvalidResponse);
    }
    let mut out = messages.to_vec();
    put(&mut out, &data)?;
    Ok(out)
}
fn project(
    mut out: Vec<Message>,
    mut manifest: Value,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let original = out.clone();
    let mut data = frame(&out)?;
    let original_digest = super::learning_window::digest(&data)?;
    let text = source(&out, &data);
    let mut rows = Vec::new();
    let entries = data["entries"]
        .as_array_mut()
        .ok_or(OpenAiError::InvalidResponse)?;
    if entries.len() > crate::MAX_MODEL_ATTEMPTS {
        return Err(OpenAiError::Capacity);
    }
    for e in entries {
        if e["proposed_function"] != "review_research_reference"
            || e["result"]["reference_retained"] != true
            || e["result"]["model_review"] != e["proposed_arguments"]
        {
            continue;
        }
        let duplicate = text
            .as_deref()
            .is_some_and(|t| e["result"]["selected_reference"]["content"].as_str() == Some(t));
        e["result"]["model_review"] = arguments_marker();
        if duplicate {
            e["result"]["selected_reference"]["content"] =
                text_marker(text.as_deref().ok_or(OpenAiError::InvalidResponse)?);
        }
        rows.push(json!({"turn":e["turn"],"source":duplicate}));
    }
    if !rows.is_empty() {
        data[KEY] = json!({"version":1,"original_frame_sha256":original_digest,"reviews":rows});
        put(&mut out, &data)?;
        if super::learning_window::digest(&restore(&out)?)?
            != super::learning_window::digest(&original)?
        {
            return Err(OpenAiError::InvalidResponse);
        }
        let count = if data["literal_source_message"]["index"] == 3 {
            4
        } else {
            3
        };
        manifest["projected_messages_sha256"] =
            json!(super::learning_window::digest(&&out[..count])?);
    }
    manifest["profile"] = super::learning_review_duplicates_profile();
    Ok((out, manifest))
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_review_duplicates_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = super::research_choice::history(messages)?;
    project(out, m)
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::research_choice::attach(request, messages)?;
    request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?["profile"] =
        super::learning_review_duplicates_profile();
    Ok(())
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = super::research_choice::view(request, messages)?;
    project(out, m)
}
