//! Explicit rejection-only v3; captured provider data through controlled callbacks.
use super::*;
use crate::tools::{PROPOSAL_REJECTION_KEY, ProposalMode};
#[derive(Clone, Copy)]
enum Version {
    V2,
    V3,
}
async fn fixture_recovery(
    original: &kinetra_core::DanceTaskDeclaration,
    version: Version,
) -> Fixture {
    let tools = AllowedTools::new(&[ToolKind::ReadContext, ToolKind::DiscoverCapabilities])
        .expect("read-only surface");
    fixture_recovery_tools(original, version, tools).await
}
async fn fixture_recovery_tools(
    original: &kinetra_core::DanceTaskDeclaration,
    version: Version,
    tools: AllowedTools,
) -> Fixture {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!("kinetra-learning-context-recovery-{nonce}"));
    let identity = original.identity();
    let scope = BrainRecordScope::new(identity.id(), identity.session()).expect("scope");
    let clock = ClockId::new(nonce).expect("clock");
    let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
    let context =
        "Controlled unknown proposal rejection; never aliases, provider calls or execution.";
    let deadline = Instant::now() + Duration::from_secs(30);
    let create = match version {
        Version::V2 => BrainConversation::for_learning_context_window_task,
        Version::V3 => BrainConversation::for_learning_context_recovery_task,
    };
    let conversation =
        create(config.clone(), original, context, tools, deadline).expect("explicit version");
    let journal = match version {
        Version::V2 => {
            BrainCallJournal::create_learning_context_window(
                scope, clock, &config, context, deadline, &directory,
            )
            .await
        }
        Version::V3 => {
            BrainCallJournal::create_learning_context_recovery(
                scope, clock, &config, context, deadline, &directory,
            )
            .await
        }
    }
    .expect("versioned root");
    Fixture {
        directory,
        scope,
        clock,
        conversation,
        journal,
    }
}
fn captured_unknown() -> ModelResponse {
    let captured: ModelResponse = serde_json::from_str(include_str!(
        "learning_context_actual_unknown_proposal.json"
    ))
    .expect("original provider fixture");
    let mut response = Fixture::response("controlled-captured-unknown");
    response.content = captured.content;
    response
}
async fn respond(f: &mut Fixture, response: ModelResponse) -> Result<ModelTurn, OpenAiError> {
    f.conversation
        .offer_tools(&[ToolKind::ReadContext])
        .expect("only original Context");
    crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async move {
        Ok(response)
    })
    .await
}
#[test]
fn actual_unknown_candidate_name_is_rejected_without_dispatch_then_context_consumes_original_budget()
 {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let mut f = fixture_recovery(&original, Version::V3).await;
        assert!(f.conversation.rejected_proposal_feedback().is_err());
        let charge: serde_json::Value =
            serde_json::from_str(&worker.call(LearningSimCommand::Model).await).expect("charge");
        assert_eq!(charge["reserved"], "model");
        let turn = respond(&mut f, captured_unknown())
            .await
            .expect("controlled rejection data");
        assert!(matches!(
            turn.tool_call().expect("one original call").arguments(),
            ToolArguments::RejectedProposal
        ));
        let feedback = f
            .conversation
            .rejected_proposal_feedback()
            .expect("single trusted offered schema");
        let rejection: serde_json::Value =
            serde_json::from_str(&feedback).expect("correction data");
        assert_eq!(rejection["executed"], false);
        assert_eq!(rejection["proposal_rejected"], true);
        assert_eq!(rejection["expected_tool"], "read_context");
        assert_eq!(
            rejection["expected_arguments_schema"]["additionalProperties"],
            false
        );
        result(&mut f, &turn, &feedback).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::ReadContext, 1).await;
        let raw = worker.call(LearningSimCommand::Context).await;
        let wire: serde_json::Value = serde_json::from_str(&raw).expect("actual original Context");
        assert_eq!(wire["status"]["model_calls"], 2);
        assert_eq!(wire["status"]["queries"], 1);
        assert_eq!(wire["status"]["candidates"], 0);
        assert_eq!(wire["status"]["motions"], 0);
        let projected =
            crate::learning_context_result_feedback(&raw, &original).expect("original outcome");
        result(&mut f, &turn, &projected).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::DiscoverCapabilities, 2).await;
        let body = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &turn, &body).await;
        worker.call(LearningSimCommand::Stop).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(5), worker.child.wait())
                .await
                .expect("bounded reap")
                .expect("exit")
                .success()
        );
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("close");
        let h = history(&f);
        assert_eq!(
            h.verify_learning_context_recovery_results(&original, std::slice::from_ref(&raw))
                .expect("cold v3 association"),
            1
        );
        assert!(
            h.verify_learning_context_results(&original, std::slice::from_ref(&raw))
                .is_err()
        );
        assert!(
            h.verify_learning_context_recovery_results(&original, &[])
                .is_err()
        );
        let request = f.read("attempt-01-request.json");
        let messages = request.payload()["request"]["messages"]
            .as_array()
            .expect("messages");
        assert!(
            messages
                .iter()
                .flat_map(|m| m["content"].as_array().expect("content"))
                .any(|p| p["type"] == "tool_result"
                    && p["is_error"] == true
                    && p["content"][0]["text"] == feedback)
        );
        let budget = h.verify().expect("whole original accounting");
        assert_eq!(budget.reserved_tokens(), 30000);
        retain(
            &worker.bootstrap,
            &raw,
            &projected,
            &f,
            "KINETRA_LEARNING_CONTEXT_RECOVERY_EVIDENCE",
            None,
        )
        .await;
        println!(
            "learning_context_recovery actual_worker=true captured_unknown_name=true normalized_fixture=true unknown_never_aliased=true correction_error_feedback=true original_models=3 original_reservations=30000 original_queries=2 motions=0 next_context_accepted=true real_provider=false"
        );
    });
}
#[test]
fn v2_unknown_tool_remains_fatal_and_v3_v2_roots_never_mix_before_callback() {
    run(async {
        let original =
            learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
                .expect("original");
        let mut legacy = fixture_recovery(&original, Version::V2).await;
        assert!(matches!(
            respond(&mut legacy, captured_unknown()).await,
            Err(OpenAiError::InvalidTool)
        ));
        legacy
            .journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("failed old root");
        assert_eq!(
            history(&legacy)
                .verify()
                .expect("old rejection still valid")
                .accepted_decisions(),
            0
        );
        for version in [Version::V2, Version::V3] {
            let mut f = fixture_recovery(&original, version).await;
            f.conversation.rules.proposals = match version {
                Version::V2 => ProposalMode::RejectUnknown,
                Version::V3 => ProposalMode::Strict,
            };
            let called = std::cell::Cell::new(false);
            let result =
                crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| {
                    called.set(true);
                    async { Ok(captured_unknown()) }
                })
                .await;
            assert!(result.is_err());
            assert!(!called.get());
            assert!(!f.directory.join("attempt-00-request.json").exists());
            f.journal
                .close(BrainJournalEnd::CallerFailed)
                .await
                .expect("mismatch closure");
        }
    });
}
#[test]
fn v3_request_recovery_marker_is_closed_required_and_cannot_be_injected_into_v2() {
    run(async {
        let original =
            learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
                .expect("original");
        let mut f = fixture_recovery(&original, Version::V3).await;
        respond(&mut f, captured_unknown())
            .await
            .expect("rejection data");
        let root = f.read("root.json");
        let request = f.read("attempt-00-request.json");
        crate::brain_record::profile::request(&root, &request).expect("original marker");
        for value in [
            None,
            Some(json!({"version":1})),
            Some(json!({"version":2,"unknown_function":"execute"})),
        ] {
            let mut changed = f.read("attempt-00-request.json");
            let metadata = changed.0.payload["request"]["metadata"]
                .as_object_mut()
                .expect("metadata");
            if let Some(value) = value {
                metadata.insert(PROPOSAL_REJECTION_KEY.into(), value);
            } else {
                metadata.remove(PROPOSAL_REJECTION_KEY);
            }
            assert!(crate::brain_record::profile::request(&root, &changed).is_err());
        }
        let mut old = f.read("root.json");
        old.0.payload["conversation_profile"]["name"] = json!("bounded-learning-context-v2");
        assert!(crate::brain_record::profile::request(&old, &request).is_err());
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("unexecuted close");
    });
}
#[test]
fn v3_unknown_names_never_become_known_actions_and_bad_identifiers_or_parallel_calls_still_fail() {
    run(async {
        let original =
            learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
                .expect("original");
        for name in [
            "invoke_skill",
            "write_motor",
            "MotorCommand",
            "../motor",
            "motor-command",
            "",
        ] {
            let mut f = fixture_recovery(&original, Version::V3).await;
            let mut response = captured_unknown();
            let ContentPart::ToolCall(call) = &mut response.content[0] else {
                panic!("original call")
            };
            name.clone_into(&mut call.name);
            let result = respond(&mut f, response).await;
            if [
                "invoke_skill",
                "write_motor",
                "MotorCommand",
                "motor-command",
            ]
            .contains(&name)
            {
                assert!(matches!(
                    result
                        .expect("non-executing data")
                        .tool_call()
                        .expect("call")
                        .arguments(),
                    ToolArguments::RejectedProposal
                ));
            } else {
                assert!(matches!(result, Err(OpenAiError::InvalidTool)));
            }
            f.journal
                .close(BrainJournalEnd::CallerFailed)
                .await
                .expect("close");
        }
        for length in [64, 65] {
            let mut f = fixture_recovery(&original, Version::V3).await;
            let mut response = captured_unknown();
            let ContentPart::ToolCall(call) = &mut response.content[0] else {
                panic!("call")
            };
            call.name = "x".repeat(length);
            let result = respond(&mut f, response).await;
            if length == 64 {
                assert!(matches!(
                    result
                        .expect("bounded rejection")
                        .tool_call()
                        .expect("call")
                        .arguments(),
                    ToolArguments::RejectedProposal
                ));
            } else {
                assert!(matches!(result, Err(OpenAiError::InvalidTool)));
            }
            f.journal
                .close(BrainJournalEnd::CallerFailed)
                .await
                .expect("name bound");
        }
        for parallel in [false, true] {
            let mut f = fixture_recovery(&original, Version::V3).await;
            let mut response = captured_unknown();
            if parallel {
                response.content.push(response.content[0].clone());
            } else {
                let ContentPart::ToolCall(call) = &mut response.content[0] else {
                    panic!("call")
                };
                call.id.clear();
            }
            assert!(respond(&mut f, response).await.is_err());
            f.journal
                .close(BrainJournalEnd::CallerFailed)
                .await
                .expect("fatal closure");
        }
    });
}

#[test]
fn unknown_rejection_keeps_raw_json_consistency_and_single_offered_feedback_checks() {
    run(async {
        let original =
            learning_context_declaration(include_str!("learning_context_actual_bootstrap.json"))
                .expect("original");
        for raw in ["{", "{\"x\":1,\"x\":2}", "{\"different\":true}"] {
            let mut f = fixture_recovery(&original, Version::V3).await;
            let mut response = captured_unknown();
            let ContentPart::ToolCall(call) = &mut response.content[0] else {
                panic!("original call")
            };
            call.raw_arguments = Some(raw.into());
            assert!(respond(&mut f, response).await.is_err());
            assert!(f.conversation.rejected_proposal_feedback().is_err());
            f.journal
                .close(BrainJournalEnd::CallerFailed)
                .await
                .expect("failed original");
        }
        let mut f = fixture_recovery(&original, Version::V3).await;
        f.conversation
            .offer_tools(&[ToolKind::ReadContext, ToolKind::DiscoverCapabilities])
            .expect("two read tools");
        crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
            Ok(captured_unknown())
        })
        .await
        .expect("rejected data");
        assert!(f.conversation.rejected_proposal_feedback().is_err());
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("bounded stop");
    });
}

async fn rejected_body(worker: &mut Worker) {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("learning_context_actual_passed.json"))
            .expect("source fixture");
    let document = fixture["source_materials"]
        .as_array()
        .expect("materials")
        .iter()
        .find(|m| m["kind"] == "Reference")
        .expect("reference")["document_json"]
        .as_str()
        .expect("original bytes");
    let document: kinetra_protocol::FetchedLearningReference =
        serde_json::from_str(document).expect("controlled source");
    let reference_id = document.digest.clone();
    worker.call(LearningSimCommand::Search).await;
    worker
        .call(LearningSimCommand::Reference { document })
        .await;
    let candidate_input = kinetra_protocol::DanceCandidateInput {
        reference_id,
        cues: vec![
            kinetra_protocol::DanceCueInput {
                x_mm: 300,
                y_mm: 200,
                heading_milliradians: 300,
                arrive_ms: 1500,
                hold_ms: 500,
            },
            kinetra_protocol::DanceCueInput {
                x_mm: -200,
                y_mm: 200,
                heading_milliradians: -300,
                arrive_ms: 3500,
                hold_ms: 600,
            },
            kinetra_protocol::DanceCueInput {
                x_mm: 300,
                y_mm: -300,
                heading_milliradians: 200,
                arrive_ms: 5500,
                hold_ms: 700,
            },
            kinetra_protocol::DanceCueInput {
                x_mm: 0,
                y_mm: 0,
                heading_milliradians: 0,
                arrive_ms: 8000,
                hold_ms: 0,
            },
        ],
    };
    let rejected: serde_json::Value = serde_json::from_str(
        &worker
            .call(LearningSimCommand::Candidate {
                proposal: candidate_input,
            })
            .await,
    )
    .expect("actual body rejection");
    assert_eq!(rejected["proposal_rejected"], true);
    assert_eq!(rejected["executed"], false);
    assert_eq!(rejected["status"]["candidate_revision"], 1);
    assert_eq!(rejected["status"]["candidates"], 1);
    assert_eq!(rejected["status"]["motions"], 0);
}

async fn controlled_feedback_candidate(
    worker: &mut Worker,
) -> (serde_json::Value, kinetra_protocol::DanceCandidateInput) {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("learning_context_actual_passed.json"))
            .expect("reference fixture");
    let source = fixture["source_materials"]
        .as_array()
        .expect("sources")
        .iter()
        .find(|v| v["kind"] == "Reference")
        .expect("reference")["document_json"]
        .as_str()
        .expect("bytes");
    let document: kinetra_protocol::FetchedLearningReference =
        serde_json::from_str(source).expect("controlled reference");
    let reference_id = document.digest.clone();
    worker.call(LearningSimCommand::Search).await;
    worker
        .call(LearningSimCommand::Reference { document })
        .await;
    // Controlled integer-distance timing failure, not a provider-generated proposal.
    let arguments = json!({"reference_id":reference_id,"cues":[
        {"x_mm":100,"y_mm":0,"heading_milliradians":400,"arrive_ms":500,"hold_ms":100},
        {"x_mm":-100,"y_mm":0,"heading_milliradians":0,"arrive_ms":2000,"hold_ms":100},
        {"x_mm":0,"y_mm":0,"heading_milliradians":0,"arrive_ms":8000,"hold_ms":0}
    ]});
    let candidate: kinetra_protocol::DanceCandidateInput =
        serde_json::from_value(arguments.clone()).expect("typed original cues");
    (arguments, candidate)
}
fn assert_feedback_body_rejection(rejected: &serde_json::Value) {
    assert_eq!(
        rejected["candidate_feasibility"]["transit_shortfall_cues"],
        json!([0, 1])
    );
    assert_eq!(rejected["status"]["candidates"], 1);
    assert_eq!(rejected["status"]["candidate_revision"], 1);
    assert!(
        rejected["reason"]
            .as_str()
            .expect("reason")
            .contains("ImpossibleTiming(0)")
    );
    assert_eq!(rejected["status"]["motions"], 0);
}
#[test]
fn actual_worker_rejected_candidate_feedback_is_lossless_in_next_accepted_v8_request() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let (arguments, candidate) = controlled_feedback_candidate(&mut worker).await;
        let tools = AllowedTools::new(&[ToolKind::SubmitDanceCandidate, ToolKind::ReadContext])
            .expect("bounded surface");
        let mut f = fixture_recovery_tools(&original, Version::V3, tools).await;
        f.conversation
            .offer_tools(&[ToolKind::SubmitDanceCandidate])
            .expect("candidate only");
        let charge: serde_json::Value =
            serde_json::from_str(&worker.call(LearningSimCommand::Model).await).expect("paid call");
        assert_eq!(charge["reserved"], "model");
        let mut response = Fixture::response("controlled-candidate-feedback");
        response.content = vec![ContentPart::ToolCall(NativeCall {
            id: "controlled-candidate-feedback-call".into(),
            name: ToolKind::SubmitDanceCandidate.name().into(),
            raw_arguments: Some(arguments.to_string()),
            arguments,
            metadata: BTreeMap::new(),
        })];
        let turn = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            |_, _| async move { Ok(response) },
        )
        .await
        .expect("recorded proposal");
        let raw = worker
            .call(LearningSimCommand::Candidate {
                proposal: candidate,
            })
            .await;
        let rejected: serde_json::Value = serde_json::from_str(&raw).expect("actual rejection");
        assert_feedback_body_rejection(&rejected);
        result(&mut f, &turn, &raw).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::ReadContext, 1).await;
        let context = worker.call(LearningSimCommand::Context).await;
        let projected =
            crate::learning_context_result_feedback(&context, &original).expect("original context");
        result(&mut f, &turn, &projected).await;
        worker.call(LearningSimCommand::Stop).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(5), worker.child.wait())
                .await
                .expect("bounded reap")
                .expect("exit")
                .success()
        );
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed history");
        let h = history(&f);
        let usage = h.verify().expect("public closed history");
        assert_eq!(usage.accepted_decisions(), 2);
        assert_eq!(usage.confirmed_feedback(), 2);
        assert_eq!(usage.reserved_tokens(), 20000);
        let request = f.read("attempt-01-request.json");
        let model: runifold::model::ModelRequest =
            serde_json::from_value(request.payload()["request"].clone()).expect("recorded request");
        let ContentPart::ToolResult(reply) = &model.messages[3].content[0] else {
            panic!("original feedback")
        };
        let ContentPart::Text { text } = &reply.content[0] else {
            panic!("text")
        };
        let packed: serde_json::Value = serde_json::from_str(text).expect("packed feedback");
        assert_eq!(
            packed["tool_result_projection"],
            "learning-candidate-feedback-lossless-v1"
        );
        assert_eq!(
            crate::brain::window::expand_learning_result(&packed).expect("original restored"),
            rejected
        );
        retain(
            &worker.bootstrap,
            &raw,
            &raw,
            &f,
            "KINETRA_LEARNING_FEEDBACK_WINDOW_EVIDENCE",
            None,
        )
        .await;
        println!(
            "learning_feedback_worker actual_worker=true controlled_normalized_model=true controlled_cues=true offline_reference=true root_window=8 next_accepted_request=true original_result_restored=true original_models=2 reserved=20000 candidates=1 motions=0 provider=false"
        );
    });
}
#[test]
fn rejected_body_candidate_preserves_burned_revision_without_inventing_acceptance_in_next_context()
{
    run(async {
        let mut worker = Worker::open().await;
        let original =
            learning_context_declaration(&worker.bootstrap).expect("independent original task");
        rejected_body(&mut worker).await;
        let mut f = fixture_recovery(&original, Version::V3).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::ReadContext, 0).await;
        let raw = worker.call(LearningSimCommand::Context).await;
        let projected = crate::learning_context_result_feedback(&raw, &original)
            .expect("valid rejected-attempt context");
        let value: serde_json::Value =
            serde_json::from_str(&projected).expect("complete projection");
        assert!(value["original_packet"]["current"].is_null());
        assert_eq!(value["original_packet"]["usage"][6], 1);
        assert!(
            !value["source_materials"]
                .as_array()
                .expect("sources")
                .iter()
                .any(|m| m["kind"] == "Candidate")
        );
        result(&mut f, &turn, &projected).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::DiscoverCapabilities, 1).await;
        let body = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &turn, &body).await;
        worker.call(LearningSimCommand::Stop).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(5), worker.child.wait())
                .await
                .expect("bounded reap")
                .expect("exit")
                .success()
        );
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed source");
        assert_eq!(
            history(&f)
                .verify_learning_context_recovery_results(&original, std::slice::from_ref(&raw))
                .expect("next normalized consumption"),
            1
        );
        let mut forged: serde_json::Value = serde_json::from_str(&raw).expect("original wire");
        forged["status"]["candidate_revision"] = json!(2);
        assert!(crate::learning_context_result_feedback(&forged.to_string(), &original).is_err());
        retain(
            &worker.bootstrap,
            &raw,
            &projected,
            &f,
            "KINETRA_LEARNING_CONTEXT_REJECTED_CANDIDATE_EVIDENCE",
            None,
        )
        .await;
        println!(
            "learning_context_rejected_candidate actual_worker=true body_rejected=true candidate_credit=1 reported_revision=1 accepted_candidate_absent=true current_candidate_absent=true original_models=2 original_queries=2 next_normalized_request=true motions=0 provider=false"
        );
    });
}

#[test]
fn actual_worker_lossless_context_preserves_body_configuration_and_next_accepted_request() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("original task");
        let mut f = fixture_recovery(&original, Version::V3).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::DiscoverCapabilities, 0).await;
        let body = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &turn, &body).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::ReadContext, 1).await;
        let raw = worker.call(LearningSimCommand::Context).await;
        let projected = crate::learning_context_result_feedback(&raw, &original)
            .expect("complete original reply");
        result(&mut f, &turn, &projected).await;
        let turn = proposal(&mut f, &mut worker, ToolKind::DiscoverCapabilities, 2).await;
        let next = worker.call(LearningSimCommand::Body).await;
        result(&mut f, &turn, &next).await;
        worker.call(LearningSimCommand::Stop).await;
        assert!(
            tokio::time::timeout(Duration::from_secs(5), worker.child.wait())
                .await
                .expect("bounded reap")
                .expect("exit")
                .success()
        );
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original closure");
        let h = history(&f);
        assert_eq!(
            h.verify_learning_context_recovery_results(&original, std::slice::from_ref(&raw))
                .expect("exact reconstructed next normalized result"),
            1
        );
        let budget = h.verify().expect("original history");
        assert_eq!(budget.reserved_tokens(), 30000);
        let root = f.read("root.json");
        let record = f.read("attempt-02-request.json");
        assert_eq!(root.payload()["message_window_profile"]["version"], 8);
        let request: runifold::model::ModelRequest =
            serde_json::from_value(record.payload()["request"].clone())
                .expect("actual normalized request");
        let manifest = &request.metadata["kinetra_state_window"];
        assert_eq!(
            manifest["context_linked_execution_profiles"]
                .as_array()
                .expect("immutable link")
                .len(),
            1
        );
        assert_eq!(
            manifest["lossless_learning_contexts"]
                .as_array()
                .expect("lossless context")
                .len(),
            1
        );
        let original_messages = &f.conversation.messages[..6];
        crate::brain::window::verify(&root, &request, original_messages)
            .expect("declared v8 replay");
        let mut old_v7 = f.read("root.json");
        old_v7.0.payload["message_window_profile"] =
            crate::brain::window::learning_compact_profile();
        assert!(crate::brain::window::verify(&old_v7, &request, original_messages).is_err());
        let mut legacy = f.read("root.json");
        legacy.0.payload["message_window_profile"] = crate::brain::window::learning_profile();
        assert!(crate::brain::window::verify(&legacy, &request, original_messages).is_err());
        let mut wrong = root;
        wrong.0.payload["conversation_profile"]["name"] = json!("bounded-learning-context-v2");
        assert!(crate::brain::window::recorded(&wrong).is_err());
        retain(
            &worker.bootstrap,
            &raw,
            &projected,
            &f,
            "KINETRA_LEARNING_CONTEXT_LOSSLESS_EVIDENCE",
            None,
        )
        .await;
        println!(
            "learning_context_lossless_worker actual_worker=true root_window=8 original_projection_exact=true immutable_body_profile_linked=true normalized_next_request_accepted=true original_models=3 original_reservations=30000 original_queries=3 motions=0 legacy_mixed_request_refused=true provider=false"
        );
    });
}
