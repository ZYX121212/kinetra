use super::*;
fn document(text: &str) -> ResearchDocument {
    ResearchDocument::from_response(
        "movement in:readme",
        "https://api.github.com/repos/owner/repo/readme".into(),
        42,
        text.as_bytes().to_vec(),
    )
    .expect("controlled document")
}
#[test]
fn complete_document_is_bounded_separate_from_legacy_reference_and_excludes_body_from_metadata_debug()
 {
    let text = "body-only-marker ".repeat(3000);
    let doc = document(&text);
    let metadata = serde_json::to_value(doc.metadata()).expect("metadata");
    assert!(doc.metadata().document_bytes() > 4096);
    assert_eq!(
        doc.metadata().content_sha256(),
        kinetra_protocol::learning_content_digest(&text)
    );
    assert!(metadata.get("content").is_none() && metadata.get("text").is_none());
    assert!(!metadata.to_string().contains("body-only-marker"));
    assert!(!format!("{doc:?}").contains("body-only-marker"));
    assert_eq!(metadata["retention"], "Complete");
    assert_eq!(metadata["task_binding"], "CallerMustBind");
    assert_eq!(metadata["execution_authority"], "None");
    let legacy = kinetra_protocol::FetchedLearningReference {
        source_url: doc.metadata().source_url().into(),
        content: text,
        fetched_at_unix_millis: 42,
        truncated: false,
        digest: doc.metadata().content_sha256().into(),
    };
    assert!(legacy.validate().is_err());
    assert!(
        document(&"x".repeat(MAX_RESEARCH_DOCUMENT_BYTES))
            .metadata()
            .document_bytes()
            == MAX_RESEARCH_DOCUMENT_BYTES
    );
}
#[test]
fn utf8_slices_reconstruct_whole_large_document_exactly_without_exceeding_window() {
    let text = "é舞🙂".repeat(7000);
    let doc = document(&text);
    let handle = doc.metadata().handle().clone();
    let mut offset = 0;
    let mut restored = String::new();
    let mut count = 0;
    loop {
        let slice = doc
            .read_slice(&handle, offset, 512)
            .expect("exact byte window");
        assert!(slice.content_utf8().len() <= 512);
        assert_eq!(slice.content_utf8(), &text[offset..slice.next_offset()]);
        let meta = serde_json::to_value(&slice).expect("slice");
        assert_eq!(meta["document_handle"], handle.as_str());
        assert_eq!(meta["content_sha256"], doc.metadata().content_sha256());
        assert_eq!(meta["returned_bytes"], slice.content_utf8().len());
        restored.push_str(slice.content_utf8());
        count += 1;
        offset = slice.next_offset();
        if slice.reaches_end() {
            break;
        }
    }
    assert!(count > 100);
    assert_eq!(restored, text);
    let eof = doc.read_slice(&handle, offset, 512).expect("explicit EOF");
    assert!(eof.reaches_end() && eof.content_utf8().is_empty());
    assert_eq!(eof.next_offset(), offset);
}
#[test]
fn document_identity_refuses_foreign_provenance_and_invalid_windows_without_progress_or_lease() {
    let doc = document("é舞🙂 data");
    let h = doc.metadata().handle();
    let other = ResearchDocument::from_response(
        "other query",
        "https://api.github.com/repos/owner/repo/readme".into(),
        42,
        "é舞🙂 data".as_bytes().to_vec(),
    )
    .expect("other provenance");
    assert_ne!(h, other.metadata().handle());
    assert_eq!(
        doc.read_slice(other.metadata().handle(), 0, 512)
            .expect_err("foreign"),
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
            doc.read_slice(h, offset, size)
                .expect_err("invalid selection"),
            ResearchDocumentError::InvalidWindow
        );
    }
    assert_eq!(
        doc.read_slice(h, 0, 4).expect("boundary").content_utf8(),
        "é"
    );
    let before = serde_json::to_value(doc.metadata()).expect("before");
    doc.read_slice(h, 0, 512).expect("local read");
    assert_eq!(serde_json::to_value(doc.metadata()).expect("after"), before);
}
#[test]
fn document_construction_rejects_oversize_non_utf8_empty_and_foreign_sources_without_excerpt_fallback()
 {
    let url = "https://api.github.com/repos/owner/repo/readme";
    for (bytes, error) in [
        (vec![b'x'; 65537], ResearchDocumentError::Capacity),
        (vec![0xff], ResearchDocumentError::InvalidUtf8),
        (b" \n".to_vec(), ResearchDocumentError::Empty),
    ] {
        assert_eq!(
            ResearchDocument::from_response("topic", url.into(), 42, bytes)
                .expect_err("source rejected"),
            error
        );
    }
    for bad in [
        "https://localhost/repos/owner/repo/readme",
        "https://api.github.com.evil/repos/owner/repo/readme",
        "https://api.github.com/repos/owner/../readme",
        "https://api.github.com/repos/owner/a%2fb/readme",
    ] {
        assert_eq!(
            ResearchDocument::from_response("topic", bad.into(), 42, b"text".to_vec())
                .expect_err("provenance"),
            ResearchDocumentError::Provenance
        );
    }
    assert!(ResearchDocument::from_response("", url.into(), 42, b"text".to_vec()).is_err());
    assert!(ResearchDocument::from_response("topic", url.into(), 0, b"text".to_vec()).is_err());
}
#[test]
fn complete_archive_restore_rechecks_exact_body_identity_and_never_renews_metadata_or_authority() {
    let original = document("Historical body\n");
    let metadata = serde_json::to_string(original.metadata()).expect("original metadata");
    let bytes = b"Historical body\n".to_vec();
    let restored =
        ResearchDocument::restore_complete(&metadata, bytes.clone()).expect("cold complete source");
    assert_eq!(
        serde_json::to_value(restored.metadata()).expect("restored"),
        serde_json::to_value(original.metadata()).expect("original")
    );
    assert_eq!(restored.metadata().fetched_at_unix_millis(), 42);
    assert!(ResearchDocument::restore_complete(&metadata, b"changed".to_vec()).is_err());
    for key in [
        "handle",
        "content_sha256",
        "execution_authority",
        "task_binding",
        "unexpected",
    ] {
        let mut v = serde_json::to_value(original.metadata()).expect("metadata");
        v[key] = serde_json::json!("changed");
        assert!(ResearchDocument::restore_complete(&v.to_string(), bytes.clone()).is_err());
    }
    assert!(ResearchDocument::restore_complete(&"x".repeat(4097), bytes).is_err());
}

#[test]
fn complete_small_fetch_becomes_unactivated_review_owner_without_time_or_content_change() {
    let reference = kinetra_protocol::FetchedLearningReference {
        source_url: "https://api.github.com/repos/owner/repo/readme".into(),
        content: "# topic\nA complete small source.".into(),
        fetched_at_unix_millis: 42,
        truncated: false,
        digest: kinetra_protocol::learning_content_digest("# topic\nA complete small source."),
    };
    let owned = ResearchDocument::from_complete_reference("original query", &reference)
        .expect("small complete source");
    assert_eq!(owned.metadata().document_bytes(), reference.content.len());
    assert_eq!(owned.metadata().content_sha256(), reference.digest);
    assert_eq!(owned.metadata().fetched_at_unix_millis(), 42);
    assert_eq!(owned.metadata().query(), "original query");
    assert_eq!(
        owned
            .read_slice(owned.metadata().handle(), 0, 512)
            .expect("whole small preview")
            .content_utf8(),
        reference.content
    );
    let mut prefix = reference.clone();
    prefix.truncated = true;
    assert!(ResearchDocument::from_complete_reference("original query", &prefix).is_err());
    let mut altered = reference;
    altered.content.push('!');
    assert!(ResearchDocument::from_complete_reference("original query", &altered).is_err());
}
