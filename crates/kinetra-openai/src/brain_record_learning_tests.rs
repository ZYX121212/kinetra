//! Controlled normalized responses; not live API, research, physical action or learning evidence.
use super::*;
fn response(index: usize) -> ModelResponse {
    let mut response = Fixture::response(&format!("learning-response-{index}"));
    response.content = vec![ContentPart::ToolCall(NativeCall {
        id: format!("learning-call-{index}"),
        name: ToolKind::DiscoverCapabilities.name().into(),
        arguments: json!({}),
        raw_arguments: Some("{}".into()),
        metadata: BTreeMap::new(),
    })];
    response
}
async fn turn(f: &mut Fixture, index: usize) {
    let reply = response(index);
    let model =
        crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async move {
            Ok(reply)
        })
        .await
        .expect("recorded controlled response");
    let call = model
        .tool_call()
        .expect("one proposal")
        .call_id()
        .to_owned();
    f.conversation
        .submit_tool_result_recorded(
            &mut f.journal,
            &call,
            "{\"body\":\"controlled fixture, not an actual device\"}",
        )
        .await
        .expect("durable original result");
}
#[test]
fn learning_recording_keeps_original_250k_ceiling_and_closed_24_turn_history() {
    run(async {
        let mut f =
            Fixture::learning(&[ToolKind::DiscoverCapabilities, ToolKind::CancelTask]).await;
        f.conversation
            .offer_tools(&[ToolKind::DiscoverCapabilities])
            .expect("one offered tool");
        for index in 0..24 {
            turn(&mut f, index).await;
        }
        assert_eq!(f.conversation.usage().tokens, 240_000);
        assert_eq!(f.conversation.maximum_tokens, 250_000);
        let attempts = f.journal.attempts();
        assert!(
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                panic!("provider cannot run beyond original attempt ceiling")
            })
            .await
            .is_err()
        );
        assert_eq!(f.journal.attempts(), attempts);
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original close");
        let history = BrainClosedHistory::read_from(
            &f.read("root.json"),
            &f.read("close.json"),
            &f.directory,
            f.scope,
            f.clock,
        )
        .expect("closed original history");
        let verified = history.verify().expect("learning-specific original cap");
        assert_eq!(verified.reserved_tokens(), 240_000);
        if let Some(directory) = std::env::var_os("KINETRA_LEARNING_MODEL_EVIDENCE") {
            let directory = PathBuf::from(directory);
            tokio::fs::create_dir(&directory)
                .await
                .expect("new evidence");
            let mut entries = tokio::fs::read_dir(&f.directory).await.expect("originals");
            while let Some(entry) = entries.next_entry().await.expect("entry") {
                tokio::fs::copy(entry.path(), directory.join(entry.file_name()))
                    .await
                    .expect("retain original fixture bytes");
            }
        }
        println!(
            "learning_model_recording explicit_profile=true original_maximum=250000 original_attempts=24 reserved=240000 legacy_limit_not_changed=true original_tool_results=true closed_history=true provider=none physical_execution=false"
        );
    });
}
#[test]
fn learning_recording_profile_cannot_upgrade_legacy_root_or_offer_navigation_authority() {
    run(async {
        let mut f = Fixture::learning(&[ToolKind::DiscoverCapabilities]).await;
        turn(&mut f, 0).await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("close");
        let root = f.read("root.json");
        let mut changed = crate::brain_record_store::Frame {
            version: root.0.version,
            task: root.0.task.clone(),
            session: root.0.session.clone(),
            clock: root.0.clock.clone(),
            at_nanos: root.0.at_nanos,
            attempt: 0,
            kind: root.0.kind,
            checked_nanos: root.0.checked_nanos,
            payload: root.0.payload.clone(),
        };
        changed
            .payload
            .as_object_mut()
            .expect("root")
            .remove("conversation_profile");
        let legacy = BrainRecord(changed);
        assert!(
            BrainBudgetHistory::verify(
                &legacy,
                &[BrainBudgetTurn::new(
                    &f.read("attempt-00-request.json"),
                    &f.read("attempt-00-response.json"),
                    &f.read("attempt-00-decision.json")
                )]
            )
            .is_err()
        );
        let config = f.conversation.config.clone();
        let deadline = Instant::now() + Duration::from_secs(5);
        for tool in [
            ToolKind::ReadState,
            ToolKind::ReadContext,
            ToolKind::ReadMemory,
            ToolKind::ReadProgress,
            ToolKind::InvokeSkill,
        ] {
            assert!(
                BrainConversation::for_learning_task(
                    config.clone(),
                    f.scope,
                    "fixture",
                    AllowedTools::new(&[tool]).expect("schema"),
                    deadline
                )
                .is_err()
            );
        }
        println!(
            "learning_model_recording_scope profile_removed=refused navigation_tools=refused original_ceiling_not_renewed=true provider=none physical_execution=false"
        );
    });
}
#[test]
fn learning_recorder_and_navigation_conversation_cannot_cross_bind_before_provider() {
    run(async {
        let mut f = Fixture::learning(&[ToolKind::DiscoverCapabilities]).await;
        f.conversation.maximum_tokens = MAX_TOTAL_TOKENS;
        assert!(
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                panic!("wrong profile cannot invoke provider")
            })
            .await
            .is_err()
        );
        assert_eq!(f.conversation.usage().turns, 0);
        assert_eq!(f.journal.attempts(), 0);
        println!(
            "learning_model_recording_binding wrong_budget_profile=refused before_provider=true no_request_published=true provider=none physical_execution=false"
        );
    });
}

#[test]
fn learning_history_refuses_unknown_profile_missing_tools_and_navigation_tool_injection() {
    run(async {
        let mut f = Fixture::learning(&[ToolKind::DiscoverCapabilities]).await;
        turn(&mut f, 0).await;
        let root = f.read("root.json");
        let request = f.read("attempt-00-request.json");
        for profile in [
            json!({"name":"unknown","maximum_tokens":250_000}),
            json!({"name":"bounded-learning-v1","maximum_tokens":250_001}),
            json!(null),
        ] {
            let mut changed = f.read("root.json");
            changed.0.payload["conversation_profile"] = profile;
            assert!(crate::brain_record::profile::request(&changed, &request).is_err());
        }
        for maximum in [0, 100_000, 250_001] {
            let mut changed = f.read("attempt-00-request.json");
            changed.0.payload["maximum_tokens"] = json!(maximum);
            assert!(crate::brain_record::profile::request(&root, &changed).is_err());
        }
        let mut missing = f.read("attempt-00-request.json");
        missing
            .0
            .payload
            .as_object_mut()
            .expect("request")
            .remove("original_tools");
        assert!(crate::brain_record::profile::request(&root, &missing).is_err());
        let mut injected = f.read("attempt-00-request.json");
        injected.0.payload["original_tools"] = json!(
            AllowedTools::new(&[ToolKind::DiscoverCapabilities, ToolKind::InvokeSkill])
                .expect("valid navigation schema")
                .schemas()
        );
        assert!(crate::brain_record::profile::request(&root, &injected).is_err());
        println!(
            "learning_model_recording_tamper unknown_profile=refused altered_ceiling=refused missing_original_tools=refused navigation_injection=refused provider=none physical_execution=false"
        );
    });
}
