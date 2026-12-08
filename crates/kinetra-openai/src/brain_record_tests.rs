use crate::*;
use kinetra_core::{ClockId, SessionId, TaskId};
use runifold::model::{
    ContentPart, FinishReason, ModelError, ModelErrorKind, ModelResponse, ModelUsage,
    ReasoningPart, ToolCall as NativeCall,
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
struct Fixture {
    directory: PathBuf,
    scope: BrainRecordScope,
    clock: ClockId,
    conversation: BrainConversation,
    journal: BrainCallJournal,
}
impl Fixture {
    async fn new() -> Self {
        Self::with_tools(&[ToolKind::ReadState]).await
    }
    async fn with_tools(tools: &[ToolKind]) -> Self {
        Self::with_original(tools, None, None).await
    }
    async fn with_original(
        tools: &[ToolKind],
        original_scope: Option<BrainRecordScope>,
        original_directory: Option<PathBuf>,
    ) -> Self {
        Self::with_context(
            tools,
            original_scope,
            original_directory,
            "controlled fixture, not live API or hardware evidence",
        )
        .await
    }
    async fn with_context(
        tools: &[ToolKind],
        original_scope: Option<BrainRecordScope>,
        original_directory: Option<PathBuf>,
        context: &str,
    ) -> Self {
        Self::with_mode(tools, original_scope, original_directory, context, false).await
    }
    async fn learning(tools: &[ToolKind]) -> Self {
        Self::with_mode(
            tools,
            None,
            None,
            "controlled learning recording fixture, no provider or physical execution",
            true,
        )
        .await
    }
    async fn with_mode(
        tools: &[ToolKind],
        original_scope: Option<BrainRecordScope>,
        original_directory: Option<PathBuf>,
        context: &str,
        learning: bool,
    ) -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let directory = original_directory.unwrap_or_else(|| {
            std::env::temp_dir().join(format!(
                "kinetra-brain-record-{}-{:?}-{unique}",
                std::process::id(),
                std::thread::current().id()
            ))
        });
        let scope = original_scope.unwrap_or_else(|| {
            BrainRecordScope::new(TaskId::from_u128(unique), SessionId::from_u128(unique + 1))
                .expect("scope")
        });
        let clock = ClockId::new(unique + 2).expect("clock id");
        let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
        let deadline = Instant::now() + Duration::from_secs(60);
        let tools = AllowedTools::new(tools).expect("tools");
        let conversation = if learning {
            BrainConversation::for_learning_task(config.clone(), scope, context, tools, deadline)
        } else {
            BrainConversation::for_task(config.clone(), scope, context, tools, deadline)
        }
        .expect("conversation");
        let journal = if learning {
            BrainCallJournal::create_learning(scope, clock, &config, context, deadline, &directory)
                .await
        } else {
            BrainCallJournal::create(scope, clock, &config, context, deadline, &directory).await
        }
        .expect("root");
        Self {
            directory,
            scope,
            clock,
            conversation,
            journal,
        }
    }
    fn response(id: &str) -> ModelResponse {
        ModelResponse {
            id: Some(id.into()),
            model: BrainConfig::new(BrainProvider::OpenAi, "fixture-model")
                .expect("config")
                .reference(),
            content: vec![ContentPart::ToolCall(NativeCall {
                id: "call_fixture".into(),
                name: "read_state".into(),
                arguments: json!({"query":"world_scene"}),
                raw_arguments: Some(r#"{"query":"world_scene"}"#.into()),
                metadata: BTreeMap::new(),
            })],
            finish_reason: FinishReason::ToolCalls,
            usage: ModelUsage::default(),
            warnings: vec![],
            provider_metadata: BTreeMap::new(),
            provider_events: vec![],
        }
    }
    fn read(&self, name: &str) -> BrainRecord {
        BrainRecord::read(&self.directory.join(name), self.scope, self.clock)
            .expect("reopened record")
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!(
                "failed model record fixture retained: {}",
                self.directory.display()
            );
            return;
        }
        std::fs::remove_dir_all(&self.directory).expect("remove owned fixture");
    }
}
fn run(work: impl std::future::Future<Output = ()>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(work);
    runtime.shutdown_timeout(Duration::from_secs(5));
}
#[test]
fn original_request_is_reopened_before_provider_and_results_before_continuation() {
    run(async {
        let mut f = Fixture::new().await;
        let response = Fixture::response("response_0");
        let original = serde_json::to_value(&response).expect("response");
        let path = f.directory.join("attempt-00-request.json");
        let scope = f.scope;
        let clock = f.clock;
        let turn = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |request, context| async move {
                let record =
                    BrainRecord::read(&path, scope, clock).expect("request exists before provider");
                assert_eq!(
                    record.payload()["request"],
                    serde_json::to_value(request).expect("request")
                );
                assert_eq!(
                    record.payload()["runifold_invocation"],
                    context.invocation_id().to_string()
                );
                assert_eq!(record.payload()["admission_turns"], 1);
                Ok(response)
            },
        )
        .await
        .expect("durable proposal");
        assert_eq!(f.read("attempt-00-response.json").payload(), &original);
        assert_eq!(
            f.read("attempt-00-decision.json").payload()["accepted"],
            true
        );
        assert!(
            f.conversation
                .submit_tool_result("call_fixture", "bypass")
                .is_err()
        );
        assert!(
            f.conversation
                .submit_tool_result_recorded(&mut f.journal, "wrong", "{}")
                .await
                .is_err()
        );
        assert!(!f.directory.join("attempt-00-tool-result.json").exists());
        let feedback = "original trusted feedback\nwith exact whitespace";
        f.conversation
            .submit_tool_result_recorded(
                &mut f.journal,
                turn.tool_call().expect("tool").call_id(),
                feedback,
            )
            .await
            .expect("recorded result");
        assert_eq!(
            f.read("attempt-00-tool-result.json").payload()["original_result"],
            feedback
        );
        assert!(
            f.conversation
                .submit_tool_result_recorded(&mut f.journal, "call_fixture", "again")
                .await
                .is_err()
        );
        let response = Fixture::response("response_1");
        let error=crate::brain_record_call::respond(&mut f.conversation,&mut f.journal, move |request,_| async move {
        assert!(request.messages.iter().flat_map(|m| &m.content).any(|p| matches!(p,ContentPart::ToolResult(r) if r.content.iter().any(|p|matches!(p,ContentPart::Text { text } if text == feedback)))));
        Ok(response)
    }).await.expect_err("duplicate original call rejected");
        assert!(matches!(error, OpenAiError::ToolIdentity));
        assert_eq!(
            f.read("attempt-01-decision.json").payload()["accepted"],
            false
        );
        assert_eq!(f.journal.attempts(), 2);
        assert!(f.journal.is_poisoned());
    });
}
#[test]
fn file_faults_never_release_proposal_or_reset_original_quota() {
    run(async {
        for suffix in ["request", "response", "decision"] {
            let mut f = Fixture::new().await;
            let response = Fixture::response("response_0");
            let collision = f.directory.join(format!("attempt-00-{suffix}.json"));
            std::fs::write(&collision, b"existing original").expect("collision");
            let entered = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let observed = entered.clone();
            assert!(
                crate::brain_record_call::respond(
                    &mut f.conversation,
                    &mut f.journal,
                    move |_, _| async move {
                        observed.store(true, std::sync::atomic::Ordering::SeqCst);
                        Ok(response)
                    }
                )
                .await
                .is_err()
            );
            assert_eq!(
                entered.load(std::sync::atomic::Ordering::SeqCst),
                suffix != "request"
            );
            assert_eq!(
                std::fs::read(collision).expect("original retained"),
                b"existing original"
            );
            assert_eq!(f.conversation.usage().turns, 1);
            assert!(f.journal.is_poisoned());
            assert!(
                crate::brain_record_call::respond(
                    &mut f.conversation,
                    &mut f.journal,
                    |_, _| async { panic!("poisoned retry reached provider") }
                )
                .await
                .is_err()
            );
            assert_eq!(f.conversation.usage().turns, 1);
        }
    });
}
#[test]
fn late_response_is_recorded_but_cancellation_cannot_release_proposal() {
    run(async {
        let mut f = Fixture::new().await;
        let response = Fixture::response("late");
        let cancel = f.conversation.cancellation();
        assert!(matches!(
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                move |_, _| async move {
                    cancel.cancel();
                    Ok(response)
                }
            )
            .await,
            Err(OpenAiError::Cancelled)
        ));
        assert_eq!(
            f.read("attempt-00-decision.json").payload()["rejection"],
            "cancelled"
        );
        assert!(f.journal.is_poisoned());
    });
}
#[test]
fn failure_category_excludes_provider_message_and_plain_reasoning_is_never_saved() {
    run(async {
        let mut f = Fixture::new().await;
        assert!(
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                Err(ModelError::local(
                    ModelErrorKind::Transport,
                    "fixture-secret-never-save",
                ))
            })
            .await
            .is_err()
        );
        assert!(
            !std::fs::read_to_string(f.directory.join("attempt-00-provider-failure.json"))
                .expect("failure")
                .contains("fixture-secret")
        );
        let mut f = Fixture::new().await;
        let mut response = Fixture::response("reasoning");
        response.content.push(ContentPart::Reasoning(ReasoningPart {
            text: Some("private reasoning fixture".into()),
            signature: None,
            redacted: false,
            provider_data: vec![],
        }));
        assert!(
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                move |_, _| async move { Ok(response) }
            )
            .await
            .is_err()
        );
        assert!(!f.directory.join("attempt-00-response.json").exists());
        assert!(f.journal.is_poisoned());
    });
}
#[test]
fn original_binding_and_canonical_reader_reject_relabeling_and_ambiguous_bytes() {
    run(async {
        let mut f = Fixture::new().await;
        let root = f.directory.join("root.json");
        let original = std::fs::read(&root).expect("root");
        let wrong =
            BrainRecordScope::new(TaskId::from_u128(1), f.scope.session_id()).expect("wrong");
        assert!(BrainRecord::read(&root, wrong, f.clock).is_err());
        for bytes in [
            original[..original.len() - 1].to_vec(),
            [original.as_slice(), b" "].concat(),
            [b"{\"version\":1,".as_slice(), &original[1..]].concat(),
            vec![b'x'; MAX_BRAIN_RECORD_BYTES + 1],
        ] {
            std::fs::write(&root, bytes).expect("fixture bytes");
            assert!(BrainRecord::read(&root, f.scope, f.clock).is_err());
        }
        std::fs::write(root, original).expect("restore");
        f.conversation.original_context.push_str("changed");
        let response = Fixture::response("never");
        assert!(
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                move |_, _| async move { Ok(response) }
            )
            .await
            .is_err()
        );
        assert_eq!(f.conversation.usage().turns, 0);
    });
}

#[test]
fn result_record_failure_poisoning_and_opaque_continuation_preservation() {
    run(async {
        for suffix in ["tool-result", "tool-result-decision"] {
            let mut f = Fixture::new().await;
            let mut response = Fixture::response("opaque");
            response.content.push(ContentPart::Reasoning(ReasoningPart {
                text: None,
                signature: Some("opaque-continuation-fixture".into()),
                redacted: true,
                provider_data: vec![],
            }));
            let original = serde_json::to_value(&response).expect("original");
            crate::brain_record_call::respond(
                &mut f.conversation,
                &mut f.journal,
                move |_, _| async move { Ok(response) },
            )
            .await
            .expect("proposal");
            assert_eq!(f.read("attempt-00-response.json").payload(), &original);
            let collision = f.directory.join(format!("attempt-00-{suffix}.json"));
            std::fs::write(&collision, b"retain original").expect("collision");
            assert!(
                f.conversation
                    .submit_tool_result_recorded(&mut f.journal, "call_fixture", "trusted result")
                    .await
                    .is_err()
            );
            assert!(f.journal.is_poisoned());
            assert_eq!(f.journal.attempts(), 1);
            assert_eq!(
                std::fs::read(collision).expect("retained"),
                b"retain original"
            );
            assert!(
                f.conversation
                    .submit_tool_result_recorded(&mut f.journal, "call_fixture", "again")
                    .await
                    .is_err()
            );
        }
    });
}
#[test]
fn permissions_are_private_and_existing_root_is_never_replaced() {
    run(async {
        let f = Fixture::new().await;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&f.directory)
                    .expect("directory")
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
            assert_eq!(
                std::fs::metadata(f.directory.join("root.json"))
                    .expect("root")
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        let original = std::fs::read(f.directory.join("root.json")).expect("original");
        let config = BrainConfig::new(BrainProvider::OpenAi, "fixture-model").expect("config");
        assert!(
            BrainCallJournal::create(
                f.scope,
                f.clock,
                &config,
                "other",
                Instant::now() + Duration::from_secs(60),
                &f.directory
            )
            .await
            .is_err()
        );
        assert_eq!(
            std::fs::read(f.directory.join("root.json")).expect("retained"),
            original
        );
    });
}

#[test]
fn namespaced_plain_reasoning_is_refused_before_response_publication() {
    run(async {
        for metadata in [
            json!({"reasoning_content":"private fixture"}),
            json!({"type":"reasoning_delta","delta":"private fixture"}),
            json!({"kind":"reasoning","content":[{"text":"private fixture"}]}),
        ] {
            let mut f = Fixture::new().await;
            let mut response = Fixture::response("metadata");
            response
                .provider_metadata
                .insert("fixture".into(), metadata);
            assert!(
                crate::brain_record_call::respond(
                    &mut f.conversation,
                    &mut f.journal,
                    move |_, _| async move { Ok(response) }
                )
                .await
                .is_err()
            );
            assert!(!f.directory.join("attempt-00-response.json").exists());
            assert!(f.journal.is_poisoned());
        }
    });
}

#[test]
fn accepted_action_binds_exact_turn_and_worker_invocation_before_result() {
    run(async {
        let mut f = Fixture::with_tools(&[ToolKind::InvokeSkill]).await;
        let mut response = Fixture::response("response_action");
        let arguments = json!({"context_id":"00000000000000000000000000000001",
            "skill_id":"00000000000000000000000000000002","entity_id":"00000000000000000000000000000003",
            "skill_revision":1,"scene_revision":2,"state_version":3});
        response.content = vec![ContentPart::ToolCall(NativeCall {
            id: "action_call".into(),
            name: "invoke_skill".into(),
            arguments: arguments.clone(),
            raw_arguments: None,
            metadata: BTreeMap::new(),
        })];
        let turn = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |_, _| async move { Ok(response) },
        )
        .await
        .expect("accepted original proposal");
        assert!(f.journal.tool_result("action_call", "{}").await.is_err());
        let foreign =
            ModelTurn::from_brain("foreign_response".into(), 0, 0, turn.tool_call().cloned());
        assert!(
            f.journal
                .bind_action(&foreign, kinetra_core::InvocationId::from_u128(9))
                .await
                .is_err()
        );
        assert!(
            f.journal
                .bind_action(&turn, kinetra_core::InvocationId::from_u128(0))
                .await
                .is_err()
        );
        assert!(!f.directory.join("attempt-00-action-binding.json").exists());
        f.journal
            .bind_action(&turn, kinetra_core::InvocationId::from_u128(9))
            .await
            .expect("durable binding");
        let record = f.read("attempt-00-action-binding.json");
        assert_eq!(record.kind(), BrainRecordKind::ActionBinding);
        assert_eq!(record.payload()["arguments"], arguments);
        assert_eq!(
            record.payload()["invocation_id"],
            "00000000000000000000000000000009"
        );
        assert_eq!(record.payload()["response_id"], "response_action");
        assert_eq!(record.payload()["call_id"], "action_call");
        assert_eq!(record.payload()["execution_authority"], false);
        assert!(
            f.journal
                .bind_action(&turn, kinetra_core::InvocationId::from_u128(10))
                .await
                .is_err()
        );
        crate::brain_record_call::tool_result(
            &mut f.conversation,
            &mut f.journal,
            "action_call",
            "{\"verified\":false}",
        )
        .await
        .expect("original result after binding");
    });
}
#[test]
fn action_binding_collision_poison_blocks_original_tool_continuation() {
    run(async {
        let mut f = Fixture::with_tools(&[ToolKind::InvokeSkill]).await;
        let mut response = Fixture::response("response_collision");
        response.content = vec![ContentPart::ToolCall(NativeCall {
            id: "collision_call".into(),
            name: "invoke_skill".into(),
            arguments: json!({"context_id":"00000000000000000000000000000001","skill_id":"00000000000000000000000000000002",
            "entity_id":"00000000000000000000000000000003","skill_revision":1,"scene_revision":2,"state_version":3}),
            raw_arguments: None,
            metadata: BTreeMap::new(),
        })];
        let turn = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |_, _| async move { Ok(response) },
        )
        .await
        .expect("proposal");
        let path = f.directory.join("attempt-00-action-binding.json");
        std::fs::write(&path, b"original collision").expect("collision fixture");
        assert!(
            f.journal
                .bind_action(&turn, kinetra_core::InvocationId::from_u128(9))
                .await
                .is_err()
        );
        assert!(f.journal.is_poisoned());
        assert_eq!(
            std::fs::read(path).expect("original retained"),
            b"original collision"
        );
        assert!(
            crate::brain_record_call::tool_result(
                &mut f.conversation,
                &mut f.journal,
                "collision_call",
                "{}"
            )
            .await
            .is_err()
        );
        assert!(!f.directory.join("attempt-00-tool-result.json").exists());
    });
}

async fn action_fixture() -> Fixture {
    let mut f = Fixture::with_tools(&[ToolKind::InvokeSkill]).await;
    let mut response = Fixture::response("response_action");
    response.content = vec![ContentPart::ToolCall(NativeCall {
        id: "action_call".into(),
        name: "invoke_skill".into(),
        arguments: json!({"context_id":"00000000000000000000000000000001", "skill_id":"00000000000000000000000000000002", "entity_id":"00000000000000000000000000000003", "skill_revision":1,"scene_revision":2,"state_version":3}),
        raw_arguments: None,
        metadata: BTreeMap::new(),
    })];
    let turn = crate::brain_record_call::respond(
        &mut f.conversation,
        &mut f.journal,
        move |_, _| async move { Ok(response) },
    )
    .await
    .expect("controlled provider fixture");
    f.journal
        .bind_action(&turn, kinetra_core::InvocationId::from_u128(9))
        .await
        .expect("original binding");
    f
}
fn changed_record(
    f: &Fixture,
    name: &str,
    change: impl FnOnce(&mut crate::brain_record_store::Frame),
) -> BrainRecord {
    let mut frame: crate::brain_record_store::Frame =
        serde_json::from_slice(&std::fs::read(f.directory.join(name)).expect("original fixture"))
            .expect("original frame");
    change(&mut frame);
    let path = f.directory.join(format!("changed-{name}"));
    std::fs::write(
        &path,
        crate::brain_record_store::encode(&frame).expect("canonical fixture"),
    )
    .expect("fixture");
    let scope = BrainRecordScope::new(
        TaskId::from_u128(u128::from_str_radix(&frame.task, 16).expect("task")),
        SessionId::from_u128(u128::from_str_radix(&frame.session, 16).expect("session")),
    )
    .expect("independent alternate fixture scope");
    let clock = ClockId::new(u128::from_str_radix(&frame.clock, 16).expect("clock"))
        .expect("independent alternate epoch");
    BrainRecord::read(&path, scope, clock).expect("single valid canonical record remains untrusted")
}
#[test]
fn original_model_action_association_reopens_typed_proposal_without_provider_or_authority() {
    run(async {
        let f = action_fixture().await;
        let result = BrainActionBinding::verify(
            &f.read("root.json"),
            &f.read("attempt-00-request.json"),
            &f.read("attempt-00-response.json"),
            &f.read("attempt-00-decision.json"),
            &f.read("attempt-00-action-binding.json"),
        )
        .expect("original normalized object association");
        assert_eq!(result.scope(), f.scope);
        assert_eq!(result.response_id(), "response_action");
        assert_eq!(result.call_id(), "action_call");
        assert_eq!(
            result.invocation_id(),
            kinetra_core::InvocationId::from_u128(9)
        );
        assert!(
            matches!(result.arguments(), ToolArguments::InvokeSkill {skill_revision, scene_revision, state_version, ..} if skill_revision.get()==1 && scene_revision.get()==2 && state_version.get()==3)
        );
        assert_eq!(
            f.journal.attempts(),
            1,
            "reading creates no new provider attempt"
        );
        assert!(!f.directory.join("attempt-01-request.json").exists());
    });
}
#[test]
fn original_model_action_association_refuses_relabelled_changed_or_ambiguous_records() {
    run(async {
        let f = action_fixture().await;
        let root = f.read("root.json");
        let request = f.read("attempt-00-request.json");
        let response = f.read("attempt-00-response.json");
        let decision = f.read("attempt-00-decision.json");
        let binding = f.read("attempt-00-action-binding.json");
        for case in 0..16 {
            let changed =
                changed_record(&f, "attempt-00-action-binding.json", |frame| match case {
                    0 => frame.task = "00000000000000000000000000000008".into(),
                    1 => frame.clock = "00000000000000000000000000000008".into(),
                    2 => frame.attempt = 1,
                    3 => frame.at_nanos = 0,
                    4 => frame.kind = BrainRecordKind::Decision,
                    5 => frame.payload["response_id"] = json!("other"),
                    6 => frame.payload["call_id"] = json!("other"),
                    7 => {
                        frame.payload["arguments"]["entity_id"] =
                            json!("00000000000000000000000000000004");
                    }
                    8 => frame.payload["arguments"]["state_version"] = json!(99),
                    9 => frame.payload["execution_authority"] = json!(true),
                    10 => {
                        frame.payload["invocation_id"] = json!("00000000000000000000000000000000");
                    }
                    11 => {
                        frame.payload["arguments"]["context_id"] =
                            json!("00000000000000000000000000000004");
                    }
                    12 => {
                        frame.payload["arguments"]["skill_id"] =
                            json!("00000000000000000000000000000004");
                    }
                    13 => frame.payload["arguments"]["skill_revision"] = json!(2),
                    14 => frame.payload["arguments"]["scene_revision"] = json!(99),
                    _ => frame.payload["unexpected"] = json!(true),
                });
            assert!(
                BrainActionBinding::verify(&root, &request, &response, &decision, &changed)
                    .is_err(),
                "binding case {case}"
            );
        }
        let rejected = changed_record(&f, "attempt-00-decision.json", |frame| {
            frame.payload["accepted"] = json!(false);
        });
        assert!(
            BrainActionBinding::verify(&root, &request, &response, &rejected, &binding).is_err()
        );
        let no_offer = changed_record(&f, "attempt-00-request.json", |frame| {
            frame.payload["request"]["tools"] = json!([]);
        });
        assert!(
            BrainActionBinding::verify(&root, &no_offer, &response, &decision, &binding).is_err()
        );
        let raw_mismatch = changed_record(&f, "attempt-00-response.json", |frame| {
            let mut normalized: ModelResponse =
                serde_json::from_value(frame.payload.clone()).expect("normalized fixture");
            let ContentPart::ToolCall(call) = &mut normalized.content[0] else {
                panic!("original call");
            };
            call.raw_arguments = Some("{}".into());
            frame.payload = serde_json::to_value(normalized).expect("canonical typed mismatch");
        });
        assert!(
            BrainActionBinding::verify(&root, &request, &raw_mismatch, &decision, &binding)
                .is_err()
        );
    });
}

#[test]
fn original_model_action_association_refuses_parallel_private_and_wrong_model_responses() {
    run(async {
        let f = action_fixture().await;
        let root = f.read("root.json");
        let request = f.read("attempt-00-request.json");
        let decision = f.read("attempt-00-decision.json");
        let binding = f.read("attempt-00-action-binding.json");
        for case in 0..4 {
            let changed = changed_record(&f, "attempt-00-response.json", |frame| {
                let mut normalized: ModelResponse =
                    serde_json::from_value(frame.payload.clone()).expect("normalized fixture");
                match case {
                    0 => {
                        normalized.model = BrainConfig::new(BrainProvider::OpenAi, "foreign-model")
                            .expect("config")
                            .reference();
                    }
                    1 => normalized.content.push(normalized.content[0].clone()),
                    2 => {
                        normalized.provider_metadata.insert(
                            "fixture".into(),
                            json!({"reasoning_content":"controlled private fixture"}),
                        );
                    }
                    _ => {
                        let ContentPart::ToolCall(call) = &mut normalized.content[0] else {
                            panic!("original call");
                        };
                        call.name = "unoffered_tool".into();
                    }
                }
                frame.payload =
                    serde_json::to_value(normalized).expect("canonical alternate object");
            });
            assert!(
                BrainActionBinding::verify(&root, &request, &changed, &decision, &binding).is_err(),
                "response conflict {case}"
            );
        }
    });
}

fn worker_history(
    f: &Fixture,
    command: Vec<u8>,
    feedback: &str,
    failure: bool,
    duplicate: bool,
) -> (
    kinetra_protocol::TaskCommandCloseRecord,
    Vec<kinetra_protocol::TaskCommandRecord>,
) {
    use kinetra_core::{ClockDomain, Timestamp};
    use kinetra_protocol::{
        TaskCommandCloseRecord, TaskCommandEvent as E, TaskCommandExtent, TaskCommandIngressEnd,
        TaskCommandIngressEndReason, TaskCommandRecord, TaskCommandScope,
    };
    let clock = ClockId::new(f.clock.get() + 5).expect("separate worker epoch");
    let scope = TaskCommandScope::new(f.scope.task_id(), f.scope.session_id(), clock)
        .expect("original scope");
    let at = |n| Timestamp::from_nanos(ClockDomain::monotonic(clock.get()).expect("clock"), n);
    let mut events = vec![
        (
            0,
            E::Input {
                bytes: command.clone(),
                complete: true,
            },
        ),
        (
            0,
            E::Response {
                bytes: feedback.into(),
                original_input: None,
            },
        ),
        (0, E::LocalWritePrepared),
        (
            0,
            if failure {
                E::LocalWriteFailed
            } else {
                E::LocalWriteCompleted
            },
        ),
    ];
    if duplicate {
        events.extend([
            (
                1,
                E::Input {
                    bytes: command,
                    complete: true,
                },
            ),
            (
                1,
                E::Response {
                    bytes: feedback.into(),
                    original_input: Some(0),
                },
            ),
            (1, E::LocalWritePrepared),
            (1, E::LocalWriteCompleted),
        ]);
    }
    let records = events
        .into_iter()
        .enumerate()
        .map(|(sequence, (input, event))| {
            let record = TaskCommandRecord::new(
                scope,
                u16::try_from(sequence).expect("bounded fixture"),
                input,
                at(100 + u64::from(input)),
                at(200 + sequence as u64),
                event,
            )
            .expect("worker producer fixture");
            TaskCommandRecord::read_from(
                &mut record.encode().expect("record bytes").as_slice(),
                scope,
            )
            .expect("independently reopened original")
        })
        .collect::<Vec<_>>();
    let count = if duplicate { 2 } else { 1 };
    let close = TaskCommandCloseRecord::new(
        scope,
        TaskCommandExtent::new(
            u16::try_from(records.len()).expect("bounded fixture"),
            count,
        )
        .expect("extent"),
        at(400),
        Some(
            TaskCommandIngressEnd::new(count, at(300), TaskCommandIngressEndReason::Eof)
                .expect("end"),
        ),
    )
    .expect("close");
    let close = TaskCommandCloseRecord::read_from(
        &mut close.encode().expect("close bytes").as_slice(),
        scope,
    )
    .expect("independent close");
    close
        .require_closed_history(&records)
        .expect("complete original stages");
    (close, records)
}
fn fixture_command(f: &Fixture) -> Vec<u8> {
    format!("invoke-once {:032x} {:032x} 726573706f6e73655f616374696f6e 616374696f6e5f63616c6c 00000000000000000000000000000003 1 00000000000000000000000000000009 00000000000000000000000000000002 1 2 3\n", f.scope.task_id().as_u128(), f.scope.session_id().as_u128()).into_bytes()
}
async fn recorded_feedback(f: &mut Fixture, feedback: &str) -> BrainActionBinding {
    let action = BrainActionBinding::verify(
        &f.read("root.json"),
        &f.read("attempt-00-request.json"),
        &f.read("attempt-00-response.json"),
        &f.read("attempt-00-decision.json"),
        &f.read("attempt-00-action-binding.json"),
    )
    .expect("action");
    crate::brain_record_call::tool_result(
        &mut f.conversation,
        &mut f.journal,
        "action_call",
        feedback,
    )
    .await
    .expect("original feedback");
    action
}
#[test]
fn original_worker_feedback_association_requires_complete_original_local_write_and_exact_bytes() {
    run(async {
        let mut f = action_fixture().await;
        let feedback =
            "{\"invocation_id\":\"00000000000000000000000000000009\",\"verified\":false}";
        let action = recorded_feedback(&mut f, feedback).await;
        let result = f.read("attempt-00-tool-result.json");
        let decision = f.read("attempt-00-tool-result-decision.json");
        let command = fixture_command(&f);
        let (close, records) = worker_history(&f, command.clone(), feedback, false, true);
        action
            .verify_worker_feedback(&close, &records, 0, &result, &decision)
            .expect("original worker bytes, distinct clocks, false physical claim preserved");
        assert!(
            action
                .verify_worker_feedback(&close, &records, 1, &result, &decision)
                .is_err(),
            "cached delivery is not the original action"
        );
        assert!(
            action
                .verify_worker_feedback(
                    &close,
                    &records[..records.len() - 1],
                    0,
                    &result,
                    &decision
                )
                .is_err(),
            "close prevents shrinking history"
        );
        assert!(
            action
                .verify_worker_feedback(&close, &records, 2, &result, &decision)
                .is_err()
        );
        let (failed, records) = worker_history(&f, command.clone(), feedback, true, false);
        assert!(
            action
                .verify_worker_feedback(&failed, &records, 0, &result, &decision)
                .is_err()
        );
        let (changed, records) =
            worker_history(&f, command.clone(), "{\"verified\":true}", false, false);
        assert!(
            action
                .verify_worker_feedback(&changed, &records, 0, &result, &decision)
                .is_err()
        );
        let original = String::from_utf8(command).expect("original command");
        for field in 0..12 {
            let mut fields = original.split_ascii_whitespace().collect::<Vec<_>>();
            fields[field] = "changed";
            let substituted = format!("{}\n", fields.join(" ")).into_bytes();
            let (close, records) = worker_history(&f, substituted, feedback, false, false);
            assert!(
                action
                    .verify_worker_feedback(&close, &records, 0, &result, &decision)
                    .is_err(),
                "worker field {field}"
            );
        }
        let original_scope = f.scope;
        f.scope = BrainRecordScope::new(TaskId::from_u128(8), original_scope.session_id())
            .expect("foreign worker scope");
        let (foreign, records) = worker_history(&f, fixture_command(&f), feedback, false, false);
        assert!(
            action
                .verify_worker_feedback(&foreign, &records, 0, &result, &decision)
                .is_err()
        );
        f.scope = original_scope;
        assert_eq!(f.journal.attempts(), 1);
    });
}
#[test]
fn original_worker_feedback_association_refuses_relabelled_or_unaccepted_model_continuation() {
    run(async {
        let mut f = action_fixture().await;
        let feedback = "{\"verified\":false}";
        let action = recorded_feedback(&mut f, feedback).await;
        let (close, records) = worker_history(&f, fixture_command(&f), feedback, false, false);
        let result = f.read("attempt-00-tool-result.json");
        let decision = f.read("attempt-00-tool-result-decision.json");
        for case in 0..8 {
            let changed = changed_record(&f, "attempt-00-tool-result.json", |frame| match case {
                0 => frame.task = "00000000000000000000000000000008".into(),
                1 => frame.clock = "00000000000000000000000000000008".into(),
                2 => frame.attempt = 1,
                3 => frame.at_nanos = 0,
                4 => frame.kind = BrainRecordKind::Response,
                5 => frame.payload["response_id"] = json!("other"),
                6 => frame.payload["call_id"] = json!("other"),
                _ => frame.payload["unexpected"] = json!(true),
            });
            assert!(
                action
                    .verify_worker_feedback(&close, &records, 0, &changed, &decision)
                    .is_err(),
                "continuation {case}"
            );
        }
        let rejected = changed_record(&f, "attempt-00-tool-result-decision.json", |frame| {
            frame.payload["accepted"] = json!(false);
        });
        assert!(
            action
                .verify_worker_feedback(&close, &records, 0, &result, &rejected)
                .is_err()
        );
    });
}

#[path = "brain_record_budget_tests.rs"]
mod budget_tests;

#[path = "brain_record_close_tests.rs"]
mod close_tests;

#[path = "brain_record_history_tests.rs"]
mod history_tests;

#[path = "brain_reasoning_tests.rs"]
mod reasoning_tests;
#[path = "brain_record_worker_history_tests.rs"]
mod worker_history_tests;

#[path = "brain_input_budget_tests.rs"]
mod input_budget_tests;

#[path = "brain_record_reservation_tests.rs"]
mod reservation_tests;

#[path = "brain_window_tests.rs"]
mod window_tests;

#[path = "brain_record_learning_tests.rs"]
mod learning;

#[path = "brain_record_learning_memory_tests.rs"]
mod learning_memory;

#[path = "brain_record_learning_context_tests.rs"]
mod learning_context;
