//! Original v11 replay plus explicit controlled notebook proposals; no new provider calls.
use super::super::super::{evidence_notes_project, evidence_stream_project};
use super::*;
fn original() -> (Vec<Message>, runifold::model::ModelRequest) {
    let fixture: Value = serde_json::from_str(include_str!(
        "learning_evidence_actual_window11_messages.json"
    ))
    .expect("original records");
    (
        serde_json::from_value(fixture["original_messages"].clone()).expect("messages"),
        serde_json::from_value(fixture["recorded_v11_request"].clone()).expect("request"),
    )
}
fn set_notes(messages: &mut [Message], turn: usize, through: u64, notes: &str) {
    let call = messages[2 + turn * 2]
        .content
        .iter()
        .find(|p| matches!(p, ContentPart::ToolCall(_)))
        .expect("call")
        .clone();
    messages[2+turn*2].content=vec![ContentPart::Text{text:json!({"working_notes_profile":PROFILE,"through_evidence_query":through,"notes":notes}).to_string()},call];
}
fn memory_view(messages: &[Message]) -> Value {
    messages
        .iter()
        .flat_map(|m| &m.content)
        .find_map(|p| {
            if let ContentPart::ToolResult(r) = p {
                if r.name.as_deref() != Some("read_memory") {
                    return None;
                }
                let [ContentPart::Text { text }] = r.content.as_slice() else {
                    return None;
                };
                serde_json::from_str(text).ok()
            } else {
                None
            }
        })
        .expect("original Memory view")
}
#[test]
fn window12_keeps_actual_window11_failed_request_and_unknown_reading_notes() {
    let (messages, actual) = original();
    let before = serde_json::to_vec(&messages).expect("source");
    let (old, manifest) = evidence_stream_project(&messages).expect("legacy v11");
    assert_eq!(old.len(), actual.messages.len());
    for (i, (a, b)) in old.iter().zip(&actual.messages).enumerate() {
        assert!(
            serde_json::to_value(a).expect("a") == serde_json::to_value(b).expect("b"),
            "original v11 message mismatch {i}"
        );
    }
    assert_eq!(manifest, actual.metadata["kinetra_state_window"]);
    let (new, manifest) = evidence_notes_project(&messages).expect("v12 fallback");
    assert_eq!(manifest["profile"]["version"], 12);
    assert_eq!(manifest["bounded_working_notes"]["provided"], false);
    for turn in [5, 6, 9] {
        for part in messages[2 + turn * 2]
            .content
            .iter()
            .filter(|p| matches!(p, ContentPart::Text { .. }))
        {
            assert!(
                new.iter().flat_map(|m| &m.content).any(|p| p == part),
                "unknown reading prose remains available"
            );
        }
    }
    assert_eq!(
        new.last(),
        old.last(),
        "pending latest evidence must remain exact"
    );
    assert_eq!(serde_json::to_vec(&messages).expect("retained"), before);
}
#[test]
fn window12_explicit_bounded_notes_supersede_only_covered_reading_prose() {
    let (mut messages, _) = original();
    set_notes(
        &mut messages,
        9,
        6,
        "Historical Memory query was Available; it does not grant a lease. Search now returned a truncated reference. Preserve original scope, budgets and body constraints; reference reading is incomplete.",
    );
    let (old, _) = evidence_stream_project(&messages).expect("old view");
    let (new, manifest) = evidence_notes_project(&messages).expect("explicit new notes");
    let notes = &manifest["bounded_working_notes"];
    assert_eq!(notes["provided"], true);
    assert_eq!(notes["latest_note_turn"], 9);
    assert_eq!(notes["through_evidence_query"], 6);
    let retired = notes["retired_originals"]
        .as_array()
        .expect("retired notes");
    assert_eq!(retired.len(), 2);
    assert_eq!(retired[0]["original_turn"], 5);
    assert_eq!(retired[1]["original_turn"], 6);
    assert_eq!(notes["summary_semantics_verified"], false);
    assert_eq!(notes["execution_authority"], false);
    assert_eq!(notes["source_documents_consumed"], false);
    assert_eq!(notes["original_journal_retained"], true);
    assert_eq!(new.last(), old.last());
    assert!(
        new.iter().any(|m| m == &messages[20]),
        "latest explicit model notes and exact function call retained"
    );
    let old_bytes = serde_json::to_vec(&old).expect("old").len();
    let new_bytes = serde_json::to_vec(&new).expect("new").len();
    assert!(new_bytes + 1000 < old_bytes);
    println!(
        "window12_controlled_note_proposal old_bytes={old_bytes} notes_bytes={new_bytes} original_source_fixture=true real_provider_note_compliance=false latest_evidence_preserved=true"
    );
}
#[test]
fn window12_notes_reject_false_coverage_unknown_duplicate_and_overlong_shapes_without_loss() {
    let (base, _) = original();
    let valid = json!({"working_notes_profile":PROFILE,"through_evidence_query":6,"notes":"uncertain historical findings"});
    let mut variants = Vec::new();
    for through in [0, 5, 7, 48, 49] {
        let mut v = valid.clone();
        v["through_evidence_query"] = json!(through);
        variants.push(v.to_string());
    }
    for text in [
        String::new(),
        " ".to_owned(),
        "中".repeat(342),
        "bad\0note".to_owned(),
    ] {
        let mut v = valid.clone();
        v["notes"] = json!(text);
        variants.push(v.to_string());
    }
    let mut unknown = valid.clone();
    unknown["grant_permission"] = json!(true);
    variants.push(unknown.to_string());
    variants.push(format!("{{\"working_notes_profile\":\"{PROFILE}\",\"through_evidence_query\":6,\"notes\":\"a\",\"notes\":\"b\"}}"));
    for invalid in variants {
        let mut messages = base.clone();
        set_notes(&mut messages, 9, 6, "temporary");
        messages[20].content[0] = ContentPart::Text {
            text: invalid.clone(),
        };
        let (new, manifest) = evidence_notes_project(&messages).expect("unknown note fallback");
        assert_eq!(manifest["bounded_working_notes"]["provided"], false);
        assert!(
            new.iter()
                .flat_map(|m| &m.content)
                .any(|p| matches!(p,ContentPart::Text{text} if text==&invalid))
        );
        assert!(
            new.iter()
                .flat_map(|m| &m.content)
                .any(|p| p == &base[12].content[0]),
            "older reading note never silently lost"
        );
    }
    let mut escaped = base.clone();
    set_notes(&mut escaped, 9, 6, &"\"".repeat(1024));
    let (_, manifest) =
        evidence_notes_project(&escaped).expect("escaped JSON with bounded decoded UTF8");
    assert_eq!(manifest["bounded_working_notes"]["provided"], true);
    let mut boundary = base;
    set_notes(&mut boundary, 9, 6, &format!("{}a", "中".repeat(341)));
    let (_, manifest) = evidence_notes_project(&boundary).expect("exact UTF8 byte bound");
    assert_eq!(manifest["bounded_working_notes"]["provided"], true);
}
#[test]
fn window12_invalid_later_notes_do_not_expand_an_earlier_valid_summarys_scope() {
    let (mut messages, _) = original();
    set_notes(
        &mut messages,
        6,
        5,
        "Only the first historical slice has returned; no Reference was retrieved yet.",
    );
    set_notes(&mut messages, 9, 99, "future source claims are invalid");
    let (new, manifest) = evidence_notes_project(&messages).expect("earlier explicit boundary");
    let notes = &manifest["bounded_working_notes"];
    assert_eq!(notes["latest_note_turn"], 6);
    assert_eq!(notes["through_evidence_query"], 5);
    assert_eq!(
        notes["retired_originals"]
            .as_array()
            .expect("retired")
            .len(),
        1
    );
    assert!(
        new.iter().any(|m| m == &messages[20]),
        "invalid later note is preserved opaque"
    );
}
#[test]
fn window12_original_memory_health_is_separate_from_current_access_or_empty_history() {
    let (messages, _) = original();
    let (new, _) = evidence_notes_project(&messages).expect("current view");
    let available = memory_view(&new);
    assert_eq!(available["original_query_health"], "Available");
    assert_eq!(available["original_query_available"], true);
    assert_eq!(available["current_access_granted"], false);
    assert_eq!(available["current_observation"], false);
    assert_eq!(available["execution_authority"], false);
    // Explicit representation-only refusal variant, not an actual vendor or owner outcome.
    let mut expired = messages;
    let [ContentPart::ToolResult(result)] = expired[7].content.as_mut_slice() else {
        panic!("Memory")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("text")
    };
    let mut value: Value = serde_json::from_str(text).expect("source");
    value["learning_memory"]["receipt"]["health"] = json!("Expired");
    value["learning_memory"]["snapshot"] = Value::Null;
    *text = value.to_string();
    let (new, _) = evidence_notes_project(&expired).expect("explicit refusal");
    let view = memory_view(&new);
    assert_eq!(view["original_query_health"], "Expired");
    assert_eq!(view["original_query_available"], false);
    assert_eq!(view["current_access_granted"], false);
}
#[test]
fn window12_preserves_an_unsupported_unpaired_history_tail() {
    let (messages, _) = original();
    let mut malformed = messages[..2].to_vec();
    let tail = Message::user("Unpaired unknown source material must not disappear.");
    malformed.push(tail);
    let (view, manifest) = evidence_notes_project(&malformed).expect("conservative tail");
    assert_eq!(view, malformed);
    assert_eq!(manifest["bounded_working_notes"]["provided"], false);
}

#[test]
fn window12_unknown_read_outcome_does_not_authorize_retiring_its_model_text() {
    let (mut messages, _) = original();
    set_notes(
        &mut messages,
        9,
        6,
        "Only known original read outcomes are covered by this bounded note.",
    );
    let first_text = messages[12].content[0].clone();
    let [ContentPart::ToolResult(result)] = messages[13].content.as_mut_slice() else {
        panic!("first read")
    };
    let [ContentPart::Text { text }] = result.content.as_mut_slice() else {
        panic!("outcome")
    };
    let mut value: Value = serde_json::from_str(text).expect("source");
    value["evidence_projection"] = json!("unknown-future-read-format");
    *text = value.to_string();
    let (view, manifest) =
        evidence_notes_project(&messages).expect("unknown result remains opaque");
    let retired = manifest["bounded_working_notes"]["retired_originals"]
        .as_array()
        .expect("known note plan");
    assert_eq!(retired.len(), 1);
    assert_eq!(retired[0]["original_turn"], 6);
    assert!(
        view.iter()
            .flat_map(|m| &m.content)
            .any(|p| p == &first_text),
        "unknown original read text is retained"
    );
}
