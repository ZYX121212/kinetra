//! Finite research recovery from typed original Context; never an effective allowance.
use super::{ContentPart, Message, OpenAiError, Value, json};
use kinetra_core::{LearningContextPhase, TaskBudgetContract};
use runifold::model::ModelRequest;
use serde::Serialize;
#[derive(Serialize)]
struct Balance {
    limit: u16,
    used: u16,
    remaining: u16,
}
impl Balance {
    fn new(limit: u16, used: u16) -> Option<Self> {
        Some(Self {
            limit,
            used,
            remaining: limit.checked_sub(used)?,
        })
    }
}
pub(super) fn budget(messages: &[Message]) -> Option<Value> {
    let raw = super::native_selections::original_context(messages)?;
    let archive = crate::learning_context_feedback::recorded_archive(raw).ok()?;
    let packet = archive.packet();
    if packet.phase() != LearningContextPhase::Reference {
        return None;
    }
    let context = super::native_selections::context(messages)?;
    let usage = packet.usage();
    let limits = packet.original().limits();
    let archive_digest: [u8; 32] =
        serde_json::from_value(context["original_archive_sha256"].clone()).ok()?;
    let searches = Balance::new(limits.searches(), usage.searches)?;
    let models = Balance::new(limits.model_calls(), usage.model_calls)?;
    Some(
        json!({"searches":searches,"model_calls":models,"context_id":context["context_id"],"source_task_id":context["original_scope"]["task_id"],"source_session_id":context["original_scope"]["session_id"],"assembled":context["assembled"],"archive_version":kinetra_protocol::LEARNING_CONTEXT_ARCHIVE_VERSION,"source_archive_sha256":crate::learning_context_feedback::hex(&archive_digest),"producer_authenticated":false,"historical_only":true,"current_allowance_verified":false,"new_allowance":false}),
    )
}
fn current(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let search = request.tools.iter().any(|t| t.name == "search_references");
    let review = request
        .tools
        .iter()
        .any(|t| t.name == "review_research_reference");
    if search && !review {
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
        offer["research_recovery"] = json!({"version":1,"budget_at_last_context":budget(messages),"instruction":"No retained candidate is not global source absence. Inspect the reported outcome in research_query_decision: oversized responses are a finite retrieval limit, not evidence that movement references do not exist. Within the original balances, you may choose a new exact query using 1-3 movement-topic keywords or different fields. Repository size:<N uses model-selected integer N in KB; it does not guarantee README size or relevance. Reserve calls for reading, review, fresh Context, candidate, trial/revision and formal execution. Cancel if no grounded plan is possible. No search, query rewrite or retry is automatic.","execution_authority":false,"cancelled_task_resumable":false});
        *text = offer.to_string();
        for tool in &mut request.tools {
            if tool.name == "search_references" {
                tool.description.push_str(" See research_recovery for historical original balances and finite failure scope; it grants no renewed allowance.");
            }
        }
    }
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
    m["profile"] = super::learning_search_balance_profile();
    m["current_request_offer"]["offer_message_sha256"] = json!(offer);
    m["current_request_offer"]["original_tool_specs_sha256"] = json!(tools);
    Ok(())
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request
        .metadata
        .get(super::KEY)
        .is_some_and(|m| m["profile"] == super::learning_search_balance_profile())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, mut m) = super::review_duplicates::history(messages)?;
    m["profile"] = super::learning_search_balance_profile();
    Ok((out, m))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::review_duplicates::attach(request, messages)?;
    current(request, messages)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut legacy = request.clone();
    let (out, m) = super::review_duplicates::history(messages)?;
    legacy.messages = out;
    legacy.metadata.insert(super::KEY.into(), m);
    super::review_duplicates::attach(&mut legacy, messages)?;
    let (out, m) = super::review_duplicates::view(&legacy, messages)?;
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
