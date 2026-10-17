//! Controlled original producer closure; no real provider or physical success.
use super::*;
fn objects(f: &Fixture, names: &[&str]) -> Vec<BrainRecord> {
    names.iter().map(|name| f.read(name)).collect()
}
const ACCEPTED: [&str; 6] = [
    "root.json",
    "attempt-00-request.json",
    "attempt-00-response.json",
    "attempt-00-decision.json",
    "attempt-00-tool-result.json",
    "attempt-00-tool-result-decision.json",
];
async fn accepted() -> Fixture {
    let mut f = Fixture::new().await;
    crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
        Ok(Fixture::response("response_original_close"))
    })
    .await
    .expect("controlled original response");
    f.conversation
        .submit_tool_result_recorded(&mut f.journal, "call_fixture", "original trusted feedback")
        .await
        .expect("original feedback");
    f
}
#[test]
fn original_model_producer_close_requires_exact_ordered_extent_and_prevents_continuation() {
    run(async {
        let mut f = accepted().await;
        assert!(!f.directory.join("close.json").exists());
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("original producer end");
        let close = f.read("close.json");
        let mut records = objects(&f, &ACCEPTED);
        let verified =
            BrainJournalClose::verify(&close, &records).expect("complete emitted objects");
        assert_eq!(verified.attempts(), 1);
        assert_eq!(verified.records(), 6);
        assert_eq!(verified.end(), BrainJournalEnd::CallerReturned);
        assert_eq!(verified.tail(), BrainJournalTail::Ready);
        assert!(BrainJournalClose::verify(&close, &records[..5]).is_err());
        records.swap(1, 2);
        assert!(BrainJournalClose::verify(&close, &records).is_err());
        records.swap(1, 2);
        records[4] = changed_record(&f, "attempt-00-tool-result.json", |frame| {
            frame.payload["original_result"] = json!("changed original feedback");
        });
        assert!(BrainJournalClose::verify(&close, &records).is_err());
        let before = std::fs::read(f.directory.join("close.json")).expect("original bytes");
        assert!(
            f.journal
                .close(BrainJournalEnd::CallerFailed)
                .await
                .is_err()
        );
        assert!(
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                panic!("closed producer must never invoke")
            })
            .await
            .is_err()
        );
        assert_eq!(
            before,
            std::fs::read(f.directory.join("close.json")).expect("retained original bytes")
        );
        assert_eq!(f.conversation.usage().turns, 1);
    });
}
#[test]
fn original_model_close_rejects_relabelled_end_counts_extra_objects_and_false_closure() {
    run(async {
        let mut f = accepted().await;
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("close");
        let records = objects(&f, &ACCEPTED);
        for (key, value) in [("producer_closed", json!(false)), ("attempts", json!(0))] {
            let close = changed_record(&f, "close.json", |frame| {
                frame.payload[key] = value;
            });
            assert!(BrainJournalClose::verify(&close, &records).is_err());
        }
        let close = changed_record(&f, "close.json", |frame| {
            frame.clock = "00000000000000000000000000000019".into();
        });
        assert!(BrainJournalClose::verify(&close, &records).is_err());
        let close = f.read("close.json");
        let mut extra = objects(&f, &ACCEPTED);
        extra.push(f.read("root.json"));
        assert!(BrainJournalClose::verify(&close, &extra).is_err());
        let source = changed_record(&f, "attempt-00-request.json", |frame| {
            frame.kind = BrainRecordKind::ToolResult;
        });
        let entry = serde_json::to_value(
            crate::brain_record_close::Entry::from_frame(&source.0)
                .expect("recomputed source digest"),
        )
        .expect("entry");
        let replaced = changed_record(&f, "close.json", |frame| {
            frame.payload["records"][1] = entry;
        });
        let mut malformed = objects(&f, &ACCEPTED);
        malformed[1] = source;
        assert!(
            BrainJournalClose::verify(&replaced, &malformed).is_err(),
            "recomputed digest does not establish valid original stage order"
        );
        let changed = changed_record(&f, "close.json", |frame| {
            frame.at_nanos = 0;
        });
        assert!(BrainJournalClose::verify(&changed, &records).is_err());
    });
}
#[test]
fn original_interrupted_provider_and_pending_tool_are_closed_without_invented_outcomes() {
    run(async {
        let mut f = Fixture::new().await;
        let entered = std::cell::Cell::new(false);
        tokio::select! {
            r=crate::brain_record_call::respond(&mut f.conversation,&mut f.journal,|_,_| {
                entered.set(true);std::future::pending::<Result<ModelResponse,ModelError>>()
            })=>panic!("provider must remain pending: {r:?}"),
            ()=async {while !entered.get() {tokio::task::yield_now().await;}}=>{}
        }
        f.journal
            .close(BrainJournalEnd::Interrupted)
            .await
            .expect("original dropped invocation end");
        let records = objects(&f, &["root.json", "attempt-00-request.json"]);
        let history = BrainJournalClose::verify(&f.read("close.json"), &records)
            .expect("pending producer end");
        assert_eq!(history.tail(), BrainJournalTail::PendingProvider);
        assert_eq!(history.end(), BrainJournalEnd::Interrupted);
        assert!(!f.directory.join("attempt-00-response.json").exists());
        let mut f = Fixture::new().await;
        crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
            Ok(Fixture::response("pending_tool_original"))
        })
        .await
        .expect("original pending proposal");
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("caller ended before feedback");
        let records = objects(&f, &ACCEPTED[..4]);
        assert_eq!(
            BrainJournalClose::verify(&f.read("close.json"), &records)
                .expect("original pending tool")
                .tail(),
            BrainJournalTail::PendingTool
        );
        assert!(!f.directory.join("attempt-00-tool-result.json").exists());
    });
}
#[test]
fn original_close_keeps_rejected_local_decision_and_refuses_uncertain_publication() {
    run(async {
        let mut f = Fixture::new().await;
        let cancellation = f.conversation.cancellation();
        let result =
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                cancellation.cancel();
                Ok(Fixture::response("cancelled_original"))
            })
            .await;
        assert!(matches!(result, Err(OpenAiError::Cancelled)));
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("retained original rejection");
        assert_eq!(
            BrainJournalClose::verify(&f.read("close.json"), &objects(&f, &ACCEPTED[..4]))
                .expect("original rejected tail")
                .tail(),
            BrainJournalTail::Rejected
        );
        let mut f = Fixture::new().await;
        std::fs::write(
            f.directory.join("attempt-00-request.json"),
            b"independent existing bytes",
        )
        .expect("collision");
        assert!(
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                panic!("uncertain publication must never invoke")
            })
            .await
            .is_err()
        );
        assert!(
            f.journal
                .close(BrainJournalEnd::CallerFailed)
                .await
                .is_err()
        );
        assert!(!f.directory.join("close.json").exists());
        assert_eq!(
            std::fs::read(f.directory.join("attempt-00-request.json"))
                .expect("original collision retained"),
            b"independent existing bytes"
        );
        let mut f = accepted().await;
        std::fs::write(
            f.directory.join("close.json"),
            b"foreign original close bytes",
        )
        .expect("close collision");
        assert!(
            f.journal
                .close(BrainJournalEnd::CallerReturned)
                .await
                .is_err()
        );
        assert!(
            f.journal
                .close(BrainJournalEnd::CallerReturned)
                .await
                .is_err()
        );
        assert_eq!(
            std::fs::read(f.directory.join("close.json")).expect("collision retained"),
            b"foreign original close bytes"
        );
    });
}
#[test]
fn original_close_preserves_provider_failure_abort_and_zero_attempts() {
    run(async {
        let mut f = Fixture::new().await;
        assert!(
            crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
                Err(ModelError::local(
                    ModelErrorKind::Transport,
                    "never persist provider secret",
                ))
            })
            .await
            .is_err()
        );
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("provider failure close");
        let records = objects(
            &f,
            &[
                "root.json",
                "attempt-00-request.json",
                "attempt-00-provider-failure.json",
            ],
        );
        assert_eq!(
            BrainJournalClose::verify(&f.read("close.json"), &records)
                .expect("original provider failure")
                .tail(),
            BrainJournalTail::ProviderFailed
        );
        let mut f = Fixture::new().await;
        let checked = Instant::now();
        let request = f
            .conversation
            .begin_at(checked)
            .expect("original admission");
        let context = runifold::model::ModelCallContext::for_run(&f.conversation.run);
        f.journal
            .request(
                &request,
                &context,
                f.conversation.usage(),
                f.conversation.maximum_tokens,
                checked,
                f.conversation.original_tools(),
            )
            .await
            .expect("original request gate");
        f.journal
            .abort("cancelled")
            .await
            .expect("original pre-provider abort");
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("abort close");
        let records = objects(
            &f,
            &[
                "root.json",
                "attempt-00-request.json",
                "attempt-00-aborted.json",
            ],
        );
        assert_eq!(
            BrainJournalClose::verify(&f.read("close.json"), &records)
                .expect("original aborted tail")
                .tail(),
            BrainJournalTail::Aborted
        );
        let mut f = Fixture::new().await;
        f.journal
            .close(BrainJournalEnd::CallerFailed)
            .await
            .expect("zero attempt end");
        let summary =
            BrainJournalClose::verify(&f.read("close.json"), &objects(&f, &["root.json"]))
                .expect("original empty producer");
        assert_eq!(summary.attempts(), 0);
        assert_eq!(summary.records(), 1);
    });
}
#[test]
fn original_close_retains_bound_action_and_uncommitted_feedback_as_pending() {
    run(async {
        let mut f = action_fixture().await;
        f.journal
            .close(BrainJournalEnd::Interrupted)
            .await
            .expect("pending bound action");
        let mut names = ACCEPTED[..4].to_vec();
        names.push("attempt-00-action-binding.json");
        assert_eq!(
            BrainJournalClose::verify(&f.read("close.json"), &objects(&f, &names))
                .expect("original bound pending tail")
                .tail(),
            BrainJournalTail::PendingBoundTool
        );
        let mut f = Fixture::new().await;
        crate::brain_record_call::respond(&mut f.conversation, &mut f.journal, |_, _| async {
            Ok(Fixture::response("pending_feedback_original"))
        })
        .await
        .expect("original response");
        f.journal
            .tool_result("call_fixture", "original but not yet committed")
            .await
            .expect("original result file gate");
        f.journal
            .close(BrainJournalEnd::Interrupted)
            .await
            .expect("pending feedback end");
        assert_eq!(
            BrainJournalClose::verify(&f.read("close.json"), &objects(&f, &ACCEPTED[..5]))
                .expect("original uncommitted feedback")
                .tail(),
            BrainJournalTail::PendingFeedback
        );
        assert!(
            !f.directory
                .join("attempt-00-tool-result-decision.json")
                .exists()
        );
    });
}
