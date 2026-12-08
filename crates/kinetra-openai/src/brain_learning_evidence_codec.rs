//! Reversible metadata dictionaries; numeric spellings are checked against original text.
use super::{OpenAiError, Value};
const TAG: &str = "learning-source-metadata-dictionary-v1";
/// Parse canonical formatter text with correctly rounded standard float parsing.
/// The legacy decoder remains unchanged for every old window/profile.
pub(super) fn exact(raw: &str) -> Result<Value, OpenAiError> {
    if raw.len() > crate::MAX_CONTEXT_BYTES {
        return Err(OpenAiError::Capacity);
    }
    let mut value = crate::json::decode(raw.as_bytes())?;
    let mut tokens = Vec::new();
    let bytes = raw.as_bytes();
    let mut index = 0;
    let mut quoted = false;
    let mut escaped = false;
    while index < bytes.len() {
        let b = bytes[index];
        if quoted {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                quoted = false;
            }
            index += 1;
            continue;
        }
        if b == b'"' {
            quoted = true;
            index += 1;
            continue;
        }
        if b == b'-' || b.is_ascii_digit() {
            let start = index;
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_digit()
                    || matches!(bytes[index], b'-' | b'+' | b'.' | b'e' | b'E'))
            {
                index += 1;
            }
            tokens.push(&raw[start..index]);
        } else {
            index += 1;
        }
    }
    correct(&mut value, &mut tokens.into_iter())?;
    // Reject unrecognized ordering/spellings rather than changing numeric or unknown data.
    if serde_json::to_string(&value).map_err(OpenAiError::Json)? != raw.trim() {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(value)
}
fn correct<'a>(
    value: &mut Value,
    tokens: &mut impl Iterator<Item = &'a str>,
) -> Result<(), OpenAiError> {
    match value {
        Value::Number(number) => {
            let raw = tokens.next().ok_or(OpenAiError::InvalidResponse)?;
            *number = if raw.contains(['.', 'e', 'E']) {
                serde_json::Number::from_f64(
                    raw.parse::<f64>()
                        .map_err(|_| OpenAiError::InvalidResponse)?,
                )
                .ok_or(OpenAiError::InvalidResponse)?
            } else {
                raw.parse().map_err(|_| OpenAiError::InvalidResponse)?
            };
        }
        Value::Array(values) => {
            for value in values {
                correct(value, tokens)?;
            }
        }
        Value::Object(values) => {
            for value in values.values_mut() {
                correct(value, tokens)?;
            }
        }
        _ => {}
    }
    Ok(())
}
pub(super) fn compact(raw: &str) -> Result<Option<String>, OpenAiError> {
    let Ok(value) = exact(raw) else {
        return Ok(None);
    };
    let mut packed = super::codec::compact(&value)?;
    if packed == value {
        return Ok(None);
    }
    let object = packed.as_object_mut().ok_or(OpenAiError::InvalidResponse)?;
    object.remove("context_projection");
    object.insert("tool_result_projection".into(), Value::String(TAG.into()));
    if let Some(references) = readable_references(&value) {
        packed["source_read_references"] = references;
    }
    let text = serde_json::to_string(&packed).map_err(OpenAiError::Json)?;
    if text.len() >= raw.len() {
        return Ok(None);
    }
    let restored = expand(&exact(&text)?)?;
    if serde_json::to_string(&restored).map_err(OpenAiError::Json)? != raw.trim() {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(Some(text))
}
pub(super) fn expand(value: &Value) -> Result<Value, OpenAiError> {
    if value["tool_result_projection"] != TAG {
        return Err(OpenAiError::InvalidResponse);
    }
    let mut packed = value.clone();
    let object = packed.as_object_mut().ok_or(OpenAiError::InvalidResponse)?;
    if object.contains_key("context_projection") {
        return Err(OpenAiError::InvalidResponse);
    }
    let references = object.remove("source_read_references");
    object.remove("tool_result_projection");
    object.insert(
        "context_projection".into(),
        Value::String("learning-context-lossless-v2".into()),
    );
    let original = super::codec::expand(&packed)?;
    if references != readable_references(&original) {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(original)
}
fn readable_references(original: &Value) -> Option<Value> {
    if original["context_projection"] != "learning-context-decision-v1" {
        return None;
    }
    let sources=original["source_references"].as_array()?.iter().map(|s|serde_json::json!({"source_index":s["source_index"],"source_sha256":s["sha256"],"source_bytes":s["bytes"],"kind":s["kind"]})).collect::<Vec<_>>();
    Some(serde_json::json!({"context_id":original["context_id"],"sources":sources}))
}
