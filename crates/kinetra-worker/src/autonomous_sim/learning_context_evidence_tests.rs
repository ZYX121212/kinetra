//! Actual owner admission, immutable bytes, cancellation and ledger boundary tests.
use super::*;
use std::{fs, path::PathBuf};
fn request(
    owner: &LearningOwner,
    context: ContextId,
    index: u8,
    offset: u32,
    maximum: u16,
) -> LearningEvidenceRequest {
    let path = PathBuf::from(owner.archive.directory()).join("original-task.json");
    LearningEvidenceRequest::new(
        context,
        index,
        super::super::archive::sources::whole_digest(&fs::read(path).expect("source"))
            .expect("digest"),
        offset,
        maximum,
    )
    .expect("selection")
}
fn capture(owner: &LearningOwner) -> Capture {
    Capture {
        id: ContextId::new(7).expect("id"),
        catalog: owner.archive.context_catalog(),
    }
}
fn wait(reader: &mut Reader, owner: &mut LearningOwner) -> Value {
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(result) = reader.poll(owner).expect("poll") {
            return result;
        }
        assert!(Instant::now() < until, "bounded actual completion");
        thread::yield_now();
    }
}
#[test]
fn actual_context_then_evidence_shares_ledger_and_reassembles_original_unicode_source() {
    let mut owner = LearningOwner::new().expect("owner");
    let reference_text = "汉字🚀 precision 0.09508203652002513".to_owned();
    owner
        .retain_reference(kinetra_protocol::FetchedLearningReference {
            source_url: "https://example.com/controlled-reference".into(),
            digest: kinetra_protocol::learning_content_digest(&reference_text),
            content: reference_text,
            fetched_at_unix_millis: 1,
            truncated: false,
        })
        .expect("controlled retained source");
    let memory = super::super::super::memory::Reader::bind(None, &owner).expect("disabled");
    let mut context = super::super::Reader::new().expect("reader");
    assert!(
        context
            .begin(&mut owner, &memory)
            .expect("admission")
            .is_none()
    );
    let until = Instant::now() + Duration::from_secs(2);
    let wire = loop {
        if let Some(value) = context.poll(&mut owner).expect("poll") {
            break value;
        }
        assert!(Instant::now() < until);
        thread::yield_now();
    };
    assert_eq!(wire["health"], "Prepared");
    let context_id = context.capture.as_ref().expect("original capture").id;
    let original = fs::read(PathBuf::from(owner.archive.directory()).join("reference.json"))
        .expect("original");
    let digest = super::super::archive::sources::whole_digest(&original).expect("digest");
    let mut offset = 0;
    let mut assembled = Vec::new();
    let mut count = 1;
    while offset < original.len() {
        let selection = LearningEvidenceRequest::new(
            context_id,
            1,
            digest,
            u32::try_from(offset).expect("offset"),
            7,
        )
        .expect("window");
        assert!(
            context
                .begin_evidence(&mut owner, &memory, selection)
                .expect("paid selection")
                .is_none()
        );
        let until = Instant::now() + Duration::from_secs(2);
        let result = loop {
            if let Some(value) = context.poll(&mut owner).expect("poll") {
                break value;
            }
            assert!(Instant::now() < until);
            thread::yield_now();
        };
        count += 1;
        assert_eq!(result["health"], "Prepared");
        assert_eq!(result["query_ordinal"], count);
        assert_eq!(result["result_delivered"], false);
        assert_eq!(result["observation_refreshed"], false);
        assert_eq!(result["source_pins_checked"], true);
        assert_eq!(result["execution_authority"], false);
        let evidence = &result["evidence"];
        assert_eq!(evidence["source_sha256"], json!(digest));
        assert_eq!(
            evidence["original_record"]["recorded_at_nanos"],
            owner.at.as_nanos()
        );
        assert_eq!(evidence["original_record"]["version"], 1);
        assembled.extend_from_slice(
            evidence["content_utf8"]
                .as_str()
                .expect("exact UTF-8")
                .as_bytes(),
        );
        offset = usize::try_from(evidence["next_offset"].as_u64().expect("next")).expect("bounded");
    }
    assert_eq!(assembled, original);
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), count);
    assert_eq!(owner.budget.used(TaskWorkKind::MotionAttempt), 0);
    fs::remove_dir_all(owner.archive.directory()).expect("cleanup");
}
#[test]
fn evidence_binding_refusal_is_paid_without_io_and_cannot_reset_other_query_usage() {
    let mut owner = LearningOwner::new().expect("owner");
    let original = capture(&owner);
    let mut reader = Reader::new(None).expect("reader");
    let response = reader
        .begin(&mut owner, None, request_for(&original, 0))
        .expect("paid refusal")
        .expect("reply");
    assert_eq!(response["health"], "Binding");
    assert_eq!(response["query_ordinal"], 1);
    assert!(!reader.busy);
    let wrong =
        LearningEvidenceRequest::new(ContextId::new(8).expect("other id"), 0, [1; 32], 0, 128)
            .expect("valid foreign request");
    assert_eq!(
        reader
            .begin(&mut owner, Some(&original), wrong)
            .expect("binding")
            .expect("reply")["health"],
        "Binding"
    );
    for _ in 2..48 {
        owner
            .budget
            .reserve(TaskWorkKind::StateQuery, owner.at)
            .expect("other task reads");
    }
    assert!(
        reader
            .begin(&mut owner, Some(&original), request_for(&original, 0))
            .is_err()
    );
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 48);
    assert!(!reader.busy);
    fs::remove_dir_all(owner.archive.directory()).expect("cleanup");
}
fn request_for(capture: &Capture, offset: u32) -> LearningEvidenceRequest {
    LearningEvidenceRequest::new(capture.id, 0, [1; 32], offset, 128)
        .expect("syntactically valid selection")
}
#[test]
fn parked_evidence_expiry_retains_credit_and_stop_never_joins_ordinary_io() {
    let mut owner = LearningOwner::new().expect("owner");
    let original = capture(&owner);
    let (started_tx, started) = mpsc::sync_channel(1);
    let (release, release_rx) = mpsc::sync_channel(1);
    let mut reader = Reader::spawn(move |job| {
        started_tx.send(()).expect("started");
        release_rx.recv().expect("release");
        job.original.evidence(&job.current, &job.request, job.until)
    })
    .expect("held IO");
    let selection = request(&owner, original.id, 0, 0, 128);
    reader
        .begin(&mut owner, Some(&original), selection.clone())
        .expect("admission");
    started
        .recv_timeout(Duration::from_secs(2))
        .expect("confirmed live job");
    owner.at = reader.pending.as_ref().expect("original deadline").until;
    let expired = reader.poll(&mut owner).expect("expiry").expect("receipt");
    assert_eq!(expired["health"], "Expired");
    assert!(expired["evidence"].is_null());
    assert!(reader.busy);
    assert_eq!(
        reader
            .begin(&mut owner, Some(&original), selection.clone())
            .expect("paid capacity")
            .expect("reply")["health"],
        "Capacity"
    );
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 2);
    release.send(()).expect("finish expired job");
    let until = Instant::now() + Duration::from_secs(2);
    while reader.busy {
        reader.poll(&mut owner).expect("drain");
        assert!(Instant::now() < until);
        thread::yield_now();
    }
    reader
        .begin(&mut owner, Some(&original), selection)
        .expect("second live job");
    started
        .recv_timeout(Duration::from_secs(2))
        .expect("parked again");
    assert!(reader.pending());
    assert!(reader.busy);
    // Actual stop acknowledgement precedes releasing the IO worker.
    let mut memory = super::super::super::memory::Reader::bind(None, &owner).expect("disabled");
    let mut context = super::super::Reader::new().expect("context");
    context.evidence = Some(reader);
    let mut acknowledged = false;
    super::super::super::stop_all(&mut owner, &mut memory, &mut context, |value| {
        assert_eq!(value["stationary"], true);
        acknowledged = true;
        Ok(())
    })
    .expect("stop independent of IO");
    assert!(acknowledged);
    assert!(context.evidence.as_ref().expect("reader").busy);
    let cancelled: Value = serde_json::from_slice(
        &fs::read(PathBuf::from(owner.archive.directory()).join("context-read-3-cancelled.json"))
            .expect("original cancellation record"),
    )
    .expect("record");
    assert_eq!(cancelled["health"], "Cancelled");
    assert_eq!(cancelled["query_ordinal"], 3);
    assert!(cancelled["evidence"].is_null());
    release.send(()).expect("release after stop");
    fs::remove_dir_all(owner.archive.directory()).expect("cleanup");
}
#[test]
fn evidence_reads_reject_changed_source_foreign_owner_and_wrong_digest_without_content() {
    let mut owner = LearningOwner::new().expect("owner");
    let original = capture(&owner);
    let selection = request(&owner, original.id, 0, 0, 128);
    let mut reader = Reader::new(None).expect("reader");
    reader
        .begin(&mut owner, Some(&original), request_for(&original, 0))
        .expect("admit wrong digest");
    let refused = wait(&mut reader, &mut owner);
    assert_eq!(refused["health"], "SourceUnavailable");
    assert!(refused["evidence"].is_null());
    let other = LearningOwner::new().expect("foreign owner");
    assert!(
        original
            .catalog
            .evidence(
                &other.archive.context_catalog(),
                &selection,
                Instant::now() + Duration::from_secs(2)
            )
            .is_err()
    );
    let path = PathBuf::from(owner.archive.directory()).join("original-task.json");
    let original_bytes = fs::read(&path).expect("original");
    fs::write(&path, b"{}").expect("tamper");
    reader
        .begin(&mut owner, Some(&original), selection.clone())
        .expect("admission");
    assert_eq!(wait(&mut reader, &mut owner)["health"], "SourceUnavailable");
    fs::write(&path, original_bytes).expect("restore");
    let end = fs::metadata(&path).expect("length").len();
    let eof = LearningEvidenceRequest::new(
        original.id,
        0,
        selection.source_sha256(),
        u32::try_from(end).expect("offset"),
        128,
    )
    .expect("syntax");
    reader
        .begin(&mut owner, Some(&original), eof)
        .expect("paid EOF");
    assert_eq!(wait(&mut reader, &mut owner)["health"], "SourceUnavailable");
    fs::remove_dir_all(owner.archive.directory()).expect("cleanup");
    fs::remove_dir_all(other.archive.directory()).expect("cleanup foreign");
}
#[test]
fn historical_memory_document_is_not_authorized_by_an_old_fixed_copy() {
    let mut owner = LearningOwner::new().expect("owner");
    owner.archive.memory_record(1,"completed",&json!({"completed_at_nanos":owner.at.as_nanos(),"private_historical_data":"controlled historical fixture, no current access proof"})).expect("historical fixture");
    let digest = super::super::archive::sources::whole_digest(
        &fs::read(PathBuf::from(owner.archive.directory()).join("memory-read-1-completed.json"))
            .expect("original fixture"),
    )
    .expect("digest");
    let original = capture(&owner);
    let mut reader = Reader::new(None).expect("reader");
    let selection =
        LearningEvidenceRequest::new(original.id, 1, digest, 0, 4096).expect("selection");
    reader
        .begin(&mut owner, Some(&original), selection)
        .expect("charged admission");
    let result = wait(&mut reader, &mut owner);
    assert_eq!(result["health"], "SourceUnavailable");
    assert!(result["evidence"].is_null());
    assert_eq!(result["memory_current_repository_verified"], false);
    assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 1);
    fs::remove_dir_all(owner.archive.directory()).expect("cleanup");
}

#[test]
fn evidence_never_returns_partial_utf8_or_reads_through_revoked_file_metadata() {
    use std::os::unix::fs::PermissionsExt;
    let mut owner = LearningOwner::new().expect("owner");
    let content = "汉🚀 original controlled source".to_owned();
    owner
        .retain_reference(kinetra_protocol::FetchedLearningReference {
            source_url: "https://example.com/boundary-fixture".into(),
            digest: kinetra_protocol::learning_content_digest(&content),
            content,
            fetched_at_unix_millis: 1,
            truncated: false,
        })
        .expect("controlled reference");
    let directory = PathBuf::from(owner.archive.directory());
    let path = directory.join("reference.json");
    let bytes = fs::read(&path).expect("original source");
    let text = std::str::from_utf8(&bytes).expect("UTF-8");
    let digest = super::super::archive::sources::whole_digest(&bytes).expect("digest");
    let original = capture(&owner);
    let offset = u32::try_from(text.find('汉').expect("actual Unicode")).expect("offset");
    let check = |selection: &LearningEvidenceRequest| {
        original.catalog.evidence(
            &owner.archive.context_catalog(),
            selection,
            Instant::now() + Duration::from_secs(2),
        )
    };
    for (index, start, maximum) in [(1, offset, 1), (1, offset + 1, 4096), (15, 0, 4096)] {
        let selection = LearningEvidenceRequest::new(original.id, index, digest, start, maximum)
            .expect("syntax");
        assert!(
            check(&selection).is_err(),
            "invalid content must not become a healthy empty"
        );
    }
    let selection =
        LearningEvidenceRequest::new(original.id, 1, digest, offset, 7).expect("valid exact slice");
    assert_eq!(
        check(&selection).expect("both Unicode codepoints")["content_utf8"],
        "汉🚀"
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644))
        .expect("revoke private source mode");
    assert!(check(&selection).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("restore fixture");
    let extra = directory.join("extra-link");
    fs::hard_link(&path, &extra).expect("second link");
    assert!(check(&selection).is_err());
    fs::remove_file(extra).expect("restore single link");
    fs::remove_file(&path).expect("source removed");
    assert!(check(&selection).is_err());
    fs::remove_dir_all(directory).expect("cleanup");
}
