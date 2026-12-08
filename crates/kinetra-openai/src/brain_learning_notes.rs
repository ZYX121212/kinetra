//! Explicit bounded model-authored notebook proposals; never verified knowledge or authority.
use super::super::{Group, digest};
use super::{ContentPart, Message, OpenAiError, Value, json};
const MAX_NOTE_BYTES: usize = 1024;
const PROFILE: &str = "learning-working-notes-v1";
pub(super) struct Plan {
    pub(super) retired: Vec<usize>,
    latest: usize,
    through: u64,
    original_note_sha256: String,
    retired_sources: Vec<Value>,
}
fn note(group: &Group<'_>, reads: &[(usize, u64)]) -> Option<u64> {
    if !matches!(
        group.call.name.as_str(),
        "read_evidence" | "submit_dance_candidate"
    ) || group.pair[0].content.len() != 2
    {
        return None;
    }
    let mut texts = group.pair[0].content.iter().filter_map(|part| {
        if let ContentPart::Text { text } = part {
            Some(text)
        } else {
            None
        }
    });
    let text = texts.next()?;
    if texts.next().is_some() || text.len() > MAX_NOTE_BYTES * 6 + 256 {
        return None;
    }
    let value = crate::json::decode(text.as_bytes()).ok()?;
    crate::learning_context_feedback::keys(
        &value,
        &["working_notes_profile", "through_evidence_query", "notes"],
    )
    .ok()?;
    let through = value["through_evidence_query"].as_u64()?;
    let expected = reads
        .iter()
        .rev()
        .find(|(turn, _)| *turn < group.index)
        .map_or(0, |(_, query)| *query);
    let notes = value["notes"].as_str()?;
    (value["working_notes_profile"] == PROFILE
        && through == expected
        && through <= 48
        && !notes.trim().is_empty()
        && notes.len() <= MAX_NOTE_BYTES
        && !notes.contains('\0'))
    .then_some(through)
}
pub(super) fn plan(all: &[Group<'_>], reads: &[(usize, u64)]) -> Result<Option<Plan>, OpenAiError> {
    let Some((latest, through)) = all
        .iter()
        .rev()
        .find_map(|g| note(g, reads).map(|through| (g, through)))
    else {
        return Ok(None);
    };
    let mut retired = Vec::new();
    let mut retired_sources = Vec::new();
    for group in all.iter().filter(|g| g.index < latest.index) {
        if ((group.call.name == "read_evidence"
            && reads
                .iter()
                .any(|(turn, query)| *turn == group.index && *query <= through))
            || note(group, reads).is_some())
            && group.pair[0]
                .content
                .iter()
                .any(|p| matches!(p, ContentPart::Text { .. }))
        {
            retired.push(group.index);
            retired_sources.push(json!({"original_turn":group.index,"original_assistant_sha256":digest(&group.pair[0])?}));
        }
    }
    Ok(Some(Plan {
        retired,
        latest: latest.index,
        through,
        original_note_sha256: digest(&latest.pair[0])?,
        retired_sources,
    }))
}
pub(super) fn manifest(plan: Option<&Plan>) -> Value {
    match plan {
        Some(p) => {
            json!({"profile":PROFILE,"maximum_note_utf8_bytes":MAX_NOTE_BYTES,"provided":true,"latest_note_turn":p.latest,"through_evidence_query":p.through,"original_assistant_sha256":p.original_note_sha256,"retired_originals":p.retired_sources,"summary_semantics_verified":false,"historical_only":true,"producer_authenticated":false,"current_access_granted":false,"execution_authority":false,"source_documents_consumed":false,"original_journal_retained":true})
        }
        None => {
            json!({"profile":PROFILE,"maximum_note_utf8_bytes":MAX_NOTE_BYTES,"provided":false,"summary_semantics_verified":false,"historical_only":true,"producer_authenticated":false,"current_access_granted":false,"execution_authority":false,"source_documents_consumed":false,"original_journal_retained":true})
        }
    }
}
pub(super) fn memory_outcome(
    group: &Group<'_>,
    output: &mut [Message],
) -> Result<Option<Value>, OpenAiError> {
    let memory = &group.result;
    let health = &memory["learning_memory"]["receipt"]["health"];
    if !matches!(
        health.as_str(),
        Some("Available" | "Unavailable" | "Expired" | "Cancelled" | "Capacity")
    ) {
        return Ok(None);
    }
    let [ContentPart::ToolResult(result)] = output[3 + group.index * 2].content.as_mut_slice()
    else {
        return Ok(None);
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        return Ok(None);
    };
    let mut value = crate::json::decode(text.as_bytes())?;
    if value["projection_profile"] != "learning-memory-journal-reference-v1" {
        return Ok(None);
    }
    value["original_query_health"] = health.clone();
    value["original_query_available"] = json!(health == "Available");
    value["current_access_statement"] =
        json!("No ongoing access lease is asserted; this is not the original query health.");
    *text = serde_json::to_string(&value).map_err(OpenAiError::Json)?;
    Ok(Some(
        json!({"memory_turn":group.index,"original_query_health":health,"original_pair_sha256":digest(&group.pair)?}),
    ))
}

#[cfg(test)]
#[path = "brain_learning_notes_tests.rs"]
mod tests;
