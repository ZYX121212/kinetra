//! Controlled source association, never a live-provider or source-authority test.
use super::*;

fn state() -> serde_json::Value {
    json!({"context_id":format!("{:032x}",1),"skill_id":format!("{:032x}",2),
        "skill_revision":1,"scene_revision":2,"state_version":3,
        "entities":[format!("{:032x}",3)],"next_invocation_id":format!("{:032x}",9),
        "observation":{"source_id":"original fixture metadata", "valid_until_nanos":0}})
}
async fn observed_action(body: &str) -> Fixture {
    let mut f = observed_action_open(body).await;
    f.journal
        .close(BrainJournalEnd::CallerReturned)
        .await
        .expect("original end");
    f
}
async fn observed_action_open(body: &str) -> Fixture {
    let mut f = Fixture::with_tools(&[ToolKind::ReadState, ToolKind::InvokeSkill]).await;
    f.conversation
        .offer_tools(&[ToolKind::ReadState])
        .expect("state only");
    let response = Fixture::response("state_response");
    crate::brain_record_call::respond(
        &mut f.conversation,
        &mut f.journal,
        move |_, _| async move { Ok(response) },
    )
    .await
    .expect("original query");
    crate::brain_record_call::tool_result(
        &mut f.conversation,
        &mut f.journal,
        "call_fixture",
        body,
    )
    .await
    .expect("original observation");
    f.conversation
        .offer_tools(&[ToolKind::InvokeSkill])
        .expect("action only");
    let mut response = Fixture::response("action_response");
    response.content = vec![ContentPart::ToolCall(NativeCall {
        id: "observed_action".into(),
        name: "invoke_skill".into(),
        arguments: json!({"context_id":format!("{:032x}",1),"skill_id":format!("{:032x}",2),
            "entity_id":format!("{:032x}",3),"skill_revision":1,"scene_revision":2,"state_version":3}),
        raw_arguments: None,
        metadata: BTreeMap::new(),
    })];
    let turn = crate::brain_record_call::respond(
        &mut f.conversation,
        &mut f.journal,
        move |_, _| async move { Ok(response) },
    )
    .await
    .expect("original action");
    f.journal
        .bind_action(&turn, kinetra_core::InvocationId::from_u128(9))
        .await
        .expect("original invocation");
    crate::brain_record_call::tool_result(
        &mut f.conversation,
        &mut f.journal,
        "observed_action",
        "{\"verified\":false}",
    )
    .await
    .expect("original failure");
    f
}
fn observed_commands(f: &Fixture, body: &str) -> Vec<(Vec<u8>, String)> {
    let h = history(f);
    let get = |kind| h.record(1, kind).expect("action record");
    let action = BrainActionBinding::verify(
        &f.read("root.json"),
        get(BrainRecordKind::Request),
        get(BrainRecordKind::Response),
        get(BrainRecordKind::Decision),
        get(BrainRecordKind::ActionBinding),
    )
    .expect("original binding");
    vec![
        (b"state\n".to_vec(), body.into()),
        (b"model\n".to_vec(), "budget acknowledgement".into()),
        (
            action
                .worker_command()
                .expect("original input")
                .into_bytes(),
            "{\"verified\":false}".into(),
        ),
    ]
}
#[test]
fn planning_observation_association_preserves_original_bytes_and_failed_action_without_authority() {
    run(async {
        let body = format!(" {}  ", state());
        let f = observed_action(&body).await;
        let before = std::fs::read(f.directory.join("close.json")).expect("source");
        let (close, records) = worker(&f, &observed_commands(&f, &body));
        assert_eq!(
            history(&f)
                .verify_worker_observations(&close, &records)
                .expect("associated query"),
            1
        );
        assert_ne!(
            f.clock,
            records[0].scope().clock_id(),
            "no comparison across clock epochs"
        );
        assert_eq!(f.journal.attempts(), 2, "no provider reexecution");
        assert_eq!(
            before,
            std::fs::read(f.directory.join("close.json")).expect("unchanged")
        );
    });
}
#[test]
fn planning_observation_association_refuses_missing_substituted_repeated_reordered_or_intervening_queries()
 {
    run(async {
        let body = state().to_string();
        let f = observed_action(&body).await;
        let original = observed_commands(&f, &body);
        for case in 0..6 {
            let mut commands = original.clone();
            match case {
                0 => {
                    commands.remove(0);
                }
                1 => commands[0].1.push(' '),
                2 => commands.insert(1, commands[0].clone()),
                3 => commands.swap(0, 2),
                4 => commands.insert(1, (b"state\n".to_vec(), "unseen new observation".into())),
                _ => commands[0].0 = b"progress\n".to_vec(),
            }
            let (close, records) = worker(&f, &commands);
            assert!(
                history(&f)
                    .verify_worker_observations(&close, &records)
                    .is_err(),
                "query case {case}"
            );
        }
        let (close, records) = worker(&f, &original);
        assert!(
            history(&f)
                .verify_worker_observations(&close, &records[..records.len() - 1])
                .is_err()
        );
    });
}
#[test]
fn planning_observation_association_refuses_each_changed_context_argument_and_invocation() {
    run(async {
        for key in [
            "context_id",
            "skill_id",
            "skill_revision",
            "scene_revision",
            "state_version",
            "entities",
            "next_invocation_id",
        ] {
            let mut changed = state();
            changed[key] = serde_json::Value::Null;
            let body = changed.to_string();
            let f = observed_action(&body).await;
            let (close, records) = worker(&f, &observed_commands(&f, &body));
            assert!(
                history(&f)
                    .verify_worker_observations(&close, &records)
                    .is_err(),
                "context {key}"
            );
        }
        let mut f = action_fixture().await;
        recorded_feedback(&mut f, "{\"verified\":false}").await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("closed");
        let (close, records) = worker_history(
            &f,
            fixture_command(&f),
            "{\"verified\":false}",
            false,
            false,
        );
        assert!(
            history(&f)
                .verify_worker_observations(&close, &records)
                .is_err(),
            "no observation provenance"
        );
    });
}
#[test]
fn planning_observation_association_refuses_reusing_consumed_context_despite_complete_action_feedback()
 {
    run(async {
        let body = state().to_string();
        let mut f = observed_action_open(&body).await;
        let mut response: ModelResponse =
            serde_json::from_value(f.read("attempt-01-response.json").payload().clone())
                .expect("original type");
        response.id = Some("reused_response".into());
        let ContentPart::ToolCall(call) = &mut response.content[0] else {
            panic!("call")
        };
        call.id = "reused_call".into();
        let turn = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            move |_, _| async move { Ok(response) },
        )
        .await
        .expect("proposal");
        f.journal
            .bind_action(&turn, kinetra_core::InvocationId::from_u128(10))
            .await
            .expect("bound");
        crate::brain_record_call::tool_result(
            &mut f.conversation,
            &mut f.journal,
            "reused_call",
            "{\"verified\":false}",
        )
        .await
        .expect("feedback");
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original end");
        let h = history(&f);
        let get = |kind| h.record(2, kind).expect("second action");
        let action = BrainActionBinding::verify(
            &f.read("root.json"),
            get(BrainRecordKind::Request),
            get(BrainRecordKind::Response),
            get(BrainRecordKind::Decision),
            get(BrainRecordKind::ActionBinding),
        )
        .expect("bound action");
        let mut commands = observed_commands(&f, &body);
        commands.push((
            action.worker_command().expect("input").into_bytes(),
            "{\"verified\":false}".into(),
        ));
        let (close, records) = worker(&f, &commands);
        assert_eq!(
            h.verify_worker_feedback(&close, &records)
                .expect("both complete actions"),
            2
        );
        assert!(
            h.verify_worker_observations(&close, &records).is_err(),
            "a consumed observation cannot bind another action"
        );
    });
}
