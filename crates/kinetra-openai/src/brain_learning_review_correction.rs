//! Reversible nonexecuting schema feedback and bounded literal-review guidance.
use super::{ContentPart, Message, OpenAiError, Value, json};
use crate::ToolKind;
use runifold::model::ModelRequest;
const KEY: &str = "correction_schemas";
const ENCODING: &str = "original-source-tool-schemas-v1";
const FORMAT: &str = "expected_tools binds original source-native schema names/SHA. Full feedback stays recorded; only current request tools are offers.";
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
fn put(messages: &mut [Message], value: &Value) -> Result<(), OpenAiError> {
    let [ContentPart::Text { text }] = messages
        .get_mut(2)
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    *text = value.to_string();
    Ok(())
}
fn schemas(names: &[Value]) -> Result<Value, OpenAiError> {
    if names.is_empty() || names.len() > 16 {
        return Err(OpenAiError::InvalidResponse);
    }
    let catalog = [
        ToolKind::DiscoverCapabilities,
        ToolKind::SearchReferences,
        ToolKind::SubmitDanceCandidate,
        ToolKind::TrialDanceCandidate,
        ToolKind::ExecuteDanceCandidate,
        ToolKind::CancelTask,
        ToolKind::ReadMemory,
        ToolKind::ReadContext,
        ToolKind::ReadEvidence,
        ToolKind::ReadResearchDocument,
        ToolKind::ReviewResearchReference,
    ];
    let kinds = names
        .iter()
        .map(|name| {
            catalog
                .iter()
                .find(|k| Some(k.name()) == name.as_str())
                .copied()
                .ok_or(OpenAiError::InvalidResponse)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = crate::AllowedTools::new(&kinds)?.schemas();
    for v in &mut out {
        super::source_handles::schema(v);
    }
    Ok(json!(out))
}
fn entry<'a>(data: &'a mut Value, turn: &Value) -> Result<&'a mut Value, OpenAiError> {
    let rows = data["entries"]
        .as_array_mut()
        .filter(|a| a.len() <= crate::MAX_MODEL_ATTEMPTS)
        .ok_or(OpenAiError::InvalidResponse)?;
    let indices = rows
        .iter()
        .enumerate()
        .filter(|(_, e)| e["turn"] == *turn)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let [i] = indices.as_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    let row = &mut rows[*i];
    if row["is_error"] != true
        || row["result"]["proposal_rejected"] != true
        || row["result"]["executed"] != false
    {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(row)
}
pub(super) fn restore(messages: &[Message]) -> Result<Vec<Message>, OpenAiError> {
    let Some(message) = messages.get(2) else {
        return Ok(messages.to_vec());
    };
    let [ContentPart::Text { text }] = message.content.as_slice() else {
        return Ok(messages.to_vec());
    };
    // Ordinary historical frames have no new marker. Avoid another parse on
    // all prior profiles; a matching marker still receives closed validation.
    if !text.contains("\"correction_schemas\"") {
        return Ok(messages.to_vec());
    }
    let mut data = frame(messages)?;
    let Some(marker) = data.get(KEY).cloned() else {
        return Ok(messages.to_vec());
    };
    crate::learning_context_feedback::keys(
        &marker,
        &["version", "original_frame_sha256", "turns", "format"],
    )
    .map_err(|_| OpenAiError::InvalidResponse)?;
    if marker["version"] != 1 || marker["format"] != FORMAT {
        return Err(OpenAiError::InvalidResponse);
    }
    let turns = marker["turns"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= crate::MAX_MODEL_ATTEMPTS)
        .ok_or(OpenAiError::InvalidResponse)?;
    let mut seen = Vec::new();
    for turn in turns {
        let number = turn
            .as_u64()
            .filter(|n| *n < crate::MAX_MODEL_ATTEMPTS as u64)
            .ok_or(OpenAiError::InvalidResponse)?;
        if seen.contains(&number) {
            return Err(OpenAiError::InvalidResponse);
        }
        seen.push(number);
        let row = entry(&mut data, turn)?;
        let reference = &row["result"]["expected_tools"];
        crate::learning_context_feedback::keys(reference, &["encoding", "names", "sha256"])
            .map_err(|_| OpenAiError::InvalidResponse)?;
        if reference["encoding"] != ENCODING {
            return Err(OpenAiError::InvalidResponse);
        }
        let names = reference["names"]
            .as_array()
            .ok_or(OpenAiError::InvalidResponse)?;
        let original = schemas(names)?;
        if json!(super::learning_window::digest(&original)?) != reference["sha256"] {
            return Err(OpenAiError::InvalidResponse);
        }
        row["result"]["expected_tools"] = original;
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
fn project(out: Vec<Message>, manifest: Value) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut original = super::evidence_pairs::restore(&out)?;
    let mut data = frame(&original)?;
    let digest = super::learning_window::digest(&data)?;
    let mut turns = Vec::new();
    for row in data["entries"]
        .as_array_mut()
        .ok_or(OpenAiError::InvalidResponse)?
    {
        if row["is_error"] != true
            || row["result"]["proposal_rejected"] != true
            || row["result"]["executed"] != false
        {
            continue;
        }
        let Some(tools) = row["result"]["expected_tools"]
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= 16)
        else {
            continue;
        };
        let names = tools.iter().map(|t| t["name"].clone()).collect::<Vec<_>>();
        let Ok(canonical) = schemas(&names) else {
            continue;
        };
        if canonical != row["result"]["expected_tools"] {
            continue;
        }
        row["result"]["expected_tools"] = json!({"encoding":ENCODING,"names":names,"sha256":super::learning_window::digest(&canonical)?});
        turns.push(row["turn"].clone());
    }
    let (out, mut m) = if turns.is_empty() {
        (out, manifest)
    } else {
        data[KEY] =
            json!({"version":1,"original_frame_sha256":digest,"turns":turns,"format":FORMAT});
        put(&mut original, &data)?;
        let restored = restore(&original)?;
        if restored != super::evidence_pairs::restore(&out)? {
            return Err(OpenAiError::InvalidResponse);
        }
        super::evidence_pairs::project(original, manifest)?
    };
    m["profile"] = super::learning_review_correction_profile();
    Ok((out, m))
}
fn latest_review(messages: &[Message]) -> Option<(&runifold::model::ToolCall, Value, bool)> {
    if !messages.len().is_multiple_of(2) || messages.len() > 2 + 2 * crate::MAX_MODEL_ATTEMPTS {
        return None;
    }
    let pair = messages.get(2..)?.chunks_exact(2).rev().find(|pair| {
        pair[0]
            .content
            .iter()
            .any(|p| matches!(p,ContentPart::ToolCall(c) if c.name=="review_research_reference"))
    })?;
    if pair[0].role != runifold::model::Role::Assistant
        || pair[1].role != runifold::model::Role::Tool
    {
        return None;
    }
    if pair[0]
        .content
        .iter()
        .any(|p| !matches!(p, ContentPart::Text { .. } | ContentPart::ToolCall(_)))
    {
        return None;
    }
    let calls = pair[0]
        .content
        .iter()
        .filter_map(|p| {
            if let ContentPart::ToolCall(c) = p {
                Some(c)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let [call] = calls.as_slice() else {
        return None;
    };
    let [ContentPart::ToolResult(result)] = pair[1].content.as_slice() else {
        return None;
    };
    if result.call_id != call.id || result.name.as_deref() != Some(call.name.as_str()) {
        return None;
    }
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    Some((
        call,
        crate::json::decode(text.as_bytes()).ok()?,
        result.is_error,
    ))
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let review = request
        .tools
        .iter()
        .any(|t| t.name == "review_research_reference");
    let [ContentPart::Text { text }] = request
        .messages
        .last_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    let mut offer = super::exact_evidence_value(text)?;
    if review {
        offer["argument_contract"] = json!("Use declared native fields only; no notes argument.");
        offer["research_choice"]["instruction"] = json!(
            "Quote current text literally, including Markdown; quote/idea/adaptation each use1..512 UTF-8 bytes. Coverage is not relevance. Inspect/search/cancel if unsuitable. Reserve original calls for Context, candidate, trial/revision/formal."
        );
        if let Some((call, result, is_error)) = latest_review(messages) {
            let fields = ["quoted_text", "movement_idea", "body_adaptation"];
            let lengths = fields
                .iter()
                .map(|field| {
                    (
                        field.to_string(),
                        call.arguments[field]
                            .as_str()
                            .map(str::len)
                            .map_or(Value::Null, |n| json!(n)),
                    )
                })
                .collect::<serde_json::Map<_, _>>();
            if !is_error
                && result["reference_review_rejected"] == true
                && result["reason"] == "QuotedTextNotInSelectedSource"
            {
                offer["review_correction"] = json!({"reason":"QuotedTextNotInSelectedSource","text_utf8_bytes":lengths,"maximum_each":512,"execution_authority":false,"source_and_arguments_unchanged":true});
            } else if is_error && result["proposal_rejected"] == true && result["executed"] == false
            {
                offer["review_correction"] = json!({"reason":"LocalSchemaRejection","text_utf8_bytes":lengths,"maximum_each":512,"execution_authority":false,"source_and_arguments_unchanged":true});
            }
        }
    }
    *text = offer.to_string();
    let digest = super::learning_window::digest(
        request
            .messages
            .last()
            .ok_or(OpenAiError::InvalidResponse)?,
    )?;
    let m = request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    m["profile"] = super::learning_review_correction_profile();
    m["current_request_offer"]["offer_message_sha256"] = json!(digest);
    Ok(())
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_review_correction_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, m) = super::candidate_reference::history(messages)?;
    project(out, m)
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::candidate_reference::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    let (out, m) = super::candidate_reference::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), m);
    super::candidate_reference::attach(&mut legacy, messages)?;
    let (out, m) = super::candidate_reference::view(&legacy, messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), m);
    current(&mut legacy, messages)?;
    if legacy.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    let m = legacy
        .metadata
        .remove(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    project(legacy.messages, m)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_catalog_is_bounded_native_and_refuses_foreign_or_duplicate_names() {
        for names in [
            vec![],
            vec![json!("move_actuator")],
            vec![json!("cancel_task"), json!("cancel_task")],
            vec![json!("cancel_task"); 17],
        ] {
            assert!(schemas(&names).is_err());
        }
        let v = schemas(&[
            json!("read_research_document"),
            json!("review_research_reference"),
        ])
        .expect("original source schemas");
        assert_eq!(
            v[0]["parameters"]["properties"]["maximum_bytes"]["maximum"],
            1024
        );
        assert_eq!(
            v[1]["parameters"]["properties"]["quoted_text"]["maxLength"],
            512
        );
        assert_eq!(
            v[1]["parameters"]["properties"]["selection"]["required"],
            json!(["document_handle", "offset", "maximum_bytes"])
        );
    }
}
