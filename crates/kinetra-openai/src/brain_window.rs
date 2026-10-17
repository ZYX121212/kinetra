//! Source-linked historical State representation on non-control model threads.
use crate::{BrainRecord, BrainRecordError, MAX_CONTEXT_BYTES, OpenAiError};
use runifold::model::{ContentPart, Message, Role};
use serde_json::{Value, json};
const KEY: &str = "kinetra_state_window";
#[path = "brain_context_window.rs"]
mod context_window;

pub(crate) fn profile() -> Value {
    json!({"version":5,"method":"source-linked-context-after-fresh-state-v5"})
}
fn linked_profile() -> Value {
    json!({"version":4,"method":"consumed-state-context-linked-memory-v4"})
}
fn table_profile() -> Value {
    json!({"version":3,"method":"consumed-superseded-state-v3"})
}
fn compact_profile() -> Value {
    json!({"version":2,"method":"consumed-superseded-state-v2"})
}
fn legacy_profile() -> Value {
    json!({"version":1,"method":"consumed-superseded-state-v1"})
}
#[derive(Clone, Copy)]
enum Projection {
    Original,
    Compact,
    Table,
    ContextLinked,
    ContextRetired,
}
pub(crate) fn recorded(root: &BrainRecord) -> Result<bool, BrainRecordError> {
    match root.payload().get("message_window_profile") {
        None => Ok(false),
        Some(v)
            if *v == profile()
                || *v == linked_profile()
                || *v == table_profile()
                || *v == compact_profile()
                || *v == legacy_profile() =>
        {
            Ok(true)
        }
        _ => Err(BrainRecordError::Binding),
    }
}
struct Group<'a> {
    index: usize,
    call: &'a runifold::model::ToolCall,
    result: Value,
    pair: &'a [Message],
}
fn groups(messages: &[Message], text_calls: bool) -> Vec<Group<'_>> {
    if !messages.len().is_multiple_of(2)
        || messages.iter().flat_map(|m| &m.content).any(|p| {
            matches!(
                p,
                ContentPart::ProviderOpaque(_) | ContentPart::Reasoning(_)
            )
        })
        || messages[2..]
            .chunks_exact(2)
            .any(|p| p[0].role != Role::Assistant || p[1].role != Role::Tool)
    {
        return Vec::new();
    }
    messages[2..]
        .chunks_exact(2)
        .enumerate()
        .filter_map(|(index, pair)| {
            let call = if text_calls {
                let mut calls = pair[0].content.iter().filter_map(|part| match part {
                    ContentPart::ToolCall(call) => Some(call),
                    _ => None,
                });
                let call = calls.next()?;
                if calls.next().is_some()
                    || pair[0]
                        .content
                        .iter()
                        .any(|p| !matches!(p, ContentPart::Text { .. } | ContentPart::ToolCall(_)))
                {
                    return None;
                }
                call
            } else {
                let [ContentPart::ToolCall(call)] = pair[0].content.as_slice() else {
                    return None;
                };
                call
            };
            let [ContentPart::ToolResult(result)] = pair[1].content.as_slice() else {
                return None;
            };
            let [ContentPart::Text { text }] = result.content.as_slice() else {
                return None;
            };
            if pair[0].role != Role::Assistant
                || pair[1].role != Role::Tool
                || call.id != result.call_id
                || result.is_error
            {
                return None;
            }
            Some(Group {
                index,
                call,
                result: crate::json::decode(text.as_bytes()).ok()?,
                pair,
            })
        })
        .collect()
}
fn digest(value: &impl serde::Serialize) -> Result<String, OpenAiError> {
    let text = serde_json::to_string(value).map_err(OpenAiError::Json)?;
    if text.len() > MAX_CONTEXT_BYTES {
        return Err(OpenAiError::Capacity);
    }
    Ok(kinetra_protocol::learning_content_digest(&text))
}
fn retired(old: &Group<'_>, new: &Group<'_>, action: &Group<'_>, projection: Projection) -> bool {
    let original = &old.result;
    let later = &new.result;
    let args = &action.call.arguments;
    let names = [
        "context_id",
        "state_version",
        "scene_revision",
        "skill_id",
        "skill_revision",
    ];
    if names
        .iter()
        .any(|k| original.get(k).is_none() || original.get(k) != args.get(k))
    {
        return false;
    }
    let observation = &original["observation"];
    let newer = &later["observation"];
    let domains = ["clock_id", "clock_kind", "frame_id"];
    let time = observation["evaluated_at_nanos"].as_u64();
    let next = newer["evaluated_at_nanos"].as_u64();
    (matches!(projection, Projection::Original) || original_valid(original))
        && original["next_invocation_id"].is_string()
        && action.result["invocation_id"] == original["next_invocation_id"]
        && domains
            .iter()
            .all(|k| observation[k].is_string() && observation[k] == newer[k])
        && time.zip(next).is_some_and(|(a, b)| a < b)
}
fn original_valid(state: &Value) -> bool {
    let observation = &state["observation"];
    let robot = &observation["robot_state"];
    let at = robot["observed_at_nanos"].as_u64();
    let until = robot["valid_until_nanos"].as_u64();
    let query = observation["evaluated_at_nanos"].as_u64();
    robot["source_id"].as_str().is_some_and(|s| !s.is_empty())
        && robot["version"].as_u64().is_some()
        && robot["version"] == state["state_version"]
        && at
            .zip(query)
            .zip(until)
            .is_some_and(|((at, query), until)| at <= query && query <= until)
}
fn entry(old: &Group<'_>, action: &Group<'_>) -> Result<Value, OpenAiError> {
    let state = &old.result;
    let observation = &state["observation"];
    Ok(
        json!({"state_turn":old.index,"consumed_action_turn":action.index,
        "call_id":old.call.id,"consumed_call_id":action.call.id,
        "native_pair_sha256":digest(&old.pair)?,
        "context_id":state["context_id"],"state_version":state["state_version"],
        "scene_revision":state["scene_revision"],"original_clock":observation["clock_id"],
        "clock_kind":observation["clock_kind"],"frame":observation["frame_id"],
        "original_observed_at_nanos":observation["robot_state"]["observed_at_nanos"],
        "original_valid_until_nanos":observation["robot_state"]["valid_until_nanos"],
        "invocation_id":action.result["invocation_id"],
        "source":"original-closed-model-journal-response-and-tool-result"}),
    )
}
/// Pure representation only. Consumption here is a data association, never authority;
/// independent original Worker/state verification remains required for physical claims.
pub(crate) fn project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::ContextRetired)
}
#[cfg(test)]
pub(crate) fn linked_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::ContextLinked)
}
#[cfg(test)]
pub(crate) fn table_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::Table)
}
#[cfg(test)]
pub(crate) fn compact_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::Compact)
}
#[cfg(test)]
pub(crate) fn legacy_project(messages: &[Message]) -> Result<(Vec<Message>, Value), OpenAiError> {
    project_versioned(messages, Projection::Original)
}
fn project_versioned(
    messages: &[Message],
    projection: Projection,
) -> Result<(Vec<Message>, Value), OpenAiError> {
    if messages.len() < 2 || messages.len() > 2 + 2 * crate::MAX_MODEL_ATTEMPTS {
        return Err(OpenAiError::Capacity);
    }
    let all = groups(
        messages,
        matches!(
            projection,
            Projection::ContextLinked | Projection::ContextRetired
        ),
    );
    let states: Vec<_> = all.iter().filter(|g| g.call.name == "read_state").collect();
    let mut removed = Vec::new();
    let mut entries = Vec::new();
    for pair in states.windows(2) {
        let (old, new) = (pair[0], pair[1]);
        let actions: Vec<_> = all
            .iter()
            .filter(|g| old.index < g.index && g.index < new.index && g.call.name == "invoke_skill")
            .collect();
        if let [action] = actions.as_slice()
            && retired(old, new, action, projection)
        {
            removed.push(old.index);
            entries.push(entry(old, action)?);
        }
    }
    let mut manifest = json!({"profile":match projection {Projection::Original=>legacy_profile(),Projection::Compact=>compact_profile(),Projection::Table=>table_profile(),Projection::ContextLinked=>linked_profile(),Projection::ContextRetired=>profile()},"original_messages_sha256":digest(&messages)?,
        "original_message_count":messages.len(),"retired_states":entries});
    let (mut linked, references) = if matches!(
        projection,
        Projection::ContextLinked | Projection::ContextRetired
    ) {
        link_memory(messages)?
    } else {
        (messages.to_vec(), Vec::new())
    };
    if matches!(
        projection,
        Projection::ContextLinked | Projection::ContextRetired
    ) {
        manifest["context_linked_memory"] = json!(references);
    }
    if matches!(projection, Projection::ContextRetired) {
        manifest["retired_contexts"] = json!(context_window::retire(messages, &mut linked)?);
    }
    let mut output = messages[..2].to_vec();
    if !removed.is_empty() {
        let data = json!({"state_window":guide(&manifest, projection),"historical_record":true,
            "current_observation":false,"execution_authority":false,"fresh_state_required":true});
        output.push(Message::user(
            serde_json::to_string(&data).map_err(OpenAiError::Json)?,
        ));
    }
    for (index, pair) in linked[2..].chunks(2).enumerate() {
        if !removed.contains(&index) {
            output.extend_from_slice(pair);
        } else if matches!(
            projection,
            Projection::ContextLinked | Projection::ContextRetired
        ) {
            let text: Vec<_> = pair[0]
                .content
                .iter()
                .filter(|part| matches!(part, ContentPart::Text { .. }))
                .cloned()
                .collect();
            if !text.is_empty() {
                let mut assistant = pair[0].clone();
                assistant.content = text;
                output.push(assistant);
            }
        }
    }
    Ok((output, manifest))
}
fn guide(manifest: &Value, projection: Projection) -> Value {
    let mut view = manifest.clone();
    if matches!(projection, Projection::ContextRetired) {
        view.as_object_mut()
            .expect("constructed manifest")
            .remove("retired_contexts");
    }
    if matches!(
        projection,
        Projection::Compact
            | Projection::Table
            | Projection::ContextLinked
            | Projection::ContextRetired
    ) && let Some(entries) = view["retired_states"].as_array_mut()
    {
        for entry in entries {
            if let Some(object) = entry.as_object_mut() {
                for key in [
                    "call_id",
                    "consumed_call_id",
                    "native_pair_sha256",
                    "source",
                    "invocation_id",
                ] {
                    object.remove(key);
                }
            }
        }
    }
    if matches!(
        projection,
        Projection::Table | Projection::ContextLinked | Projection::ContextRetired
    ) {
        table_guide(view)
    } else {
        view
    }
}
/// Columns and dictionaries preserve every v2 historical scalar; the full manifest stays exact.
fn table_guide(mut view: Value) -> Value {
    const COLUMNS: [&str; 9] = [
        "state_turn",
        "consumed_action_turn",
        "context_id",
        "state_version",
        "scene_revision",
        "clock_ref",
        "frame_ref",
        "original_observed_at_nanos",
        "original_valid_until_nanos",
    ];
    let mut clocks = Vec::new();
    let mut frames = Vec::new();
    let rows: Vec<Value> = view["retired_states"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let clock =
                json!({"clock_id":entry["original_clock"],"clock_kind":entry["clock_kind"]});
            let clock = intern(&mut clocks, clock);
            let frame = intern(&mut frames, entry["frame"].clone());
            let mut row: Vec<Value> = COLUMNS.iter().map(|key| entry[*key].clone()).collect();
            row[5] = json!(clock);
            row[6] = json!(frame);
            json!(row)
        })
        .collect();
    view["retired_state_columns"] = json!(COLUMNS);
    view["original_clocks"] = json!(clocks);
    view["original_frames"] = json!(frames);
    view["retired_states"] = json!(rows);
    view
}
fn intern(values: &mut Vec<Value>, value: Value) -> usize {
    if let Some(index) = values.iter().position(|v| *v == value) {
        return index;
    }
    let index = values.len();
    values.push(value);
    index
}
fn query_pair(pair: &[Message]) -> Option<(&str, Value)> {
    if pair.len() != 2 || pair[0].role != Role::Assistant || pair[1].role != Role::Tool {
        return None;
    }
    let mut calls = pair[0].content.iter().filter_map(|part| match part {
        ContentPart::ToolCall(call) => Some(call),
        _ => None,
    });
    let call = calls.next()?;
    if calls.next().is_some()
        || pair[0]
            .content
            .iter()
            .any(|part| !matches!(part, ContentPart::Text { .. } | ContentPart::ToolCall(_)))
    {
        return None;
    }
    let [ContentPart::ToolResult(result)] = pair[1].content.as_slice() else {
        return None;
    };
    let [ContentPart::Text { text }] = result.content.as_slice() else {
        return None;
    };
    if result.call_id != call.id || result.is_error {
        return None;
    }
    Some((&call.name, crate::json::decode(text.as_bytes()).ok()?))
}
// Only the duplicated records are replaced. Query facts, assistant text and original
// journal pairs remain exact; independently verified Context contains every record.
fn link_memory(messages: &[Message]) -> Result<(Vec<Message>, Vec<Value>), OpenAiError> {
    let mut output = messages.to_vec();
    let mut references = Vec::new();
    for (index, pair) in messages[2..].chunks_exact(2).enumerate() {
        let Some(("read_memory", memory)) = query_pair(pair) else {
            continue;
        };
        let Some(records) = memory["memory_query"]["snapshot"]["records"]
            .as_array()
            .filter(|v| !v.is_empty())
        else {
            continue;
        };
        let Some(query_digest) = memory["query_archive_digest"].as_str().filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }) else {
            continue;
        };
        if !matches!(
            memory["memory_query"]["health"].as_str(),
            Some("Available" | "Degraded")
        ) || memory["execution_authority"] != false
            || memory["current_observation"] != false
            || memory["historical_record"] != true
            || memory["fresh_state_required"] != true
        {
            continue;
        }
        for (later, context_pair) in messages[2..].chunks_exact(2).enumerate().skip(index + 1) {
            let Some(("read_context", context)) = query_pair(context_pair) else {
                continue;
            };
            if context["context_query"]["health"] != "Recorded"
                || context["execution_authority"] != false
                || context["current_observation"] != false
                || context["historical_record"] != true
                || context["fresh_state_required"] != true
            {
                continue;
            }
            let Some(positions) = context_positions(records, query_digest, &context) else {
                continue;
            };
            let reference = json!({"memory_turn":index,"context_turn":later,
                "original_memory_pair_sha256":digest(&pair)?,"original_context_pair_sha256":digest(&context_pair)?,
                "query_archive_digest":query_digest,"entry_indices":positions});
            let mut linked_memory = memory.clone();
            linked_memory["memory_query"]["snapshot"]["records"] = json!({
                "representation":"complete-records-in-later-context-v1","reference":reference,
                "source":"original-context-packet-history-entries","historical_record":true,"execution_authority":false});
            let ContentPart::ToolResult(result) = &mut output[3 + index * 2].content[0] else {
                continue;
            };
            result.content = vec![ContentPart::text(
                serde_json::to_string(&linked_memory).map_err(OpenAiError::Json)?,
            )];
            references.push(reference);
            break;
        }
    }
    Ok((output, references))
}
fn context_positions(records: &[Value], query_digest: &str, context: &Value) -> Option<Vec<usize>> {
    let packet = crate::original_context_packet(&context["context_query"]["packet"]).ok()?;
    let raw_digest = packet["history"]["query"]["digest"].as_array()?;
    let expected_digest: Option<Vec<u8>> = raw_digest
        .iter()
        .map(|v| u8::try_from(v.as_u64()?).ok())
        .collect();
    let expected_digest = expected_digest.filter(|v| v.len() == 32)?;
    let expected: String = expected_digest
        .iter()
        .flat_map(|b| {
            let digits = b"0123456789abcdef";
            [
                char::from(digits[usize::from(b >> 4)]),
                char::from(digits[usize::from(b & 15)]),
            ]
        })
        .collect();
    if expected != query_digest {
        return None;
    }
    let entries = packet["history"]["entries"].as_array()?;
    records
        .iter()
        .map(|record| {
            let positions: Vec<_> = entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.get("record") == Some(record))
                .map(|(i, _)| i)
                .collect();
            match positions.as_slice() {
                [position] => Some(*position),
                _ => None,
            }
        })
        .collect()
}
pub(crate) fn attach(
    request: &mut runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(), OpenAiError> {
    let (projected, manifest) = project(messages)?;
    request.messages = projected;
    request.metadata.insert(KEY.into(), manifest);
    Ok(())
}
pub(crate) fn verify(
    root: &BrainRecord,
    request: &runifold::model::ModelRequest,
    messages: &[Message],
) -> Result<(), BrainRecordError> {
    let (expected, manifest) = if recorded(root)? {
        let projection = if root.payload()["message_window_profile"] == legacy_profile() {
            Projection::Original
        } else if root.payload()["message_window_profile"] == compact_profile() {
            Projection::Compact
        } else if root.payload()["message_window_profile"] == profile() {
            Projection::ContextRetired
        } else if root.payload()["message_window_profile"] == linked_profile() {
            Projection::ContextLinked
        } else {
            Projection::Table
        };
        let (m, v) =
            project_versioned(messages, projection).map_err(BrainRecordError::ModelBoundary)?;
        (m, Some(v))
    } else {
        (messages.to_vec(), None)
    };
    if serde_json::to_value(&request.messages).map_err(BrainRecordError::Json)?
        != serde_json::to_value(expected).map_err(BrainRecordError::Json)?
        || request.metadata.get(KEY) != manifest.as_ref()
    {
        return Err(BrainRecordError::Binding);
    }
    Ok(())
}
