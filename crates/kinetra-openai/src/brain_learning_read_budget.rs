//! New-task read/context budgets; original reads are never rewritten or truncated.
use super::{ContentPart, Message, OpenAiError, Value, document_progress, json, literal_source};
use crate::{ToolArguments, ToolKind};
use runifold::model::ModelRequest;
pub(super) const READ_BYTES: u16 = 1024;
const RETAINED_BYTES: usize = 2048;
pub(super) fn narrow(schema: &mut Value) {
    if schema["name"] == "read_research_document" {
        schema["parameters"]["properties"]["maximum_bytes"]["maximum"] = json!(READ_BYTES);
    }
}
pub(super) fn exceeds(arguments: &ToolArguments) -> bool {
    matches!(arguments,ToolArguments::ReadResearchDocument(s) if s.maximum_bytes()>READ_BYTES)
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|v| v["profile"] == super::learning_read_budget_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let groups = super::groups(messages, true);
    if groups.iter().any(|g| {
        g.call.name == "read_research_document"
            && g.result["available"] == true
            && g.call.arguments["maximum_bytes"]
                .as_u64()
                .is_none_or(|n| n > u64::from(READ_BYTES))
    }) {
        return Err(OpenAiError::InvalidResponse);
    }
    let (out, m) = document_progress::history_with_limit(messages, RETAINED_BYTES, READ_BYTES)?;
    let (out, mut m) = literal_source::project(out, m)?;
    m["profile"] = super::learning_read_budget_profile();
    Ok((out, m))
}
fn narrow_tools(request: &mut ModelRequest) {
    for tool in &mut request.tools {
        if tool.name == "read_research_document" {
            tool.input_schema["properties"]["maximum_bytes"]["maximum"] = json!(READ_BYTES);
        }
    }
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    narrow_tools(request);
    literal_source::attach(request, messages)?;
    for tool in &mut request.tools {
        if tool.name == "read_research_document" {
            tool.description="Read at most1024 pinned UTF-8 bytes per call. Each current read is retained completely; at most2048 recent contiguous source bytes stay in the model input. Previously delivered ranges and complete originals remain recorded. Inspect a useful passage, review it, search or cancel; coverage is not understanding. Original query/call budgets remain; no automatic read or argument rewrite.".into();
        }
    }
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
    if let Some(selection) = offer.get_mut("retained_reference_selection") {
        let p = document_progress::progress_with_limit(messages, RETAINED_BYTES)
            .ok_or(OpenAiError::InvalidResponse)?;
        let t = &p["retained_text"];
        let n = t["content_utf8"]
            .as_str()
            .ok_or(OpenAiError::InvalidResponse)?
            .len();
        selection["offset"] = t["offset"].clone();
        selection["maximum_bytes"] = json!(n);
    }
    offer["document_read_budget"] = json!({"version":1,"maximum_read_bytes":READ_BYTES,"maximum_retained_text_bytes":RETAINED_BYTES,"complete_current_read_required":true,"older_text_remains_in_original_journal":true,"reported_token_headroom_guaranteed":false,"new_allowance":false,"execution_authority":false});
    *text = offer.to_string();
    let offer = super::learning_window::digest(
        request
            .messages
            .last()
            .ok_or(OpenAiError::InvalidResponse)?,
    )?;
    let tools = super::learning_window::digest(&request.tools)?;
    let m = request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    m["profile"] = super::learning_read_budget_profile();
    m["current_request_offer"]["offer_message_sha256"] = json!(offer);
    m["current_request_offer"]["original_tool_specs_sha256"] = json!(tools);
    Ok(())
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    // Rebuild schemas and descriptions from approved tool kinds, never trust
    // request-provided schema bounds or source text as a tool specification.
    let kinds = [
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
    let mut expected = request.clone();
    for tool in &mut expected.tools {
        let kind = kinds
            .iter()
            .find(|k| k.name() == tool.name)
            .ok_or(OpenAiError::InvalidTool)?;
        tool.description = kind.description().into();
        tool.input_schema = crate::AllowedTools::new(&[*kind])?.schemas()[0]["parameters"].clone();
    }
    let (out, m) = history(messages)?;
    expected.messages = out;
    expected.metadata.insert(super::KEY.into(), m);
    attach(&mut expected, messages)?;
    if expected.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok((
        expected.messages,
        expected
            .metadata
            .remove(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?,
    ))
}
