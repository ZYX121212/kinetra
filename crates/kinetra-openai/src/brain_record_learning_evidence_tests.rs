//! Actual Worker queries plus controlled normalized callbacks; no real provider or motion.
use super::*;
use serde_json::Value;
fn active_frame(request: &Value) -> Value {
    let value: Value = serde_json::from_str(
        request["messages"][2]["content"][0]["text"]
            .as_str()
            .expect("decision frame"),
    )
    .expect("frame JSON");
    crate::brain::window::expanded_shared_frame(&value).expect("exact decoded frame")
}
async fn fixture_v4(original: &kinetra_core::DanceTaskDeclaration) -> Fixture {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("kinetra-learning-evidence-model-{nonce}"));
    let task = original.identity();
    let scope = BrainRecordScope::new(task.id(), task.session()).expect("scope");
    let clock = ClockId::new(nonce).expect("clock");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let deadline = Instant::now() + Duration::from_secs(30);
    let context =
        "Controlled v4 original evidence consumption; no provider, authority or physical success.";
    let tools = AllowedTools::new(&[
        ToolKind::ReadContext,
        ToolKind::ReadEvidence,
        ToolKind::ReadMemory,
        ToolKind::DiscoverCapabilities,
        ToolKind::CancelTask,
    ])
    .expect("surface");
    let conversation = BrainConversation::for_learning_evidence_task(
        config.clone(),
        original,
        context,
        tools,
        deadline,
    )
    .expect("v4");
    let journal = BrainCallJournal::create_learning_evidence(
        scope, clock, &config, context, deadline, &directory,
    )
    .await
    .expect("v4 root");
    Fixture {
        directory,
        scope,
        clock,
        conversation,
        journal,
    }
}
async fn turn(
    f: &mut Fixture,
    worker: &mut Worker,
    kind: ToolKind,
    args: serde_json::Value,
    index: u16,
) -> ModelTurn {
    turn_text(f, worker, kind, args, index, None).await
}
async fn turn_text(
    f: &mut Fixture,
    worker: &mut Worker,
    kind: ToolKind,
    args: serde_json::Value,
    index: u16,
    notes: Option<serde_json::Value>,
) -> ModelTurn {
    let charge: serde_json::Value =
        serde_json::from_str(&worker.call(LearningSimCommand::Model).await).expect("charge");
    assert_eq!(charge["reserved"], "model");
    let choices = if kind == ToolKind::SubmitDanceCandidate
        && matches!(
            f.conversation.rules.history,
            crate::brain::window::HistoryMode::LearningStrictTools
                | crate::brain::window::HistoryMode::LearningReviewCorrection
                | crate::brain::window::HistoryMode::LearningCandidateBudget
                | crate::brain::window::HistoryMode::LearningCandidateMaterial
                | crate::brain::window::HistoryMode::LearningReferenceAlternatives
                | crate::brain::window::HistoryMode::LearningReferenceRole
                | crate::brain::window::HistoryMode::LearningSearchOutcome
                | crate::brain::window::HistoryMode::LearningCandidateReference
                | crate::brain::window::HistoryMode::LearningEvidencePairs
                | crate::brain::window::HistoryMode::LearningSearchBalance
                | crate::brain::window::HistoryMode::LearningReviewDuplicates
                | crate::brain::window::HistoryMode::LearningResearchChoice
        ) {
        vec![kind, ToolKind::ReadEvidence, ToolKind::CancelTask]
    } else {
        vec![kind]
    };
    f.conversation
        .offer_tools(&choices)
        .expect("exact offered tools");
    let names = choices.iter().map(|k| k.name()).collect::<Vec<_>>();
    let mut args = args;
    native_source_arguments(f.conversation.rules.history, kind, &mut args);
    let mut response = Fixture::response(&format!("evidence-response-{index}"));
    response.content = vec![ContentPart::ToolCall(NativeCall {
        id: format!("evidence-call-{index}"),
        name: kind.name().into(),
        raw_arguments: Some(args.to_string()),
        arguments: args,
        metadata: BTreeMap::new(),
    })];
    if let Some(notes) = notes {
        response.content.insert(
            0,
            ContentPart::Text {
                text: notes.to_string(),
            },
        );
    }
    let expected_window =
        f.read("root.json").payload()["message_window_profile"]["version"].clone();
    crate::brain_record_call::respond(
        &mut f.conversation,
        &mut f.journal,
        |request, _| async move {
            assert_eq!(
                request.metadata["kinetra_state_window"]["profile"]["version"],
                expected_window
            );
            let [ContentPart::Text { text }] = request
                .messages
                .last()
                .expect("current offer")
                .content
                .as_slice()
            else {
                panic!("offer frame")
            };
            let offer: serde_json::Value = serde_json::from_str(text).expect("current snapshot");
            assert_eq!(offer["offered_tools"], json!(names));
            assert_eq!(offer["execution_authority"], false);
            for part in request.messages.iter().flat_map(|m| &m.content) {
                if let ContentPart::ToolResult(r) = part {
                    for p in &r.content {
                        if let ContentPart::Text { text } = p {
                            let v: serde_json::Value =
                                serde_json::from_str(text).expect("JSON result");
                            if v["context_projection"] == "learning-context-decision-v1" {
                                assert!(v.get("source_materials").is_none());
                                assert_eq!(v["source_documents_included"], false);
                            }
                        }
                    }
                }
            }
            Ok(response)
        },
    )
    .await
    .expect("normalized accepted response")
}
fn native_source_arguments(
    history: crate::brain::window::HistoryMode,
    kind: ToolKind,
    args: &mut serde_json::Value,
) {
    if matches!(
        history,
        crate::brain::window::HistoryMode::LearningSourceHandles
            | crate::brain::window::HistoryMode::LearningReviewCorrection
            | crate::brain::window::HistoryMode::LearningCandidateBudget
            | crate::brain::window::HistoryMode::LearningCandidateMaterial
            | crate::brain::window::HistoryMode::LearningReferenceAlternatives
            | crate::brain::window::HistoryMode::LearningReferenceRole
            | crate::brain::window::HistoryMode::LearningSearchOutcome
            | crate::brain::window::HistoryMode::LearningCandidateReference
            | crate::brain::window::HistoryMode::LearningEvidencePairs
            | crate::brain::window::HistoryMode::LearningSearchBalance
            | crate::brain::window::HistoryMode::LearningReviewDuplicates
            | crate::brain::window::HistoryMode::LearningResearchChoice
            | crate::brain::window::HistoryMode::LearningStrictTools
    ) {
        let selected = if kind == ToolKind::ReviewResearchReference {
            &mut args["selection"]
        } else {
            args
        };
        if matches!(
            kind,
            ToolKind::ReadResearchDocument | ToolKind::ReviewResearchReference
        ) && let Some(object) = selected.as_object_mut()
        {
            for key in ["source_attempt", "candidate_index", "pin_sha256"] {
                object.remove(key);
            }
        }
    }
}
fn selection(raw: &str) -> kinetra_protocol::LearningEvidenceRequest {
    let value: serde_json::Value = serde_json::from_str(raw).expect("original Context");
    kinetra_protocol::LearningEvidenceRequest::new(
        kinetra_core::ContextId::new(
            u128::from_str_radix(value["context_id"].as_str().expect("id"), 16).expect("hex"),
        )
        .expect("id"),
        0,
        serde_json::from_value(
            value["source_manifest"]["sources"][0]["artifact"]["sha256"].clone(),
        )
        .expect("digest"),
        0,
        64,
    )
    .expect("selection")
}
#[test]
fn actual_v4_decisions_and_evidence_enter_next_model_request_and_retire_only_after_consumption() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let mut f = fixture_v4(&original).await;
        let t = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 0).await;
        let first = worker.call(LearningSimCommand::Context).await;
        let full = crate::learning_context_result_feedback(&first, &original).expect("prepared");
        result(&mut f, &t, &full).await;
        let request = selection(&first);
        let t = turn_text(
            &mut f,
            &mut worker,
            ToolKind::ReadEvidence,
            serde_json::to_value(&request).expect("args"),
            1,
            Some(json!({"working_notes_profile":"learning-working-notes-v1","through_evidence_query":0,"notes":"The first selected historical source has not yet returned; preserve original budgets and source scope."})),
        )
        .await;
        let read = worker
            .call(LearningSimCommand::Evidence {
                request: request.clone(),
            })
            .await;
        let evidence =
            crate::learning_context_evidence_result_feedback(&read, &first, &original, &request)
                .expect("source exact");
        result(&mut f, &t, &evidence).await;
        let t = turn(
            &mut f,
            &mut worker,
            ToolKind::DiscoverCapabilities,
            json!({}),
            2,
        )
        .await;
        let body = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &t, &body).await;
        let t = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 3).await;
        let second = worker.call(LearningSimCommand::Context).await;
        let full = crate::learning_context_result_feedback(&second, &original)
            .expect("new prepared Context");
        result(&mut f, &t, &full).await;
        let t = turn_text(
            &mut f,
            &mut worker,
            ToolKind::ReadEvidence,
            serde_json::to_value(&request).expect("old args"),
            4,
            Some(json!({"working_notes_profile":"learning-working-notes-v1","through_evidence_query":2,"notes":"The original first slice returned historical bytes; an old Context selection must still be refused. No fresh state or authority was obtained."})),
        )
        .await;
        let denied = worker
            .call(LearningSimCommand::Evidence {
                request: request.clone(),
            })
            .await;
        let wire: serde_json::Value = serde_json::from_str(&denied).expect("old binding refusal");
        assert_eq!(wire["health"], "Binding");
        result(
            &mut f,
            &t,
            &crate::learning_context_evidence_result_feedback(
                &denied, &second, &original, &request,
            )
            .expect("explicit refused data"),
        )
        .await;
        let t = turn(&mut f, &mut worker, ToolKind::CancelTask, json!({}), 5).await;
        let stopped = worker.call(LearningSimCommand::Stop).await;
        result(&mut f, &t, &stopped).await;
        worker.child.wait().await.expect("reaped");
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed");
        let contexts = vec![first, second];
        let reads = vec![read, denied];
        assert_association(&f, &original, &contexts, &reads);
        let request: serde_json::Value = serde_json::from_slice(
            &std::fs::read(f.directory.join("attempt-05-request.json")).expect("last request"),
        )
        .expect("request");
        let window = &request["payload"]["request"]["metadata"]["kinetra_state_window"];
        assert!(window.get("bounded_working_notes").is_none());
        let original_response = f.read("attempt-04-response.json");
        assert_eq!(original_response.payload()["content"][0]["type"], "text");
        let frame = active_frame(&request["payload"]["request"]);
        assert_eq!(frame["decision_state"], "bounded-exact-learning-state-v2");
        assert_eq!(frame["execution_authority"], false);

        retain_v4(&f, &worker.bootstrap, &contexts, &reads);
        println!(
            "learning_evidence_v4 actual_worker=true normalized_fixture=true contexts=2 reads=2 available_slices=1 explicit_binding_refusal=true model_calls=6 original_queries=5 full_source_consumption=false real_provider=false motions=0"
        );
    });
}
fn assert_association(
    f: &Fixture,
    original: &kinetra_core::DanceTaskDeclaration,
    contexts: &[String],
    reads: &[String],
) {
    let h = history(f);
    let consumed = h
        .verify_learning_evidence_results(original, contexts, reads, None)
        .expect("original v4 delivery");
    assert_eq!(
        (
            consumed.contexts(),
            consumed.reads(),
            consumed.available_slices(),
            consumed.memory_reads()
        ),
        (2, 2, 1, 0)
    );
    assert!(
        h.verify_learning_context_recovery_results(original, contexts)
            .is_err()
    );
    assert!(
        h.verify_learning_evidence_results(original, contexts, &reads[..1], None)
            .is_err()
    );
    assert!(
        h.verify_learning_evidence_results(
            original,
            contexts,
            &[reads[0].clone(), reads[0].clone()],
            None
        )
        .is_err()
    );
    let request = f.read("attempt-03-request.json");
    let window = &request.payload()["request"]["metadata"]["kinetra_state_window"];
    assert_eq!(window["profile"]["version"], 25);
    assert_eq!(window["decision_state_source_pairs"]["count"], 3);
    assert!(
        window["decision_state_source_pairs"]["sha256"]
            .as_str()
            .is_some_and(|digest| digest.len() == 64)
    );
    assert_eq!(window["original_journal_retained"], true);
    assert!(window.get("projection_counts").is_none());
    assert_eq!(
        f.read("root.json").payload()["conversation_profile"]["name"],
        "bounded-learning-context-v4"
    );
}
fn retain_v4(f: &Fixture, bootstrap: &str, contexts: &[String], reads: &[String]) {
    let Some(target) = std::env::var_os("KINETRA_LEARNING_EVIDENCE_MODEL_EVIDENCE") else {
        return;
    };
    retain_v4_at(&PathBuf::from(target), f, bootstrap, contexts, reads);
}
fn retain_v4_at(
    target: &std::path::Path,
    f: &Fixture,
    bootstrap: &str,
    contexts: &[String],
    reads: &[String],
) {
    std::fs::create_dir(target).expect("exclusive retained evidence");
    std::fs::set_permissions(target, std::fs::Permissions::from_mode(0o700)).expect("private");
    for entry in std::fs::read_dir(&f.directory).expect("model history") {
        let e = entry.expect("entry");
        if e.file_type().expect("type").is_file() {
            std::fs::copy(e.path(), target.join(e.file_name())).expect("copy original");
        }
    }
    std::fs::write(target.join("bootstrap.wire.json"), bootstrap).expect("bootstrap");
    std::fs::set_permissions(
        target.join("bootstrap.wire.json"),
        std::fs::Permissions::from_mode(0o600),
    )
    .expect("private bootstrap");
    let bootstrap_value: serde_json::Value =
        serde_json::from_str(bootstrap).expect("original Worker root");
    let source = PathBuf::from(
        bootstrap_value["evidence_directory"]
            .as_str()
            .expect("original source directory"),
    );
    let copied = target.join("original-worker");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&copied)
        .expect("exclusive original Worker evidence");
    for entry in std::fs::read_dir(source).expect("original source entries") {
        let entry = entry.expect("entry");
        if entry.file_type().expect("file type").is_file() {
            std::fs::copy(entry.path(), copied.join(entry.file_name())).expect("original bytes");
        }
    }

    for (kind, values) in [("context", contexts), ("evidence", reads)] {
        for (index, raw) in values.iter().enumerate() {
            let path = target.join(format!("{kind}-{index}.wire.json"));
            std::fs::write(&path, raw).expect("raw");
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .expect("private original wire");
        }
    }
}

#[test]
fn actual_v4_memory_and_evidence_share_original_query_order_and_require_independent_scope() {
    run(async {
        let scope = kinetra_core::MemoryScope::new(
            kinetra_core::PrincipalId::from_u128(3),
            kinetra_core::RobotId::new(77).expect("robot"),
        )
        .expect("scope");
        let repository = empty_repository(scope);
        let mut worker = Worker::open_in(Some(&repository)).await;
        let original = learning_context_declaration(&worker.bootstrap).expect("task");
        let mut f = fixture_v4(&original).await;
        let mut binding =
            LearningMemoryBinding::from_bootstrap(&worker.bootstrap, scope.robot()).expect("scope");
        let t = turn(
            &mut f,
            &mut worker,
            ToolKind::ReadMemory,
            json!({"query":"World"}),
            0,
        )
        .await;
        let memory = worker
            .call(LearningSimCommand::Memory {
                query: "World".into(),
            })
            .await;
        let projected = binding
            .project_compact(
                &memory,
                &kinetra_core::MemorySearchTerms::new("World").expect("terms"),
            )
            .expect("scoped original result");
        result(&mut f, &t, &projected).await;
        let t = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 1).await;
        let context = worker.call(LearningSimCommand::Context).await;
        result(
            &mut f,
            &t,
            &crate::learning_context_result_feedback(&context, &original).expect("Context"),
        )
        .await;
        let request = memory_selection(&context);
        let t = turn(
            &mut f,
            &mut worker,
            ToolKind::ReadEvidence,
            serde_json::to_value(&request).expect("args"),
            2,
        )
        .await;
        let read = worker
            .call(LearningSimCommand::Evidence {
                request: request.clone(),
            })
            .await;
        let read_wire: serde_json::Value = serde_json::from_str(&read).expect("wire");
        assert_eq!(read_wire["health"], "Prepared");
        assert_eq!(
            read_wire["evidence"]["selected_memory_access"]["historical_record_count"],
            0
        );
        result(
            &mut f,
            &t,
            &crate::learning_context_evidence_result_feedback(&read, &context, &original, &request)
                .expect("current scoped empty selection"),
        )
        .await;
        let t = turn(
            &mut f,
            &mut worker,
            ToolKind::DiscoverCapabilities,
            json!({}),
            3,
        )
        .await;
        let body = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &t, &body).await;
        worker.call(LearningSimCommand::Stop).await;
        worker.child.wait().await.expect("reaped");
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed");
        assert_memory_association(&f, &original, &context, &read, &memory, scope);
        std::fs::remove_dir_all(repository).expect("owned repository cleanup");
    });
}

fn empty_repository(scope: kinetra_core::MemoryScope) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let repository = std::env::temp_dir().join(format!("kinetra-v4-memory-{nonce}"));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&repository)
        .expect("private repository");
    let repository = repository.canonicalize().expect("canonical");
    let snapshot =
        kinetra_core::MemorySnapshot::new(scope, kinetra_core::MemoryRevision::FIRST, &[], &[])
            .expect("empty scoped repository");
    let path = repository.join("memory.archive");
    std::fs::write(
        &path,
        kinetra_protocol::MemoryArchive::new(snapshot)
            .encode()
            .expect("archive"),
    )
    .expect("original repository");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("private");
    repository
}
fn assert_memory_association(
    f: &Fixture,
    original: &kinetra_core::DanceTaskDeclaration,
    context: &str,
    read: &str,
    memory: &str,
    scope: kinetra_core::MemoryScope,
) {
    let h = history(f);
    let contexts = [context.to_owned()];
    let reads = [read.to_owned()];
    let memories = [memory.to_owned()];
    let verified = h
        .verify_learning_evidence_results(original, &contexts, &reads, Some((scope, &memories)))
        .expect("joint original query ledger");
    assert_eq!(
        (
            verified.contexts(),
            verified.reads(),
            verified.available_slices(),
            verified.memory_reads()
        ),
        (1, 1, 1, 1)
    );
    assert!(
        h.verify_learning_evidence_results(original, &contexts, &reads, None)
            .is_err()
    );
    let foreign = kinetra_core::MemoryScope::new(
        scope.principal(),
        kinetra_core::RobotId::new(78).expect("foreign robot"),
    )
    .expect("scope");
    assert!(
        h.verify_learning_evidence_results(original, &contexts, &reads, Some((foreign, &memories)))
            .is_err()
    );
}

#[test]
fn recorded_v4_slice_without_a_following_accepted_model_response_is_not_consumed() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("task");
        let mut fixture = fixture_v4(&original).await;
        let call = turn(
            &mut fixture,
            &mut worker,
            ToolKind::ReadContext,
            json!({}),
            0,
        )
        .await;
        let context = worker.call(LearningSimCommand::Context).await;
        result(
            &mut fixture,
            &call,
            &crate::learning_context_result_feedback(&context, &original).expect("Context"),
        )
        .await;
        let request = selection(&context);
        let call = turn(
            &mut fixture,
            &mut worker,
            ToolKind::ReadEvidence,
            serde_json::to_value(&request).expect("args"),
            1,
        )
        .await;
        let read = worker
            .call(LearningSimCommand::Evidence {
                request: request.clone(),
            })
            .await;
        result(
            &mut fixture,
            &call,
            &crate::learning_context_evidence_result_feedback(&read, &context, &original, &request)
                .expect("exact read"),
        )
        .await;
        worker.call(LearningSimCommand::Stop).await;
        worker.child.wait().await.expect("reaped");
        fixture
            .journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed");
        let history = history(&fixture);
        history.verify().expect("closed journal alone");
        assert!(
            history
                .verify_learning_evidence_results(&original, &[context], &[read], None)
                .is_err(),
            "recorded feedback does not prove next acceptance"
        );
    });
}
#[test]
fn v4_multiple_offers_return_exact_correction_choices_without_aliasing_unknown_names() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("task");
        let mut fixture = fixture_v4(&original).await;
        worker.call(LearningSimCommand::Model).await;
        fixture
            .conversation
            .offer_tools(&[ToolKind::ReadContext, ToolKind::ReadEvidence])
            .expect("two trusted choices");
        let mut response = Fixture::response("unknown-evidence-proposal");
        response.content = vec![ContentPart::ToolCall(NativeCall {
            id: "unknown-evidence".into(),
            name: "read_any_file".into(),
            raw_arguments: Some("{}".into()),
            arguments: json!({}),
            metadata: BTreeMap::new(),
        })];
        let call = crate::brain_record_call::respond(
            &mut fixture.conversation,
            &mut fixture.journal,
            |_, _| async move { Ok(response) },
        )
        .await
        .expect("bounded non-executing rejection");
        assert!(matches!(
            call.tool_call().expect("one proposal").arguments(),
            ToolArguments::RejectedProposal
        ));
        assert!(
            fixture.conversation.rejected_proposal_feedback().is_err(),
            "legacy single schema path remains strict"
        );
        let correction = fixture
            .conversation
            .rejected_evidence_proposal_feedback()
            .expect("versioned choices");
        let value: serde_json::Value = serde_json::from_str(&correction).expect("JSON");
        assert_eq!(value["proposed_tool"], "read_any_file");
        assert_eq!(value["executed"], false);
        assert_eq!(
            value["expected_tools"].as_array().expect("choices").len(),
            2
        );
        result(&mut fixture, &call, &correction).await;
        worker.call(LearningSimCommand::Stop).await;
        worker.child.wait().await.expect("reaped");
        fixture
            .journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("close");
        history(&fixture)
            .verify()
            .expect("original rejected name retained");
    });
}

fn memory_selection(context: &str) -> kinetra_protocol::LearningEvidenceRequest {
    let context_wire: serde_json::Value = serde_json::from_str(context).expect("source refs");
    let index = context_wire["source_manifest"]["sources"]
        .as_array()
        .expect("sources")
        .iter()
        .position(|v| v["kind"] == "MemoryReply")
        .expect("Memory ref");
    kinetra_protocol::LearningEvidenceRequest::new(
        selection(context).context(),
        u8::try_from(index).expect("bounded"),
        serde_json::from_value(
            context_wire["source_manifest"]["sources"][index]["artifact"]["sha256"].clone(),
        )
        .expect("digest"),
        0,
        256,
    )
    .expect("selection")
}

#[test]
fn window16_records_native_tool_violation_and_cold_verification_refuses_forged_acceptance() {
    run(async {
        let original = crate::learning_context_declaration(include_str!(
            "learning_context_actual_bootstrap.json"
        ))
        .expect("original typed declaration");
        let mut f = fixture_v4(&original).await;
        let mut response = Fixture::response("controlled_required_text");
        response.content = vec![ContentPart::text(
            "I would read the source. This is not a tool call.",
        )];
        response.finish_reason = runifold::model::FinishReason::Stop;
        let result = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            |request, _| async move {
                assert_eq!(request.tool_choice, runifold::model::ToolChoice::Required);
                Ok(response)
            },
        )
        .await;
        assert!(matches!(result, Err(OpenAiError::InvalidResponse)));
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("failed close retained");
        let root = f.read("root.json");
        let close = f.read("close.json");
        let history = BrainClosedHistory::read_from(&root, &close, &f.directory, f.scope, f.clock)
            .expect("original failed history");
        let verified = history.verify().expect("truthful failed history");
        assert_eq!(verified.accepted_decisions(), 0);
        assert_eq!(verified.confirmed_feedback(), 0);
        assert_eq!(verified.reserved_tokens(), 10_000);
        let request = f.read("attempt-00-request.json");
        let response = f.read("attempt-00-response.json");
        assert_eq!(
            f.read("attempt-00-decision.json").payload()["accepted"],
            false
        );
        let forged = changed_record(&f, "attempt-00-decision.json", |frame| {
            frame.payload =
                json!({"accepted":true,"response_id":"controlled_required_text","call_id":null});
        });
        assert!(
            BrainBudgetHistory::verify(
                &root,
                &[BrainBudgetTurn::new(&request, &response, &forged)]
            )
            .is_err()
        );
        let initial = crate::brain::initial_messages(
            root.payload()["original_context"]
                .as_str()
                .expect("context"),
        );
        let mut normalized: runifold::model::ModelRequest =
            serde_json::from_value(request.payload()["request"].clone()).expect("request");
        crate::brain::window::verify(&root, &normalized, &initial)
            .expect("original Required binding");
        normalized.tool_choice = runifold::model::ToolChoice::Auto;
        assert!(
            crate::brain::window::verify(&root, &normalized, &initial).is_err(),
            "a new root cannot downgrade to Auto even with an otherwise unchanged source"
        );
    });
}

#[test]
fn window18_actual_worker_reference_view_enters_next_accepted_request_and_public_delivery_verifies()
{
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let reserved: Value = serde_json::from_str(&worker.call(LearningSimCommand::Search).await)
            .expect("original search charge");
        assert_eq!(reserved["reserved"], "search");
        // Synthetic source, actual owner/query/archives; this is not public HTTP evidence.
        let body = "Controlled synthetic reference: move, pause, turn and return under the current body limits.";
        let document = kinetra_protocol::FetchedLearningReference {
            source_url: "https://fixture.invalid/synthetic-readonly-reference".into(),
            content: body.into(),
            fetched_at_unix_millis: 1,
            truncated: false,
            digest: kinetra_protocol::learning_content_digest(body),
        };
        let retained: Value = serde_json::from_str(
            &worker
                .call(LearningSimCommand::Reference { document })
                .await,
        )
        .expect("retained controlled source");
        assert_eq!(retained["reference_retained"], true);
        let mut f = fixture_v4(&original).await;
        let t = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 0).await;
        let context = worker.call(LearningSimCommand::Context).await;
        result(
            &mut f,
            &t,
            &crate::learning_context_result_feedback(&context, &original)
                .expect("original full Context"),
        )
        .await;
        let value: Value = serde_json::from_str(&context).expect("context wire");
        let index = value["source_materials"]
            .as_array()
            .expect("sources")
            .iter()
            .position(|s| s["kind"] == "Reference")
            .expect("reference source");
        let selected = kinetra_protocol::LearningEvidenceRequest::new(
            kinetra_core::ContextId::new(
                u128::from_str_radix(value["context_id"].as_str().expect("id"), 16).expect("hex"),
            )
            .expect("context"),
            u8::try_from(index).expect("bounded source index"),
            serde_json::from_value(
                value["source_manifest"]["sources"][index]["artifact"]["sha256"].clone(),
            )
            .expect("original digest"),
            0,
            4096,
        )
        .expect("exact selection");
        let t = turn(
            &mut f,
            &mut worker,
            ToolKind::ReadEvidence,
            serde_json::to_value(&selected).expect("args"),
            1,
        )
        .await;
        let read = worker
            .call(LearningSimCommand::Evidence {
                request: selected.clone(),
            })
            .await;
        let full =
            crate::learning_context_evidence_result_feedback(&read, &context, &original, &selected)
                .expect("independent source binding");
        result(&mut f, &t, &full).await;
        let t = turn(&mut f, &mut worker, ToolKind::CancelTask, json!({}), 2).await;
        let stopped = worker.call(LearningSimCommand::Stop).await;
        result(&mut f, &t, &stopped).await;
        worker.child.wait().await.expect("worker reaped");
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed original controlled history");
        assert_reference_delivery(&f, &original, &context, &read);
        if let Some(target) = std::env::var_os("KINETRA_LEARNING_REFERENCE_VIEW_EVIDENCE") {
            retain_v4_at(
                &PathBuf::from(target),
                &f,
                &worker.bootstrap,
                std::slice::from_ref(&context),
                std::slice::from_ref(&read),
            );
        }
    });
}

fn assert_reference_delivery(
    f: &Fixture,
    original: &kinetra_core::DanceTaskDeclaration,
    context: &str,
    read: &str,
) {
    let root = f.read("root.json");
    let close = f.read("close.json");
    let history = BrainClosedHistory::read_from(&root, &close, &f.directory, f.scope, f.clock)
        .expect("original history");
    let verified = history
        .verify()
        .expect("closed source and model continuity");
    assert_eq!(verified.accepted_decisions(), 3);
    assert_eq!(verified.confirmed_feedback(), 3);
    assert_eq!(verified.reserved_tokens(), 30_000);
    let delivery = history
        .verify_learning_evidence_results(
            original,
            std::slice::from_ref(&context.to_owned()),
            std::slice::from_ref(&read.to_owned()),
            None,
        )
        .expect("public original reference delivery");
    assert_eq!(
        (
            delivery.contexts(),
            delivery.reads(),
            delivery.available_slices(),
            delivery.memory_reads()
        ),
        (1, 1, 1, 0)
    );
    let request = f.read("attempt-02-request.json");
    let stage = serde_json::from_str::<Value>(
        request.payload()["request"]["messages"]
            .as_array()
            .expect("messages")
            .last()
            .expect("offer")["content"][0]["text"]
            .as_str()
            .expect("offer text"),
    )
    .expect("offer JSON")["source_stage"]
        .clone();
    assert_eq!(stage["reference_in_recorded_context"], true);
    assert_eq!(
        stage["context_id"],
        serde_json::from_str::<Value>(context).expect("context")["context_id"]
    );
    assert_eq!(
        stage["reference_source_indexes"],
        json!([serde_json::from_str::<Value>(read).expect("read")["selection"]["source_index"]])
    );
    let frame = active_frame(&request.payload()["request"]);
    let compact = frame["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .find(|e| e["proposed_function"] == "read_evidence")
        .expect("last read")["result"]
        .clone();
    assert_eq!(
        compact["evidence_projection"],
        "recorded-reference-read-view-v1"
    );
    assert_eq!(
        compact["content_utf8"],
        serde_json::from_str::<Value>(read).expect("wire")["evidence"]["content_utf8"]
    );
}

#[test]
fn window22_actual_worker_active_context_data_has_public_normalized_delivery() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let mut f = fixture_v4(&original).await;
        let mut contexts = Vec::new();
        for index in 0..2 {
            let t = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), index).await;
            let context = worker.call(LearningSimCommand::Context).await;
            result(
                &mut f,
                &t,
                &crate::learning_context_result_feedback(&context, &original)
                    .expect("original context"),
            )
            .await;
            contexts.push(context);
        }
        let t = turn(&mut f, &mut worker, ToolKind::CancelTask, json!({}), 2).await;
        let stopped = worker.call(LearningSimCommand::Stop).await;
        result(&mut f, &t, &stopped).await;
        worker.child.wait().await.expect("worker reaped");
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed controlled model");
        let root = f.read("root.json");
        let close = f.read("close.json");
        let history = BrainClosedHistory::read_from(&root, &close, &f.directory, f.scope, f.clock)
            .expect("closed original history");
        let verified = history.verify().expect("exact decision data replay");
        assert_eq!(
            (
                verified.accepted_decisions(),
                verified.confirmed_feedback(),
                verified.reserved_tokens()
            ),
            (3, 3, 30_000)
        );
        let delivery = history
            .verify_learning_evidence_results(&original, &contexts, &[], None)
            .expect("public normalized contexts");
        assert_eq!((delivery.contexts(), delivery.reads()), (2, 0));
        let request = f.read("attempt-02-request.json");
        let frame = request.payload()["request"]["messages"]
            .as_array()
            .expect("messages")
            .iter()
            .filter_map(|m| {
                m["content"][0]["text"]
                    .as_str()
                    .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            })
            .find(|v| {
                matches!(
                    v["decision_state"].as_str(),
                    Some("bounded-exact-learning-state-v2" | "bounded-exact-learning-state-v3")
                )
            })
            .expect("actual accepted decision data");
        assert_eq!(frame["entries"].as_array().expect("entries").len(), 1);
        assert_eq!(frame["execution_authority"], false);
        assert!(
            history
                .verify_learning_evidence_results(&original, &contexts[..1], &[], None)
                .is_err()
        );
        if let Some(target) = std::env::var_os("KINETRA_LEARNING_CONTEXT_LEDGER_EVIDENCE") {
            retain_v4_at(
                &PathBuf::from(target),
                &f,
                &worker.bootstrap,
                &contexts,
                &[],
            );
        }
        println!(
            "window22_active_context actual_worker=true controlled_model=true accepted=3 feedback=3 contexts=2 active_entries=1 public_sdk=true missing_context=refused provider=none physical_motion=false"
        );
    });
}

#[path = "brain_record_learning_context_delivery_tests.rs"]
mod delivery_tests;
#[path = "brain_record_learning_research_tests.rs"]
mod research_tests;
