//! Historical Context metadata and exact native read selections; never access or authority.
use super::{
    ContentPart, Message, OpenAiError, Role, Value, json, research_window, shared_metadata,
};
use runifold::model::ModelRequest;

fn thin(raw: &str) -> Option<String> {
    let decision = crate::learning_context_feedback::project_recorded_decision(raw).ok()?;
    crate::learning_context_feedback::project_thin_decision(&decision).ok()
}
pub(super) fn original_context(messages: &[Message]) -> Option<&str> {
    // Find the newest attempted Context before parsing its result. A malformed
    // or rejected latest reply must not fall back to an older prepared capture.
    let pair = messages.get(2..)?.chunks_exact(2).rev().find(|pair| {
        pair[0]
            .content
            .iter()
            .any(|p| matches!(p,ContentPart::ToolCall(c) if c.name=="read_context"))
    })?;
    if pair[0].role != Role::Assistant || pair[1].role != Role::Tool {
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
    if call.arguments != json!({}) {
        return None;
    }
    if let Some(raw) = &call.raw_arguments
        && super::exact_evidence_value(raw).ok() != Some(json!({}))
    {
        return None;
    }
    let [ContentPart::ToolResult(result)] = pair[1].content.as_slice() else {
        return None;
    };
    if result.is_error
        || result.call_id != call.id
        || result.name.as_deref() != Some("read_context")
    {
        return None;
    }
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    Some(text)
}
pub(super) fn context(messages: &[Message]) -> Option<Value> {
    super::exact_evidence_value(&thin(original_context(messages)?)?).ok()
}
fn frame(message: &Message) -> Result<Value, OpenAiError> {
    let [ContentPart::Text { text }] = message.content.as_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    shared_metadata::expand_frame(&super::exact_evidence_value(text)?)
}
fn project(
    mut output: Vec<Message>,
    mut manifest: Value,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut data = frame(output.get(2).ok_or(OpenAiError::InvalidResponse)?)?;
    let originals = super::groups(messages, true);
    let mut changed = Vec::new();
    for (index, entry) in data["entries"]
        .as_array_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .iter_mut()
        .enumerate()
    {
        if entry["proposed_function"] != "read_context"
            || entry["result"]["context_projection"] != "learning-context-complete-v1"
        {
            continue;
        }
        let Some(original) = originals
            .iter()
            .find(|g| json!(g.index) == entry["turn"] && g.call.id == entry["call_id"])
        else {
            return Err(OpenAiError::InvalidResponse);
        };
        if original.result != entry["result"] {
            return Err(OpenAiError::InvalidResponse);
        }
        let mut selected = original.pair[1].clone();
        let [ContentPart::ToolResult(result)] = selected.content.as_mut_slice() else {
            return Err(OpenAiError::InvalidResponse);
        };
        let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
            return Err(OpenAiError::InvalidResponse);
        };
        let original_digest = kinetra_protocol::learning_content_digest(text);
        let Some(projected) = thin(text) else {
            continue;
        };
        *text = projected;
        let mut replacement = super::decision_state::entry::pack(&selected)?;
        for field in ["turn", "call_id", "proposed_function", "proposed_arguments"] {
            replacement[field] = entry[field].clone();
        }
        let proof = super::compact_decision_state::compact(&mut replacement)?;
        manifest["decision_entry_integrity"][index] = proof;
        *entry = replacement;
        changed.push(json!({"turn":original.index,"call_id":original.call.id,"original_full_reply_sha256":original_digest,"selected_message_sha256":super::learning_window::digest(&selected)?,"historical_only":true,"source_documents_consumed":false,"execution_authority":false}));
    }
    let [ContentPart::Text { text }] = output[2].content.as_mut_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    *text = serde_json::to_string(&data).map_err(OpenAiError::Json)?;
    manifest["historical_context_metadata_views"] = json!(changed);
    let (output, mut manifest) = shared_metadata::project(output, manifest)?;
    manifest["profile"] = super::learning_native_selections_profile();
    Ok((output, manifest))
}
fn offset(data: &Value, context: &Value, source: &Value) -> Option<u64> {
    for coverage in data["read_coverage"].as_array().into_iter().flatten() {
        if coverage["reading_progress"] != "recorded-reference-byte-ranges-v1" {
            continue;
        }
        for read in coverage["sources"].as_array().into_iter().flatten() {
            if read["source"]["context_id"] == context["context_id"]
                && read["source"]["source_index"] == source["source_index"]
                && read["source"]["source_sha256"] == source["source_sha256"]
            {
                if read["retained_record_ranges_complete"] == true {
                    return None;
                }
                return read["next_uncovered_offset"].as_u64();
            }
        }
    }
    Some(0)
}
fn selections(request: &ModelRequest, messages: &[Message]) -> Result<Vec<Value>, OpenAiError> {
    if !request.tools.iter().any(|t| t.name == "read_evidence") {
        return Ok(Vec::new());
    }
    let Some(context) = context(messages) else {
        return Ok(Vec::new());
    };
    // Literal source windows relocate text and intern correlation fields. Restore
    // and verify that reversible representation before decoding the shared frame.
    let restored = super::literal_source::expanded_messages(&request.messages)?;
    let data = frame(restored.get(2).ok_or(OpenAiError::InvalidResponse)?)?;
    let sources = context["source_read_references"]["sources"]
        .as_array()
        .ok_or(OpenAiError::InvalidResponse)?;
    if sources.len() > 16 {
        return Err(OpenAiError::Capacity);
    }
    let mut reads = Vec::new();
    for source in sources.iter().filter(|s| s["kind"] == "Reference") {
        let Some(offset) = offset(&data, &context, source) else {
            continue;
        };
        if offset
            >= source["source_bytes"]
                .as_u64()
                .ok_or(OpenAiError::InvalidResponse)?
        {
            return Err(OpenAiError::InvalidResponse);
        }
        let arguments = json!({"context_id":context["context_id"],"source_index":source["source_index"],"source_sha256":source["source_sha256"],"offset":offset,"maximum_bytes":512});
        let selection: kinetra_protocol::LearningEvidenceRequest =
            serde_json::from_value(arguments).map_err(OpenAiError::Json)?;
        reads.push(json!({"name":"read_evidence","arguments":selection,"source_bytes":source["source_bytes"],"historical_only":true,"current_access_granted":false,"execution_authority":false,"source_documents_consumed":false}));
    }
    Ok(reads)
}
fn offer(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let reads = selections(request, messages)?;
    let [ContentPart::Text { text }] = request
        .messages
        .last_mut()
        .ok_or(OpenAiError::InvalidResponse)?
        .content
        .as_mut_slice()
    else {
        return Err(OpenAiError::InvalidResponse);
    };
    let mut data = super::exact_evidence_value(text)?;
    data["native_reference_read_arguments"] = json!({"version":1,"reads":reads,"instruction":"Copy a listed arguments object literally into read_evidence when choosing that read; do not convert its 32 integer digest bytes from hex. These are historical source selectors, not current access, observations or permission. Each actual read is independently checked and charged against the original task. Complete ranges do not prove understanding.","execution_authority":false});
    *text = serde_json::to_string(&data).map_err(OpenAiError::Json)?;
    let proof = super::learning_window::digest(
        request
            .messages
            .last()
            .ok_or(OpenAiError::InvalidResponse)?,
    )?;
    request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?["current_request_offer"]["offer_message_sha256"] =
        json!(proof);
    Ok(())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (output, manifest) = research_window::history(messages)?;
    project(output, manifest, messages)
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    research_window::attach(request, messages)?;
    offer(request, messages)?;
    request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?["profile"] =
        super::learning_native_selections_profile();
    Ok(())
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (output, manifest) = research_window::view(request, messages)?;
    let (output, manifest) = project(output, manifest, messages)?;
    let mut selected = request.clone();
    selected.messages = output;
    selected.metadata.insert(super::KEY.into(), manifest);
    offer(&mut selected, messages)?;
    Ok((
        selected.messages,
        selected
            .metadata
            .remove(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?,
    ))
}
