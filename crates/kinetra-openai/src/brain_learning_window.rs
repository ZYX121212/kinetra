//! Source-complete learning Context replacement; complete original history stays retained.
use super::{ContentPart, Group, Message, OpenAiError, Value, groups, json};
pub(super) fn digest(value: &impl serde::Serialize) -> Result<String, OpenAiError> {
    let text = serde_json::to_string(value).map_err(OpenAiError::Json)?;
    if text.len() > super::HistoryMode::LearningContext.capacity() {
        return Err(OpenAiError::Capacity);
    }
    Ok(kinetra_protocol::learning_content_digest(&text))
}
fn prepared(group: &Group<'_>) -> bool {
    let v = &group.result;
    let p = &v["original_packet"];
    if crate::learning_context_feedback::keys(
        v,
        &[
            "context_projection",
            "historical_only",
            "execution_authority",
            "current_freshness_verified",
            "model_delivery_verified",
            "producer_authenticated",
            "physical_truth_authenticated",
            "memory_current_repository_verified",
            "original_archive_sha256",
            "original_wire_sha256",
            "original_packet",
            "source_manifest",
            "source_materials",
            "decision_view",
        ],
    )
    .is_err()
        || crate::learning_context_feedback::keys(
            p,
            &[
                "id",
                "original",
                "phase",
                "usage",
                "device",
                "map",
                "body",
                "observation",
                "temporal",
                "memory",
                "sources",
                "current",
                "assembled",
            ],
        )
        .is_err()
    {
        return false;
    }
    for (value, fields) in [
        (
            &v["decision_view"],
            &[
                "phase",
                "memory",
                "assessment_at_original_assembly",
                "pose",
                "velocity",
                "complete_observation",
            ][..],
        ),
        (
            &p["observation"],
            &["observed", "source", "until", "value", "version"][..],
        ),
        (&p["assembled"], &["kind", "epoch", "nanos"][..]),
    ] {
        if crate::learning_context_feedback::keys(value, fields).is_err() {
            return false;
        }
    }
    group.call.name == "read_context"
        && v["context_projection"] == "learning-context-complete-v1"
        && v["historical_only"] == true
        && [
            "execution_authority",
            "current_freshness_verified",
            "model_delivery_verified",
            "producer_authenticated",
            "physical_truth_authenticated",
            "memory_current_repository_verified",
        ]
        .iter()
        .all(|k| v[k] == false)
        && v["original_wire_sha256"].as_str().is_some_and(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        && v["original_archive_sha256"].as_array().is_some_and(|a| {
            a.len() == 32 && a.iter().all(|v| v.as_u64().is_some_and(|n| n <= 255))
        })
        && p["original"].is_object()
        && p["usage"]
            .as_array()
            .is_some_and(|a| a.len() == 8 && a.iter().all(|v| v.as_u64().is_some()))
        && p["assembled"]["nanos"].as_u64().is_some()
        && p["assembled"]["epoch"].is_array()
        && v["source_manifest"]["sources"]
            .as_array()
            .is_some_and(|s| !s.is_empty() && s.len() <= 16)
        && v["source_materials"]
            .as_array()
            .is_some_and(|s| !s.is_empty() && s.len() <= 16)
}
fn covers(new: &Value, old: &Value) -> bool {
    for field in ["original", "body", "device", "map"] {
        if new["original_packet"][field] != old["original_packet"][field] {
            return false;
        }
    }
    let a = &old["original_packet"]["assembled"];
    let b = &new["original_packet"]["assembled"];
    if a["kind"] != b["kind"]
        || a["epoch"] != b["epoch"]
        || a["nanos"]
            .as_u64()
            .zip(b["nanos"].as_u64())
            .is_none_or(|(a, b)| a >= b)
    {
        return false;
    }
    let a = old["original_packet"]["usage"]
        .as_array()
        .expect("prepared usage");
    let b = new["original_packet"]["usage"]
        .as_array()
        .expect("prepared usage");
    if a.iter().zip(b).any(|(a, b)| a.as_u64() > b.as_u64()) || a[3].as_u64() >= b[3].as_u64() {
        return false;
    }
    for (a, b) in [
        (&old["source_materials"], &new["source_materials"]),
        (
            &old["original_packet"]["sources"],
            &new["original_packet"]["sources"],
        ),
        (
            &old["source_manifest"]["sources"],
            &new["source_manifest"]["sources"],
        ),
    ] {
        let Some((a, b)) = a.as_array().zip(b.as_array()) else {
            return false;
        };
        if !a.iter().all(|entry| b.contains(entry)) {
            return false;
        }
    }
    true
}
fn replace(output: &mut [Message], index: usize, value: &Value) -> Result<(), OpenAiError> {
    let [ContentPart::ToolResult(result)] = output[3 + index * 2].content.as_mut_slice() else {
        return Err(OpenAiError::InvalidResponse);
    };
    result.content = vec![ContentPart::Text {
        text: serde_json::to_string(value).map_err(OpenAiError::Json)?,
    }];
    Ok(())
}
fn reference_result(group: &Group<'_>) -> bool {
    let value = &group.result;
    crate::learning_context_feedback::keys(
        value,
        &["reference_retained", "reference_id", "reference", "status"],
    )
    .is_ok()
        && value["reference_retained"] == true
        && value["reference_id"] == value["reference"]["digest"]
        && crate::learning_context_feedback::keys(
            &value["status"],
            &[
                "phase",
                "candidate_revision",
                "task_completed",
                "continuation_blocked_by",
                "model_calls",
                "candidates",
                "trials",
                "queries",
                "motions",
                "simulation_time_nanos",
            ],
        )
        .is_ok()
        && [
            "candidate_revision",
            "model_calls",
            "candidates",
            "trials",
            "queries",
            "motions",
            "simulation_time_nanos",
        ]
        .iter()
        .all(|name| value["status"][name].as_u64().is_some())
        && value["status"]["phase"] == "Candidate"
        && value["status"]["task_completed"] == false
        && (value["status"]["continuation_blocked_by"].is_null()
            || value["status"]["continuation_blocked_by"].is_string())
}
pub(super) fn project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    if messages.len() < 2 || messages.len() > 2 + 2 * crate::MAX_MODEL_ATTEMPTS {
        return Err(OpenAiError::Capacity);
    }
    let all = groups(messages, true);
    let mut output = messages.to_vec();
    let mut retired = Vec::new();
    let mut references = Vec::new();
    if let Some(latest) = all.iter().rev().find(|g| prepared(g)) {
        for old in all
            .iter()
            .filter(|g| g.index < latest.index && prepared(g) && covers(&latest.result, &g.result))
        {
            let reference = json!({"context_turn":old.index,"superseding_context_turn":latest.index,"original_pair_sha256":digest(&old.pair)?});
            let value = json!({"context_projection":"learning-context-journal-reference-v1","historical_only":true,"execution_authority":false,
                "original_turn":old.index,"superseded_by":latest.index,"original_wire_sha256":old.result["original_wire_sha256"]});
            replace(&mut output, old.index, &value)?;
            retired.push(reference);
        }
        // Retrieved text is present once, byte-for-byte, in the latest complete source material.
        for old in all.iter().filter(|g| {
            g.index < latest.index && g.call.name == "search_references" && reference_result(g)
        }) {
            if let Some(material) =
                latest.result["source_materials"]
                    .as_array()
                    .and_then(|sources| {
                        sources.iter().find(|source| {
                            source["kind"] == "Reference"
                                && source["document_json"]
                                    .as_str()
                                    .and_then(|s| crate::json::decode(s.as_bytes()).ok())
                                    .is_some_and(|v| v == old.result["reference"])
                        })
                    })
            {
                let reference = json!({"reference_turn":old.index,"context_turn":latest.index,"original_pair_sha256":digest(&old.pair)?,"material_sha256":material["sha256"]});
                let mut value = old.result.clone();
                value["reference"] = json!({"encoding":"learning-context-material-reference-v1","context_turn":latest.index,"kind":"Reference","sha256":material["sha256"]});
                replace(&mut output, old.index, &value)?;
                references.push(reference);
            }
        }
    }
    let manifest = json!({"profile":super::learning_profile(),"original_message_count":messages.len(),"original_messages_sha256":digest(&messages)?,"retired_learning_contexts":retired,"context_linked_references":references});
    Ok((output, manifest))
}

#[cfg(test)]
#[path = "brain_learning_window_tests.rs"]
mod tests;

#[path = "brain_learning_codec.rs"]
mod codec;
#[path = "brain_learning_feedback_codec.rs"]
mod feedback_codec;
pub(super) fn expand_result(value: &Value) -> Result<Value, OpenAiError> {
    if value["tool_result_projection"] == "learning-source-metadata-dictionary-v1" {
        return evidence_codec::expand(value);
    }
    if value.get("tool_result_projection").is_some() {
        feedback_codec::expand(value)
    } else {
        codec::expand(value)
    }
}
fn body_profile_source<'a>(body: &Group<'_>, context: &'a Group<'_>) -> Option<(usize, &'a Value)> {
    let value = &body.result;
    if body.call.name != "discover_capabilities"
        || body.index >= context.index
        || crate::learning_context_feedback::keys(
            value,
            &[
                "angular_milliradians_per_second",
                "body",
                "duration_ms",
                "execution_profile",
                "linear_mm_per_second",
                "maximum_cues",
                "maximum_hold_ms",
                "minimum_cues",
                "must_return_home",
                "profile_source",
                "proposal_fields",
                "radius_mm",
                "status",
            ],
        )
        .is_err()
    {
        return None;
    }
    let source = &value["profile_source"];
    if crate::learning_context_feedback::keys(
        source,
        &[
            "clock_id",
            "configuration_revision",
            "delivery_freshness_verified",
            "file",
            "immutable_task_configuration",
            "prepared_at_nanos",
            "session_id",
            "sha256",
            "task_id",
            "valid_until_nanos",
        ],
    )
    .is_err()
        || source["immutable_task_configuration"] != true
        || source["delivery_freshness_verified"] != false
        || source["file"] != "original-task.json"
    {
        return None;
    }
    let material = context.result["source_materials"]
        .as_array()?
        .iter()
        .enumerate()
        .find_map(|(i, m)| {
            if m["kind"] != "TaskOrigin" || m["sha256"] != source["sha256"] {
                return None;
            }
            let raw = m["document_json"].as_str()?;
            let document = crate::json::decode(raw.as_bytes()).ok()?;
            let sha = codec::hex(source["sha256"].as_array()?)?;
            if sha.len() != 64 || kinetra_protocol::learning_content_digest(raw) != sha {
                return None;
            }
            for key in ["clock_id", "session_id", "task_id"] {
                if source[key] != document[key] || !source[key].is_string() {
                    return None;
                }
            }
            if source["configuration_revision"]
                != document["execution_profile"]["configuration_revision"]
                || source["valid_until_nanos"] != document["deadline_nanos"]
                || source["prepared_at_nanos"]
                    .as_u64()
                    .zip(context.result["original_packet"]["assembled"]["nanos"].as_u64())
                    .is_none_or(|(a, b)| a > b)
                || document["execution_profile"] != value["execution_profile"]
            {
                return None;
            }
            Some((i, m))
        })?;
    Some(material)
}
/// Version 7 retains v6 originals and adds reversible Context dictionaries plus exact
/// immutable execution-profile references. It does not summarize or renew any data.
pub(super) fn compact_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = project(messages)?;
    manifest["profile"] = super::learning_compact_profile();
    let all = groups(messages, true);
    let mut compacted = Vec::new();
    let mut profiles = Vec::new();
    if let Some(latest) = all.iter().rev().find(|g| prepared(g)) {
        for old in &all {
            if let Some((index, material)) = body_profile_source(old, latest) {
                let mut linked = old.result.clone();
                linked["execution_profile"] = json!({"encoding":"learning-context-execution-profile-reference-v1","context_turn":latest.index,"source_material_index":index,"field":"execution_profile"});
                replace(&mut output, old.index, &linked)?;
                profiles.push(json!({"body_turn":old.index,"context_turn":latest.index,"source_material_index":index,"material_sha256":material["sha256"],"original_pair_sha256":digest(&old.pair)?}));
            }
        }
        let value = codec::compact(&latest.result)?;
        if value != latest.result {
            replace(&mut output, latest.index, &value)?;
            compacted.push(json!({"context_turn":latest.index,"original_pair_sha256":digest(&latest.pair)?,"original_projection_sha256":digest(&latest.result)?}));
        }
    }
    manifest["lossless_learning_contexts"] = json!(compacted);
    manifest["context_linked_execution_profiles"] = json!(profiles);
    Ok((output, manifest))
}

/// Version 8 adds reversible rejection timing tables to the unchanged v7 projection.
pub(super) fn feedback_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = compact_project(messages)?;
    manifest["profile"] = super::learning_feedback_profile();
    let mut packed = Vec::new();
    let all = groups(messages, true);
    let mut first = None;
    for group in &all {
        if group.call.name != "submit_dance_candidate" {
            continue;
        }
        // The legacy parser can round some float spellings. A new representation
        // must never replace the original text with that already-rounded value.
        let [ContentPart::ToolResult(result)] = group.pair[1].content.as_slice() else {
            continue;
        };
        let [ContentPart::Text { text }] = result.content.as_slice() else {
            continue;
        };
        if serde_json::to_string(&group.result).map_err(OpenAiError::Json)? != text.trim() {
            continue;
        }
        let value = if first.is_some() {
            feedback_codec::compact_with(&group.result, first)?
        } else {
            feedback_codec::compact(&group.result)?
        };
        if value != group.result {
            replace(&mut output, group.index, &value)?;
            packed.push(json!(group.index));
            if first.is_none() {
                first = Some((group.index, &group.result));
            }
        }
    }
    manifest["lossless_candidate_feedback"] = json!(packed);
    Ok((output, manifest))
}

#[path = "brain_learning_evidence_window.rs"]
mod evidence_window;
pub(super) fn evidence_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    evidence_window::project(messages)
}

#[path = "brain_learning_evidence_codec.rs"]
mod evidence_codec;
pub(super) fn exact_evidence_value(raw: &str) -> Result<Value, OpenAiError> {
    evidence_codec::exact(raw)
}
pub(super) fn evidence_dictionary_project(
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    let (mut output, mut manifest) = evidence_project(messages)?;
    manifest["profile"] = super::learning_evidence_dictionary_profile();
    let mut packed = Vec::new();
    let mut memory_references = Vec::new();
    let pairs = messages.len().saturating_sub(2) / 2;
    for group in groups(messages, true) {
        let memory = &group.result;
        if group.index + 1 < pairs
            && group.call.name == "read_memory"
            && memory["projection_profile"] == "learning-memory-compact-v2"
            && memory["worker_result_prepared"] == true
            && memory["historical_record"] == true
            && memory["current_observation"] == false
            && memory["execution_authority"] == false
            && memory["producer_authenticated"] == false
            && crate::learning_context_feedback::keys(
                memory,
                &[
                    "current_observation",
                    "execution_authority",
                    "fresh_state_required",
                    "historical_record",
                    "learning_memory",
                    "model_delivery",
                    "producer_authenticated",
                    "projection_profile",
                    "query_archive_digest",
                    "worker_result_prepared",
                ],
            )
            .is_ok()
        {
            replace(
                &mut output,
                group.index,
                &json!({"projection_profile":"learning-memory-journal-reference-v1","historical_record":true,"current_observation":false,"execution_authority":false,"producer_authenticated":false,"original_turn":group.index,"query_archive_digest":memory["query_archive_digest"],"original_query":group.call.arguments["query"],"source_bodies_included":false,"fresh_state_required":true,"current_access_granted":false}),
            )?;
            memory_references.push(json!({"memory_turn":group.index,"consuming_response_turn":group.index+1,"original_pair_sha256":digest(&group.pair)?}));
            continue;
        }
        let [ContentPart::ToolResult(result)] = output[3 + group.index * 2].content.as_mut_slice()
        else {
            continue;
        };
        let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
            continue;
        };
        let value = crate::json::decode(text.as_bytes())?;
        let eligible = (group.call.name == "read_context"
            && value["context_projection"] == "learning-context-decision-v1")
            || (group.call.name == "read_memory"
                && value["projection_profile"] == "learning-memory-compact-v2")
            || (group.call.name == "read_evidence"
                && value["evidence_projection"] == "learning-context-evidence-result-v1");
        if eligible && let Some(compacted) = evidence_codec::compact(text)? {
            let original = kinetra_protocol::learning_content_digest(text);
            *text = compacted;
            packed.push(json!({"tool_turn":group.index,"original_result_sha256":original}));
        }
    }
    manifest["reversible_metadata_dictionaries"] = json!(packed);
    manifest["consumed_memory_references"] = json!(memory_references);
    Ok((output, manifest))
}

#[cfg(test)]
#[path = "brain_learning_evidence_codec_tests.rs"]
mod evidence_codec_tests;

/// Explicit v11 bounded evidence ledger; v9/v10 replay stays unchanged.
pub(super) fn evidence_stream_project(
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    evidence_window::stream_project(messages)
}

/// Version 12 accepts explicit bounded model notes without promoting their truth.
pub(super) fn evidence_notes_project(
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    evidence_window::notes_project(messages)
}

pub(super) fn latest_evidence_query(messages: &[Message]) -> u64 {
    evidence_window::latest_query(messages)
}

pub(super) fn evidence_progress_project(
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    evidence_window::progress_project(messages)
}
pub(super) fn evidence_progress_view(
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    evidence_window::progress_view(request, messages)
}

pub(super) fn evidence_read_view_project(
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    evidence_window::compact_progress_project(messages)
}
pub(super) fn evidence_read_view(
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(Vec<Message>, Value), OpenAiError> {
    evidence_window::compact_progress_view(request, messages)
}

// Literal octet formatting shared with the new version; the legacy codec is unchanged.
pub(super) fn literal_octets(values: &[Value]) -> Option<String> {
    codec::hex(values)
}

pub(super) fn reviewed_reference_progress(
    messages: &[Message],
) -> Result<Option<Value>, OpenAiError> {
    evidence_window::reviewed_progress(messages)
}
