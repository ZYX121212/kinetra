//! Retire already-delivered Context bytes only after an adjacent original fresh State.
//! Original complete packets stay in the journal; guide and complete Memory stay offered.
use super::{ContentPart, Message, OpenAiError, Value, digest, json, original_valid, query_pair};
fn historical(value: &Value) -> bool {
    value["historical_record"] == true
        && value["current_observation"] == false
        && value["execution_authority"] == false
        && value["fresh_state_required"] == true
}
fn same_domain(context: &Value, state: &Value) -> bool {
    let at = &context["context_query"]["assembled_at"];
    let observation = &state["observation"];
    at["clock_id"].is_string()
        && at["clock_id"] == observation["clock_id"]
        && at["clock_kind"].is_string()
        && at["clock_kind"] == observation["clock_kind"]
        && at["nanos"]
            .as_u64()
            .zip(observation["evaluated_at_nanos"].as_u64())
            .is_some_and(|(a, b)| a < b)
}
fn frame_and_goal(context: &Value, state: &Value, packet: &Value) -> Option<()> {
    let raw = packet["control_frame"]
        .as_array()
        .filter(|v| v.len() == 16)?;
    let bytes: Option<Vec<u8>> = raw.iter().map(|v| u8::try_from(v.as_u64()?).ok()).collect();
    let frame: String = bytes?
        .iter()
        .flat_map(|b| {
            let digits = b"0123456789abcdef";
            [
                char::from(digits[usize::from(b >> 4)]),
                char::from(digits[usize::from(b & 15)]),
            ]
        })
        .collect();
    if state["observation"]["frame_id"] != frame {
        return None;
    }
    let goal = &context["context_query"]["decision_view"]["goal"];
    let targets = goal["targets"].as_array().filter(|v| !v.is_empty())?;
    let home = goal["home"].as_str()?;
    let entities = state["entities"].as_array()?;
    if targets
        .iter()
        .any(|target| !target.is_string() || !entities.contains(target))
        || !entities.contains(&json!(home))
    {
        return None;
    }
    Some(())
}
pub(super) fn retire(
    original: &[Message],
    output: &mut [Message],
) -> Result<Vec<Value>, OpenAiError> {
    let mut references = Vec::new();
    let pairs = original[2..].chunks_exact(2).collect::<Vec<_>>();
    for (index, adjacent) in pairs.windows(2).enumerate() {
        let Some(("read_context", mut context)) = query_pair(adjacent[0]) else {
            continue;
        };
        let Some(("read_state", state)) = query_pair(adjacent[1]) else {
            continue;
        };
        if !historical(&context)
            || context["query_archive_digest"].as_str().is_none_or(|s| {
                s.len() != 64
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
            || context["context_query"]["health"] != "Recorded"
            || !original_valid(&state)
            || !same_domain(&context, &state)
            || !matches!(
                context["context_projection"].as_str(),
                Some("complete-typed-v2" | "complete-typed-v3")
            )
        {
            continue;
        }
        let encoded = context["context_query"]["packet"].clone();
        let Ok(packet) = crate::original_context_packet(&encoded) else {
            continue;
        };
        if frame_and_goal(&context, &state, &packet).is_none()
            || encoded["encoding"] != "kinetra-context-json-v2"
            || !encoded["body"]["history"].is_object()
            || !encoded["clocks"].is_array()
        {
            continue;
        }
        let reference = json!({"context_turn":index,"fresh_state_turn":index+1,
            "original_context_pair_sha256":digest(&adjacent[0])?,"original_state_pair_sha256":digest(&adjacent[1])?,
            "original_packet_sha256":digest(&encoded)?,"query_archive_digest":context["query_archive_digest"],
            "source":"original-closed-model-journal-context-tool-result"});
        context["original_context_projection"] = context["context_projection"].clone();
        context["context_projection"] = json!("journal-window-v1");
        context["context_query"]["packet"] = json!({"encoding":"journal-context-reference-v1","reference":reference,
            "retained_memory":{"encoding":"context-memory-fragment-v1","clocks":encoded["clocks"],"history":encoded["body"]["history"]},
            "complete_original_packet_in_journal":true,"current_observation":false,"execution_authority":false});
        let ContentPart::ToolResult(result) = &mut output[3 + index * 2].content[0] else {
            continue;
        };
        result.content = vec![ContentPart::text(
            serde_json::to_string(&context).map_err(OpenAiError::Json)?,
        )];
        references.push(reference);
    }
    Ok(references)
}
