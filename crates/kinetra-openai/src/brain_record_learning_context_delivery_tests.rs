//! Real Worker sources, controlled late caller/normalized model fixture and exact replay.
use super::*;
async fn delivery_follow_up(
    f: &mut Fixture,
    worker: &mut Worker,
    original: &kinetra_core::DanceTaskDeclaration,
    raw: &str,
    recover: bool,
) -> (Option<String>, Option<String>) {
    if recover {
        let second = turn(f, worker, ToolKind::ReadContext, json!({}), 1).await;
        let fresh = worker.call(LearningSimCommand::Context).await;
        result(
            f,
            &second,
            &crate::learning_context_result_feedback(&fresh, original)
                .expect("new original Context"),
        )
        .await;
        (Some(fresh), None)
    } else {
        // Deliberately incorrect caller fixture: preparation does not undo rejected delivery.
        let request = selection(raw);
        let second = turn(
            f,
            worker,
            ToolKind::ReadEvidence,
            serde_json::to_value(&request).expect("selection"),
            1,
        )
        .await;
        let read = worker
            .call(LearningSimCommand::Evidence {
                request: request.clone(),
            })
            .await;
        result(
            f,
            &second,
            &crate::learning_context_evidence_result_feedback(&read, raw, original, &request)
                .expect("original owner reply"),
        )
        .await;
        (None, Some(read))
    }
}

#[test]
fn caller_refusal_is_exact_next_input_then_new_context_recovers_but_rejected_source_cannot_be_read()
{
    run(async {
        for recover in [true, false] {
            let mut worker = Worker::open().await;
            let original = crate::learning_context_declaration(&worker.bootstrap)
                .expect("independent original");
            let mut f = fixture_v4(&original).await;
            let first = turn(&mut f, &mut worker, ToolKind::ReadContext, json!({}), 0).await;
            let raw = worker.call(LearningSimCommand::Context).await;
            // Controlled caller delay, not a claim about the Worker preparation time or a provider.
            tokio::time::sleep(Duration::from_millis(150)).await;
            let refusal = crate::learning_context_delivery_refusal_feedback(
                &raw,
                &original,
                Duration::from_millis(150),
            )
            .expect("late caller refuses original");
            result(&mut f, &first, &refusal).await;
            let mut contexts = vec![raw.clone()];
            let mut reads = Vec::new();
            let (new_context, new_read) =
                delivery_follow_up(&mut f, &mut worker, &original, &raw, recover).await;
            contexts.extend(new_context);
            reads.extend(new_read);
            let body = turn(
                &mut f,
                &mut worker,
                ToolKind::DiscoverCapabilities,
                json!({}),
                2,
            )
            .await;
            let body_wire = worker.call(LearningSimCommand::Body).await;
            result(&mut f, &body, &body_wire).await;
            let stopped: Value =
                serde_json::from_str(&worker.call(LearningSimCommand::Stop).await).expect("stop");
            assert_eq!(stopped["stopped"], true);
            assert_ne!(stopped["task_completed"], true);
            assert!(
                tokio::time::timeout(Duration::from_secs(3), worker.child.wait())
                    .await
                    .expect("bounded reap")
                    .expect("exit")
                    .success()
            );
            f.journal
                .close(BrainJournalEnd::CallerReturned)
                .await
                .expect("closed original history");
            let history = BrainClosedHistory::read_from(
                &f.read("root.json"),
                &f.read("close.json"),
                &f.directory,
                f.scope,
                f.clock,
            )
            .expect("closed exact history");
            let delivered =
                history.verify_learning_evidence_results(&original, &contexts, &reads, None);
            if recover {
                let delivery = delivered.expect("refusal then new charged Context delivered");
                assert_eq!((delivery.contexts(), delivery.reads()), (2, 0));
            } else {
                assert!(delivered.is_err());
            }
            let request = f.read("attempt-01-request.json");
            let frame: Value = serde_json::from_str(
                request.payload()["request"]["messages"][2]["content"][0]["text"]
                    .as_str()
                    .expect("decision frame"),
            )
            .expect("original input");
            let frame =
                crate::brain::window::expanded_shared_frame(&frame).expect("exact decoded frame");
            let entry = &frame["entries"][0];
            assert_eq!(
                entry["result"],
                serde_json::from_str::<Value>(&refusal).expect("exact refusal")
            );
            assert_eq!(entry["result"]["available"], false);
            assert!(entry["result"].get("source_materials").is_none());
            if let Some(path) = std::env::var_os("KINETRA_CONTEXT_DELIVERY_MODEL_EVIDENCE") {
                std::fs::create_dir_all(&path).expect("controlled evidence root");
                retain_v4_at(
                    &PathBuf::from(path).join(if recover {
                        "recovered"
                    } else {
                        "invalid-evidence"
                    }),
                    &f,
                    &worker.bootstrap,
                    &contexts,
                    &reads,
                );
            }
        }
    });
}
