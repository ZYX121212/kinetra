//! Complete original CP68 Worker records; these tests make no provider or motion calls.
use super::*;
use kinetra_core::{
    ClockDomain, PrincipalId, SessionId, TaskId, TaskIdentity, TaskLimits, Timestamp,
};
use std::time::Duration;
const ORIGINAL: &str = include_str!("learning_context_actual_passed.json");

fn evidence_selection(
    full: &Value,
    index: u8,
    offset: u32,
    maximum: u16,
) -> LearningEvidenceSelection {
    let bytes: [u8; 16] =
        serde_json::from_value(full["original_packet"]["id"].clone()).expect("context id");
    let context = kinetra_core::ContextId::new(u128::from_be_bytes(bytes)).expect("original id");
    let digest: [u8; 32] =
        serde_json::from_value(full["source_materials"][usize::from(index)]["sha256"].clone())
            .expect("original digest");
    LearningEvidenceSelection::new(context, index, digest, offset, maximum)
        .expect("bounded selection")
}

#[test]
fn decision_view_omits_documents_explicitly_and_legacy_complete_projection_stays_byte_exact() {
    let original = declaration(false);
    let legacy =
        learning_context_tool_feedback(ORIGINAL, &original).expect("old complete contract");
    // Independently captured from the preceding qualified binary, before refactoring.
    assert_eq!(legacy.len(), 21922);
    assert_eq!(
        kinetra_protocol::learning_content_digest(&legacy),
        "93913167739f1118a7d5cd97f7e9b90d1b9615b2ca2ea41e6e89e17ba6abfc5e"
    );
    let full: Value = serde_json::from_str(&legacy).expect("complete view");
    let decision =
        learning_context_decision_feedback(ORIGINAL, &original).expect("explicit decision view");
    let view: Value = serde_json::from_str(&decision).expect("decision JSON");
    assert_eq!(view["context_projection"], "learning-context-decision-v1");
    let original_wire: Value = serde_json::from_str(ORIGINAL).expect("original wire identity");
    assert_eq!(view["context_id"], original_wire["context_id"]);
    assert_eq!(view["source_documents_included"], false);
    assert!(view.get("source_materials").is_none());
    for name in [
        "original_packet",
        "source_manifest",
        "decision_view",
        "original_wire_sha256",
        "original_archive_sha256",
    ] {
        assert_eq!(view[name], full[name], "{name}");
    }
    for flag in [
        "execution_authority",
        "current_freshness_verified",
        "model_delivery_verified",
        "producer_authenticated",
        "physical_truth_authenticated",
        "memory_current_repository_verified",
    ] {
        assert_eq!(view[flag], false);
    }
    let refs = view["source_references"].as_array().expect("references");
    let materials = full["source_materials"]
        .as_array()
        .expect("original sources");
    assert_eq!(refs.len(), materials.len());
    for (index, (r, m)) in refs.iter().zip(materials).enumerate() {
        assert_eq!(r["source_index"], index);
        assert_eq!(r["sha256"], m["sha256"]);
        assert_eq!(
            r["bytes"],
            m["document_json"].as_str().expect("bytes").len()
        );
        assert_eq!(r["document_included"], false);
    }
    assert!(decision.len() + 4096 < legacy.len());
    println!(
        "learning_decision_projection original_complete_bytes={} decision_bytes={} sources={} complete_source_consumption=false model_dispatch=false query_reservation=false provider=false",
        legacy.len(),
        decision.len(),
        refs.len()
    );
}

#[test]
fn evidence_slices_reassemble_original_utf8_documents_and_keep_source_scope_time_and_version() {
    let original = declaration(false);
    let full = full_value(ORIGINAL, &original).expect("validated capture");
    for (index, material) in full["source_materials"]
        .as_array()
        .expect("sources")
        .iter()
        .enumerate()
    {
        let expected = material["document_json"].as_str().expect("original text");
        let mut recovered = String::new();
        let mut offset = 0;
        while recovered.len() < expected.len() {
            let selection = evidence_selection(
                &full,
                u8::try_from(index).expect("bounded source"),
                offset,
                257,
            );
            assert_eq!(selection.offset(), offset);
            assert_eq!(
                selection.source_index(),
                u8::try_from(index).expect("bounded source index")
            );
            assert_eq!(selection.maximum_bytes(), 257);
            let raw = learning_context_evidence_feedback(ORIGINAL, &original, selection)
                .expect("original slice");
            let result: Value = serde_json::from_str(&raw).expect("slice JSON");
            assert_eq!(result["source_sha256"], json!(selection.source_digest()));
            assert_eq!(
                result["context_id"],
                format!("{:032x}", selection.context().get())
            );
            assert_eq!(
                result["original_source_record"],
                full["original_packet"]["sources"][index]
            );
            assert_eq!(
                result["original_manifest_record"],
                full["source_manifest"]["sources"][index]
            );
            assert_eq!(result["original_wire_sha256"], full["original_wire_sha256"]);
            assert_eq!(result["source_bytes"], expected.len());
            assert_eq!(result["observation_refreshed"], false);
            assert_eq!(result["execution_authority"], false);
            let chunk = result["content_utf8"].as_str().expect("exact text");
            assert!(!chunk.is_empty() && chunk.len() <= 257);
            assert_eq!(
                chunk,
                &expected[recovered.len()..recovered.len() + chunk.len()]
            );
            recovered.push_str(chunk);
            offset = u32::try_from(result["next_offset"].as_u64().expect("offset"))
                .expect("bounded offset");
            assert_eq!(result["reaches_end"], recovered.len() == expected.len());
            assert_eq!(
                result["complete_document_included"],
                selection.offset() == 0 && recovered.len() == expected.len()
            );
        }
        assert_eq!(recovered, expected);
    }
}

#[test]
fn evidence_selection_refuses_foreign_context_digest_index_offsets_and_unsafe_windows() {
    let original = declaration(false);
    let full = full_value(ORIGINAL, &original).expect("capture");
    let selection = evidence_selection(&full, 0, 0, 32);
    for args in [
        (16, selection.source_digest(), 0, 32),
        (0, [0; 32], 0, 32),
        (0, selection.source_digest(), 0, 0),
        (0, selection.source_digest(), 0, 4097),
        (0, selection.source_digest(), u32::MAX, 32),
    ] {
        assert!(
            LearningEvidenceSelection::new(selection.context(), args.0, args.1, args.2, args.3)
                .is_err()
        );
    }
    let foreign = LearningEvidenceSelection::new(
        kinetra_core::ContextId::new(selection.context().get() + 1).expect("foreign id"),
        0,
        selection.source_digest(),
        0,
        32,
    )
    .expect("well-shaped");
    assert!(matches!(
        learning_context_evidence_feedback(ORIGINAL, &original, foreign),
        Err(LearningContextFeedbackError::Binding)
    ));
    let wrong = LearningEvidenceSelection::new(selection.context(), 0, [1; 32], 0, 32)
        .expect("well-shaped digest");
    assert!(matches!(
        learning_context_evidence_feedback(ORIGINAL, &original, wrong),
        Err(LearningContextFeedbackError::Binding)
    ));
    let missing_index = u8::try_from(full["source_materials"].as_array().expect("sources").len())
        .expect("bounded source count");
    let missing = LearningEvidenceSelection::new(
        selection.context(),
        missing_index,
        selection.source_digest(),
        0,
        32,
    )
    .expect("in-range type, absent in capture");
    assert!(matches!(
        learning_context_evidence_feedback(ORIGINAL, &original, missing),
        Err(LearningContextFeedbackError::Binding)
    ));
    let end = u32::try_from(
        full["source_materials"][0]["document_json"]
            .as_str()
            .expect("document")
            .len(),
    )
    .expect("bounded");
    let eof = evidence_selection(&full, 0, end, 32);
    assert!(learning_context_evidence_feedback(ORIGINAL, &original, eof).is_err());
    assert!(learning_context_evidence_feedback(ORIGINAL, &declaration(true), selection).is_err());
}

#[test]
fn evidence_utf8_boundaries_never_shift_start_or_return_healthy_empty_content() {
    // The retained capture is ASCII; exercise the same slicing primitive directly
    // with multibyte data rather than fabricate an authenticated source document.
    let text = "head汉🚀tail";
    assert!(decision::source_range(text, 5, 32).is_err());
    assert!(decision::source_range(text, 4, 1).is_err());
    assert!(decision::source_range(text, 15, 32).is_err());
    assert!(decision::source_range(text, 0, 0).is_err());
    assert!(decision::source_range(text, 0, 4097).is_err());
    assert_eq!(
        decision::source_range(text, 4, 3).expect("exact character"),
        4..7
    );
    assert_eq!(
        &text[decision::source_range(text, 4, 6).expect("end floor")],
        "汉"
    );
    assert_eq!(
        &text[decision::source_range(text, 7, 4).expect("four-byte character")],
        "🚀"
    );
    assert_eq!(
        &text[decision::source_range(text, 7, 32).expect("final bounded range")],
        "🚀tail"
    );
}

#[test]
fn decision_and_evidence_do_not_turn_unavailable_or_altered_sources_into_empty_success() {
    let original = declaration(false);
    let full = full_value(ORIGINAL, &original).expect("capture");
    let selection = evidence_selection(&full, 0, 0, 32);
    for (path, value) in [
        ("/health", json!("Expired")),
        ("/source_materials", json!([])),
        ("/source_materials/0/document_json", json!("altered")),
        ("/source_manifest/producer_authenticated", json!(true)),
        ("/execution_authority", json!(true)),
    ] {
        let mut wire: Value = serde_json::from_str(ORIGINAL).expect("wire");
        *wire.pointer_mut(path).expect("original field") = value;
        let raw = wire.to_string();
        assert!(learning_context_decision_feedback(&raw, &original).is_err());
        assert!(learning_context_evidence_feedback(&raw, &original, selection).is_err());
    }
    assert!(learning_context_decision_feedback(ORIGINAL, &declaration(true)).is_err());
}
fn declaration(foreign: bool) -> DanceTaskDeclaration {
    let bootstrap: Value =
        serde_json::from_str(include_str!("learning_context_actual_bootstrap.json"))
            .expect("independent original Worker bootstrap");
    let id = |key: &str| {
        u128::from_str_radix(bootstrap[key].as_str().expect("identity"), 16).expect("hex")
    };
    let clock = ClockDomain::simulation(id("clock_id")).expect("original clock");
    let identity = TaskIdentity::new(
        TaskId::from_u128(id("task_id") + u128::from(foreign)),
        SessionId::from_u128(id("session_id")),
        PrincipalId::from_u128(id("principal_id")),
        Timestamp::from_nanos(
            clock,
            bootstrap["declared_at_nanos"].as_u64().expect("time"),
        ),
        Timestamp::from_nanos(
            clock,
            bootstrap["deadline_nanos"].as_u64().expect("deadline"),
        ),
    )
    .expect("original independent task");
    let limits = TaskLimits::new(32, 2, 24, 48)
        .expect("original limits")
        .with_learning(3, 4, 3)
        .expect("original learning limits");
    DanceTaskDeclaration::new(identity, limits, Duration::from_secs(8), 3)
        .expect("original dance goal")
}
#[test]
fn original_worker_context_preserves_complete_sources_and_historical_observation() {
    let result = learning_context_tool_feedback(ORIGINAL, &declaration(false))
        .expect("complete actual Worker context");
    let projected = decode(result.as_bytes()).expect("projection");
    let wire = decode(ORIGINAL.as_bytes()).expect("original");
    assert_eq!(projected["source_materials"], wire["source_materials"]);
    assert_eq!(projected["source_manifest"], wire["source_manifest"]);
    let bytes = unhex(
        wire["context_archive_hex"]
            .as_str()
            .expect("original archive"),
    )
    .expect("hex");
    assert_eq!(
        projected["original_packet"],
        decode(&bytes[48..]).expect("original packet")
    );
    assert_eq!(
        projected["original_wire_sha256"],
        kinetra_protocol::learning_content_digest(ORIGINAL)
    );
    assert_eq!(projected["decision_view"]["phase"], "Execute");
    for key in [
        "execution_authority",
        "current_freshness_verified",
        "model_delivery_verified",
        "producer_authenticated",
        "physical_truth_authenticated",
        "memory_current_repository_verified",
    ] {
        assert_eq!(projected[key], false);
    }
    assert!(result.len() <= crate::MAX_CONTEXT_BYTES);
    assert!(learning_context_tool_feedback(ORIGINAL, &declaration(true)).is_err());
}
#[test]
fn source_substitution_scope_time_usage_and_authority_are_never_projected() {
    let original: Value = serde_json::from_str(ORIGINAL).expect("original");
    let substitutions = [
        ("/execution_authority", json!(true)),
        ("/result_delivered", json!(true)),
        ("/producer_authenticated", json!(true)),
        ("/current_freshness_verified", json!(true)),
        ("/memory_current_repository_verified", json!(true)),
        ("/physical_truth_authenticated", json!(true)),
        ("/historical_record", json!(false)),
        ("/source_contents_verified", json!(false)),
        ("/context_profile", json!("learning-context-v2")),
        ("/health", json!("Expired")),
        ("/clock_kind", json!("monotonic")),
        ("/task_id", json!("00000000000000000000000000000001")),
        ("/query_ordinal", json!(1)),
        ("/original_memory_queries", json!(1)),
        ("/completed_at_nanos", json!(0)),
        ("/deadline_nanos", json!(u64::MAX)),
        ("/status/task_completed", json!(true)),
        ("/status/candidates", json!(0)),
        ("/source_manifest/current_repository_verified", json!(true)),
        ("/source_manifest/sources/0/artifact/bytes", json!(1)),
        (
            "/source_manifest/sources/0/artifact/file",
            json!("../foreign"),
        ),
        (
            "/source_manifest/sources/0/cause",
            json!("00000000000000000000000000000001"),
        ),
        ("/source_materials/0/document_json", json!("{}")),
        ("/source_materials/0/encoding", json!("rounded-json")),
        ("/source_manifest/sources/5/children/0/sha256/0", json!(0)),
        ("/physical_children_cold_replayed", json!(0)),
    ];
    for (pointer, replacement) in substitutions {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).expect("original field") = replacement;
        assert!(
            learning_context_tool_feedback(&changed.to_string(), &declaration(false)).is_err(),
            "{pointer}"
        );
    }
    let mut unknown = original.clone();
    unknown["permit"] = json!("forged");
    assert!(learning_context_tool_feedback(&unknown.to_string(), &declaration(false)).is_err());
    let duplicate = ORIGINAL.replacen('{', "{\"execution_authority\":false,", 1);
    assert!(learning_context_tool_feedback(&duplicate, &declaration(false)).is_err());
}

#[test]
fn withdrawing_current_candidate_preserves_accepted_revision_history() {
    use kinetra_core::{LearningContextInput, LearningContextPhase};
    let mut wire = decode(ORIGINAL.as_bytes()).expect("original fixture");
    let bytes = unhex(wire["context_archive_hex"].as_str().expect("archive")).expect("hex");
    let (archive, _) = LearningContextArchive::decode_with_digest(&bytes).expect("original");
    let p = archive.packet();
    // Construct a domain-valid withdrawal variant; this is not a new actual Worker trace.
    let packet = LearningContextPacket::new(LearningContextInput {
        id: p.id(),
        original: p.original().clone(),
        phase: LearningContextPhase::Candidate,
        usage: p.usage(),
        device: p.observation().state().device_id(),
        map_frame: p.observation().state().pose().frame(),
        body_frame: p.observation().state().velocity().frame(),
        observation: p.observation().clone(),
        assembled_at: p.assembled_at(),
        current_candidate: None,
        memory: p.memory(),
        sources: p.sources(),
    })
    .expect("candidate withdrawn, original sources retained");
    let bytes = LearningContextArchive::new(packet)
        .encode()
        .expect("complete variant");
    let (_, digest) = LearningContextArchive::decode_with_digest(&bytes).expect("closed");
    wire["context_archive_hex"] = json!(hex(&bytes));
    wire["context_archive_sha256"] = json!(digest);
    wire["status"]["phase"] = json!("Candidate");
    let result = learning_context_tool_feedback(&wire.to_string(), &declaration(false))
        .expect("accepted history remains at revision two");
    let projected = decode(result.as_bytes()).expect("projection");
    assert_eq!(projected["decision_view"]["phase"], "Candidate");
    assert!(projected["original_packet"]["current"].is_null());
    wire["status"]["candidate_revision"] = json!(0);
    assert!(learning_context_tool_feedback(&wire.to_string(), &declaration(false)).is_err());
}

#[test]
fn prepared_memory_remains_history_after_original_repository_was_removed() {
    let binding = crate::LearningMemoryBinding::from_bootstrap(
        include_str!("learning_context_actual_memory_bootstrap.json"),
        kinetra_core::RobotId::new(77).expect("independent original robot"),
    )
    .expect("independent configured task");
    let raw = include_str!("learning_context_actual_memory.json");
    let result =
        learning_context_tool_feedback(raw, binding.original()).expect("historical receipt");
    let projected = decode(result.as_bytes()).expect("complete projection");
    assert_eq!(projected["decision_view"]["memory"], "PreparedHistory");
    assert_eq!(projected["memory_current_repository_verified"], false);
    let wire = decode(raw.as_bytes()).expect("original");
    assert_eq!(projected["source_materials"], wire["source_materials"]);
    assert_eq!(projected["original_packet"]["usage"][4], 1);
    let mut forged = wire;
    forged["memory_current_repository_verified"] = json!(true);
    assert!(learning_context_tool_feedback(&forged.to_string(), binding.original()).is_err());
}

#[test]
fn rejected_attempt_revision_and_candidate_credit_do_not_fabricate_an_accepted_candidate() {
    use kinetra_core::{LearningContextInput, LearningContextPhase};
    let mut wire = decode(ORIGINAL.as_bytes()).expect("original source fixture");
    let bytes = unhex(wire["context_archive_hex"].as_str().expect("archive")).expect("hex");
    let (archive, _) = LearningContextArchive::decode_with_digest(&bytes).expect("original packet");
    let p = archive.packet();
    let mut usage = p.usage();
    usage.candidates += 1;
    // Synthetic domain-valid variants: one additional credit can be consumed before
    // revision allocation, or by a body rejection after revision allocation.
    let packet = LearningContextPacket::new(LearningContextInput {
        id: p.id(),
        original: p.original().clone(),
        phase: LearningContextPhase::Candidate,
        usage,
        device: p.observation().state().device_id(),
        map_frame: p.observation().state().pose().frame(),
        body_frame: p.observation().state().velocity().frame(),
        observation: p.observation().clone(),
        assembled_at: p.assembled_at(),
        current_candidate: None,
        memory: p.memory(),
        sources: p.sources(),
    })
    .expect("rejected new attempt with accepted history retained");
    let bytes = LearningContextArchive::new(packet)
        .encode()
        .expect("complete archive");
    let (_, digest) = LearningContextArchive::decode_with_digest(&bytes).expect("canonical source");
    wire["context_archive_hex"] = json!(hex(&bytes));
    wire["context_archive_sha256"] = json!(digest);
    wire["status"]["phase"] = json!("Candidate");
    wire["status"]["candidates"] = json!(3);
    for revision in [2, 3] {
        wire["status"]["candidate_revision"] = json!(revision);
        let projected = learning_context_tool_feedback(&wire.to_string(), &declaration(false))
            .expect("separate allocated revision and original credit");
        let projected = decode(projected.as_bytes()).expect("projection");
        assert!(projected["original_packet"]["current"].is_null());
        assert_eq!(projected["original_packet"]["usage"][6], 3);
    }
    for revision in [0, 1, 4, u64::MAX] {
        wire["status"]["candidate_revision"] = json!(revision);
        assert!(learning_context_tool_feedback(&wire.to_string(), &declaration(false)).is_err());
    }
}
