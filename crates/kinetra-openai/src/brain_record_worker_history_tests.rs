//! Whole original journal association with controlled Worker producer records.
use super::*;
use kinetra_protocol::{TaskCommandCloseRecord, TaskCommandRecord};
#[cfg(unix)]
#[path = "brain_record_memory_tests.rs"]
mod memory_tests;
#[path = "brain_record_observation_tests.rs"]
mod observation_tests;
fn history(f: &Fixture) -> BrainClosedHistory {
    BrainClosedHistory::read_from(
        &f.read("root.json"),
        &f.read("close.json"),
        &f.directory,
        f.scope,
        f.clock,
    )
    .expect("independent original sources")
}
async fn completed_actions() -> Fixture {
    let mut f = action_fixture().await;
    recorded_feedback(&mut f, "{\"verified\":false}").await;
    let mut response: ModelResponse =
        serde_json::from_value(f.read("attempt-00-response.json").payload().clone())
            .expect("original model type");
    response.id = Some("response_second".into());
    let ContentPart::ToolCall(call) = &mut response.content[0] else {
        panic!("call")
    };
    call.id = "action_second".into();
    let turn = crate::brain_record_call::respond(
        &mut f.conversation,
        &mut f.journal,
        move |_, _| async move { Ok(response) },
    )
    .await
    .expect("second accepted action");
    f.journal
        .bind_action(&turn, kinetra_core::InvocationId::from_u128(10))
        .await
        .expect("original binding");
    crate::brain_record_call::tool_result(
        &mut f.conversation,
        &mut f.journal,
        "action_second",
        "{\"verified\":true}",
    )
    .await
    .expect("original feedback");
    f.journal
        .close(BrainJournalEnd::CallerReturned)
        .await
        .expect("original closed producer");
    f
}
fn commands(f: &Fixture) -> Vec<(Vec<u8>, String)> {
    let source = history(f);
    (0..2)
        .map(|attempt| {
            let get = |kind| source.record(attempt, kind).expect("original member");
            let action = BrainActionBinding::verify(
                &f.read("root.json"),
                get(BrainRecordKind::Request),
                get(BrainRecordKind::Response),
                get(BrainRecordKind::Decision),
                get(BrainRecordKind::ActionBinding),
            )
            .expect("original bound proposal");
            (
                action.worker_command().expect("exact input").into_bytes(),
                get(BrainRecordKind::ToolResult).payload()["original_result"]
                    .as_str()
                    .expect("feedback")
                    .into(),
            )
        })
        .collect()
}
fn worker(
    f: &Fixture,
    commands: &[(Vec<u8>, String)],
) -> (TaskCommandCloseRecord, Vec<TaskCommandRecord>) {
    use kinetra_protocol::{
        TaskCommandEvent as E, TaskCommandExtent, TaskCommandIngressEnd,
        TaskCommandIngressEndReason, TaskCommandScope,
    };
    let scope = TaskCommandScope::new(
        f.scope.task_id(),
        f.scope.session_id(),
        ClockId::new(f.clock.get() + 5).expect("clock"),
    )
    .expect("independent worker scope");
    let at = |n| {
        kinetra_core::Timestamp::from_nanos(
            kinetra_core::ClockDomain::monotonic(scope.clock_id().get()).expect("clock"),
            n,
        )
    };
    let mut records = Vec::new();
    for (index, (input, feedback)) in commands.iter().enumerate() {
        let index = u16::try_from(index).expect("finite fixture");
        for event in [
            E::Input {
                bytes: input.clone(),
                complete: true,
            },
            E::Response {
                bytes: feedback.clone(),
                original_input: None,
            },
            E::LocalWritePrepared,
            E::LocalWriteCompleted,
        ] {
            let record = TaskCommandRecord::new(
                scope,
                u16::try_from(records.len()).expect("sequence"),
                index,
                at(100 + u64::from(index)),
                at(200 + records.len() as u64),
                event,
            )
            .expect("original stages");
            records.push(
                TaskCommandRecord::read_from(
                    &mut record.encode().expect("bytes").as_slice(),
                    scope,
                )
                .expect("reopened"),
            );
        }
    }
    let count = u16::try_from(commands.len()).expect("count");
    let close = TaskCommandCloseRecord::new(
        scope,
        TaskCommandExtent::new(u16::try_from(records.len()).expect("records"), count)
            .expect("extent"),
        at(400),
        Some(
            TaskCommandIngressEnd::new(count, at(300), TaskCommandIngressEndReason::Eof)
                .expect("ingress"),
        ),
    )
    .expect("closure");
    (
        TaskCommandCloseRecord::read_from(&mut close.encode().expect("bytes").as_slice(), scope)
            .expect("independent close"),
        records,
    )
}
#[test]
fn closed_model_worker_association_checks_every_original_action_and_retains_false_outcome() {
    run(async {
        let f = completed_actions().await;
        let commands = commands(&f);
        let (close, records) = worker(&f, &commands);
        let before = std::fs::read(f.directory.join("close.json")).expect("source");
        assert_eq!(
            history(&f)
                .verify_worker_feedback(&close, &records)
                .expect("all original feedback"),
            2
        );
        assert!(commands[0].1.contains("false"));
        assert_eq!(
            before,
            std::fs::read(f.directory.join("close.json")).expect("unchanged")
        );
        assert_eq!(f.journal.attempts(), 2, "no model reexecution");
    });
}
#[test]
fn closed_model_worker_association_refuses_missing_extra_reordered_changed_and_incomplete_sources()
{
    run(async {
        let f = completed_actions().await;
        let original = commands(&f);
        let source = history(&f);
        for case in 0..5 {
            let mut changed = original.clone();
            match case {
                0 => {
                    changed.pop();
                }
                1 => {
                    changed.reverse();
                }
                2 => {
                    changed[1].1 = "substituted".into();
                }
                3 => {
                    changed.push((b"invoke 3 1\n".to_vec(), "unbound".into()));
                }
                _ => {
                    changed.push(original[1].clone());
                }
            }
            let (close, records) = worker(&f, &changed);
            assert!(
                source.verify_worker_feedback(&close, &records).is_err(),
                "source case {case}"
            );
        }
        let (close, records) = worker(&f, &original);
        assert!(
            source
                .verify_worker_feedback(&close, &records[..records.len() - 1])
                .is_err()
        );
    });
}
#[test]
fn closed_model_worker_association_refuses_pending_feedback_and_does_not_count_cached_delivery() {
    run(async {
        let mut f = action_fixture().await;
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("pending original end");
        let (close, records) = worker_history(
            &f,
            fixture_command(&f),
            "{\"verified\":false}",
            false,
            false,
        );
        assert!(
            history(&f)
                .verify_worker_feedback(&close, &records)
                .is_err()
        );
        let mut f = action_fixture().await;
        recorded_feedback(&mut f, "{\"verified\":false}").await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original end");
        let (close, records) =
            worker_history(&f, fixture_command(&f), "{\"verified\":false}", false, true);
        assert_eq!(
            history(&f)
                .verify_worker_feedback(&close, &records)
                .expect("original plus cached delivery"),
            1
        );
        let (close, records) =
            worker_history(&f, fixture_command(&f), "{\"verified\":false}", true, false);
        assert!(
            history(&f)
                .verify_worker_feedback(&close, &records)
                .is_err()
        );
    });
}
