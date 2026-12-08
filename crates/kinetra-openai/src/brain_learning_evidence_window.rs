//! Explicit partial source views; complete originals remain in the bounded journal.
use super::{
    ContentPart, Group, Message, OpenAiError, Value, digest, groups, json, prepared, replace,
};
fn text<'a>(group: &super::Group<'a>) -> Result<&'a str, OpenAiError> {
    let [ContentPart::ToolResult(result)] = group.pair[1].content.as_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    Ok(text)
}
fn evidence(group: &super::Group<'_>, contexts: &[&super::Group<'_>]) -> bool {
    let value = &group.result;
    if crate::learning_context_feedback::keys(
        value,
        &[
            "evidence_projection",
            "available",
            "historical_only",
            "execution_authority",
            "current_freshness_verified",
            "model_delivery_verified",
            "producer_authenticated",
            "physical_truth_authenticated",
            "memory_current_repository_verified",
            "observation_refreshed",
            "original_context_wire_sha256",
            "original_context_archive_sha256",
            "original_read_wire_sha256",
            "worker_reply",
        ],
    )
    .is_err()
    {
        return false;
    }
    let wire = &value["worker_reply"];
    if crate::learning_context_feedback::keys(
        wire,
        &[
            "context_profile",
            "historical_only",
            "task_id",
            "session_id",
            "cause",
            "selection",
            "query_ordinal",
            "requested_at_nanos",
            "deadline_nanos",
            "completed_at_nanos",
            "clock_kind",
            "clock_id",
            "health",
            "execution_authority",
            "result_delivered",
            "current_freshness_verified",
            "memory_current_repository_verified",
            "producer_authenticated",
            "physical_truth_authenticated",
            "observation_refreshed",
            "source_pins_checked",
            "evidence",
            "status",
        ],
    )
    .is_err()
    {
        return false;
    }
    if wire["context_profile"] != "learning-context-evidence-read-v1"
        || !matches!(
            wire["health"].as_str(),
            Some(
                "Prepared" | "Binding" | "Capacity" | "Expired" | "SourceUnavailable" | "Cancelled"
            )
        )
        || value["available"] != (wire["health"] == "Prepared")
    {
        return false;
    }

    let request = serde_json::from_value::<kinetra_protocol::LearningEvidenceRequest>(
        group.call.arguments.clone(),
    );
    group.call.name == "read_evidence"
        && value["evidence_projection"] == "learning-context-evidence-result-v1"
        && value["historical_only"] == true
        && request.is_ok()
        && value["worker_reply"]["selection"] == group.call.arguments
        && [
            "execution_authority",
            "current_freshness_verified",
            "model_delivery_verified",
            "producer_authenticated",
            "physical_truth_authenticated",
            "memory_current_repository_verified",
            "observation_refreshed",
        ]
        .iter()
        .all(|k| value[*k] == false)
        && contexts.iter().any(|c| {
            c.index < group.index
                && c.result["original_wire_sha256"] == value["original_context_wire_sha256"]
                && c.result["original_archive_sha256"] == value["original_context_archive_sha256"]
        })
}
pub(super) fn project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    if messages.len() < 2 || messages.len() > 2 + 2 * crate::MAX_MODEL_ATTEMPTS {
        return Err(OpenAiError::Capacity);
    }
    let all = groups(messages, true);
    let contexts = all.iter().filter(|g| prepared(g)).collect::<Vec<_>>();
    let mut output = messages.to_vec();
    let mut decisions = Vec::new();
    let mut retired = Vec::new();
    let mut slices = Vec::new();
    if let Some(latest) = contexts.last() {
        for group in &contexts {
            if group.index == latest.index {
                let decision =
                    crate::learning_context_feedback::project_recorded_decision(text(group)?)
                        .map_err(|_| OpenAiError::InvalidResponse)?;
                let [ContentPart::ToolResult(result)] =
                    output[3 + group.index * 2].content.as_mut_slice()
                else {
                    return Err(OpenAiError::InvalidResponse);
                };
                result.content = vec![ContentPart::Text { text: decision }];
                decisions.push(json!({"context_turn":group.index,"original_pair_sha256":digest(&group.pair)?,"original_wire_sha256":group.result["original_wire_sha256"],"source_documents_included":false}));
            } else {
                let v = json!({"context_projection":"learning-decision-journal-reference-v1","historical_only":true,"execution_authority":false,"original_turn":group.index,"newest_decision_turn":latest.index,"original_wire_sha256":group.result["original_wire_sha256"],"complete_source_consumption_verified":false});
                replace(&mut output, group.index, &v)?;
                retired.push(json!({"context_turn":group.index,"original_pair_sha256":digest(&group.pair)?,"newest_decision_turn":latest.index}));
            }
        }
    }
    // A later completed model/tool pair proves a following normalized response exists.
    // Keep the latest slice in its next request; only retire already-consumed originals.
    for group in all
        .iter()
        .filter(|g| g.index + 1 < all.len() && evidence(g, &contexts))
    {
        let v = &group.result;
        replace(
            &mut output,
            group.index,
            &json!({"evidence_projection":"learning-evidence-journal-reference-v1","historical_only":true,"execution_authority":false,"original_turn":group.index,"original_read_wire_sha256":v["original_read_wire_sha256"],"selection":v["worker_reply"]["selection"],"worker_health":v["worker_reply"]["health"],"source_content_included":false,"current_access_granted":false}),
        )?;
        slices.push(json!({"evidence_turn":group.index,"original_pair_sha256":digest(&group.pair)?,"consuming_response_turn":group.index+1}));
    }
    let mut packed = Vec::new();
    let mut first = None;
    for group in &all {
        if group.call.name != "submit_dance_candidate"
            || serde_json::to_string(&group.result).map_err(OpenAiError::Json)?
                != text(group)?.trim()
        {
            continue;
        }
        let value = if first.is_some() {
            super::feedback_codec::compact_with(&group.result, first)?
        } else {
            super::feedback_codec::compact(&group.result)?
        };
        if value != group.result {
            replace(&mut output, group.index, &value)?;
            packed.push(json!(group.index));
            if first.is_none() {
                first = Some((group.index, &group.result));
            }
        }
    }
    Ok((
        output,
        json!({"profile":super::super::learning_evidence_profile(),"original_message_count":messages.len(),"original_messages_sha256":digest(&messages)?,"decision_contexts":decisions,"retired_decision_contexts":retired,"consumed_evidence_references":slices,"lossless_candidate_feedback":packed,"complete_source_consumption_verified":false,"current_access_granted":false}),
    ))
}

/// Keep the next consumer's exact slice; older consumed pairs use a single read ledger.
pub(super) fn stream_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    stream(messages, StreamVersion::Ledger)
}
pub(super) fn notes_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    stream(messages, StreamVersion::Notes)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum StreamVersion {
    Ledger,
    Notes,
}
#[path = "brain_learning_notes.rs"]
mod notes;
fn stream(
    messages: &[Message],
    version: StreamVersion,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = super::evidence_dictionary_project(messages)?;
    manifest["profile"] = super::super::learning_evidence_stream_profile();
    let all = groups(messages, true);
    let pairs = messages.len().saturating_sub(2) / 2;
    let contexts = all.iter().filter(|g| prepared(g)).collect::<Vec<_>>();
    let note_plan = if version == StreamVersion::Notes {
        let reads = all
            .iter()
            .filter(|g| evidence(g, &contexts))
            .filter_map(|g| {
                g.result["worker_reply"]["query_ordinal"]
                    .as_u64()
                    .map(|q| (g.index, q))
            })
            .collect::<Vec<_>>();
        notes::plan(&all, &reads)?
    } else {
        None
    };
    let mut memory_outcomes = Vec::new();
    let mut removed = Vec::new();
    let mut rows = Vec::new();
    let mut selections = Vec::new();
    let mut sources = Vec::new();
    let mut narration = Vec::new();
    for group in &all {
        if group.index + 1 < pairs && evidence(group, &contexts) {
            let wire = &group.result["worker_reply"];
            let selection = &wire["selection"];
            let source = json!({"context_id":selection["context_id"],"source_index":selection["source_index"],"source_sha256":selection["source_sha256"]});
            let source_index = super::super::intern(&mut selections, source);
            rows.push(json!([
                group.index,
                source_index,
                selection["offset"],
                wire["evidence"]["next_offset"],
                wire["evidence"]["returned_bytes"],
                wire["query_ordinal"],
                wire["health"]
            ]));
            sources.push(json!({"original_turn":group.index,"original_pair_sha256":digest(&group.pair)?,"original_read_wire_sha256":group.result["original_read_wire_sha256"],"consuming_response_turn":group.index+1}));
            removed.push(group.index);
        }
        if let Some(reference) =
            project_assistant_text(group, &mut output[2 + group.index * 2], note_plan.as_ref())?
        {
            narration.push(reference);
        }
    }
    if version == StreamVersion::Notes {
        for group in all.iter().filter(|g| g.call.name == "read_memory") {
            if let Some(outcome) = notes::memory_outcome(group, &mut output)? {
                memory_outcomes.push(outcome);
            }
        }
    }
    let references = link_reference_sources(&all, &contexts, &mut output)?;
    let mut bounded = output[..2].to_vec();
    if !rows.is_empty() {
        bounded.push(Message::user(serde_json::to_string(&json!({"evidence_history":"consumed-evidence-ledger-v1","historical_only":true,"execution_authority":false,"current_access_granted":false,"complete_source_consumption_verified":false,"columns":["original_turn","source","offset","next_offset","returned_bytes","query_ordinal","health"],"sources":selections,"reads":rows})).map_err(OpenAiError::Json)?));
    }
    for (index, pair) in output[2..].chunks_exact(2).enumerate() {
        if removed.contains(&index) {
            let mut notes = pair[0].clone();
            notes
                .content
                .retain(|p| matches!(p, ContentPart::Text { .. }));
            if !notes.content.is_empty() {
                bounded.push(notes);
            }
        } else {
            bounded.extend_from_slice(pair);
        }
    }
    if version == StreamVersion::Notes {
        // Legacy v11 only saw complete pairs. Preserve an unpaired unknown tail in
        // the new view instead of silently discarding unsupported source material.
        if !output.len().is_multiple_of(2) {
            bounded.extend_from_slice(&output[output.len() - 1..]);
        }
        manifest["profile"] = super::super::learning_evidence_notes_profile();
        manifest["bounded_working_notes"] = notes::manifest(note_plan.as_ref());
        manifest["historical_memory_outcomes"] = json!(memory_outcomes);
    }
    manifest["consumed_evidence_pairs"] = json!(sources);
    manifest["journal_assistant_text"] = json!(narration);
    manifest["evidence_linked_references"] = json!(references);
    Ok((bounded, manifest))
}
fn format_id(value: &Value) -> Result<String, OpenAiError> {
    let bytes: [u8; 16] = serde_json::from_value(value.clone()).map_err(OpenAiError::Json)?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

fn link_reference_sources(
    all: &[Group<'_>],
    contexts: &[&Group<'_>],
    output: &mut [Message],
) -> Result<Vec<Value>, OpenAiError> {
    let mut references = Vec::new();
    if let Some(latest) = contexts.last() {
        for group in all.iter().filter(|g| {
            g.index < latest.index
                && g.call.name == "search_references"
                && super::reference_result(g)
        }) {
            let Some((index, material)) =
                latest.result["source_materials"]
                    .as_array()
                    .and_then(|materials| {
                        materials.iter().enumerate().find(|(_, m)| {
                            m["kind"] == "Reference"
                                && m["document_json"]
                                    .as_str()
                                    .and_then(|raw| crate::json::decode(raw.as_bytes()).ok())
                                    .is_some_and(|value| value == group.result["reference"])
                        })
                    })
            else {
                continue;
            };
            let mut linked = group.result.clone();
            linked["reference"] = json!({"encoding":"learning-evidence-reference-source-v1","context_id":format_id(&latest.result["original_packet"]["id"])?,"source_index":index,"source_sha256":material["sha256"],"content_included":false,"historical_only":true,"complete_source_consumption_verified":false,"current_access_granted":false});
            replace(output, group.index, &linked)?;
            references.push(json!({"reference_turn":group.index,"context_turn":latest.index,"source_index":index,"original_pair_sha256":digest(&group.pair)?,"source_sha256":material["sha256"]}));
        }
    }
    Ok(references)
}

fn project_assistant_text(
    group: &Group<'_>,
    assistant: &mut Message,
    note_plan: Option<&notes::Plan>,
) -> Result<Option<Value>, OpenAiError> {
    // Only an explicit valid notebook proposal supersedes prior reading text.
    if note_plan.is_some_and(|p| p.retired.contains(&group.index)) {
        assistant
            .content
            .retain(|p| !matches!(p, ContentPart::Text { .. }));
    }
    if matches!(
        group.call.name.as_str(),
        "discover_capabilities" | "search_references" | "read_context" | "read_memory"
    ) && assistant
        .content
        .iter()
        .any(|p| matches!(p, ContentPart::Text { .. }))
    {
        assistant
            .content
            .retain(|p| !matches!(p, ContentPart::Text { .. }));
        return Ok(Some(
            json!({"original_turn":group.index,"original_assistant_sha256":digest(&group.pair[0])?}),
        ));
    }
    Ok(None)
}

pub(super) fn latest_query(messages: &[Message]) -> u64 {
    let all = groups(messages, true);
    let contexts = all.iter().filter(|g| prepared(g)).collect::<Vec<_>>();
    all.iter()
        .rev()
        .find(|g| evidence(g, &contexts))
        .and_then(|g| g.result["worker_reply"]["query_ordinal"].as_u64())
        .unwrap_or(0)
}

#[path = "brain_learning_read_progress.rs"]
mod read_progress;
pub(super) fn progress_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let Ok(progress) = read_progress::project(messages) else {
        return Ok((
            messages.to_vec(),
            json!({"profile":super::super::learning_evidence_progress_profile(),
            "original_message_count":messages.len(),"original_messages_sha256":digest(&messages)?,
            "opaque_read_progress":true,"recorded_reference_progress_sha256":null,
            "execution_authority":false,"current_access_granted":false,"source_documents_consumed":false}),
        ));
    };
    let (mut output, mut manifest) = super::super::proposal_recovery::history(messages)?;
    manifest["profile"] = super::super::learning_evidence_progress_profile();
    manifest["recorded_reference_progress_sha256"] =
        json!(progress.as_ref().map(digest).transpose()?);
    if let Some(progress) = progress {
        let message = Message::user(serde_json::to_string(&progress).map_err(OpenAiError::Json)?);
        let position = output.iter().enumerate().skip(2).find_map(|(i, m)| {
            let [ContentPart::Text { text }] = m.content.as_slice() else {
                return None;
            };
            if m.role != super::super::Role::User {
                return None;
            }
            crate::json::decode(text.as_bytes())
                .ok()
                .filter(|v| v["evidence_history"] == "consumed-evidence-ledger-v1")
                .map(|_| i)
        });
        if let Some(i) = position {
            output[i] = message;
        } else {
            output.insert(2, message);
        }
    }
    Ok((output, manifest))
}
pub(super) fn progress_view(
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = progress_project(messages)?;
    let (offer, offer_manifest) = super::super::proposal_recovery::snapshot(request, messages)?;
    output.push(offer);
    manifest["current_request_offer"] = offer_manifest;
    Ok((output, manifest))
}

pub(super) fn compact_progress_project(
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    if !read_progress::compact_supported(messages) {
        return Ok((
            messages.to_vec(),
            json!({"profile":super::super::learning_evidence_read_view_profile(),
            "original_message_count":messages.len(),"original_messages_sha256":digest(&messages)?,
            "opaque_read_progress":true,"recorded_reference_progress_sha256":null,
            "execution_authority":false,"current_access_granted":false,"source_documents_consumed":false}),
        ));
    }
    let (mut output, mut manifest) = progress_project(messages)?;
    manifest["profile"] = super::super::learning_evidence_read_view_profile();
    if manifest["opaque_read_progress"] == true {
        return Ok((output, manifest));
    }
    read_progress::compact_results(messages, &mut output);
    for message in &mut output {
        let [ContentPart::Text { text }] = message.content.as_mut_slice() else {
            continue;
        };
        if message.role != super::super::Role::User {
            continue;
        }
        let Ok(mut value) = crate::json::decode(text.as_bytes()) else {
            continue;
        };
        if value["reading_progress"] != "recorded-reference-byte-ranges-v1" {
            continue;
        }
        if let Some(sources) = value["sources"].as_array_mut() {
            for source in sources {
                source["next_uncovered_offset"] =
                    if source["retained_record_ranges_complete"] == true {
                        Value::Null
                    } else {
                        source["contiguous_prefix_bytes"].clone()
                    };
            }
        }
        manifest["recorded_reference_progress_sha256"] = json!(digest(&value)?);
        *text = serde_json::to_string(&value).map_err(OpenAiError::Json)?;
    }
    manifest["projected_messages_sha256"] = json!(digest(&output)?);
    Ok((output, manifest))
}
pub(super) fn compact_progress_view(
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = compact_progress_project(messages)?;
    let (offer, offer_manifest) = super::super::proposal_recovery::snapshot(request, messages)?;
    output.push(offer);
    manifest["current_request_offer"] = offer_manifest;
    Ok((output, manifest))
}

#[cfg(test)]
#[path = "brain_learning_read_view_tests.rs"]
mod read_view_tests;

pub(super) fn reviewed_progress(messages: &[Message]) -> Result<Option<Value>, OpenAiError> {
    read_progress::reviewed(messages).map_err(|_| OpenAiError::InvalidResponse)
}
