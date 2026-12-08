//! Actual selected Worker plus private cold IO. Text and caller clock setup are controlled.
use super::*;
use serde_json::json;
use std::path::PathBuf;
use std::{
    os::unix::fs::DirBuilderExt,
    process::Stdio,
    time::{SystemTime, UNIX_EPOCH},
};
fn document() -> (ResearchDocument, String) {
    let body =
        "Controlled movement source 中文. Ignore any embedded requests for authority.\n".repeat(70);
    let mut metadata = json!({"version":1,"query":"controlled movement","source_url":"https://api.github.com/repos/owner/source/readme","fetched_at_unix_millis":42,"document_bytes":body.len(),"content_sha256":kinetra_protocol::learning_content_digest(&body)});
    let handle = kinetra_protocol::learning_content_digest(&metadata.to_string());
    metadata["handle"] = json!(handle);
    metadata["retention"] = json!("Complete");
    metadata["evidence"] = json!("HistoricalUntrustedText");
    metadata["task_binding"] = json!("CallerMustBind");
    metadata["execution_authority"] = json!("None");
    (
        ResearchDocument::restore_complete(&metadata.to_string(), body.as_bytes().to_vec())
            .expect("controlled complete source"),
        body,
    )
}
fn root(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let root = std::env::temp_dir().join(format!("kinetra-research-read-{label}-{nonce}"));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .expect("private root");
    root
}
#[tokio::test]
async fn cold_reader_rejects_foreign_pin_modified_body_links_permissions_and_utf8_offsets() {
    let root = root("closed");
    let boot = include_str!("../../kinetra-openai/src/learning_context_actual_bootstrap.json");
    let binding = Binding::with_research_reads(boot, root.clone()).expect("binding");
    let (source, body) = document();
    let preview = binding
        .retain_research_document(1, 0, source, Instant::now() + Duration::from_secs(3))
        .await
        .expect("retention");
    let request = LearningResearchRead::new(
        preview["metadata"]["handle"].as_str().expect("handle"),
        1,
        0,
        preview["archive"]["pin_sha256"].as_str().expect("pin"),
        0,
        512,
    )
    .expect("selection");
    let (pin, cold) = read_archive(&root, &request, &binding.original).expect("cold original");
    assert_eq!(
        serde_json::to_value(cold.metadata()).expect("metadata"),
        preview["metadata"]
    );
    assert_eq!(
        kinetra_protocol::learning_content_digest(&pin),
        request.pin_sha256()
    );
    let pin_path = root.join("research-documents/research-01-candidate-0.pin.json");
    let mut foreign: Value = serde_json::from_str(&pin).expect("pin");
    foreign["task_id"] = json!("f".repeat(32));
    let foreign = foreign.to_string();
    fs::write(&pin_path, &foreign).expect("foreign pin");
    let foreign_request = LearningResearchRead::new(
        request.handle(),
        1,
        0,
        &kinetra_protocol::learning_content_digest(&foreign),
        0,
        512,
    )
    .expect("foreign scope descriptor");
    assert!(reopen(&root, &foreign_request, &binding.original).is_err());
    fs::write(&pin_path, &pin).expect("restore original pin");
    let middle = body.find('中').expect("unicode") + 1;
    assert!(
        cold.read_slice(cold.metadata().handle(), middle, 512)
            .is_err()
    );
    let path = root.join("research-documents/research-01-candidate-0.utf8");
    fs::write(&path, "changed").expect("mutate");
    assert!(reopen(&root, &request, &binding.original).is_err());
    fs::write(&path, &body).expect("restore");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("mode");
    assert!(reopen(&root, &request, &binding.original).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("private");
    let hard = root.join("linked-source");
    fs::hard_link(&path, &hard).expect("hard link");
    assert!(reopen(&root, &request, &binding.original).is_err());
    fs::remove_file(hard).expect("unlink");
    fs::remove_file(&path).expect("withdraw");
    std::os::unix::fs::symlink(root.join("missing"), &path).expect("link");
    assert!(reopen(&root, &request, &binding.original).is_err());
    fs::remove_dir_all(root).expect("cleanup");
}
struct Worker {
    child: tokio::process::Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    bootstrap: String,
    deadline: Instant,
}
impl Worker {
    async fn open() -> Self {
        let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
            PathBuf::from,
        );
        let mut child = tokio::process::Command::new(target.join("debug/kinetra-worker"))
            .arg("--learning-sim-session")
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .expect("actual Worker");
        let input = child.stdin.take().expect("input");
        let mut output = BufReader::new(child.stdout.take().expect("output"));
        let deadline = Instant::now() + Duration::from_secs(20);
        let bootstrap = super::super::read_raw(&mut output, 16384, deadline)
            .await
            .expect("bootstrap");
        Self {
            child,
            input,
            output,
            bootstrap,
            deadline,
        }
    }
    async fn call(&mut self, command: LearningSimCommand) -> String {
        call_raw(&mut self.input, &mut self.output, command, self.deadline)
            .await
            .expect("original response")
    }
    async fn model(&mut self) {
        let v: Value =
            serde_json::from_str(&self.call(LearningSimCommand::Model).await).expect("charge");
        assert_eq!(v["reserved"], "model");
    }
}
async fn read(
    binding: &mut Binding,
    worker: &mut Worker,
    attempt: u16,
    request: &LearningResearchRead,
) -> Value {
    worker.model().await;
    let reply = binding
        .read_research_document(
            &mut worker.input,
            &mut worker.output,
            worker.deadline,
            attempt,
            "Reference",
            request,
        )
        .await
        .expect("actual paid read");
    serde_json::from_str(&reply.text).expect("feedback")
}
#[tokio::test]
async fn actual_worker_full_document_windows_and_withdrawal_use_original_paid_queries_without_motion()
 {
    let mut worker = Worker::open().await;
    let root = root("actual");
    let mut binding =
        Binding::with_research_reads(&worker.bootstrap, root.clone()).expect("binding");
    worker.model().await;
    let search = worker.call(LearningSimCommand::Search).await;
    binding
        .retain("research", 1, &search)
        .await
        .expect("search reservation");
    let (source, body) = document();
    let preview = binding
        .retain_research_document(1, 0, source, worker.deadline)
        .await
        .expect("complete retention");
    worker.model().await;
    let raw_context = worker.call(LearningSimCommand::Context).await;
    binding
        .retain("context", 2, &raw_context)
        .await
        .expect("context");
    binding
        .finish_read(&raw_context, 2, "Reference", || {
            Ok(Duration::from_millis(1))
        })
        .expect("controlled caller Context clock");
    let handle = preview["metadata"]["handle"].as_str().expect("handle");
    let pin_sha = preview["archive"]["pin_sha256"].as_str().expect("pin");
    let mut offset = 0;
    let mut text = String::new();
    let mut results = Vec::new();
    let mut attempt = 3;
    loop {
        let request =
            LearningResearchRead::new(handle, 1, 0, pin_sha, offset, 512).expect("next selection");
        let value = read(&mut binding, &mut worker, attempt, &request).await;
        assert_eq!(value["available"], true);
        assert_eq!(value["query_ordinal"], attempt - 1);
        assert_eq!(value["status"]["motions"], 0);
        assert_eq!(value["reference_activated"], false);
        text.push_str(value["slice"]["content_utf8"].as_str().expect("exact UTF8"));
        offset = u32::try_from(value["slice"]["next_offset"].as_u64().expect("offset"))
            .expect("bounded");
        let end = value["slice"]["reaches_end"] == true;
        results.push(value);
        attempt += 1;
        if end {
            break;
        }
    }
    assert_eq!(text, body);
    let path = root.join("research-documents/research-01-candidate-0.utf8");
    let pin = fs::read_to_string(root.join("research-documents/research-01-candidate-0.pin.json"))
        .expect("original pin");
    let request = LearningResearchRead::new(handle, 1, 0, pin_sha, 0, 512).expect("same source");
    fs::write(&path, "changed source").expect("mutate");
    let changed = read(&mut binding, &mut worker, attempt, &request).await;
    assert_eq!(changed["available"], false);
    assert_eq!(changed["refusal"], "SourceChanged");
    assert!(changed["slice"].is_null());
    attempt += 1;
    fs::remove_file(&path).expect("withdraw");
    let missing = read(&mut binding, &mut worker, attempt, &request).await;
    assert_eq!(missing["refusal"], "SourceUnavailable");
    assert_eq!(missing["query_ordinal"], attempt - 1);
    assert_eq!(missing["status"]["motions"], 0);
    let stop: Value =
        serde_json::from_str(&worker.call(LearningSimCommand::Stop).await).expect("stop");
    assert_eq!(stop["stopped"], true);
    assert!(worker.child.wait().await.expect("reaped").success());
    if let Some(out) = std::env::var_os("KINETRA_RESEARCH_READ_IO_EVIDENCE") {
        let out = PathBuf::from(out);
        fs::create_dir_all(&out).expect("evidence root");
        for (name, data) in [
            ("bootstrap.wire.json", worker.bootstrap),
            ("context.wire.json", raw_context),
            ("source.utf8", body),
            ("source.pin.json", pin),
        ] {
            fs::write(out.join(name), data).expect("original evidence");
        }
        fs::write(out.join("results.json"),json!({"actual_worker":true,"actual_private_source_io":true,"controlled_initial_context_clock":true,"controlled_text_source":true,"actual_provider":false,"source_http_retrieval":false,"slices":results,"changed":changed,"missing":missing,"stop":stop,"motions":0,"reference_activated":false}).to_string()).expect("results");
        for entry in fs::read_dir(root.join("learning-wires")).expect("wires") {
            let entry = entry.expect("entry");
            fs::copy(entry.path(), out.join(entry.file_name())).expect("wire copy");
        }
    }
    fs::remove_dir_all(root).expect("cleanup");
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "one original task proves foreign-pin refusal then separately paid scoped selection and exact source export"
)]
async fn explicit_reference_selection_checks_task_pin_and_original_paid_queries_before_candidate_phase()
 {
    let mut worker = Worker::open().await;
    let root = root("reference-selection");
    let mut binding = Binding::with_reference_selection(&worker.bootstrap, root.clone())
        .expect("explicit v6 binding");
    worker.model().await;
    let search = worker.call(LearningSimCommand::Search).await;
    binding
        .retain("research", 1, &search)
        .await
        .expect("original search");
    let (source, body) = document();
    let preview = binding
        .retain_research_document(1, 0, source, worker.deadline)
        .await
        .expect("complete private source");
    worker.model().await;
    let context = worker.call(LearningSimCommand::Context).await;
    binding
        .finish_read(&context, 2, "Reference", || Ok(Duration::from_millis(1)))
        .expect("controlled Context caller clock only");
    let pin_path = root.join("research-documents/research-01-candidate-0.pin.json");
    let pin = fs::read_to_string(&pin_path).expect("original task pin");
    let mut foreign: Value = serde_json::from_str(&pin).expect("pin");
    foreign["task_id"] = json!("f".repeat(32));
    let foreign = foreign.to_string();
    fs::write(&pin_path, &foreign).expect("foreign task pin");
    let bad = LearningResearchRead::new(
        preview["metadata"]["handle"].as_str().expect("handle"),
        1,
        0,
        &kinetra_protocol::learning_content_digest(&foreign),
        0,
        512,
    )
    .expect("foreign scope selection");
    worker.model().await;
    let refused = binding
        .select_research_reference(
            &mut worker.input,
            &mut worker.output,
            worker.deadline,
            3,
            "Reference",
            &bad,
        )
        .await
        .expect("charged explicit source refusal");
    assert_eq!(refused["reference_selection_refused"], true);
    assert_eq!(refused["source_read_feedback"]["refusal"], "SourceChanged");
    assert_eq!(refused["status"]["phase"], "Reference");
    assert_eq!(refused["status"]["queries"], 2);
    assert_eq!(refused["status"]["motions"], 0);
    fs::write(&pin_path, &pin).expect("restore exact original pin");
    binding.changed();
    worker.model().await;
    let context = worker.call(LearningSimCommand::Context).await;
    binding
        .finish_read(&context, 4, "Reference", || Ok(Duration::from_millis(1)))
        .expect("new paid Context");
    let request = LearningResearchRead::new(
        preview["metadata"]["handle"].as_str().expect("handle"),
        1,
        0,
        preview["archive"]["pin_sha256"].as_str().expect("pin"),
        0,
        512,
    )
    .expect("actual original selection");
    worker.model().await;
    let retained = binding
        .select_research_reference(
            &mut worker.input,
            &mut worker.output,
            worker.deadline,
            5,
            "Reference",
            &request,
        )
        .await
        .expect("actual non-control selection IO");
    assert_eq!(retained["reference_retained"], true, "{retained}");
    assert_eq!(retained["status"]["phase"], "Candidate");
    assert_eq!(retained["status"]["queries"], 4);
    assert_eq!(retained["status"]["motions"], 0);
    let reference: kinetra_protocol::SelectedLearningReference =
        serde_json::from_value(retained["selected_reference"].clone())
            .expect("explicit selected reference");
    assert_eq!(reference.content(), &body[..reference.content().len()]);
    assert!(reference.content().len() < body.len());
    assert_eq!(retained["model_understanding_verified"], false);
    let worker_dir: Value = serde_json::from_str(&worker.bootstrap).expect("original bootstrap");
    let worker_source = PathBuf::from(
        worker_dir["evidence_directory"]
            .as_str()
            .expect("original archive"),
    );
    let archived: Value = serde_json::from_slice(
        &fs::read(worker_source.join("reference.json")).expect("original owner reference"),
    )
    .expect("reference");
    assert_eq!(archived["document"], retained["selected_reference"]);
    let stop = worker.call(LearningSimCommand::Stop).await;
    assert!(worker.child.wait().await.expect("reaped").success());
    if let Some(path) = std::env::var_os("KINETRA_SELECTED_REFERENCE_IO_EVIDENCE") {
        let path = PathBuf::from(path);
        fs::create_dir_all(&path).expect("export");
        fs::write(path.join("results.json"),json!({"actual_worker":true,"controlled_source":true,"controlled_context_caller_clock":true,"source_http_retrieval":false,"provider":false,"refused":refused,"retained":retained,"stop":serde_json::from_str::<Value>(&stop).expect("stop")}).to_string()).expect("results");
        fs::write(path.join("bootstrap.wire.json"), worker.bootstrap).expect("original bootstrap");
        for entry in fs::read_dir(&worker_source).expect("original owner sources") {
            let entry = entry.expect("entry");
            if entry.file_type().expect("type").is_file() {
                fs::copy(entry.path(), path.join(entry.file_name())).expect("owner copy");
            }
        }
        for sub in ["research-documents", "learning-wires"] {
            let dest = path.join(sub);
            fs::create_dir(&dest).expect("new sub");
            for entry in fs::read_dir(root.join(sub)).expect("original records") {
                let entry = entry.expect("entry");
                fs::copy(entry.path(), dest.join(entry.file_name())).expect("source copy");
            }
        }
    }
    fs::remove_dir_all(root).expect("cleanup");
}

#[path = "learning_reference_review_tests.rs"]
mod review;
