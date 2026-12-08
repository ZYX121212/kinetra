//! Versioned provider strict-tool encoding; local parsing and source checks remain mandatory.
use super::{Message, OpenAiError, Value, json};
use runifold::model::ModelRequest;
use std::collections::BTreeMap;
pub(super) const DEEPSEEK_BETA: &str = "https://api.deepseek.com/beta/";
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request.metadata.get(super::KEY).is_some_and(|m| {
        m["profile"] == super::learning_strict_tools_profile()
            || m["profile"] == super::learning_research_choice_profile()
            || m["profile"] == super::learning_review_duplicates_profile()
            || m["profile"] == super::learning_review_correction_profile()
            || m["profile"] == super::learning_candidate_budget_profile()
            || m["profile"] == super::learning_candidate_material_profile()
            || m["profile"] == super::learning_reference_alternatives_profile()
            || m["profile"] == super::learning_reference_role_profile()
            || m["profile"] == super::learning_search_outcome_profile()
            || m["profile"] == super::learning_candidate_reference_profile()
            || m["profile"] == super::learning_evidence_pairs_profile()
            || m["profile"] == super::learning_search_balance_profile()
    })
}
pub(super) fn metadata(provider: &str) -> Result<BTreeMap<String, Value>, OpenAiError> {
    if !matches!(provider, "deepseek" | "openai") {
        return Err(OpenAiError::InvalidResponse);
    }
    Ok(BTreeMap::from([(
        format!("{provider}.strict"),
        json!(true),
    )]))
}
fn lower(schema: &mut Value, provider: &str, depth: usize) -> Result<(), OpenAiError> {
    if depth > 32 {
        return Err(OpenAiError::Capacity);
    }
    let Some(object) = schema.as_object_mut() else {
        return Err(OpenAiError::InvalidTool);
    };
    // DeepSeek documents these four keywords as unsupported by its strict
    // endpoint. Only the wire view omits them; the original typed parser and
    // owner retain every length/count bound, including after provider output.
    if provider == "deepseek" {
        for key in ["minLength", "maxLength", "minItems", "maxItems"] {
            object.remove(key);
        }
    }
    if let Some(properties) = object.get_mut("properties") {
        for field in properties
            .as_object_mut()
            .ok_or(OpenAiError::InvalidTool)?
            .values_mut()
        {
            lower(field, provider, depth + 1)?;
        }
    }
    if let Some(items) = object.get_mut("items") {
        lower(items, provider, depth + 1)?;
    }
    Ok(())
}
pub(super) fn schema(value: &mut Value, provider: &str) -> Result<(), OpenAiError> {
    metadata(provider)?;
    lower(&mut value["parameters"], provider, 0)
}
fn contract(provider: &str) -> Result<Value, OpenAiError> {
    metadata(provider)?;
    Ok(json!({"version":1,"strict_tools":true,"provider":provider,
        "endpoint":if provider=="deepseek" {DEEPSEEK_BETA}else{"https://api.openai.com/v1/"},
        "wire_omitted_keywords":if provider=="deepseek" {vec!["minLength","maxLength","minItems","maxItems"]}else{vec![]},
        "all_original_local_bounds_enforced":true,"local_source_quote_and_safety_checks_required":true,
        "automatic_retry":false,"fallback_to_non_strict":false,"execution_authority":false}))
}
fn current(request: &mut ModelRequest) -> Result<(), OpenAiError> {
    let provider = request.model.provider.as_str();
    let metadata = metadata(provider)?;
    for tool in &mut request.tools {
        let mut value = json!({"parameters":tool.input_schema});
        schema(&mut value, provider)?;
        tool.input_schema = value["parameters"].clone();
        tool.metadata = metadata.clone();
    }
    let tool_digest = super::learning_window::digest(&request.tools)?;
    let m = request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    m["profile"] = super::learning_strict_tools_profile();
    m["provider_tool_encoding"] = contract(provider)?;
    m["current_request_offer"]["original_tool_specs_sha256"] = json!(tool_digest);
    Ok(())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (out, mut m) = super::source_handles::history(messages)?;
    m["profile"] = super::learning_strict_tools_profile();
    Ok((out, m))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    super::source_handles::attach(request, messages)?;
    current(request)
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut expected = request.clone();
    for tool in &mut expected.tools {
        let kind = [
            crate::ToolKind::DiscoverCapabilities,
            crate::ToolKind::SearchReferences,
            crate::ToolKind::SubmitDanceCandidate,
            crate::ToolKind::TrialDanceCandidate,
            crate::ToolKind::ExecuteDanceCandidate,
            crate::ToolKind::CancelTask,
            crate::ToolKind::ReadMemory,
            crate::ToolKind::ReadContext,
            crate::ToolKind::ReadEvidence,
            crate::ToolKind::ReadResearchDocument,
            crate::ToolKind::ReviewResearchReference,
        ]
        .into_iter()
        .find(|k| k.name() == tool.name)
        .ok_or(OpenAiError::InvalidTool)?;
        tool.description = kind.description().into();
        tool.input_schema = crate::AllowedTools::new(&[kind])?.schemas()[0]["parameters"].clone();
        tool.metadata.clear();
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
