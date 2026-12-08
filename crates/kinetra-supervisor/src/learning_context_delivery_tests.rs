//! Explicit controlled caller clocks and actual Worker queries; no model provider/motion.
use super::*;
use crate::learning_sim::context::{ToolKind, call_raw, read_raw};
use kinetra_protocol::LearningSimCommand;
use serde_json::json;
use std::{
    path::PathBuf,
    process::Stdio,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tokio::io::BufReader;
const BOOT: &str = include_str!("../../kinetra-openai/src/learning_context_delayed_bootstrap.json");
const RAW: &str = include_str!("../../kinetra-openai/src/learning_context_delayed_prepared.json");
#[test]
fn caller_late_prepared_context_is_not_ready_and_clears_old_source_access() {
    let mut binding = Binding::with_evidence(BOOT, PathBuf::new()).expect("original task");
    binding.latest_context = Some(RAW.into());
    let feedback = binding
        .finish_read(RAW, 6, "Reference", || Ok(Duration::from_millis(150)))
        .expect("explicit caller refusal");
    let value: Value = serde_json::from_str(&feedback.text).expect("unavailable data");
    assert_eq!(value["caller_refusal"], "OriginalRoundtripExpired");
    assert_eq!(value["available"], false);
    assert!(!binding.can_read_evidence());
    assert!(binding.latest_context.is_none());
    assert_eq!(binding.next(), Some(ToolKind::ReadContext));
    assert!(
        binding
            .finish_read(RAW, 6, "Reference", || Ok(Duration::from_millis(150)))
            .is_err()
    );
    assert_eq!(binding.prior_query, 5);
}
#[test]
fn caller_expiry_does_not_change_legacy_or_renew_an_expired_session() {
    let mut legacy = Binding::new(BOOT, PathBuf::new()).expect("legacy");
    assert!(
        legacy
            .finish_read(RAW, 6, "Reference", || Ok(Duration::from_millis(150)))
            .err()
            .expect("legacy remains fatal")
            .to_string()
            .contains("roundtrip expired")
    );
    let mut binding = Binding::with_evidence(BOOT, PathBuf::new()).expect("original");
    assert!(
        binding
            .finish_read(RAW, 6, "Reference", || Err(
                "original session deadline expired".into()
            ))
            .is_err()
    );
    assert_eq!(binding.prior_query, 0);
    assert!(!binding.can_read_evidence());
}
struct QueryWorker {
    child: tokio::process::Child,
    input: tokio::process::ChildStdin,
    output: BufReader<tokio::process::ChildStdout>,
    bootstrap: String,
    deadline: Instant,
}
async fn actual_worker() -> QueryWorker {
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
    let deadline = Instant::now() + Duration::from_secs(10);
    let bootstrap = read_raw(&mut output, 16_384, deadline)
        .await
        .expect("original bootstrap");
    QueryWorker {
        child,
        input,
        output,
        bootstrap,
        deadline,
    }
}
#[tokio::test]
async fn actual_queries_recover_only_by_new_charged_read_or_stop_after_second_refusal() {
    for recover in [true, false] {
        let QueryWorker {
            mut child,
            mut input,
            mut output,
            bootstrap,
            deadline,
        } = actual_worker().await;
        let root = std::env::temp_dir().join(format!(
            "kinetra-context-delivery-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&root)
                .expect("private test root");
        }
        let mut binding = Binding::with_evidence(&bootstrap, root.clone()).expect("task binding");
        let mut raws = Vec::new();
        let mut results = Vec::new();
        for attempt in 1..=2 {
            let charge: Value = serde_json::from_str(
                &call_raw(&mut input, &mut output, LearningSimCommand::Model, deadline)
                    .await
                    .expect("charge"),
            )
            .expect("charge JSON");
            assert_eq!(charge["reserved"], "model");
            let raw = call_raw(
                &mut input,
                &mut output,
                LearningSimCommand::Context,
                deadline,
            )
            .await
            .expect("actual Context");
            binding
                .retain("context", attempt, &raw)
                .await
                .expect("exact retained original");
            let elapsed = if recover && attempt == 2 {
                Duration::ZERO
            } else {
                Duration::from_millis(150)
            };
            let feedback = binding
                .finish_read(&raw, attempt, "Reference", || Ok(elapsed))
                .expect("controlled caller timing result");
            assert_eq!(feedback.status["queries"], attempt);
            assert_eq!(feedback.status["model_calls"], attempt);
            assert_eq!(feedback.status["motions"], 0);
            raws.push(raw);
            results.push(feedback.text);
        }
        assert!(raws[0] != raws[1]);
        assert_eq!(binding.prior_query, 2);
        if recover {
            assert!(binding.can_read_evidence());
            assert!(binding.next().is_none());
            assert_eq!(binding.latest_context.as_deref(), Some(raws[1].as_str()));
        } else {
            assert!(!binding.can_read_evidence());
            assert!(binding.latest_context.is_none());
            assert_eq!(binding.next(), Some(ToolKind::CancelTask));
            assert!(
                binding
                    .finish_read(&raws[1], 2, "Reference", || Ok(Duration::ZERO))
                    .is_err()
            );
        }
        let stop: Value = serde_json::from_str(
            &call_raw(&mut input, &mut output, LearningSimCommand::Stop, deadline)
                .await
                .expect("stop"),
        )
        .expect("stop fields");
        assert_eq!(stop["stopped"], true);
        assert_ne!(stop["task_completed"], true);
        assert!(
            tokio::time::timeout(Duration::from_secs(3), child.wait())
                .await
                .expect("reap bound")
                .expect("exit")
                .success()
        );
        if let Some(path) = std::env::var_os("KINETRA_CONTEXT_DELIVERY_EVIDENCE") {
            let path = PathBuf::from(path);
            std::fs::create_dir_all(&path).expect("evidence directory");
            std::fs::write(path.join(if recover {"recovered.json"}else{"bounded-refusals.json"}),json!({"actual_worker":true,"controlled_caller_clock":true,"actual_provider":false,"motions":0,"bootstrap":bootstrap,"original_contexts":raws,"feedback":results,"recovered":recover,"charged_queries":2,"charged_models":2,"extra_retry":false,"execution_authority":false}).to_string()).expect("controlled evidence");
        }
        std::fs::remove_dir_all(root).expect("owned test archive");
    }
}
