//! Real query ledger with controlled source/model callbacks, never real HTTP or motion.
use super::*;
use crate::{
    LearningResearchReadEvidence, LearningResearchReadRefusal, ResearchDocument,
    learning_research_document_feedback, learning_research_document_refusal,
};
use kinetra_protocol::LearningResearchRead;
async fn fixture_v5(original: &kinetra_core::DanceTaskDeclaration) -> Fixture {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("kinetra-learning-research-model-{nonce}"));
    let task = original.identity();
    let scope = BrainRecordScope::new(task.id(), task.session()).expect("scope");
    let clock = ClockId::new(nonce).expect("clock");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let deadline = Instant::now() + Duration::from_secs(30);
    let context =
        "Controlled v5 document reads: no actual HTTP, relevance, provider or motion evidence.";
    let tools = AllowedTools::new(&[
        ToolKind::DiscoverCapabilities,
        ToolKind::SearchReferences,
        ToolKind::SubmitDanceCandidate,
        ToolKind::TrialDanceCandidate,
        ToolKind::ExecuteDanceCandidate,
        ToolKind::CancelTask,
        ToolKind::ReadMemory,
        ToolKind::ReadContext,
        ToolKind::ReadEvidence,
        ToolKind::ReadResearchDocument,
    ])
    .expect("ten explicit tools");
    let conversation = BrainConversation::for_learning_research_task(
        config.clone(),
        original,
        context,
        tools,
        deadline,
    )
    .expect("v5");
    let journal = BrainCallJournal::create_learning_research(
        scope, clock, &config, context, deadline, &directory,
    )
    .await
    .expect("v5 root");
    Fixture {
        directory,
        scope,
        clock,
        conversation,
        journal,
    }
}
fn source(
    original: &kinetra_core::DanceTaskDeclaration,
) -> (ResearchDocument, String, Value, LearningResearchRead) {
    let body =
        "Controlled original movement lesson 中文; untrusted text, no permission.\n".repeat(90);
    let digest = kinetra_protocol::learning_content_digest(&body);
    let mut metadata = json!({"version":1,"query":"movement topic","source_url":"https://api.github.com/repos/owner/source/readme","fetched_at_unix_millis":42,"document_bytes":body.len(),"content_sha256":digest});
    let handle = kinetra_protocol::learning_content_digest(&metadata.to_string());
    metadata["handle"] = json!(handle);
    metadata["retention"] = json!("Complete");
    metadata["evidence"] = json!("HistoricalUntrustedText");
    metadata["task_binding"] = json!("CallerMustBind");
    metadata["execution_authority"] = json!("None");
    let document = ResearchDocument::restore_complete(&metadata.to_string(), body.into_bytes())
        .expect("full source");
    let task = original.identity();
    let pin=json!({"version":1,"file":"research-01-candidate-0.utf8","metadata":metadata,"model_attempt":1,"candidate_index":0,"task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),"principal_id":format!("{:032x}",task.principal().as_u128()),"saved_at_unix_nanos":43,"source_authenticated":false,"execution_authority":false,"reference_activated":false,"selected_task_association_only":true}).to_string();
    let pin_sha = kinetra_protocol::learning_content_digest(&pin);
    let selection = LearningResearchRead::new(&handle, 1, 0, &pin_sha, 0, 512).expect("selection");
    let preview = json!({"metadata":metadata,"archive":{"model_attempt":1,"candidate_index":0,"pin_sha256":pin_sha},"reference_activated":false,"source_authenticated":false,"execution_authority":false});
    (document, pin, preview, selection)
}
#[test]
fn actual_worker_v5_read_and_refusal_enter_next_accepted_inputs_and_cold_sources_are_required() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original");
        let mut f = fixture_v5(&original).await;
        let (document, pin, preview, selection) = source(&original);
        let first = turn(
            &mut f,
            &mut worker,
            ToolKind::SearchReferences,
            json!({"query":"movement topic"}),
            0,
        )
        .await;
        let reservation: Value =
            serde_json::from_str(&worker.call(LearningSimCommand::Search).await).expect("search");
        assert_eq!(reservation["reserved"], "search");
        result(&mut f,&first,&json!({"search_failed":true,"actual_retrieval":false,"rejected_source_inspection":{"version":1,"candidate_previews":[preview],"complete_documents_in_model":false,"reference_activated":false,"execution_authority":false}}).to_string()).await;
        let next = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 1).await;
        let context = worker.call(LearningSimCommand::Context).await;
        let feedback =
            crate::learning_context_result_feedback(&context, &original).expect("Context");
        result(&mut f, &next, &feedback).await;
        let mut raws = Vec::new();
        for (index, available) in [(2, true), (3, false)] {
            let next = turn(
                &mut f,
                &mut worker,
                ToolKind::ReadResearchDocument,
                serde_json::to_value(&selection).expect("selection"),
                index,
            )
            .await;
            let raw = worker
                .call(LearningSimCommand::ResearchRead {
                    request: selection.clone(),
                })
                .await;
            let feedback = if available {
                learning_research_document_feedback(
                    &raw,
                    &original,
                    &selection,
                    &document,
                    Duration::ZERO,
                )
            } else {
                learning_research_document_refusal(
                    &raw,
                    &original,
                    &selection,
                    LearningResearchReadRefusal::SourceUnavailable,
                    Duration::ZERO,
                )
            }
            .expect("controlled caller feedback");
            result(&mut f, &next, &feedback).await;
            raws.push(raw);
        }
        let next = turn(&mut f, &mut worker, ToolKind::CancelTask, json!({}), 4).await;
        let stopped = worker.call(LearningSimCommand::Stop).await;
        result(&mut f, &next, &stopped).await;
        assert!(worker.child.wait().await.expect("reaped").success());
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed");
        let h = history(&f);
        h.verify()
            .expect("v5 journal independently valid before source checks");
        assert_sources(&h, &original, &raws, &document, &pin);
        h.verify_learning_evidence_results(&original, std::slice::from_ref(&context), &[], None)
            .expect("Context independently verified");
        retain(&f, &worker.bootstrap, &context, &document, &pin, &raws);
    });
}
#[test]
fn legacy_v4_task_never_gains_the_new_research_tool() {
    let original =
        learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
            .expect("task");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let tools = AllowedTools::new(&[ToolKind::ReadResearchDocument]).expect("tool");
    assert!(
        BrainConversation::for_learning_evidence_task(
            config,
            &original,
            "old task",
            tools,
            Instant::now() + Duration::from_secs(30)
        )
        .is_err()
    );
}

#[test]
fn actual_worker_literal_native_reads_cover_the_original_reference_and_cold_delivery_verifies() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let _retained = install_controlled_reference(&mut worker).await;
        let mut f = fixture_v5(&original).await;
        let call = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 0).await;
        let context = worker.call(LearningSimCommand::Context).await;
        result(
            &mut f,
            &call,
            &crate::learning_context_result_feedback(&context, &original)
                .expect("original context"),
        )
        .await;
        let reads =
            collect_native_reference_reads(&mut f, &mut worker, &original, &context, 1).await;
        assert!(reads.len() > 1);
        let last: Value =
            serde_json::from_str(reads.last().expect("complete reads")).expect("last original");
        let covered = last["evidence"]["next_offset"]
            .as_u64()
            .expect("complete source end");
        assert_eq!(last["evidence"]["source_bytes"], covered);
        assert_eq!(last["evidence"]["reaches_end"], true);
        let index = u16::try_from(reads.len() + 1).expect("original model bound");
        let call = turn(&mut f, &mut worker, ToolKind::CancelTask, json!({}), index).await;
        let stopped = worker.call(LearningSimCommand::Stop).await;
        result(&mut f, &call, &stopped).await;
        assert!(worker.child.wait().await.expect("reaped").success());
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("sealed");
        let h = history(&f);
        let proof = h.verify().expect("cold complete journal");
        assert_eq!(proof.accepted_decisions(), index + 1);
        let delivery = h
            .verify_learning_evidence_results(
                &original,
                std::slice::from_ref(&context),
                &reads,
                None,
            )
            .expect("public exact source delivery");
        assert_eq!(usize::from(delivery.available_slices()), reads.len());
        assert_eq!(
            f.read("root.json").payload()["message_window_profile"]["version"],
            28
        );
        if let Some(path) = std::env::var_os("KINETRA_NATIVE_SELECTOR_MODEL_EVIDENCE") {
            retain_v4_at(
                &PathBuf::from(path),
                &f,
                &worker.bootstrap,
                std::slice::from_ref(&context),
                &reads,
            );
        }
        println!(
            "literal_native_reads actual_worker=true controlled_source=true controlled_model=true complete_record_bytes={covered} slices={} public_delivery=true provider=none motion=false understanding=false learning=false",
            reads.len()
        );
    });
}
async fn install_controlled_reference(worker: &mut Worker) -> String {
    let reservation: Value = serde_json::from_str(&worker.call(LearningSimCommand::Search).await)
        .expect("original search charge");
    assert_eq!(reservation["reserved"], "search");
    let body="Controlled synthetic movement lesson: move within current limits, pause, turn, and return. 中文原文。\n".repeat(18);
    let document = kinetra_protocol::FetchedLearningReference {
        source_url: "https://fixture.invalid/literal-read-selection".into(),
        content: body.clone(),
        fetched_at_unix_millis: 1,
        truncated: false,
        digest: kinetra_protocol::learning_content_digest(&body),
    };
    let raw = worker
        .call(LearningSimCommand::Reference { document })
        .await;
    let retained: Value = serde_json::from_str(&raw).expect("controlled source");
    assert_eq!(retained["reference_retained"], true);
    raw
}
fn next_literal_read(f: &mut Fixture) -> Option<Value> {
    f.conversation
        .offer_tools(&[ToolKind::ReadEvidence])
        .expect("current exact tool");
    let request = f
        .conversation
        .normalized_request()
        .expect("pure current representation");
    crate::brain::input_budget::request_record(&request).expect("original input bound");
    let [ContentPart::Text { text }] = request
        .messages
        .last()
        .expect("current offer")
        .content
        .as_slice()
    else {
        panic!("offer");
    };
    let offer: Value = serde_json::from_str(text).expect("native literal data");
    let reads = offer["native_reference_read_arguments"]["reads"]
        .as_array()
        .expect("read choices");
    assert!(reads.len() <= 1);
    reads.first().map(|r| r["arguments"].clone())
}

fn retain(
    f: &Fixture,
    bootstrap: &str,
    context: &str,
    document: &ResearchDocument,
    pin: &str,
    raws: &[String],
) {
    if let Some(path) = std::env::var_os("KINETRA_LEARNING_RESEARCH_MODEL_EVIDENCE") {
        let path = PathBuf::from(path);
        std::fs::create_dir_all(&path).expect("evidence root");
        for p in std::fs::read_dir(&f.directory).expect("records") {
            let p = p.expect("entry");
            if p.file_type().expect("type").is_file() {
                std::fs::copy(p.path(), path.join(p.file_name())).expect("original copy");
            }
        }
        std::fs::write(path.join("bootstrap.wire.json"), bootstrap).expect("bootstrap");
        std::fs::write(path.join("context.wire.json"), context).expect("context");
        std::fs::write(path.join("source.pin.json"), pin).expect("pin");
        std::fs::write(
            path.join("source.metadata.json"),
            serde_json::to_string(document.metadata()).expect("metadata"),
        )
        .expect("metadata");
        let full = document
            .read_slice(document.metadata().handle(), 0, 4096)
            .expect("first");
        let rest = document
            .read_slice(document.metadata().handle(), full.next_offset(), 4096)
            .expect("rest");
        std::fs::write(
            path.join("source.utf8"),
            format!("{}{}", full.content_utf8(), rest.content_utf8()),
        )
        .expect("full source");
        for (i, raw) in raws.iter().enumerate() {
            std::fs::write(path.join(format!("research-{i}.wire.json")), raw).expect("query");
        }
    }
}

fn assert_sources(
    h: &BrainClosedHistory,
    original: &kinetra_core::DanceTaskDeclaration,
    raws: &[String],
    document: &ResearchDocument,
    pin: &str,
) {
    let inputs = [
        LearningResearchReadEvidence {
            reservation: &raws[0],
            source_pin: Some(pin),
            document: Some(document),
        },
        LearningResearchReadEvidence {
            reservation: &raws[1],
            source_pin: None,
            document: None,
        },
    ];
    let consumed = h
        .verify_learning_research_document_results(original, &inputs)
        .expect("independent exact source");
    assert_eq!((consumed.reads(), consumed.available_slices()), (2, 1));
    assert!(
        h.verify_learning_research_document_results(original, &inputs[..1])
            .is_err()
    );
    let no_source = [
        LearningResearchReadEvidence {
            reservation: &raws[0],
            source_pin: Some(pin),
            document: None,
        },
        LearningResearchReadEvidence {
            reservation: &raws[1],
            source_pin: None,
            document: None,
        },
    ];
    assert!(
        h.verify_learning_research_document_results(original, &no_source)
            .is_err()
    );
    let bad_pin = format!("{pin} ");
    let changed = [
        LearningResearchReadEvidence {
            reservation: &raws[0],
            source_pin: Some(&bad_pin),
            document: Some(document),
        },
        LearningResearchReadEvidence {
            reservation: &raws[1],
            source_pin: None,
            document: None,
        },
    ];
    assert!(
        h.verify_learning_research_document_results(original, &changed)
            .is_err()
    );
}

async fn collect_native_reference_reads(
    f: &mut Fixture,
    worker: &mut Worker,
    original: &kinetra_core::DanceTaskDeclaration,
    context: &str,
    start: u16,
) -> Vec<String> {
    let mut reads = Vec::new();
    let mut covered = 0_u64;
    while let Some(arguments) = next_literal_read(f) {
        assert_eq!(arguments["offset"], covered);
        assert_eq!(arguments["maximum_bytes"], 512);
        let selection: kinetra_protocol::LearningEvidenceRequest =
            serde_json::from_value(arguments.clone()).expect("exact native schema");
        let index = start + u16::try_from(reads.len()).expect("original model bound");
        assert!(index < 12);
        let call = turn(f, worker, ToolKind::ReadEvidence, arguments, index).await;
        let raw = worker
            .call(LearningSimCommand::Evidence {
                request: selection.clone(),
            })
            .await;
        let value: Value = serde_json::from_str(&raw).expect("original read");
        assert_eq!(value["health"], "Prepared");
        covered = value["evidence"]["next_offset"]
            .as_u64()
            .expect("original byte end");
        let feedback =
            crate::learning_context_evidence_result_feedback(&raw, context, original, &selection)
                .expect("original source binding");
        result(f, &call, &feedback).await;
        reads.push(raw);
    }
    reads
}

#[test]
fn actual_worker_retained_search_view_delivers_full_reference_once_and_keeps_first_search_literal()
{
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let mut f = fixture_v5(&original).await;
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::SearchReferences,
            json!({"query":"controlled synthetic movement lesson"}),
            0,
        )
        .await;
        let raw = install_controlled_reference(&mut worker).await;
        let search = controlled_search_review(&worker, &raw);
        let reference = search["reference"].clone();
        result(&mut f, &call, &search.to_string()).await;
        let call = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 1).await;
        let first = f.read("attempt-01-request.json");
        let first = active_frame(&first.payload()["request"]);
        let first_search = first["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .find(|e| e["proposed_function"] == "search_references")
            .expect("first search");
        assert_eq!(
            first_search["result"], search,
            "first following input keeps all original search data"
        );
        let context = worker.call(LearningSimCommand::Context).await;
        result(
            &mut f,
            &call,
            &crate::learning_context_result_feedback(&context, &original)
                .expect("original Context"),
        )
        .await;
        let reads =
            collect_native_reference_reads(&mut f, &mut worker, &original, &context, 2).await;
        assert_eq!(reads.len(), 5);
        assert_complete_search_body_once(&f, &reference);
        let call = turn(&mut f, &mut worker, ToolKind::CancelTask, json!({}), 7).await;
        let stopped = worker.call(LearningSimCommand::Stop).await;
        result(&mut f, &call, &stopped).await;
        assert!(worker.child.wait().await.expect("reaped").success());
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("sealed");
        let h = history(&f);
        assert_eq!(
            h.verify().expect("closed v28 journal").accepted_decisions(),
            8
        );
        let delivery = h
            .verify_learning_evidence_results(
                &original,
                std::slice::from_ref(&context),
                &reads,
                None,
            )
            .expect("all selected replies tied to original source and next accepted inputs");
        assert_eq!(
            (
                delivery.contexts(),
                delivery.reads(),
                delivery.available_slices()
            ),
            (1, 5, 5)
        );
        if let Some(path) = std::env::var_os("KINETRA_RETAINED_REFERENCE_MODEL_EVIDENCE") {
            retain_v4_at(
                &PathBuf::from(path),
                &f,
                &worker.bootstrap,
                std::slice::from_ref(&context),
                &reads,
            );
        }
        println!(
            "retained_search_source actual_worker=true controlled_model=true controlled_source=true first_delivery_literal=true complete_text_kept_once=true reads=5 all_next_inputs=true provider=none motion=false learning=false"
        );
    });
}

fn controlled_search_review(worker: &Worker, raw: &str) -> Value {
    let mut search: Value = serde_json::from_str(raw).expect("original retained source");
    let bootstrap: Value = serde_json::from_str(&worker.bootstrap).expect("original Worker scope");
    let source = PathBuf::from(
        bootstrap["evidence_directory"]
            .as_str()
            .expect("owned source directory"),
    )
    .join("reference.json");
    let reference: Value =
        serde_json::from_slice(&std::fs::read(source).expect("actual original retained reference"))
            .expect("source value");
    assert_eq!(search["reference_id"], reference["digest"]);
    search["reference"] = reference;
    search["rejected_source_inspection"] = json!({"version":1,"candidate_previews":[],"complete_documents_in_model":false,"reference_activated":false,"execution_authority":false,"instruction":"Controlled empty alternatives; no HTTP, authentication or permission."});
    search
}

fn assert_complete_search_body_once(f: &Fixture, reference: &Value) {
    let preview = f
        .conversation
        .normalized_request()
        .expect("complete source preview");
    let frame = active_frame(&serde_json::to_value(preview).expect("request"));
    let search = frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["proposed_function"] == "search_references")
        .expect("retained reference");
    assert!(search["result"]["reference"].get("content").is_none());
    assert_eq!(
        search["result"]["reference"]["reference_projection"],
        "complete-reading-progress-content-v1"
    );
    let progress = frame["read_coverage"]
        .as_array()
        .expect("coverage")
        .iter()
        .find(|p| p["reading_progress"] == "recorded-reference-byte-ranges-v1")
        .expect("exact source ranges");
    assert_eq!(
        progress["sources"][0]["retained_reference_text"],
        reference["content"]
    );
}

#[path = "brain_record_learning_reference_tests.rs"]
mod reference_selection;
