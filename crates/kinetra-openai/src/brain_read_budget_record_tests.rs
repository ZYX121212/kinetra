//! The executable receives no `ResearchRead` for a rejected oversized model proposal.
use super::*;
#[test]
fn oversized_read_is_recorded_as_nonexecuting_correction_and_worker_gets_no_read() {
    run(async {
        let mut worker = Worker::open().await;
        let original = learning_context_declaration(&worker.bootstrap).expect("task");
        let directory=PathBuf::from(serde_json::from_str::<Value>(&worker.bootstrap).expect("bootstrap")["evidence_directory"].as_str().expect("owner directory"));
        let mut f = fixture_v7(&original).await;
        worker.call(LearningSimCommand::Model).await;
        f.conversation
            .offer_tools(&[ToolKind::ReadResearchDocument, ToolKind::CancelTask])
            .expect("offer");
        let (_, _, _, selection) = source(&original);
        let mut args = serde_json::to_value(selection).expect("selection");
        args["maximum_bytes"] = json!(4096);
        for key in ["source_attempt", "candidate_index", "pin_sha256"] {
            args.as_object_mut().expect("selection").remove(key);
        }
        let mut response = Fixture::response("oversized-read-response");
        response.content = vec![ContentPart::ToolCall(NativeCall {
            id: "oversized-read-call".into(),
            name: "read_research_document".into(),
            raw_arguments: Some(args.to_string()),
            arguments: args,
            metadata: BTreeMap::new(),
        })];
        let call = crate::brain_record_call::respond(
            &mut f.conversation,
            &mut f.journal,
            |request, _| async move {
                assert_eq!(
                    request
                        .tools
                        .iter()
                        .find(|t| t.name == "read_research_document")
                        .expect("read")
                        .input_schema["properties"]["maximum_bytes"]["maximum"],
                    1024
                );
                Ok(response)
            },
        )
        .await
        .expect("recorded rejection");
        assert!(matches!(
            call.tool_call().expect("call").arguments(),
            ToolArguments::RejectedProposal
        ));
        let feedback = f
            .conversation
            .rejected_evidence_proposal_feedback()
            .expect("exact bounded correction");
        let v: Value = serde_json::from_str(&feedback).expect("feedback");
        assert_eq!(v["executed"], false);
        assert_eq!(
            v["expected_tools"]
                .as_array()
                .expect("tools")
                .iter()
                .find(|t| t["name"] == "read_research_document")
                .expect("read")["parameters"]["properties"]["maximum_bytes"]["maximum"],
            1024
        );
        result(&mut f, &call, &feedback).await;
        let call = turn(&mut f, &mut worker, ToolKind::CancelTask, json!({}), 1).await;
        let stop = worker.call(LearningSimCommand::Stop).await;
        result(&mut f, &call, &stop).await;
        assert!(worker.child.wait().await.expect("reaped").success());
        f.journal
            .close(BrainJournalEnd::CallerReturned)
            .await
            .expect("close");
        let proof = history(&f)
            .verify()
            .expect("closed rejection matches narrowed schemas");
        assert_eq!(proof.accepted_decisions(), 2);
        assert!(
            !std::fs::read_dir(&directory)
                .expect("owner evidence")
                .any(|p| p
                    .expect("file")
                    .file_name()
                    .to_string_lossy()
                    .starts_with("research-read-"))
        );
        if let Some(path) = std::env::var_os("KINETRA_READ_BUDGET_REJECTION_EVIDENCE") {
            let path = PathBuf::from(path);
            std::fs::create_dir_all(&path).expect("evidence");
            for entry in std::fs::read_dir(&f.directory).expect("records") {
                let e = entry.expect("file");
                if e.file_type().expect("type").is_file() {
                    std::fs::copy(e.path(), path.join(e.file_name())).expect("preserve");
                }
            }
            std::fs::write(path.join("bootstrap.wire.json"), &worker.bootstrap).expect("task");
            std::fs::write(path.join("stop.wire.json"), stop).expect("stop");
        }
    });
}
