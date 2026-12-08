use super::*;
async fn fixture_v6(original: &kinetra_core::DanceTaskDeclaration) -> Fixture {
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
        "Controlled v6 document reads: no actual HTTP, relevance, provider or motion evidence.";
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
        ToolKind::SelectResearchReference,
    ])
    .expect("eleven explicit tools");
    let conversation = BrainConversation::for_learning_reference_task(
        config.clone(),
        original,
        context,
        tools,
        deadline,
    )
    .expect("v5");
    let journal = BrainCallJournal::create_learning_reference(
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
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one original source/model/owner trial and formal execution history is verified without reconstruction"
)]
fn selected_source_enters_actual_candidate_trial_and_formal_execution_with_cold_model_binding() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original");
        let mut f = fixture_v6(&original).await;
        let (document, pin, preview, selection) = source(&original);
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::SearchReferences,
            json!({"query":"movement topic"}),
            0,
        )
        .await;
        worker.call(LearningSimCommand::Search).await;
        result(&mut f,&call,&json!({"search_failed":true,"actual_retrieval":false,"rejected_source_inspection":{"version":1,"candidate_previews":[preview],"complete_documents_in_model":false,"reference_activated":false,"execution_authority":false}}).to_string()).await;
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::SelectResearchReference,
            serde_json::to_value(&selection).expect("same descriptor"),
            1,
        )
        .await;
        let refused_reservation = worker
            .call(LearningSimCommand::ResearchRead {
                request: selection.clone(),
            })
            .await;
        let unavailable = crate::learning_research_document_refusal(
            &refused_reservation,
            &original,
            &selection,
            crate::LearningResearchReadRefusal::SourceUnavailable,
            Duration::ZERO,
        )
        .expect("controlled unavailable source result");
        let refused_wire: Value = serde_json::from_str(&refused_reservation).expect("query");
        result(&mut f,&call,&json!({"reference_selection_refused":true,"reference_retained":false,"execution_authority":false,"source_read_feedback":serde_json::from_str::<Value>(&unavailable).expect("refusal"),"status":refused_wire["status"]}).to_string()).await;
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::SelectResearchReference,
            serde_json::to_value(&selection).expect("args"),
            2,
        )
        .await;
        let reservation = worker
            .call(LearningSimCommand::ResearchRead {
                request: selection.clone(),
            })
            .await;
        let selected = document
            .selected_learning_reference(&selection)
            .expect("exact original excerpt");
        let ordinal = serde_json::from_str::<Value>(&reservation).expect("query")["query_ordinal"]
            .as_u64()
            .expect("ordinal");
        let reply = worker
            .call(LearningSimCommand::SelectedReference {
                document: selected.clone(),
                query_ordinal: u16::try_from(ordinal).expect("ordinal"),
            })
            .await;
        let mut selected_result: Value = serde_json::from_str(&reply).expect("retain reply");
        assert_eq!(
            selected_result["reference_retained"], true,
            "{selected_result}"
        );
        selected_result["selected_reference"] =
            serde_json::to_value(&selected).expect("selected record");
        selected_result["model_understanding_verified"] = json!(false);
        result(&mut f, &call, &selected_result.to_string()).await;
        let candidate: kinetra_protocol::DanceCandidateInput =
            serde_json::from_value(json!({"reference_id":selected.digest(),"cues":[
        {"x_mm":20,"y_mm":0,"heading_milliradians":0,"arrive_ms":2200,"hold_ms":200},
        {"x_mm":-20,"y_mm":0,"heading_milliradians":0,"arrive_ms":4500,"hold_ms":200},
        {"x_mm":0,"y_mm":0,"heading_milliradians":0,"arrive_ms":7500,"hold_ms":500}]}))
            .expect("controlled candidate, not model learning");
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::SubmitDanceCandidate,
            serde_json::to_value(&candidate).expect("args"),
            3,
        )
        .await;
        let candidate_reply = worker
            .call(LearningSimCommand::Candidate {
                proposal: candidate,
            })
            .await;
        let accepted: Value = serde_json::from_str(&candidate_reply).expect("candidate");
        assert_eq!(accepted["candidate_accepted"], true, "{accepted}");
        let revision = accepted["candidate_revision"].as_u64().expect("revision");
        result(&mut f, &call, &candidate_reply).await;
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::TrialDanceCandidate,
            json!({"candidate_revision":revision}),
            4,
        )
        .await;
        let trial = worker.call(LearningSimCommand::Trial { revision }).await;
        assert_eq!(
            serde_json::from_str::<Value>(&trial).expect("trial")["trial_passed"],
            true,
            "{trial}"
        );
        result(&mut f, &call, &trial).await;
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::ExecuteDanceCandidate,
            json!({"candidate_revision":revision}),
            5,
        )
        .await;
        let formal = worker.call(LearningSimCommand::Execute { revision }).await;
        assert_eq!(
            serde_json::from_str::<Value>(&formal).expect("formal")["task_completed"],
            true,
            "{formal}"
        );
        result(&mut f, &call, &formal).await;
        assert!(worker.child.wait().await.expect("reaped").success());
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed");
        let h = history(&f);
        h.verify().expect("v6 closed history");
        let evidence = [
            crate::LearningReferenceSelectionEvidence {
                reservation: &refused_reservation,
                source_pin: None,
                document: None,
                owner_reply: None,
            },
            crate::LearningReferenceSelectionEvidence {
                reservation: &reservation,
                source_pin: Some(&pin),
                document: Some(&document),
                owner_reply: Some(&reply),
            },
        ];
        let proof = h
            .verify_learning_reference_selections(&original, &evidence)
            .expect("independent exact original binding and normalized delivery");
        assert_eq!(proof.retained(), 1);
        assert_eq!(proof.selections(), 2);
        assert!(
            h.verify_learning_reference_selections(&original, &[])
                .is_err()
        );
        let wrong = [
            crate::LearningReferenceSelectionEvidence {
                reservation: &refused_reservation,
                source_pin: None,
                document: None,
                owner_reply: None,
            },
            crate::LearningReferenceSelectionEvidence {
                reservation: &reservation,
                source_pin: Some("{}"),
                document: Some(&document),
                owner_reply: Some(&reply),
            },
        ];
        assert!(
            h.verify_learning_reference_selections(&original, &wrong)
                .is_err()
        );
        for field in [
            "query_ordinal",
            "original_query_deadline_nanos",
            "reference_retained_at_nanos",
            "permit",
        ] {
            let mut forged: Value = serde_json::from_str(&reply).expect("original owner reply");
            forged[field] = json!(0);
            let forged = forged.to_string();
            let changed = [
                crate::LearningReferenceSelectionEvidence {
                    reservation: &refused_reservation,
                    source_pin: None,
                    document: None,
                    owner_reply: None,
                },
                crate::LearningReferenceSelectionEvidence {
                    reservation: &reservation,
                    source_pin: Some(&pin),
                    document: Some(&document),
                    owner_reply: Some(&forged),
                },
            ];
            assert!(
                h.verify_learning_reference_selections(&original, &changed)
                    .is_err(),
                "{field}"
            );
        }
        if let Some(path) = std::env::var_os("KINETRA_SELECTED_REFERENCE_MODEL_EVIDENCE") {
            let path = PathBuf::from(path);
            std::fs::create_dir_all(&path).expect("export");
            for entry in std::fs::read_dir(&f.directory).expect("model originals") {
                let entry = entry.expect("entry");
                if entry.file_type().expect("type").is_file() {
                    std::fs::copy(entry.path(), path.join(entry.file_name()))
                        .expect("original copy");
                }
            }
            for (name, raw) in [
                ("bootstrap.wire.json", worker.bootstrap.clone()),
                ("source.pin.json", pin),
                ("reservation.wire.json", reservation),
                ("refused-reservation.wire.json", refused_reservation),
                ("owner-reference.wire.json", reply),
                ("trial.wire.json", trial),
                ("formal.wire.json", formal),
            ] {
                std::fs::write(path.join(name), raw).expect("evidence");
            }
            let boot: Value =
                serde_json::from_str(&worker.bootstrap).expect("original owner archive");
            let owner = PathBuf::from(
                boot["evidence_directory"]
                    .as_str()
                    .expect("original directory"),
            );
            let retained_owner = path.join("owner");
            std::fs::create_dir(&retained_owner).expect("new owner evidence");
            for entry in std::fs::read_dir(owner).expect("original owner files") {
                let entry = entry.expect("entry");
                if entry.file_type().expect("type").is_file() {
                    std::fs::copy(entry.path(), retained_owner.join(entry.file_name()))
                        .expect("original owner copy");
                }
            }
            let mut offset = 0;
            let mut body = String::new();
            loop {
                let s = document
                    .read_slice(document.metadata().handle(), offset, 4096)
                    .expect("full source");
                body.push_str(s.content_utf8());
                offset = s.next_offset();
                if s.reaches_end() {
                    break;
                }
            }
            std::fs::write(path.join("source.utf8"), body).expect("original body");
            std::fs::write(path.join("scope.json"),json!({"task":format!("{:032x}",f.scope.task_id().as_u128()),"session":format!("{:032x}",f.scope.session_id().as_u128()),"clock":format!("{:032x}",f.clock.get()),"actual_worker":true,"controlled_model":true,"controlled_source":true,"real_provider":false,"understanding":false,"learning":false}).to_string()).expect("scope");
        }
    });
}
#[test]
fn legacy_v5_never_gains_selection_tool() {
    let original =
        learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
            .expect("task");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let tools = AllowedTools::new(&[ToolKind::SelectResearchReference]).expect("tool");
    assert!(
        BrainConversation::for_learning_research_task(
            config,
            &original,
            "old v5",
            tools,
            Instant::now() + Duration::from_secs(3)
        )
        .is_err()
    );
}

#[path = "brain_record_learning_review_tests.rs"]
mod relevance_review;
