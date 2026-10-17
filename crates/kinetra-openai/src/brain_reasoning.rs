//! Strict opaque `OpenAI` continuation only; no plaintext or native-tool authority.
use runifold::model::ContentPart;
use serde_json::json;

pub(crate) fn encrypted_item(part: &ContentPart, provider: &str) -> bool {
    let ContentPart::ProviderOpaque(data) = part else {
        return false;
    };
    let Some(item) = data.value.as_object() else {
        return false;
    };
    provider == "openai"
        && data.provider == provider
        && data.kind == "input_item"
        && item.keys().all(|key| {
            matches!(
                key.as_str(),
                "id" | "type" | "summary" | "encrypted_content" | "content" | "status"
            )
        })
        && item.get("type").is_some_and(|v| v == "reasoning")
        && item.get("id").and_then(|v| v.as_str()).is_some_and(|id| {
            !id.is_empty() && id.len() <= 256 && id.bytes().all(|b| b.is_ascii_graphic())
        })
        && item.get("summary").is_some_and(|v| v == &json!([]))
        && item
            .get("encrypted_content")
            .and_then(|v| v.as_str())
            .is_some_and(|v| !v.is_empty() && v.len() <= crate::MAX_RESPONSE_BYTES)
        && item
            .get("content")
            .is_none_or(|v| v.is_null() || v == &json!([]))
        && item
            .get("status")
            .is_none_or(|v| v.is_null() || v == "completed")
}

pub(crate) fn unsupported_recording(part: &ContentPart, provider: &str) -> bool {
    matches!(part, ContentPart::ProviderOpaque(data) if data.value["type"]=="reasoning")
        && !encrypted_item(part, provider)
}
