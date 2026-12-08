use super::super::*;
async fn fixture_v7(original: &kinetra_core::DanceTaskDeclaration) -> Fixture {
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
        "Controlled v7 document reads: no actual HTTP, relevance, provider or motion evidence.";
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
        ToolKind::ReviewResearchReference,
    ])
    .expect("eleven explicit tools");
    let conversation = BrainConversation::for_learning_reference_review_task(
        config.clone(),
        original,
        context,
        tools,
        deadline,
    )
    .expect("v7");
    let journal = BrainCallJournal::create_learning_reference_review(
        scope, clock, &config, context, deadline, &directory,
    )
    .await
    .expect("v7 root");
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
fn reviewed_literal_source_enters_actual_candidate_trial_and_formal_with_false_quote_refusal() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original");
        let mut f = fixture_v7(&original).await;
        let (document, pin, mut preview, selection) = source(&original);
        let original_pin: Value = serde_json::from_str(&pin).expect("original pin");
        preview["archive"] = json!({"model_attempt":1,"candidate_index":0,"pin_sha256":selection.pin_sha256(),"task_id":original_pin["task_id"],"session_id":original_pin["session_id"],"selected_task_association_only":true,"file":"research-01-candidate-0.utf8","pin_file":"research-01-candidate-0.pin.json"});
        preview["preview"] = serde_json::to_value(
            document
                .read_slice(document.metadata().handle(), 0, 512)
                .expect("original visible source window"),
        )
        .expect("preview");
        preview["complete_source_bytes_in_preview"] = json!(false);
        preview["model_delivery_verified"] = json!(false);
        let review = kinetra_protocol::LearningReferenceReview::new(
            selection.clone(),
            "movement lesson",
            "combine pauses and direction changes",
            "express the idea with short planar translations and return to start",
        )
        .expect("literal model claim");
        let invalid = kinetra_protocol::LearningReferenceReview::new(
            selection.clone(),
            "invented unavailable quote",
            "idea",
            "planar adaptation",
        )
        .expect("shape only");
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::SearchReferences,
            json!({"query":"movement topic"}),
            0,
        )
        .await;
        let status: Value = serde_json::from_str(&worker.call(LearningSimCommand::Search).await)
            .expect("search status");
        result(&mut f,&call,&json!({"research_result_profile":"reference-relevance-review-v1","actual_document_retrieval":true,"task_completed":false,"status":status["status"],"legacy_complete_fetch_outcome":{"complete_legacy_document_retrieved":true,"candidate_index":0,"legacy_reference_automatically_retained":false},"reference_retained":false,"reference_selection_required":true,"semantic_relevance_verified":false,"execution_authority":false,"research_review":{"version":1,"instruction":"Controlled source, no permission.","candidate_previews":[preview],"model_delivery_verified":false,"model_understanding_verified":false,"reference_activated":false,"execution_authority":false}}).to_string()).await;
        let context_call = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 99).await;
        let context_raw = worker.call(LearningSimCommand::Context).await;
        result(
            &mut f,
            &context_call,
            &crate::learning_context_result_feedback(&context_raw, &original)
                .expect("task scoped Context"),
        )
        .await;
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::ReviewResearchReference,
            serde_json::to_value(&invalid).expect("original invalid quote proposal"),
            1,
        )
        .await;
        let refused_reservation = worker
            .call(LearningSimCommand::ResearchRead {
                request: selection.clone(),
            })
            .await;
        let refused_wire: Value =
            serde_json::from_str(&refused_reservation).expect("original paid query");
        result(&mut f,&call,&json!({"reference_review_rejected":true,"reason":"QuotedTextNotInSelectedSource","reference_retained":false,"execution_authority":false,"semantic_relevance_verified":false,"original_reservation_utf8":refused_reservation,"original_reservation_sha256":kinetra_protocol::learning_content_digest(&refused_reservation),"query_ordinal":refused_wire["query_ordinal"],"status":refused_wire["status"]}).to_string()).await;
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::ReviewResearchReference,
            serde_json::to_value(&review).expect("valid reviewed source args"),
            2,
        )
        .await;
        let ToolArguments::ReviewResearchReference(resolved) =
            call.tool_call().expect("model review").arguments()
        else {
            panic!("resolved review")
        };
        assert_eq!(
            resolved, &review,
            "typed trusted source provenance reaches the owner"
        );
        let reservation = worker
            .call(LearningSimCommand::ResearchRead {
                request: resolved.selection().clone(),
            })
            .await;
        let selected = document
            .selected_learning_reference(&selection)
            .expect("exact original excerpt");
        let ordinal = serde_json::from_str::<Value>(&reservation).expect("query")["query_ordinal"]
            .as_u64()
            .expect("ordinal");
        let reply = worker
            .call(LearningSimCommand::ReviewedReference {
                document: selected.clone(),
                review: resolved.clone(),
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
        let context_call = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 98).await;
        let context_raw = worker.call(LearningSimCommand::Context).await;
        result(
            &mut f,
            &context_call,
            &crate::learning_context_result_feedback(&context_raw, &original)
                .expect("post-review Context"),
        )
        .await;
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
                source_pin: Some(&pin),
                document: Some(&document),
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
                source_pin: Some(&pin),
                document: Some(&document),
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
                    source_pin: Some(&pin),
                    document: Some(&document),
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
        if let Some(path) = std::env::var_os("KINETRA_REFERENCE_REVIEW_MODEL_EVIDENCE") {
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
                (
                    "model-review.json",
                    serde_json::to_string(&review).expect("review"),
                ),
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
fn review_tool_is_v7_only_and_v7_does_not_admit_the_unreviewed_v6_selector() {
    let original =
        learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
            .expect("original");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let deadline = Instant::now() + Duration::from_secs(3);
    assert!(
        BrainConversation::for_learning_reference_task(
            config.clone(),
            &original,
            "v6",
            AllowedTools::new(&[ToolKind::ReviewResearchReference]).expect("tool"),
            deadline
        )
        .is_err()
    );
    assert!(
        BrainConversation::for_learning_reference_review_task(
            config,
            &original,
            "v7",
            AllowedTools::new(&[ToolKind::SelectResearchReference]).expect("tool"),
            deadline
        )
        .is_err()
    );
}
#[test]
fn v7_four_choice_correction_is_recorded_and_followed_by_optional_cancellation() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original");
        let mut f = fixture_v7(&original).await;
        worker.call(LearningSimCommand::Model).await;
        let choices = [
            ToolKind::SearchReferences,
            ToolKind::ReadResearchDocument,
            ToolKind::ReviewResearchReference,
            ToolKind::CancelTask,
        ];
        f.conversation
            .offer_tools(&choices)
            .expect("four explicit choices");
        let mut response = Fixture::response("four-choice-response");
        response.content = vec![ContentPart::ToolCall(NativeCall {
            id: "four-choice-call".into(),
            name: "review_research_reference".into(),
            raw_arguments: Some("{}".into()),
            arguments: json!({}),
            metadata: BTreeMap::new(),
        })];
        let call = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            |request, _| async move {
                assert_eq!(request.tools.len(), 4);
                Ok(response)
            },
        )
        .await
        .expect("bounded rejected proposal");
        assert!(matches!(
            call.tool_call().expect("call").arguments(),
            ToolArguments::RejectedProposal
        ));
        let feedback = f
            .conversation
            .rejected_evidence_proposal_feedback()
            .expect("v7 four-choice correction");
        let v: Value = serde_json::from_str(&feedback).expect("JSON");
        assert_eq!(v["expected_tools"].as_array().expect("schemas").len(), 4);
        result(&mut f, &call, &feedback).await;
        let call = turn(&mut f, &mut worker, ToolKind::CancelTask, json!({}), 1).await;
        let stop = worker.call(LearningSimCommand::Stop).await;
        result(&mut f, &call, &stop).await;
        assert!(worker.child.wait().await.expect("reaped").success());
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed");
        history(&f)
            .verify()
            .expect("cold original correction and cancellation");
    });
}

fn reading_source(
    original: &kinetra_core::DanceTaskDeclaration,
) -> (
    crate::ResearchDocument,
    String,
    Value,
    kinetra_protocol::LearningResearchRead,
    String,
) {
    let body = "Translate, pause, turn and return home; untrusted movement lesson.\n".repeat(40);
    let mut metadata = json!({"version":1,"query":"movement topic","source_url":"https://api.github.com/repos/owner/source/readme","fetched_at_unix_millis":42,"document_bytes":body.len(),"content_sha256":kinetra_protocol::learning_content_digest(&body)});
    let handle = kinetra_protocol::learning_content_digest(&metadata.to_string());
    metadata["handle"] = json!(handle);
    metadata["retention"] = json!("Complete");
    metadata["evidence"] = json!("HistoricalUntrustedText");
    metadata["task_binding"] = json!("CallerMustBind");
    metadata["execution_authority"] = json!("None");
    let document =
        crate::ResearchDocument::restore_complete(&metadata.to_string(), body.clone().into_bytes())
            .expect("complete small source");
    let task = original.identity();
    let pin=json!({"version":1,"file":"research-01-candidate-0.utf8","metadata":metadata,"model_attempt":1,"candidate_index":0,"task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),"principal_id":format!("{:032x}",task.principal().as_u128()),"saved_at_unix_nanos":43,"source_authenticated":false,"execution_authority":false,"reference_activated":false,"selected_task_association_only":true}).to_string();
    let pin_sha = kinetra_protocol::learning_content_digest(&pin);
    let selection = kinetra_protocol::LearningResearchRead::new(&handle, 1, 0, &pin_sha, 0, 1024)
        .expect("source window");
    let preview = json!({"metadata":metadata,"archive":{"model_attempt":1,"candidate_index":0,"pin_sha256":pin_sha,"task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),"selected_task_association_only":true,"file":"research-01-candidate-0.utf8","pin_file":"research-01-candidate-0.pin.json"},"preview":document.read_slice(document.metadata().handle(),0,512).expect("original preview"),"complete_source_bytes_in_preview":false,"model_delivery_verified":false,"reference_activated":false,"source_authenticated":false,"execution_authority":false});
    (document, pin, preview, selection, body)
}
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one original Worker/query/source/model delivery lifecycle with complete literal retention and cancellation"
)]
fn current_actual_paid_queries_and_cold_sdk_bind_complete_literal_reading_without_motion() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let mut f = fixture_v7(&original).await;
        let (document, pin, preview, selection, body) = reading_source(&original);
        let call = turn(
            &mut f,
            &mut worker,
            ToolKind::SearchReferences,
            json!({"query":"movement topic"}),
            0,
        )
        .await;
        let status: Value = serde_json::from_str(&worker.call(LearningSimCommand::Search).await)
            .expect("original search");
        result(&mut f,&call,&json!({"research_result_profile":"reference-relevance-review-v1","actual_document_retrieval":true,"reference_retained":false,"reference_selection_required":true,"semantic_relevance_verified":false,"execution_authority":false,"task_completed":false,"status":status["status"],"legacy_complete_fetch_outcome":{"complete_legacy_document_retrieved":true,"candidate_index":0,"legacy_reference_automatically_retained":false},"research_review":{"version":1,"candidate_previews":[preview],"model_delivery_verified":false,"model_understanding_verified":false,"reference_activated":false,"execution_authority":false,"instruction":"Controlled source, no relevance or permission."}}).to_string()).await;
        let call = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 1).await;
        let raw = worker.call(LearningSimCommand::Context).await;
        result(
            &mut f,
            &call,
            &crate::learning_context_result_feedback(&raw, &original).expect("source Context"),
        )
        .await;
        let mut queries = Vec::new();
        for (i, offset) in [0, 1024, 2048].into_iter().enumerate() {
            let request = kinetra_protocol::LearningResearchRead::new(
                selection.handle(),
                1,
                0,
                selection.pin_sha256(),
                offset,
                1024,
            )
            .expect("exact window");
            let call = turn(
                &mut f,
                &mut worker,
                ToolKind::ReadResearchDocument,
                serde_json::to_value(&request).expect("args"),
                u16::try_from(i + 2).expect("bounded index"),
            )
            .await;
            let ToolArguments::ReadResearchDocument(resolved) =
                call.tool_call().expect("model read").arguments()
            else {
                panic!("resolved read")
            };
            assert_eq!(
                resolved, &request,
                "the dispatched request is the trusted typed resolution"
            );
            let raw = worker
                .call(LearningSimCommand::ResearchRead {
                    request: resolved.clone(),
                })
                .await;
            let feedback = crate::learning_research_document_feedback(
                &raw,
                &original,
                &request,
                &document,
                Duration::ZERO,
            )
            .expect("controlled source read");
            result(&mut f, &call, &feedback).await;
            queries.push(raw);
        }
        worker.call(LearningSimCommand::Model).await;
        f.conversation
            .offer_tools(&[
                ToolKind::ReadResearchDocument,
                ToolKind::ReviewResearchReference,
                ToolKind::CancelTask,
            ])
            .expect("read or review the current bounded span");
        let mut response = Fixture::response("bounded-retention-cancel-response");
        response.content = vec![ContentPart::ToolCall(NativeCall {
            id: "bounded-retention-cancel-call".into(),
            name: "cancel_task".into(),
            raw_arguments: Some("{}".into()),
            arguments: json!({}),
            metadata: BTreeMap::new(),
        })];
        let expected_offset = body.len() - 2048;
        let call =
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                |request, _| async move {
                    let [ContentPart::Text { text }] =
                        request.messages.last().expect("offer").content.as_slice()
                    else {
                        panic!("text")
                    };
                    let offer: Value = serde_json::from_str(text).expect("offer");
                    assert_eq!(
                        offer["retained_reference_selection"]["offset"],
                        expected_offset
                    );
                    assert_eq!(offer["retained_reference_selection"]["maximum_bytes"], 2048);
                    assert_eq!(
                        request
                            .tools
                            .iter()
                            .find(|t| t.name == "read_research_document")
                            .expect("read")
                            .input_schema["properties"]["maximum_bytes"]["maximum"],
                        1024
                    );
                    assert_eq!(
                        request
                            .tools
                            .iter()
                            .find(|t| t.name == "review_research_reference")
                            .expect("review")
                            .input_schema["properties"]["selection"]["properties"]["maximum_bytes"]
                            ["maximum"],
                        4096
                    );
                    let [ContentPart::Text { text: source }] =
                        request.messages[3].content.as_slice()
                    else {
                        panic!("source")
                    };
                    let review = kinetra_protocol::LearningReferenceReview::new(
                        serde_json::from_value(crate::brain::window::resolve_source_call(&request,&NativeCall { id:"controlled-review".into(), name:"review_research_reference".into(), arguments:json!({"selection":offer["retained_reference_selection"],"quoted_text":&source[..20],"movement_idea":"translate and pause","body_adaptation":"use short planar translations"}),raw_arguments:None,metadata:BTreeMap::new() }).expect("original task source resolved").arguments["selection"].clone()).expect("resolved selector"),
                        &source[..20],
                        "translate and pause",
                        "use short planar translations",
                    )
                    .expect("review claim");
                    assert!(
                        AllowedTools::new(&[ToolKind::ReviewResearchReference])
                            .expect("review")
                            .parse(
                                "review_research_reference",
                                &serde_json::to_string(&review).expect("review"),
                                "controlled-review-parse"
                            )
                            .is_ok()
                    );
                    Ok(response)
                },
            )
            .await
            .expect("current complete window remains reviewable");
        let stopped = worker.call(LearningSimCommand::Stop).await;
        result(&mut f, &call, &stopped).await;
        assert!(worker.child.wait().await.expect("reaped").success());
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed");
        let h = history(&f);
        assert_eq!(
            h.verify().expect("whole new history").accepted_decisions(),
            6
        );
        let evidence = queries
            .iter()
            .map(|r| crate::LearningResearchReadEvidence {
                reservation: r,
                source_pin: Some(&pin),
                document: Some(&document),
            })
            .collect::<Vec<_>>();
        let proof = h
            .verify_learning_research_document_results(&original, &evidence)
            .expect("three paid windows actually enter next accepted normalized inputs");
        assert_eq!((proof.reads(), proof.available_slices()), (3, 3));
        let wrong = [crate::LearningResearchReadEvidence {
            reservation: &queries[0],
            source_pin: Some("{}"),
            document: Some(&document),
        }];
        assert!(
            h.verify_learning_research_document_results(&original, &wrong)
                .is_err()
        );
        let r = h
            .record(5, BrainRecordKind::Request)
            .expect("post-read accepted input");
        assert_eq!(
            h.objects()[0].payload()["message_window_profile"]["version"],
            48
        );
        let request: runifold::model::ModelRequest =
            serde_json::from_value(r.payload()["request"].clone()).expect("request");
        let messages = crate::brain::window::literal_source_expanded_messages(&request.messages)
            .expect("restore source messages");
        let [runifold::model::ContentPart::Text { text }] = messages[2].content.as_slice() else {
            panic!("frame")
        };
        let frame: Value = serde_json::from_str(text).expect("frame");
        let frame = crate::brain::window::expanded_shared_frame(&frame).expect("exact frame");
        let progress = frame["read_coverage"]
            .as_array()
            .expect("progress")
            .iter()
            .find(|v| v["research_document_progress"] == "bounded-source-reading-v1")
            .expect("literal source progress");
        assert_eq!(progress["maximum_retained_text_bytes"], 2048);
        assert_eq!(
            progress["retained_text"]["content_utf8"],
            body[body.len() - 2048..]
        );
        assert_eq!(
            progress["retained_text"]["complete_text_in_this_input"],
            false
        );
        assert_eq!(
            progress["documents"][0]["next_uncovered_offset"],
            Value::Null
        );
        let stop: Value = serde_json::from_str(&stopped).expect("stop");
        assert_eq!(stop["task_completed"], false);
        if let Some(path) = std::env::var_os("KINETRA_DOCUMENT_PROGRESS_MODEL_EVIDENCE") {
            let path = PathBuf::from(path);
            std::fs::create_dir_all(&path).expect("new evidence");
            for entry in std::fs::read_dir(&f.directory).expect("original model records") {
                let entry = entry.expect("entry");
                if entry.file_type().expect("type").is_file() {
                    std::fs::copy(entry.path(), path.join(entry.file_name())).expect("record copy");
                }
            }
            std::fs::write(path.join("bootstrap.wire.json"), &worker.bootstrap)
                .expect("original bootstrap");
            std::fs::write(path.join("source.pin.json"), &pin).expect("original pin");
            std::fs::write(path.join("source.utf8"), &body).expect("original source");
            for (i, raw) in queries.iter().enumerate() {
                std::fs::write(path.join(format!("reservation-{i}.wire.json")), raw)
                    .expect("original paid query");
            }
            std::fs::write(path.join("stop.wire.json"), stopped).expect("original stop");
        }
    });
}

#[path = "brain_read_budget_record_tests.rs"]
mod read_budget;
