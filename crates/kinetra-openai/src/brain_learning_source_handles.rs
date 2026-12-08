//! Task-local source resolution on model threads; never device access or authority.
use super::{ContentPart, Message, OpenAiError, Value, json};
use runifold::model::{ModelRequest, ToolCall};

fn source_tool(name: &str) -> bool {
    matches!(name, "read_research_document" | "review_research_reference")
}
pub(super) fn recorded(request: &ModelRequest) -> bool {
    request.metadata.get(super::KEY).is_some_and(|m| {
        m["profile"] == super::learning_source_handles_profile()
            || (m["profile"] == super::learning_strict_tools_profile()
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
                || m["profile"] == super::learning_search_balance_profile())
    })
}
pub(super) fn schema(schema: &mut Value) {
    super::read_budget::narrow(schema);
    let name = schema["name"].as_str().unwrap_or_default().to_owned();
    if !source_tool(&name) {
        return;
    }
    let selection = if name == "review_research_reference" {
        &mut schema["parameters"]["properties"]["selection"]
    } else {
        &mut schema["parameters"]
    };
    for key in ["source_attempt", "candidate_index", "pin_sha256"] {
        if let Some(properties) = selection["properties"].as_object_mut() {
            properties.remove(key);
        }
    }
    selection["required"] = json!(["document_handle", "offset", "maximum_bytes"]);
}
/// Only exact original, task-bound preview metadata can populate this bounded map.
pub(super) fn registry(messages: &[Message]) -> Result<Value, OpenAiError> {
    let groups = super::groups(messages, true);
    let Some(context) = super::native_selections::context(messages) else {
        return Ok(json!([]));
    };
    let scope = &context["original_scope"];
    let mut sources: Vec<Value> = Vec::new();
    for group in groups.iter().filter(|g| {
        g.call.name == "search_references" && super::reviewed_sources::review_shape(&g.result)
    }) {
        let previews = group.result["research_review"]["candidate_previews"]
            .as_array()
            .filter(|v| v.len() <= 2)
            .ok_or(OpenAiError::InvalidResponse)?;
        for preview in previews {
            let owner = super::reviewed_sources::owner(
                preview,
                scope,
                group.index,
                &group.call.arguments["query"],
            )
            .ok_or(OpenAiError::InvalidResponse)?;
            // A repeated exact document keeps its earliest original provenance. A
            // conflicting metadata identity is never guessed or silently replaced.
            if let Some(prior) = sources
                .iter()
                .find(|s| s["document_handle"] == owner["metadata"]["handle"])
            {
                if prior["metadata_sha256"]
                    != json!(super::learning_window::digest(&owner["metadata"])?)
                {
                    return Err(OpenAiError::InvalidResponse);
                }
                continue;
            }
            if sources.len() == 6 {
                return Err(OpenAiError::Capacity);
            }
            sources.push(json!({"document_handle":owner["metadata"]["handle"],"source_attempt":owner["source_attempt"],"candidate_index":owner["candidate_index"],"pin_sha256":owner["pin_sha256"],"metadata_sha256":super::learning_window::digest(&owner["metadata"])?,"original_preview_sha256":owner["original_preview_sha256"]}));
        }
    }
    Ok(json!(sources))
}
fn native_selection(selection: &Value) -> Result<(), OpenAiError> {
    crate::learning_context_feedback::keys(
        selection,
        &["document_handle", "offset", "maximum_bytes"],
    )
    .map_err(|_| OpenAiError::InvalidTool)
}
pub(super) fn resolve(
    name: &str,
    arguments: &Value,
    sources: &Value,
) -> Result<Value, OpenAiError> {
    if !source_tool(name) {
        return Ok(arguments.clone());
    }
    let selection = if name == "review_research_reference" {
        crate::learning_context_feedback::keys(
            arguments,
            &[
                "selection",
                "quoted_text",
                "movement_idea",
                "body_adaptation",
            ],
        )
        .map_err(|_| OpenAiError::InvalidTool)?;
        &arguments["selection"]
    } else {
        arguments
    };
    native_selection(selection)?;
    let rows = sources
        .as_array()
        .filter(|r| r.len() <= 6)
        .ok_or(OpenAiError::InvalidResponse)?;
    let matching = rows
        .iter()
        .filter(|r| r["document_handle"] == selection["document_handle"])
        .collect::<Vec<_>>();
    let [owner] = matching.as_slice() else {
        return Err(OpenAiError::InvalidTool);
    };
    let mut selected = selection.clone();
    for key in ["source_attempt", "candidate_index", "pin_sha256"] {
        selected[key] = owner[key].clone();
    }
    let typed: kinetra_protocol::LearningResearchRead =
        serde_json::from_value(selected.clone()).map_err(|_| OpenAiError::InvalidTool)?;
    if name == "read_research_document" && typed.maximum_bytes() > super::read_budget::READ_BYTES {
        return Err(OpenAiError::InvalidTool);
    }
    if name == "read_research_document" {
        Ok(selected)
    } else {
        let mut out = arguments.clone();
        out["selection"] = selected;
        Ok(out)
    }
}
pub(super) fn resolve_call(
    request: &ModelRequest,
    call: &ToolCall,
) -> Result<ToolCall, OpenAiError> {
    if !recorded(request) || !source_tool(&call.name) {
        return Ok(call.clone());
    }
    let mut out = call.clone();
    out.arguments = resolve(
        &call.name,
        &call.arguments,
        &request.metadata[super::KEY]["task_source_handles"],
    )?;
    out.raw_arguments = Some(out.arguments.to_string());
    Ok(out)
}
/// A derived history copy only. Raw native responses and their arguments stay intact.
pub(super) fn resolved_history(messages: &[Message]) -> Result<Vec<Message>, OpenAiError> {
    let mut out = messages.to_vec();
    for start in (2..messages.len()).step_by(2) {
        let sources = registry(&messages[..start])?;
        for part in &mut out[start].content {
            let ContentPart::ToolCall(call) = part else {
                continue;
            };
            if !source_tool(&call.name) {
                continue;
            }
            let resolved = resolve(&call.name, &call.arguments, &sources);
            match resolved {
                Ok(arguments) => {
                    call.raw_arguments = Some(arguments.to_string());
                    call.arguments = arguments;
                }
                Err(OpenAiError::InvalidTool) => {
                    // Keep refused native input as opaque original data. A
                    // successful available read may never lack its binding.
                    let groups = super::groups(messages, true);
                    if groups.iter().any(|g| {
                        g.call.id == call.id
                            && (g.result["available"] == true
                                || g.result["reference_retained"] == true)
                    }) {
                        return Err(OpenAiError::InvalidResponse);
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
    Ok(out)
}
fn provenance(
    manifest: &mut Value,
    original: &[Message],
    resolved: &[Message],
) -> Result<(), OpenAiError> {
    manifest["profile"] = super::learning_source_handles_profile();
    manifest["task_source_handles"] = registry(original)?;
    manifest["original_messages_sha256"] = json!(super::learning_window::digest(&original)?);
    manifest["source_argument_resolution"] = json!({"version":1,"derived_messages_sha256":super::learning_window::digest(&resolved)?,"original_native_responses_unchanged":true,"source":"original task-bound accepted search previews","execution_authority":false});
    manifest["decision_state_source_pairs"]["location"] =
        json!("recompute after task-source argument resolution from complete original journal");
    Ok(())
}
pub(super) fn history(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let resolved = resolved_history(messages)?;
    let (out, mut m) = super::read_budget::history(&resolved)?;
    provenance(&mut m, messages, &resolved)?;
    Ok((out, m))
}
pub(super) fn attach(request: &mut ModelRequest, messages: &[Message]) -> Result<(), OpenAiError> {
    let resolved = resolved_history(messages)?;
    super::read_budget::attach(request, &resolved)?;
    for tool in &mut request.tools {
        let mut value = json!({"name":tool.name,"parameters":tool.input_schema});
        schema(&mut value);
        tool.input_schema = value["parameters"].clone();
        if tool.name == "read_research_document" {
            tool.description="Choose a task document_handle, offset and maximum_bytes (at most1024). Kinetra resolves provenance from original task searches and checks the pinned document before reading. Each current read is retained completely within at most2048 recent contiguous bytes. Older text remains in the journal. Unknown handles are refused; original query and call limits apply.".into();
        } else if tool.name == "review_research_reference" {
            tool.description="Review a useful source passage. Supply selection with document_handle, offset and maximum_bytes (copy retained_reference_selection when useful), plus literal quoted_text, movement_idea and body_adaptation. Kinetra resolves original task provenance and checks the pin and quote. Source integrity and quote membership do not prove understanding or grant execution; search or cancel if unsuitable.".into();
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
    if let Some(selection) = offer.get_mut("retained_reference_selection")
        && let Some(object) = selection.as_object_mut()
    {
        for key in ["source_attempt", "candidate_index", "pin_sha256"] {
            object.remove(key);
        }
    }
    offer["source_selection"] = json!({"fields":["document_handle","offset","maximum_bytes"],"provenance_resolved_by_runtime":true,"execution_authority":false});
    *text = offer.to_string();
    let offer_digest = super::learning_window::digest(
        request
            .messages
            .last()
            .ok_or(OpenAiError::InvalidResponse)?,
    )?;
    let tools_digest = super::learning_window::digest(&request.tools)?;
    let m = request
        .metadata
        .get_mut(super::KEY)
        .ok_or(OpenAiError::InvalidResponse)?;
    provenance(m, messages, &resolved)?;
    m["current_request_offer"]["offer_message_sha256"] = json!(offer_digest);
    m["current_request_offer"]["original_tool_specs_sha256"] = json!(tools_digest);
    Ok(())
}
pub(super) fn view(
    request: &ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let mut expected = request.clone();
    // Approved schemas/descriptions, not values from the untrusted recorded request.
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
