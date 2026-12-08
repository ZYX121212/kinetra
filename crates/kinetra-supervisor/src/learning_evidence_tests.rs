//! Actual Supervisor reader and original Worker wire persistence; no provider or motion.
use super::*;
use std::os::unix::fs::DirBuilderExt;
#[test]
fn evidence_mode_is_explicit_requires_context_recovery_and_does_not_change_old_modes() {
    let parse = |raw: &[&str]| {
        let mut args = raw.iter().map(OsString::from).collect();
        Mode::take(&mut args)
    };
    assert!(parse(&["--learning-evidence"]).is_err());
    assert!(parse(&["--learning-context", "--learning-evidence"]).is_err());
    assert!(
        parse(&[
            "--learning-context",
            "--learning-proposal-recovery",
            "--learning-evidence",
            "--learning-evidence"
        ])
        .is_err()
    );
    let mode = parse(&[
        "--learning-context",
        "--learning-proposal-recovery",
        "--learning-evidence",
    ])
    .expect("explicit v4");
    assert!(mode.evidence() && mode.recovery() && mode.enabled());
    assert!(
        !parse(&["--learning-context", "--learning-proposal-recovery"])
            .expect("old mode")
            .evidence()
    );
}
#[test]
fn actual_supervisor_evidence_reader_binds_reserved_model_and_persists_original_wire_before_feedback()
 {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
                || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
                PathBuf::from,
            );
            let mut child = tokio::process::Command::new(target.join("debug/kinetra-worker"))
                .arg("--learning-sim-session")
                .env_remove("OPENAI_API_KEY")
                .env_remove("DEEPSEEK_API_KEY")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .expect("actual Worker");
            let mut input = child.stdin.take().expect("stdin");
            let mut output = BufReader::new(child.stdout.take().expect("stdout"));
            let deadline = Instant::now() + Duration::from_secs(15);
            let bootstrap = read_raw(&mut output, 16384, deadline)
                .await
                .expect("bootstrap");
            let root = std::env::temp_dir().join(format!(
                "kinetra-supervisor-evidence-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("time")
                    .as_nanos()
            ));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&root)
                .expect("private root");
            let mut binding =
                Binding::with_evidence(&bootstrap, root.clone()).expect("bound evidence mode");
            assert!(!binding.can_read_evidence());
            call_raw(&mut input, &mut output, LearningSimCommand::Model, deadline)
                .await
                .expect("first model reservation");
            let context = binding
                .read(&mut input, &mut output, deadline, 1, "Reference")
                .await
                .expect("actual Context");
            assert_eq!(context.status["model_calls"], 1);
            assert!(binding.can_read_evidence());
            let original = binding.latest_context.as_deref().expect("retained Context");
            let wire: Value = serde_json::from_str(original).expect("source refs");
            let request = kinetra_protocol::LearningEvidenceRequest::new(
                kinetra_core::ContextId::new(
                    u128::from_str_radix(wire["context_id"].as_str().expect("id"), 16)
                        .expect("hex"),
                )
                .expect("id"),
                0,
                serde_json::from_value(
                    wire["source_manifest"]["sources"][0]["artifact"]["sha256"].clone(),
                )
                .expect("digest"),
                0,
                64,
            )
            .expect("selection");
            call_raw(&mut input, &mut output, LearningSimCommand::Model, deadline)
                .await
                .expect("second original model reservation");
            let evidence = binding
                .read_evidence(&mut input, &mut output, deadline, 2, "Reference", &request)
                .await
                .expect("actual charged source slice");
            let projected: Value = serde_json::from_str(&evidence.text).expect("projection");
            assert_eq!(projected["available"], true);
            assert_eq!(evidence.status["queries"], 2);
            let saved = std::fs::read_to_string(root.join("learning-wires/evidence-02.wire.json"))
                .expect("original wire retained");
            assert_eq!(
                projected["original_read_wire_sha256"],
                kinetra_protocol::learning_content_digest(&saved)
            );
            let pin: Value = serde_json::from_slice(
                &std::fs::read(root.join("learning-wires/evidence-02.pin.json")).expect("pin"),
            )
            .expect("pin");
            assert_eq!(pin["kind"], "evidence");
            assert_eq!(pin["model_attempt"], 2);
            binding.changed();
            assert!(!binding.can_read_evidence());
            assert!(
                binding
                    .read_evidence(&mut input, &mut output, deadline, 3, "Reference", &request)
                    .await
                    .is_err()
            );
            call_raw(&mut input, &mut output, LearningSimCommand::Stop, deadline)
                .await
                .expect("stop");
            child.wait().await.expect("reaped");
            std::fs::remove_dir_all(root).expect("owned evidence cleanup");
        });
}
