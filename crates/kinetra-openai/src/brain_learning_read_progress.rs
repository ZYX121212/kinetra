//! Historical Reference byte ranges, never understanding, current access or task authority.
use super::{Group, Message, Value, evidence, groups, json, prepared};
use kinetra_protocol::{FetchedLearningReference, LearningEvidenceRequest};
#[derive(Debug)]
pub(super) enum ReadProgressError {
    Unsupported,
}
struct Source {
    selection: Value,
    bytes: usize,
    ranges: Vec<(usize, usize)>,
    total: usize,
    last_query: u64,
    reference: ReferenceText,
}
struct CheckedRange {
    selection: Value,
    bytes: usize,
    start: usize,
    end: usize,
    reference: ReferenceText,
}
#[derive(Clone, Copy)]
enum Format {
    Legacy,
    Reviewed,
}
struct ReferenceText {
    truncated: bool,
    digest: String,
    content: String,
    source_url: String,
}
fn reference(document: &str, format: Format) -> Option<ReferenceText> {
    if let Ok(reference) = serde_json::from_str::<FetchedLearningReference>(document) {
        reference.validate().ok()?;
        return Some(ReferenceText {
            truncated: reference.truncated,
            digest: reference.digest,
            content: reference.content,
            source_url: reference.source_url,
        });
    }
    if !matches!(format, Format::Reviewed) {
        return None;
    }
    let selected = crate::learning_context_feedback::recorded_reviewed_reference(document).ok()?;
    Some(ReferenceText {
        truncated: !selected.covers_complete_source(),
        digest: selected.digest().into(),
        content: selected.content().into(),
        source_url: selected.source().source_url().into(),
    })
}
fn id(value: &Value) -> Option<String> {
    let bytes: [u8; 16] = serde_json::from_value(value.clone()).ok()?;
    Some(format!("{:032x}", u128::from_be_bytes(bytes)))
}
fn record_matches(context: &Value, wire: &Value, manifest: &Value) -> bool {
    let origin = &context["original_packet"]["original"]["identity"];
    let Some(task) = id(&origin["id"]) else {
        return false;
    };
    let Some(session) = id(&origin["session"]) else {
        return false;
    };
    let Some(principal) = id(&origin["principal"]) else {
        return false;
    };
    let Some(clock) = id(&origin["declared"]["epoch"]) else {
        return false;
    };
    wire["task_id"] == task
        && wire["session_id"] == session
        && wire["clock_id"] == clock
        && wire["clock_kind"] == "simulation"
        && wire["historical_only"] == true
        && wire["source_pins_checked"] == true
        && [
            "execution_authority",
            "result_delivered",
            "current_freshness_verified",
            "memory_current_repository_verified",
            "producer_authenticated",
            "physical_truth_authenticated",
            "observation_refreshed",
        ]
        .iter()
        .all(|k| wire[k] == false)
        && wire["evidence"]["original_record"]
            == json!({
            "task_id":task,"session_id":session,"principal_id":principal,"version":1,
            "clock_id":clock,"clock_kind":"simulation","cause":manifest["cause"],
            "recorded_at_nanos":manifest["recorded_at_nanos"],"revision":manifest["revision"],
            "declared_at_nanos":origin["declared"]["nanos"],"task_deadline_nanos":origin["deadline"]["nanos"]})
}
fn query_matches(context: &Value, wire: &Value) -> Option<()> {
    let packet = &context["original_packet"];
    let original = &packet["original"];
    let query = wire["query_ordinal"].as_u64()?;
    if query <= packet["usage"][3].as_u64()? || query > original["limits"][3].as_u64()? {
        return None;
    }
    let session = u128::from_str_radix(&id(&original["identity"]["session"])?, 16).ok()?;
    let cause = session.checked_add(u128::from(query))?;
    let requested = wire["requested_at_nanos"].as_u64()?;
    let completed = wire["completed_at_nanos"].as_u64()?;
    let deadline = requested
        .saturating_add(100_000_000)
        .min(original["identity"]["deadline"]["nanos"].as_u64()?);
    if wire["cause"] != format!("{cause:032x}")
        || requested < packet["assembled"]["nanos"].as_u64()?
        || wire["deadline_nanos"] != deadline
        || completed < requested
        || completed >= deadline
        || wire["status"]["queries"] != query
        || wire["status"]["simulation_time_nanos"] != completed
        || wire["status"]["task_completed"] != false
    {
        return None;
    }
    Some(())
}
fn range(group: &Group<'_>, contexts: &[&Group<'_>]) -> Option<CheckedRange> {
    range_format(group, contexts, Format::Legacy)
}
fn range_format(
    group: &Group<'_>,
    contexts: &[&Group<'_>],
    format: Format,
) -> Option<CheckedRange> {
    let request: LearningEvidenceRequest =
        serde_json::from_value(group.call.arguments.clone()).ok()?;
    let context = contexts.iter().find(|c| {
        c.index < group.index
            && c.result["original_wire_sha256"] == group.result["original_context_wire_sha256"]
            && c.result["original_archive_sha256"]
                == group.result["original_context_archive_sha256"]
    })?;
    if id(&context.result["original_packet"]["id"])? != format!("{:032x}", request.context().get())
    {
        return None;
    }
    let index = usize::from(request.source_index());
    let material = context.result["source_materials"].as_array()?.get(index)?;
    if material["kind"] != "Reference" {
        return None;
    }
    let document = material["document_json"].as_str()?;
    let reference = reference(document, format)?;
    let digest: [u8; 32] = serde_json::from_value(material["sha256"].clone()).ok()?;
    if digest != request.source_sha256()
        || kinetra_protocol::learning_content_digest(document)
            != crate::learning_context_feedback::hex(&digest)
    {
        return None;
    }
    let wire = &group.result["worker_reply"];
    query_matches(&context.result, wire)?;
    let e = &wire["evidence"];
    crate::learning_context_feedback::keys(
        e,
        &[
            "source_index",
            "source_sha256",
            "source_bytes",
            "kind",
            "original_record",
            "original_manifest_record",
            "offset",
            "next_offset",
            "returned_bytes",
            "reaches_end",
            "complete_document_included",
            "content_utf8",
        ],
    )
    .ok()?;
    let manifest = context.result["source_manifest"]["sources"]
        .as_array()?
        .get(index)?;
    let slice_text = e["content_utf8"].as_str()?;
    let start = usize::try_from(request.offset()).ok()?;
    let end = usize::try_from(e["next_offset"].as_u64()?).ok()?;
    let count = end.checked_sub(start)?;
    let mut expected_end = start
        .checked_add(usize::from(request.maximum_bytes()))?
        .min(document.len());
    while !document.is_char_boundary(expected_end) {
        expected_end = expected_end.checked_sub(1)?;
    }
    if end != expected_end {
        return None;
    }
    if !record_matches(&context.result, wire, manifest)
        || e["original_manifest_record"] != *manifest
        || material["cause"] != manifest["cause"]
        || e["source_index"] != index
        || e["source_sha256"] != material["sha256"]
        || e["kind"] != "Reference"
        || e["source_bytes"] != document.len()
        || e["offset"] != start
        || e["returned_bytes"] != count
        || count == 0
        || count > usize::from(request.maximum_bytes())
        || document.get(start..end)? != slice_text
        || e["reaches_end"] != (end == document.len())
        || e["complete_document_included"] != (start == 0 && end == document.len())
    {
        return None;
    }
    Some(CheckedRange {
        selection: json!({"context_id":group.call.arguments["context_id"],"source_index":index,
            "source_sha256":material["sha256"],"kind":"Reference"}),
        bytes: document.len(),
        start,
        end,
        reference,
    })
}
fn merged(ranges: &[(usize, usize)]) -> (Vec<(usize, usize)>, usize, usize) {
    let mut sorted = ranges.to_vec();
    sorted.sort_unstable();
    let mut output: Vec<(usize, usize)> = Vec::new();
    for (start, end) in sorted {
        if let Some(last) = output.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
        } else {
            output.push((start, end));
        }
    }
    let covered = output.iter().map(|(start, end)| end - start).sum();
    let prefix = output.first().filter(|p| p.0 == 0).map_or(0, |p| p.1);
    (output, covered, prefix)
}
pub(super) fn project(messages: &[Message]) -> Result<Option<Value>, ReadProgressError> {
    project_format(messages, Format::Legacy)
}
pub(super) fn reviewed(messages: &[Message]) -> Result<Option<Value>, ReadProgressError> {
    project_format(messages, Format::Reviewed)
}
fn project_format(
    messages: &[Message],
    format: Format,
) -> Result<Option<Value>, ReadProgressError> {
    let all = groups(messages, true);
    let original_reads = messages
        .iter()
        .flat_map(|m| &m.content)
        .filter(|p| matches!(p,super::ContentPart::ToolCall(c) if c.name=="read_evidence"))
        .count();
    if original_reads
        != all
            .iter()
            .filter(|g| g.call.name == "read_evidence")
            .count()
    {
        return Err(ReadProgressError::Unsupported);
    }
    let contexts = all
        .iter()
        .filter(|g| prepared(g))
        .filter(|g| {
            super::text(g)
                .ok()
                .and_then(|raw| {
                    crate::learning_context_feedback::project_recorded_decision(raw).ok()
                })
                .and_then(|raw| crate::learning_context_feedback::project_thin_decision(&raw).ok())
                .is_some()
        })
        .collect::<Vec<_>>();
    let mut sources: Vec<Source> = Vec::new();
    let mut last_health = None;
    for group in all.iter().filter(|g| g.call.name == "read_evidence") {
        if !evidence(group, &contexts) {
            return Err(ReadProgressError::Unsupported);
        }
        let wire = &group.result["worker_reply"];
        last_health = wire["health"].as_str();
        if wire["health"] != "Prepared" {
            continue;
        }
        // Other kinds are not external References and cannot satisfy their coverage.
        if wire["evidence"]["kind"] != "Reference" {
            continue;
        }
        let CheckedRange {
            selection,
            bytes,
            start,
            end,
            reference,
        } = range_format(group, &contexts, format).ok_or(ReadProgressError::Unsupported)?;
        let truncated = reference.truncated;
        let query = wire["query_ordinal"]
            .as_u64()
            .ok_or(ReadProgressError::Unsupported)?;
        let i = if let Some(i) = sources.iter().position(|s| s.selection == selection) {
            i
        } else {
            sources.push(Source {
                selection,
                bytes,
                ranges: Vec::new(),
                total: 0,
                last_query: 0,
                reference,
            });
            sources.len() - 1
        };
        let source = &mut sources[i];
        if source.bytes != bytes
            || source.reference.truncated != truncated
            || query <= source.last_query
        {
            return Err(ReadProgressError::Unsupported);
        }
        source.ranges.push((start, end));
        source.total += end - start;
        source.last_query = query;
    }
    if sources.is_empty() {
        return Ok(None);
    }
    let rows=sources.into_iter().map(|source| {
        let (ranges,covered,prefix)=merged(&source.ranges);
        let complete=covered==source.bytes;
        json!({"source":source.selection,"source_bytes":source.bytes,"covered_bytes":covered,
            "contiguous_prefix_bytes":prefix,"retained_record_ranges_complete":covered==source.bytes,
            "returned_bytes_total":source.total,"duplicate_bytes":source.total-covered,
            "last_query":source.last_query,"ranges":ranges,"original_reference_truncated":source.reference.truncated,
            "reference_id":source.reference.digest,"reference_text_included":complete,
            "retained_reference_text":if complete{Some(source.reference.content)}else{None},
            "retained_reference_source_url":if complete{Some(source.reference.source_url)}else{None}})
    }).collect::<Vec<_>>();
    Ok(Some(
        json!({"reading_progress":"recorded-reference-byte-ranges-v1","historical_only":true,
        "model_understanding_verified":false,"model_delivery_verified":false,"external_full_fetch_verified":false,
        "current_access_granted":false,"execution_authority":false,"source_documents_consumed":false,
        "latest_recorded_outcome_health":last_health,"sources":rows,
        "instruction":"These are byte ranges returned in original saved outcomes, not understanding or current access. When retained_record_ranges_complete is true, its exact retained reference text is included for your own analysis. This does not imply an untruncated external document. Re-reading covered ranges returns the same bytes, not missing external content. Decide the next step from the original task and current offered tools; do not fabricate notes, findings, completion or authority."}),
    ))
}

pub(super) fn compact_supported(messages: &[Message]) -> bool {
    let all = groups(messages, true);
    let contexts = all.iter().filter(|g| prepared(g)).collect::<Vec<_>>();
    all.iter()
        .filter(|g| g.call.name == "read_evidence")
        .all(|group| {
            let wire = &group.result["worker_reply"];
            evidence(group, &contexts)
                && crate::learning_context_feedback::keys(
                    &wire["status"],
                    &[
                        "candidate_revision",
                        "candidates",
                        "continuation_blocked_by",
                        "model_calls",
                        "motions",
                        "phase",
                        "queries",
                        "simulation_time_nanos",
                        "task_completed",
                        "trials",
                    ],
                )
                .is_ok()
                && (wire["health"] != "Prepared"
                    || wire["evidence"]["kind"] != "Reference"
                    || (range(group, &contexts).is_some()
                        && super::text(group)
                            .ok()
                            .and_then(|raw| {
                                crate::learning_context_feedback::project_recorded_reference_read(
                                    raw,
                                )
                                .ok()
                            })
                            .is_some()))
        })
}

pub(super) fn compact_results(messages: &[Message], output: &mut [Message]) {
    let all = groups(messages, true);
    let contexts = all.iter().filter(|g| prepared(g)).collect::<Vec<_>>();
    for message in output {
        let [super::ContentPart::ToolResult(result)] = message.content.as_mut_slice() else {
            continue;
        };
        if result.name.as_deref() != Some("read_evidence") {
            continue;
        }
        let Some(group) = all.iter().find(|g| g.call.id == result.call_id) else {
            continue;
        };
        if !evidence(group, &contexts) || range(group, &contexts).is_none() {
            continue;
        }
        let Ok(raw) = super::text(group) else {
            continue;
        };
        let [super::ContentPart::Text { text }] = result.content.as_mut_slice() else {
            continue;
        };
        if text != raw {
            continue;
        }
        if let Ok(compact) = crate::learning_context_feedback::project_recorded_reference_read(raw)
        {
            *text = compact;
        }
    }
}

#[cfg(test)]
#[path = "brain_learning_read_progress_tests.rs"]
mod tests;
