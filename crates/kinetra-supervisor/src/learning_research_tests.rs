//! Reservation refusals preserve exact original bytes and cannot start retrieval.
use super::*;
#[test]
fn research_reservation_refusal_retains_exact_original_reply_and_false_authority() {
    let raw = " {\"proposal_rejected\":true,\"executed\":false,\"task_completed\":false,\"reason\":\"original search budget exhausted\",\"status\":{\"model_calls\":11,\"phase\":\"Reference\",\"task_completed\":false}}\n";
    let Reservation::Refused(value) = reservation(raw, 11, "Reference").expect("explicit refusal")
    else {
        panic!("refusal")
    };
    assert_eq!(value["original_reservation_reply_utf8"], raw);
    assert_eq!(
        value["original_reservation_reply_sha256"],
        kinetra_protocol::learning_content_digest(raw)
    );
    assert_eq!(value["public_retrieval_attempted"], false);
    assert_eq!(value["execution_authority"], false);
    assert!(reservation(raw, 10, "Reference").is_err());
    assert!(reservation(raw, 11, "Candidate").is_err());
}
#[test]
fn research_reservation_unknown_or_contradictory_status_never_grants_retrieval() {
    for raw in [
        r"{}",
        r#"{"reserved":"search"}"#,
        r#"{"reserved":"other","status":{"model_calls":1,"phase":"Reference","task_completed":false}}"#,
        r#"{"reserved":"search","status":{"model_calls":1,"phase":"Reference","task_completed":true}}"#,
        r#"{"reserved":"search","proposal_rejected":true,"status":{"model_calls":1,"phase":"Reference","task_completed":false}}"#,
    ] {
        assert!(reservation(raw, 1, "Reference").is_err());
    }
    assert!(matches!(reservation(r#"{"reserved":"search","status":{"model_calls":1,"phase":"Reference","task_completed":false}}"#,1,"Reference").expect("original budget reservation"),Reservation::Granted));
}

#[test]
fn research_guide_distinguishes_requested_history_from_public_reference_queries() {
    let guide = super::super::learning_instruction(
        "immutable bootstrap",
        "Query arbitrary-history-tag history; learn from public references.",
        true,
        context::Mode::SourceLinkedEvidence,
    );
    assert!(
        guide.contains("User: Query arbitrary-history-tag history; learn from public references.")
    );
    assert!(guide.contains("one complete literal substring"));
    assert!(guide.contains("short movement-topic keywords, not Memory identifiers"));
    assert!(guide.contains("Search failures spend the original research allowance"));
    assert_eq!(guide.matches("arbitrary-history-tag").count(), 1);
}
#[test]
fn research_guide_embeds_the_backend_contract_without_rewriting_user_or_goal() {
    let original = "immutable task declaration";
    let user = "Use the requested public reference idea; preserve all original constraints.";
    let text = super::super::learning_instruction(
        original,
        user,
        true,
        context::Mode::SourceLinkedEvidence,
    );
    let prefix = format!("Original immutable task: {original}\nUser: {user}\n");
    let guide = text
        .strip_prefix(&prefix)
        .expect("original source bytes unchanged");
    let encoded = guide
        .split_once("Research backend contract: ")
        .expect("declared backend")
        .1;
    let contract = serde_json::Deserializer::from_str(encoded)
        .into_iter::<Value>()
        .next()
        .expect("metadata value")
        .expect("valid bounded JSON");
    assert_eq!(contract, json!(ReadOnlyResearch::capabilities()));
    assert_eq!(contract["source_scope"], "GitHubPublicRepositoryReadme");
    assert_eq!(
        contract["default_search_fields"],
        json!(["name", "description", "topics"])
    );
    assert_eq!(contract["readme_content_qualifier"], "in:readme");
    assert_eq!(contract["connectivity_verified"], false);
    assert_eq!(contract["execution_authority"], false);
    assert!(guide.contains("A reference need not match this body"));
    assert!(guide.contains("not generic web-page search"));
    assert!(!guide.contains("owner/one"));
    assert!(!guide.contains("reference_id="));
    if let Some(path) = std::env::var_os("KINETRA_RESEARCH_CAPABILITIES_EVIDENCE") {
        use std::io::Write;
        let value = json!({"controlled_guide":true,"actual_provider":false,"original":original,"user":user,"instruction":text,"backend_contract":contract});
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .expect("exclusive guide evidence");
        file.write_all(value.to_string().as_bytes())
            .expect("exact original guide");
    }
}
#[test]
fn research_actual_owner_usage_stops_search_offers_and_refusal_retains_original_wire() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            actual_owner().await;
        });
}
async fn charge(
    input: &mut ChildStdin,
    output: &mut BufReader<ChildStdout>,
    deadline: Instant,
    attempt: &mut u16,
) {
    *attempt += 1;
    let raw = context::call_raw(input, output, LearningSimCommand::Model, deadline)
        .await
        .expect("original model reservation");
    let wire: Value = serde_json::from_str(&raw).expect("wire");
    assert_eq!(wire["reserved"], "model");
    assert_eq!(wire["status"]["model_calls"], *attempt);
}
async fn preparation_wire(root: &std::path::Path, attempt: u16) -> Value {
    let text = tokio::fs::read_to_string(
        root.join("learning-wires")
            .join(format!("context-{attempt:02}.wire.json")),
    )
    .await
    .expect("retained original Context");
    serde_json::from_str(&text).expect("original Context JSON")
}
struct OwnerFixture {
    child: tokio::process::Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    deadline: Instant,
    root: std::path::PathBuf,
    binding: context::Binding,
    attempt: u16,
}
impl OwnerFixture {
    async fn new() -> Self {
        use std::{
            os::unix::fs::DirBuilderExt,
            path::PathBuf,
            process::Stdio,
            time::{Duration, SystemTime, UNIX_EPOCH},
        };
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
            .kill_on_drop(true)
            .spawn()
            .expect("actual Worker");
        let input = child.stdin.take().expect("input");
        let mut output = BufReader::new(child.stdout.take().expect("output"));
        let deadline = Instant::now() + Duration::from_secs(20);
        let bootstrap = context::read_raw(&mut output, 16_384, deadline)
            .await
            .expect("bootstrap");
        let root = std::env::temp_dir().join(format!(
            "kinetra-research-allowance-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .expect("private source directory");
        let binding =
            context::Binding::with_evidence(&bootstrap, root.clone()).expect("original scope");
        binding
            .bootstrap(&bootstrap)
            .await
            .expect("bootstrap retained");
        Self {
            child,
            input,
            output,
            deadline,
            root,
            binding,
            attempt: 0,
        }
    }
    // Test preparation follows the existing evidence-delivery recovery contract.
    // A new paid query can replace unavailable preparation, never repair expiry.
    async fn prepared_context(&mut self) {
        let first = self
            .binding
            .read(
                &mut self.input,
                &mut self.output,
                self.deadline,
                self.attempt,
                "Reference",
            )
            .await
            .expect("original Context outcome");
        if self.binding.next() == Some(ToolKind::ReadContext) {
            let refused: Value = serde_json::from_str(&first.text).expect("original refusal");
            assert_eq!(refused["available"], false);
            assert!(
                refused["caller_refusal"] == "OriginalRoundtripExpired"
                    || refused["worker_refusal"] == "Expired"
            );
            let original_attempt = self.attempt;
            let before = preparation_wire(&self.root, original_attempt).await;
            charge(
                &mut self.input,
                &mut self.output,
                self.deadline,
                &mut self.attempt,
            )
            .await;
            let fresh = self
                .binding
                .read(
                    &mut self.input,
                    &mut self.output,
                    self.deadline,
                    self.attempt,
                    "Reference",
                )
                .await
                .expect("one fresh Context outcome");
            let after = preparation_wire(&self.root, self.attempt).await;
            assert_eq!(self.attempt, original_attempt + 1);
            assert_eq!(
                after["query_ordinal"].as_u64(),
                before["query_ordinal"]
                    .as_u64()
                    .and_then(|v| v.checked_add(1))
            );
            assert_ne!(before["context_id"], after["context_id"]);
            assert!(
                after["requested_at_nanos"].as_u64().expect("new request")
                    >= before["completed_at_nanos"]
                        .as_u64()
                        .expect("old completion")
            );
            for wire in [&before, &after] {
                assert_eq!(
                    wire["deadline_nanos"].as_u64().expect("deadline")
                        - wire["requested_at_nanos"].as_u64().expect("request"),
                    100_000_000
                );
            }
            for key in ["task_id", "session_id", "clock_id"] {
                assert_eq!(before[key], after[key]);
            }
            let proof = json!({"original_attempt":original_attempt,"fresh_attempt":self.attempt,"original_feedback":refused,"fresh_feedback":serde_json::from_str::<Value>(&fresh.text).expect("fresh feedback"),"new_model_charges":1,"new_queries":1,"maximum_retries":1,"old_expiry_repaired":false,"original_duration_nanos":100_000_000});
            let path = self
                .root
                .join("learning-wires")
                .join(format!("preparation-{original_attempt:02}.json"));
            assert!(!path.exists());
            tokio::fs::write(path, proof.to_string())
                .await
                .expect("retain bounded preparation evidence");
        }
        // Source failures and a second expiry remain failures; no retry loop.
        assert!(
            self.binding.next().is_none(),
            "fresh prepared Context required"
        );
    }
    async fn consume_original_allowance(&mut self) {
        assert!(
            self.binding
                .remaining_searches()
                .expect("unknown allowance")
                .is_none()
        );
        let maximum = self.binding.original().limits().searches();
        for used in 0..=maximum {
            charge(
                &mut self.input,
                &mut self.output,
                self.deadline,
                &mut self.attempt,
            )
            .await;
            self.prepared_context().await;
            assert_eq!(
                self.binding
                    .remaining_searches()
                    .expect("typed archive usage"),
                Some(maximum - used)
            );
            assert_eq!(
                offered(ToolKind::SearchReferences, Some(&self.binding)).expect("eligible tool"),
                if used == maximum {
                    ToolKind::CancelTask
                } else {
                    ToolKind::SearchReferences
                }
            );
            assert_eq!(
                offered(ToolKind::ReadContext, Some(&self.binding))
                    .expect("mandatory Context retained"),
                ToolKind::ReadContext
            );
            if used < maximum {
                charge(
                    &mut self.input,
                    &mut self.output,
                    self.deadline,
                    &mut self.attempt,
                )
                .await;
                let raw = context::call_raw(
                    &mut self.input,
                    &mut self.output,
                    LearningSimCommand::Search,
                    self.deadline,
                )
                .await
                .expect("original search reservation");
                assert!(matches!(
                    reservation(&raw, self.attempt, "Reference").expect("grant"),
                    Reservation::Granted
                ));
                self.binding
                    .retain("research", self.attempt, &raw)
                    .await
                    .expect("original successful reservation retained");
                self.binding.changed();
                assert!(
                    self.binding
                        .remaining_searches()
                        .expect("no stale allowance")
                        .is_none()
                );
            }
        }
        let raw = std::fs::read_to_string(self.root.join(format!(
            "learning-wires/context-{:02}.wire.json",
            self.attempt
        )))
        .expect("original context");
        for (field, value) in [
            ("context_archive_sha256", json!(vec![0; 32])),
            ("producer_authenticated", json!(true)),
            ("health", json!("SourceUnavailable")),
        ] {
            let mut changed: Value = serde_json::from_str(&raw).expect("wire");
            changed[field] = value;
            assert!(remaining(&changed.to_string(), self.binding.original()).is_err());
        }
    }
    async fn refuse_stale_offer(&mut self) -> Value {
        charge(
            &mut self.input,
            &mut self.output,
            self.deadline,
            &mut self.attempt,
        )
        .await;
        let research = ReadOnlyResearch::new().await.expect("client, no request");
        let result = Turn {
            research: &research,
            context: Some(&self.binding),
            attempt: self.attempt,
            phase: "Reference",
        }
        .search(
            &mut self.input,
            &mut self.output,
            self.deadline,
            "this query must never be fetched",
        )
        .await
        .expect("explicit original refusal");
        assert_eq!(result["research_reservation_refused"], true);
        assert_eq!(result["public_retrieval_attempted"], false);
        let raw = result["original_reservation_reply_utf8"]
            .as_str()
            .expect("exact raw");
        assert_eq!(
            std::fs::read_to_string(self.root.join(format!(
                "learning-wires/research-{:02}.wire.json",
                self.attempt
            )))
            .expect("cold original source"),
            raw
        );
        assert_eq!(result["status"]["motions"], 0);
        assert_eq!(result["status"]["task_completed"], false);
        result
    }
    async fn close(mut self, result: &Value) {
        use std::{os::unix::fs::DirBuilderExt, path::PathBuf, time::Duration};
        let stop = call(
            &mut self.input,
            &mut self.output,
            LearningSimCommand::Stop,
            self.deadline,
        )
        .await
        .expect("Stop");
        assert_eq!(stop["stopped"], true);
        drop(self.input);
        assert!(
            tokio::time::timeout(Duration::from_secs(5), self.child.wait())
                .await
                .expect("bounded reap")
                .expect("exit")
                .success()
        );
        if let Some(destination) = std::env::var_os("KINETRA_RESEARCH_ALLOWANCE_EVIDENCE") {
            let destination = PathBuf::from(destination);
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&destination)
                .expect("exclusive retained evidence");
            for entry in std::fs::read_dir(self.root.join("learning-wires")).expect("wires") {
                let entry = entry.expect("entry");
                std::fs::copy(entry.path(), destination.join(entry.file_name()))
                    .expect("exact source copy");
            }
            std::fs::write(
                destination.join("refusal-feedback.json"),
                result.to_string(),
            )
            .expect("original feedback");
        }
        std::fs::remove_dir_all(self.root).expect("owned fixture cleanup");
    }
}
async fn actual_owner() {
    let mut fixture = OwnerFixture::new().await;
    fixture.consume_original_allowance().await;
    // Controlled stale caller: the actual owner refuses and public retrieval never starts.
    let result = fixture.refuse_stale_offer().await;
    fixture.close(&result).await;
    println!(
        "research_allowance actual_worker=true original_searches=3 remaining_zero_cancels=true stale_offer_refusal=true exact_original_wire=true retrieval_attempted=false provider=none motion=false"
    );
}
