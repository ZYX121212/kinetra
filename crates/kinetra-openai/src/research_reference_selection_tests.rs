use super::*;
use serde_json::{Value, json};

fn document(query: &str, text: &str) -> ResearchDocument {
    ResearchDocument::from_response(
        query,
        "https://api.github.com/repos/owner/repo/readme".into(),
        42,
        text.as_bytes().to_vec(),
    )
    .expect("controlled complete document")
}

#[test]
fn interior_excerpt_keeps_complete_source_identity_and_exact_utf8_range() {
    let text = format!(
        "{}舞🙂 turn then pause{}",
        "a".repeat(6000),
        "z".repeat(6000)
    );
    let source = document("movement in:readme", &text);
    let selected = source
        .select_reference_excerpt(source.metadata().handle(), 6000, 4096)
        .expect("interior excerpt");
    let wire = serde_json::to_value(&selected).expect("selection");
    assert_eq!(wire["version"], 1);
    assert_eq!(wire["excerpt"]["offset"], 6000);
    assert_eq!(wire["excerpt"]["returned_bytes"], 4096);
    assert_eq!(wire["excerpt"]["next_offset"], 10096);
    assert_eq!(wire["excerpt"]["reaches_end"], false);
    assert_eq!(selected.excerpt().content_utf8(), &text[6000..10096]);
    assert_eq!(selected.source().document_bytes(), text.len());
    assert_eq!(selected.source().fetched_at_unix_millis(), 42);
    assert_eq!(
        selected.source().content_sha256(),
        kinetra_protocol::learning_content_digest(&text)
    );
    assert_eq!(wire["source"]["task_binding"], "CallerMustBind");
    assert_eq!(wire["source"]["execution_authority"], "None");
    assert!(wire.get("reference_retained").is_none());
    assert!(wire.get("reference_id").is_none());
    let identity = json!({"version":1,"source":wire["source"],"excerpt":wire["excerpt"]});
    assert_eq!(
        selected.selection_id(),
        kinetra_protocol::learning_content_digest(&identity.to_string())
    );
    assert_ne!(selected.selection_id(), selected.source().content_sha256());
    assert_ne!(
        selected.selection_id(),
        kinetra_protocol::learning_content_digest(selected.excerpt().content_utf8())
    );
}

#[test]
fn cold_restore_requires_complete_original_source_and_exact_selection() {
    let text = "é舞🙂 turn pause\n".repeat(700);
    let source = document("dance in:readme", &text);
    let selected = source
        .select_reference_excerpt(source.metadata().handle(), 2, 512)
        .expect("explicit selection with UTF-8 end rounding");
    let encoded = serde_json::to_string_pretty(&selected).expect("archived selection");
    let metadata = serde_json::to_string(source.metadata()).expect("source pin");
    let cold = ResearchDocument::restore_complete(&metadata, text.as_bytes().to_vec())
        .expect("independent full source restore");
    let reopened = cold
        .restore_reference_selection(&encoded)
        .expect("selection restore");
    assert_eq!(reopened.selection_id(), selected.selection_id());
    assert_eq!(
        reopened.excerpt().content_utf8(),
        selected.excerpt().content_utf8()
    );
    let same_bytes_other_query = document("foreign research query", &text);
    assert!(
        same_bytes_other_query
            .restore_reference_selection(&encoded)
            .is_err()
    );
    let changed = document("dance in:readme", &format!("{text}changed outside excerpt"));
    assert!(changed.restore_reference_selection(&encoded).is_err());
}

#[test]
fn changed_fields_duplicates_and_unknown_fields_cannot_be_restored() {
    let source = document("dance", &"turn then pause\n".repeat(600));
    let selected = source
        .select_reference_excerpt(source.metadata().handle(), 5, 512)
        .expect("excerpt");
    let original = serde_json::to_value(&selected).expect("wire");
    for (path, replacement) in [
        (vec!["version"], json!(2)),
        (vec!["selection_id"], json!("0".repeat(64))),
        (vec!["unexpected"], json!(true)),
        (vec!["source", "fetched_at_unix_millis"], json!(43)),
        (vec!["source", "content_sha256"], json!("0".repeat(64))),
        (vec!["source", "task_binding"], json!("Bound")),
        (vec!["source", "execution_authority"], json!("Granted")),
        (vec!["excerpt", "offset"], json!(6)),
        (vec!["excerpt", "next_offset"], json!(518)),
        (vec!["excerpt", "returned_bytes"], json!(511)),
        (vec!["excerpt", "document_bytes"], json!(512)),
        (vec!["excerpt", "reaches_end"], json!(true)),
        (vec!["excerpt", "content_utf8"], json!("invented excerpt")),
        (vec!["excerpt", "content_sha256"], json!("0".repeat(64))),
        (vec!["excerpt", "unexpected"], json!(false)),
    ] {
        let mut wire = original.clone();
        let mut target = &mut wire;
        for key in &path[..path.len() - 1] {
            target = &mut target[*key];
        }
        target[path[path.len() - 1]] = replacement;
        assert!(
            source
                .restore_reference_selection(&wire.to_string())
                .is_err(),
            "{path:?}"
        );
    }
    let encoded = original.to_string();
    let duplicate = format!("{{\"version\":1,{}", &encoded[1..]);
    assert!(source.restore_reference_selection(&duplicate).is_err());
    let duplicate_nested = encoded.replacen("\"offset\":5", "\"offset\":5,\"offset\":5", 1);
    assert_ne!(duplicate_nested, encoded);
    assert!(
        source
            .restore_reference_selection(&duplicate_nested)
            .is_err()
    );
    assert!(
        source
            .restore_reference_selection(&"x".repeat(32769))
            .is_err()
    );
    assert!(source.restore_reference_selection("null").is_err());
    assert_eq!(original.get("permit"), None::<&Value>);
}

#[test]
fn explicit_selection_refuses_empty_invalid_foreign_and_over_limit_windows() {
    let text = "é舞🙂 data";
    let source = document("dance", text);
    let other = document("different query", text);
    assert_eq!(
        source
            .select_reference_excerpt(other.metadata().handle(), 0, 512)
            .expect_err("foreign handle"),
        ResearchDocumentError::HandleMismatch
    );
    for (offset, size) in [
        (0, 0),
        (0, 4097),
        (1, 512),
        (0, 1),
        (usize::MAX, 512),
        (0, usize::MAX),
    ] {
        assert_eq!(
            source
                .select_reference_excerpt(source.metadata().handle(), offset, size)
                .expect_err("invalid window"),
            ResearchDocumentError::InvalidWindow
        );
    }
    assert_eq!(
        source
            .select_reference_excerpt(source.metadata().handle(), text.len(), 512)
            .expect_err("EOF is not a reference"),
        ResearchDocumentError::Empty
    );
    let whitespace = document("dance", " \n\t actual movement text");
    assert_eq!(
        whitespace
            .select_reference_excerpt(whitespace.metadata().handle(), 0, 4)
            .expect_err("whitespace"),
        ResearchDocumentError::Empty
    );
    let end = source
        .select_reference_excerpt(source.metadata().handle(), 2, 4096)
        .expect("end slice");
    assert!(end.excerpt().reaches_end());
    assert_eq!(end.excerpt().content_utf8(), &text[2..]);
}
