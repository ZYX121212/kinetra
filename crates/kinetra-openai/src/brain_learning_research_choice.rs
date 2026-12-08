//! Current research choices from original evidence; no calls, allowance or authority.
use super::{ContentPart, Message, OpenAiError, Value, json};
use runifold::model::ModelRequest;
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_research_choice_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, mut m) = super::strict_tools::history(messages)?;
    m["profile"] = super::learning_research_choice_profile();
    Ok((out, m))
}
fn budget(messages: &[Message]) -> Option<Value> {
    super::native_selections::context(messages)?;
    let groups = super::groups(messages, true);
    let context = groups
        .iter()
        .rev()
        .find(|g| g.call.name == "read_context")?;
    let packet = &context.result["original_packet"];
    let limit = packet["original"]["limits"][2].as_u64()?;
    let used = groups.iter().rev().find_map(|g| {
        g.result["status"]["model_calls"].as_u64().or_else(|| {
            (g.call.name == "read_context")
                .then(|| g.result["original_packet"]["usage"][2].as_u64())
                .flatten()
        })
    })?;
    // This is the last owner receipt, before reservation of this next call.
    // Missing/malformed evidence is unknown, never a renewed allowance.
    Some(
        json!({"limit":limit,"used_at_last_receipt":used,"remaining_at_last_receipt":limit.checked_sub(used)?,"this_call_costs_one":true,"current_allowance_verified":false,"historical_only":true,"new_allowance":false}),
    )
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let resolved = super::source_handles::resolved_history(messages)?;
    let progress = super::document_progress::progress_with_limit(&resolved, 2048);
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
    let research_offered = request
        .tools
        .iter()
        .any(|t| t.name == "review_research_reference");
    if research_offered {
        let retained = progress.as_ref().map(|p| &p["retained_text"]);
        let span = retained.map(|v| json!({"document_handle":v["document_handle"],"offset":v["offset"],"next_offset":v["next_offset"]}));
        let documents = progress.as_ref().map(|p| &p["documents"]);
        offer["research_choice"] = json!({"version":1,"documents":documents,"text_in_this_input":span,"model_calls":budget(messages),"instruction":"Use text_in_this_input now; rereading those same bytes spends a call without adding source content. Complete coverage is not relevance or understanding. Review only a useful literal passage with your own movement idea and body adaptation; otherwise inspect another candidate, search on movement topics or cancel. Reread older omitted bytes only when needed. Reserve remaining calls for fresh Context, candidate, trial, revision and formal execution; none is automatic.","execution_authority":false});
    }
    *text = offer.to_string();
    for tool in &mut request.tools {
        if research_offered && tool.name == "read_research_document" {
            tool.description="Read up to1024 pinned UTF-8 bytes absent from the current retained span when needed. See research_choice for coverage, current text span and original call balance at the last receipt. Every read spends a call; full coverage does not make a source useful. Assess now: review useful movement content, inspect another candidate, search or cancel. Original handle, pin and budget checks remain mandatory.".into();
        }
    }
    let digest = super::learning_window::digest(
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
    m["profile"] = super::learning_research_choice_profile();
    m["current_request_offer"]["offer_message_sha256"] = json!(digest);
    m["current_request_offer"]["original_tool_specs_sha256"] = json!(tools);
    Ok(())
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::strict_tools::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    // The prior strict codec rederives every base schema and source binding.
    // Reset only the new description to its original kind before invoking it.
    let mut legacy = request.clone();
    let (out, m) = super::strict_tools::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), m);
    super::strict_tools::attach(&mut legacy, messages)?;
    let (out, m) = super::strict_tools::view(&legacy, messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), m);
    current(&mut legacy, messages)?;
    if legacy.tools != request.tools {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok((
        legacy.messages,
        legacy
            .metadata
            .remove(super::KEY)
            .ok_or(OpenAiError::InvalidResponse)?,
    ))
}
