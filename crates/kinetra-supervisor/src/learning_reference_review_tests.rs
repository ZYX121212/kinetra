//! Actual owner and private-source IO; sources and Context caller timing are controlled.
use super::*;
use crate::learning_sim::review::{Publication, choices};
use kinetra_openai::ToolKind;
use kinetra_protocol::LearningReferenceReview;
fn fetched(body: &str) -> kinetra_protocol::FetchedLearningReference {
    kinetra_protocol::FetchedLearningReference {
        source_url: "https://api.github.com/repos/owner/review/readme".into(),
        content: body.into(),
        fetched_at_unix_millis: 42,
        truncated: false,
        digest: kinetra_protocol::learning_content_digest(body),
    }
}
#[test]
fn review_offers_always_allow_cancellation_and_never_force_candidate_for_unselected_source() {
    let offered = choices(ToolKind::SearchReferences, "Reference", true, true);
    assert_eq!(
        offered,
        vec![
            ToolKind::SearchReferences,
            ToolKind::ReadResearchDocument,
            ToolKind::ReviewResearchReference,
            ToolKind::CancelTask
        ]
    );
    for (primary, phase, ready) in [
        (ToolKind::ReadContext, "Reference", false),
        (ToolKind::ReadMemory, "Reference", true),
        (ToolKind::DiscoverCapabilities, "Reference", true),
        (ToolKind::SubmitDanceCandidate, "Candidate", true),
        (ToolKind::TrialDanceCandidate, "Trial", true),
        (ToolKind::ExecuteDanceCandidate, "Execute", true),
        (ToolKind::CancelTask, "Reference", true),
    ] {
        let tools = choices(primary, phase, true, ready);
        assert!(tools.contains(&ToolKind::CancelTask));
        assert!(tools.len() <= 4);
        assert!(!tools.contains(&ToolKind::SelectResearchReference));
        if primary == ToolKind::ReadContext {
            assert_eq!(tools, vec![primary, ToolKind::CancelTask]);
        }
    }
}
#[tokio::test]
async fn small_integrity_valid_ip_description_stays_unactivated_and_can_be_ignored_then_cancelled()
{
    let mut worker = Worker::open().await;
    let root = root("review-cancel");
    let binding = Binding::with_reference_review(&worker.bootstrap, root.clone()).expect("v7");
    let body = "# dance-choreography\ndance-choreography is an IP registry smart contract for dance choreography ownership and performance rights\n";
    let mut retained = Vec::new();
    for (attempt, text) in [
        (1, body),
        (2, "Another complete unrelated project description."),
    ] {
        worker.model().await;
        let raw = worker.call(LearningSimCommand::Search).await;
        binding
            .retain("research", attempt, &raw)
            .await
            .expect("original reservation");
        let reservation: Value = serde_json::from_str(&raw).expect("search");
        let result = Publication {
            binding: &binding,
            attempt,
            query: "movement topic",
            status: &reservation["status"],
            deadline: worker.deadline,
        }
        .retain(Some(1), Ok(fetched(text)), Vec::new())
        .await
        .expect("review candidates only");
        assert_eq!(result["reference_retained"], false);
        assert_eq!(result["status"]["phase"], "Reference");
        let candidate = &result["research_review"]["candidate_previews"][0];
        assert_eq!(candidate["archive"]["candidate_index"], 1);
        assert_eq!(candidate["complete_source_bytes_in_preview"], true);
        assert_eq!(candidate["preview"]["content_utf8"], text);
        assert_eq!(candidate["reference_activated"], false);
        retained.push(result);
    }
    let boot: Value = serde_json::from_str(&worker.bootstrap).expect("original");
    let directory = PathBuf::from(boot["evidence_directory"].as_str().expect("owner"));
    assert!(!directory.join("reference.json").exists());
    let status: Value =
        serde_json::from_str(&worker.call(LearningSimCommand::Body).await).expect("owner phase");
    assert_eq!(status["status"]["phase"], "Reference");
    assert_eq!(status["status"]["motions"], 0);
    let stop: Value =
        serde_json::from_str(&worker.call(LearningSimCommand::Stop).await).expect("cancel");
    assert_eq!(stop["stopped"], true);
    assert_eq!(stop["task_completed"], false);
    assert!(worker.child.wait().await.expect("reaped").success());
    if let Some(path) = std::env::var_os("KINETRA_REFERENCE_REVIEW_CANCEL_EVIDENCE") {
        let path = PathBuf::from(path);
        fs::create_dir_all(&path).expect("export");
        fs::write(path.join("results.json"),json!({"actual_worker":true,"controlled_source":true,"source_http_retrieval":false,"model":false,"research":retained,"stop":stop,"reference_activated":false,"motion":false}).to_string()).expect("results");
    }
    fs::remove_dir_all(root).expect("cleanup");
}
#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "one original task proves paid small-source reading, false-quote refusal, and separately paid literal review without motion"
)]
async fn paid_small_source_read_and_review_refuse_invented_quote_without_activating_before_correct_review()
 {
    let mut worker = Worker::open().await;
    let root = root("review-literal");
    let mut binding = Binding::with_reference_review(&worker.bootstrap, root.clone()).expect("v7");
    let body =
        "A controlled movement lesson: turn gently, pause, then return to the original start.";
    worker.model().await;
    let raw = worker.call(LearningSimCommand::Search).await;
    binding
        .retain("research", 1, &raw)
        .await
        .expect("source reservation");
    let status: Value = serde_json::from_str(&raw).expect("search");
    let search = Publication {
        binding: &binding,
        attempt: 1,
        query: "movement topic",
        status: &status["status"],
        deadline: worker.deadline,
    }
    .retain(Some(0), Ok(fetched(body)), Vec::new())
    .await
    .expect("unactivated complete source");
    let descriptor = &search["research_review"]["candidate_previews"][0];
    let request = LearningResearchRead::new(
        descriptor["metadata"]["handle"].as_str().expect("handle"),
        1,
        0,
        descriptor["archive"]["pin_sha256"].as_str().expect("pin"),
        0,
        512,
    )
    .expect("selection");
    worker.model().await;
    let context = worker.call(LearningSimCommand::Context).await;
    binding
        .finish_read(&context, 2, "Reference", || Ok(Duration::from_millis(1)))
        .expect("controlled caller Context time");
    assert!(
        binding
            .select_research_reference(
                &mut worker.input,
                &mut worker.output,
                worker.deadline,
                2,
                "Reference",
                &request
            )
            .await
            .is_err()
    );
    assert!(read_archive(&root, &request, &binding.original).is_err());
    assert!(read_review_archive(&root, &request, &binding.original).is_ok());
    worker.model().await;
    let read = binding
        .read_research_document(
            &mut worker.input,
            &mut worker.output,
            worker.deadline,
            3,
            "Reference",
            &request,
        )
        .await
        .expect("paid read of original small source");
    let read: Value = serde_json::from_str(&read.text).expect("read");
    assert_eq!(read["slice"]["content_utf8"], body);
    assert_eq!(read["status"]["queries"], 2);
    let fake = LearningReferenceReview::new(
        request.clone(),
        "invented source words",
        "turning idea",
        "use planar turns",
    )
    .expect("shape only");
    worker.model().await;
    let refused = binding
        .review_research_reference(
            &mut worker.input,
            &mut worker.output,
            worker.deadline,
            4,
            "Reference",
            &fake,
        )
        .await
        .expect("paid quote rejection");
    assert_eq!(refused["reference_review_rejected"], true);
    assert_eq!(refused["status"]["phase"], "Reference");
    assert_eq!(refused["status"]["queries"], 3);
    binding.changed();
    worker.model().await;
    let context = worker.call(LearningSimCommand::Context).await;
    binding
        .finish_read(&context, 5, "Reference", || Ok(Duration::from_millis(1)))
        .expect("new original Context");
    let review = LearningReferenceReview::new(
        request,
        "turn gently, pause",
        "gentle turning and pauses",
        "translate human turning into bounded planar yaw and return home",
    )
    .expect("literal review claim");
    worker.model().await;
    let retained = binding
        .review_research_reference(
            &mut worker.input,
            &mut worker.output,
            worker.deadline,
            6,
            "Reference",
            &review,
        )
        .await
        .expect("actual source/owner review admission");
    assert_eq!(retained["reference_retained"], true, "{retained}");
    assert_eq!(retained["reference_type"], "reviewed-research-excerpt-v1");
    assert_eq!(retained["semantic_relevance_verified"], false);
    assert_eq!(
        retained["model_review"],
        serde_json::to_value(&review).expect("original claim")
    );
    assert_eq!(retained["complete_source_in_worker"], true);
    assert_eq!(retained["status"]["phase"], "Candidate");
    assert_eq!(retained["status"]["queries"], 5);
    assert_eq!(retained["status"]["motions"], 0);
    let stop = worker.call(LearningSimCommand::Stop).await;
    assert!(worker.child.wait().await.expect("reaped").success());
    if let Some(path) = std::env::var_os("KINETRA_REFERENCE_REVIEW_IO_EVIDENCE") {
        let path = PathBuf::from(path);
        fs::create_dir_all(&path).expect("export");
        fs::write(path.join("results.json"),json!({"actual_worker":true,"controlled_source":true,"controlled_context_clock":true,"source_http_retrieval":false,"model":false,"search":search,"read":read,"refused":refused,"retained":retained,"stop":serde_json::from_str::<Value>(&stop).expect("stop")}).to_string()).expect("results");
        for sub in ["research-documents", "learning-wires"] {
            let dst = path.join(sub);
            fs::create_dir(&dst).expect("source folder");
            for entry in fs::read_dir(root.join(sub)).expect("originals") {
                let entry = entry.expect("entry");
                fs::copy(entry.path(), dst.join(entry.file_name())).expect("copy");
            }
        }
    }
    fs::remove_dir_all(root).expect("cleanup");
}
