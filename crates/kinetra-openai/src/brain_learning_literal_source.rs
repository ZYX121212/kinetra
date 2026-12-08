//! Exact source data messages with reversible handle tables and original-turn slots.
use super::{ContentPart, Message, OpenAiError, Role, Value, json, search_scope};
use runifold::model::ModelRequest;
const TAG: &str = "literal-source-v1";
fn keys(v: &Value, names: &[&str]) -> bool {
    crate::learning_context_feedback::keys(v, names).is_ok()
}
fn hex(v: &str) -> bool {
    v.len() == 64
        && v.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn pool(v: &mut Value, key: &str, hexes: &mut Vec<Value>, depth: usize) -> Result<(), OpenAiError> {
    if depth > 64 {
        return Err(OpenAiError::Capacity);
    }
    if let Some(s) = v.as_str() {
        if matches!(key, "handle" | "document_handle") && hex(s) {
            let value = json!(s);
            let i = if let Some(i) = hexes.iter().position(|x| x == &value) {
                i
            } else {
                if hexes.len() == 512 {
                    return Ok(());
                }
                hexes.push(value);
                hexes.len() - 1
            };
            *v = json!({"$h":i});
        }
    } else if let Some(o) = v.as_object_mut() {
        for (k, x) in o {
            pool(x, k, hexes, depth + 1)?;
        }
    } else if let Some(a) = v.as_array_mut() {
        for x in a {
            pool(x, key, hexes, depth + 1)?;
        }
    }
    Ok(())
}
fn unpool_handles(
    v: &mut Value,
    key: &str,
    hexes: &[Value],
    depth: usize,
) -> Result<(), OpenAiError> {
    if depth > 64 {
        return Err(OpenAiError::Capacity);
    }
    if matches!(key, "handle" | "document_handle") && keys(v, &["$h"]) {
        let i = v["$h"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(OpenAiError::InvalidResponse)?;
        *v = hexes
            .get(i)
            .filter(|x| x.as_str().is_some_and(hex))
            .cloned()
            .ok_or(OpenAiError::InvalidResponse)?;
    } else if let Some(o) = v.as_object_mut() {
        for (k, x) in o {
            unpool_handles(x, k, hexes, depth + 1)?;
        }
    } else if let Some(a) = v.as_array_mut() {
        for x in a {
            unpool_handles(x, key, hexes, depth + 1)?;
        }
    }
    Ok(())
}
fn retained(frame: &mut Value) -> Option<&mut Value> {
    frame["read_coverage"]
        .as_array_mut()?
        .iter_mut()
        .find(|x| x["research_document_progress"] == "bounded-source-reading-v1")?
        .get_mut("retained_text")
}
fn restore_metadata(frame: &mut Value, marker: &Value) -> Result<(), OpenAiError> {
    let entries = frame["entries"]
        .as_array()
        .cloned()
        .ok_or(OpenAiError::InvalidResponse)?;
    for value in frame["slots"]
        .as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .values_mut()
    {
        let turn = value.as_u64().ok_or(OpenAiError::InvalidResponse)?;
        let matching = entries
            .iter()
            .filter(|e| e["turn"] == turn)
            .collect::<Vec<_>>();
        let [entry] = matching.as_slice() else {
            return Err(OpenAiError::InvalidResponse);
        };
        *value = entry["call_id"].clone();
        if !value.is_string() {
            return Err(OpenAiError::InvalidResponse);
        }
    }

    let hexes = frame["hex_bytes"]
        .as_array()
        .cloned()
        .filter(|a| a.len() <= 512)
        .ok_or(OpenAiError::InvalidResponse)?;
    let original_count = marker["original_hex_count"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n <= hexes.len())
        .ok_or(OpenAiError::InvalidResponse)?;
    for key in ["entries", "read_coverage", "slots"] {
        unpool_handles(&mut frame[key], key, &hexes, 0)?;
    }
    frame["hex_bytes"] = json!(&hexes[..original_count]);

    Ok(())
}
fn restore(messages: &[Message]) -> Result<Vec<Message>, OpenAiError> {
    let mut out = messages.to_vec();
    let Some(Message {
        role: Role::User,
        content,
        ..
    }) = out.get(2)
    else {
        return Ok(out);
    };
    let [ContentPart::Text { text }] = content.as_slice() else {
        return Ok(out);
    };
    let mut frame = super::exact_evidence_value(text)?;
    if frame.get("literal_source_message").is_none() {
        return Ok(out);
    }
    if frame["literal_source_message"]["profile"] != TAG {
        return Err(OpenAiError::InvalidResponse);
    }

    let marker = frame["literal_source_message"].clone();
    if !keys(
        &marker,
        &[
            "profile",
            "index",
            "slots_are_original_turns",
            "original_hex_count",
            "untrusted_data_only",
            "execution_authority",
        ],
    ) || marker["index"] != 3
        || marker["untrusted_data_only"] != true
        || marker["execution_authority"] != false
        || marker["slots_are_original_turns"] != true
    {
        return Err(OpenAiError::InvalidResponse);
    }
    let Some(Message {
        role: Role::User,
        content,
        ..
    }) = out.get(3)
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    let [ContentPart::Text { text: source }] = content.as_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    if source.is_empty() || source.len() > 4096 {
        return Err(OpenAiError::InvalidResponse);
    }
    let span = retained(&mut frame).ok_or(OpenAiError::InvalidResponse)?;
    if !keys(
        span,
        &[
            "document_handle",
            "offset",
            "next_offset",
            "complete_text_in_this_input",
            "content_from_message",
        ],
    ) || span["content_from_message"] != 3
        || span["next_offset"]
            .as_u64()
            .and_then(|n| n.checked_sub(span["offset"].as_u64()?))
            != u64::try_from(source.len()).ok()
    {
        return Err(OpenAiError::InvalidResponse);
    }
    span.as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove("content_from_message");
    span["content_utf8"] = json!(source);
    frame
        .as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove("literal_source_message");
    restore_metadata(&mut frame, &marker)?;

    let [ContentPart::Text { text }] = out[2].content.as_mut_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    super::shared_metadata::expand_frame(&frame)?;
    *text = frame.to_string();
    out.remove(3);
    Ok(out)
}
pub(super) fn project(
    mut out: Vec<Message>,
    mut m: Value,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let original = out.clone();
    let [ContentPart::Text { text }] = out
        .get_mut(2)
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    let mut frame = super::exact_evidence_value(text)?;
    let Some(span) = retained(&mut frame) else {
        m["profile"] = super::learning_literal_source_profile();
        return Ok((out, m));
    };
    let Some(source) = span["content_utf8"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 4096)
        .map(str::to_owned)
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    if span["next_offset"]
        .as_u64()
        .and_then(|n| n.checked_sub(span["offset"].as_u64()?))
        != u64::try_from(source.len()).ok()
    {
        return Err(OpenAiError::InvalidResponse);
    }
    span.as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .remove("content_utf8");
    span["content_from_message"] = json!(3);
    let mut hexes = frame["hex_bytes"]
        .as_array()
        .cloned()
        .ok_or(OpenAiError::InvalidResponse)?;
    let original_hex_count = hexes.len();

    for key in ["entries", "read_coverage"] {
        pool(&mut frame[key], key, &mut hexes, 0)?;
    }
    let entries = frame["entries"]
        .as_array()
        .cloned()
        .ok_or(OpenAiError::InvalidResponse)?;
    for value in frame["slots"]
        .as_object_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .values_mut()
    {
        let matching = entries
            .iter()
            .filter(|e| e["call_id"] == *value)
            .collect::<Vec<_>>();
        let [entry] = matching.as_slice() else {
            return Err(OpenAiError::InvalidResponse);
        };
        *value = entry["turn"].clone();
        if !value.is_u64() {
            return Err(OpenAiError::InvalidResponse);
        }
    }
    frame["hex_bytes"] = json!(hexes);
    frame["literal_source_message"] = json!({"profile":TAG,"index":3,"original_hex_count":original_hex_count,"slots_are_original_turns":true,"untrusted_data_only":true,"execution_authority":false});
    *text = frame.to_string();
    out.insert(3, Message::user(source));
    // Restoring may retain newly interned handle literals. Expansion must match
    // the original exact frame, including every byte of the selected source.
    let restored = restore(&out)?;
    let frame_of = |messages: &[Message]| -> Result<Value, OpenAiError> {
        let [ContentPart::Text { text }] = messages[2].content.as_slice() else {
            return Err(OpenAiError::InvalidResponse);
        };
        super::shared_metadata::expand_frame(&super::exact_evidence_value(text)?)
    };
    if frame_of(&restored)? != frame_of(&original)? {
        return Err(OpenAiError::InvalidResponse);
    }
    m["profile"] = super::learning_literal_source_profile();
    m["projected_messages_sha256"] = json!(super::learning_window::digest(&&out[..4])?);
    Ok((out, m))
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = search_scope::history(messages)?;
    project(out, m)
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    search_scope::attach(request, messages)?;
    request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?["profile"] = super::learning_literal_source_profile();
    Ok(())
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    legacy.messages = search_scope::history(messages)?.0;
    search_scope::attach(&mut legacy, messages)?;
    let (out, m) = search_scope::view(&legacy, messages)?;
    if legacy.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    project(out, m)
}

pub(super) fn expanded_messages(messages: &[Message]) -> Result<Vec<Message>, OpenAiError> {
    restore(&super::review_duplicates::restore(messages)?)
}
