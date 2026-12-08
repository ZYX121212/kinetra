//! Actual local bridge/transport contracts; no model provider or motion invocation.
use super::*;
use std::{os::unix::fs::DirBuilderExt, process::Stdio};
#[test]
fn learning_context_flag_is_explicit_unique_and_requires_original_recording() {
    let mut args = vec![OsString::from("worker")];
    assert!(Mode::take(&mut args).expect("legacy") == Mode::Legacy);
    assert_eq!(args.len(), 1);
    let mut args = vec![
        OsString::from("--learning-context"),
        OsString::from("worker"),
    ];
    assert!(Mode::take(&mut args).expect("enabled") == Mode::SourceLinked);
    assert_eq!(args, vec![OsString::from("worker")]);
    let mut args = vec![OsString::from("--learning-context"); 2];
    assert!(Mode::take(&mut args).is_err());
    let args = [
        "/missing-worker",
        "openai",
        "fixture-model",
        "--learning-context",
    ]
    .into_iter()
    .map(OsString::from);
    assert!(
        super::super::run(args)
            .expect_err("recording required before credentials or worker")
            .to_string()
            .contains("requires an explicit model record")
    );
}
#[test]
fn only_context_transport_accepts_larger_complete_lines_and_preserves_original_lf() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        for command in [LearningSimCommand::Context, LearningSimCommand::Body] {
            let large = matches!(command, LearningSimCommand::Context);
            let mut child = tokio::process::Command::new("/bin/sh")
                .args([
                    "-c",
                    "read -r ignored; head -c 20000 /dev/zero | tr '\\000' 'a'; printf '\\n'",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .expect("bounded transport fixture");
            let mut input = child.stdin.take().expect("input");
            let mut output = BufReader::new(child.stdout.take().expect("output"));
            let result = call_raw(
                &mut input,
                &mut output,
                command,
                Instant::now() + Duration::from_secs(2),
            )
            .await;
            if large {
                assert_eq!(
                    result.expect("Context large frame"),
                    format!("{}\n", "a".repeat(20_000))
                );
            } else {
                assert!(result.is_err());
            }
            let _ = child.kill().await;
            child.wait().await.expect("fixture reaped");
        }
    });
}
#[test]
fn original_raw_publication_is_private_exclusive_and_never_reencodes_model_data() {
    let root = std::env::temp_dir().join(format!(
        "kinetra-learning-wire-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .expect("private root");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let binding = Binding::new(
            include_str!("../../kinetra-openai/src/learning_context_actual_bootstrap.json"),
            root.clone(),
        )
        .expect("original declaration");
        let raw = " {\"opaque\":0.09508203652002513,\"text\":\"原始\"}\n";
        binding
            .retain("context", 1, raw)
            .await
            .expect("exact original source");
        assert!(binding.retain("context", 1, raw).await.is_err());
    });
    assert_eq!(
        std::fs::read_to_string(root.join("learning-wires/context-01.wire.json"))
            .expect("cold original"),
        " {\"opaque\":0.09508203652002513,\"text\":\"原始\"}\n"
    );
    std::fs::remove_dir_all(root).expect("owned fixture");
}

#[test]
fn actual_context_bridge_preserves_wire_and_source_failure_requires_model_cancellation() {
    let root = std::env::temp_dir().join(format!(
        "kinetra-supervisor-learning-context-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .expect("private root");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let target=std::env::var_os("CARGO_TARGET_DIR").map_or_else(||PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),PathBuf::from);
        let mut child=tokio::process::Command::new(target.join("debug/kinetra-worker")).arg("--learning-sim-session").env_remove("OPENAI_API_KEY").env_remove("DEEPSEEK_API_KEY").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).kill_on_drop(true).spawn().expect("actual Worker");
        let mut input=child.stdin.take().expect("input");let mut output=BufReader::new(child.stdout.take().expect("output"));let deadline=Instant::now()+Duration::from_secs(10);
        let bootstrap=read_raw(&mut output,16_384,deadline).await.expect("original bootstrap");
        let value:Value=serde_json::from_str(&bootstrap).expect("bootstrap");
        let original_source=PathBuf::from(value["evidence_directory"].as_str().expect("actual owned archive"));
        let mut binding=Binding::new(&bootstrap,root.clone()).expect("independent original binding");binding.bootstrap(&bootstrap).await.expect("original bytes");
        let reserved:Value=serde_json::from_str(&call_raw(&mut input,&mut output,LearningSimCommand::Model,deadline).await.expect("charge")).expect("status");assert_eq!(reserved["reserved"],"model");
        let feedback=binding.read(&mut input,&mut output,deadline,1,"Reference").await.expect("actual complete prepared Context");
        assert_eq!(serde_json::from_str::<Value>(&feedback.text).expect("projection")["context_projection"],"learning-context-complete-v1");assert!(binding.next().is_none());
        let source=original_source.join("context-read-1-wire.json");let saved=root.join("learning-wires/context-01.wire.json");
        let (a,b)=tokio::task::spawn_blocking(move ||(std::fs::read(source).expect("Worker original"),std::fs::read(saved).expect("caller original"))).await.expect("cold source check");assert_eq!(a,b);
        let source=original_source.join("original-task.json");
        let original=tokio::task::spawn_blocking({let source=source.clone();move||{let bytes=std::fs::read(&source).expect("original task bytes");std::fs::write(source,b"changed source").expect("controlled corruption");bytes}}).await.expect("source fixture");
        binding.changed();call_raw(&mut input,&mut output,LearningSimCommand::Model,deadline).await.expect("second paid model");
        let refused=binding.read(&mut input,&mut output,deadline,2,"Reference").await.expect("original source refusal");
        let refusal:Value=serde_json::from_str(&refused.text).expect("refusal data");assert_eq!(refusal["worker_refusal"],"SourceUnavailable");assert_eq!(refusal["available"],false);assert_eq!(binding.next(),Some(ToolKind::CancelTask));
        tokio::task::spawn_blocking(move||std::fs::write(source,original).expect("restore original source")).await.expect("fixture");
        let stop:Value=serde_json::from_str(&call_raw(&mut input,&mut output,LearningSimCommand::Stop,deadline).await.expect("original Stop")).expect("Stop fields");assert_eq!(stop["stopped"],true);assert_ne!(stop["task_completed"],true);
        assert!(tokio::time::timeout(Duration::from_secs(5),child.wait()).await.expect("bounded reap").expect("exit").success());
        println!("supervisor_learning_context actual_worker=true original_raw_line=true prepared_then_source_refusal=true cancellation_offered=true hidden_retry=false queries=2 model_reservations=2 motions=0 actual_provider=false");
    });
    std::fs::remove_dir_all(root).expect("owned fixture");
}

#[test]
fn proposal_recovery_is_explicit_paired_unique_and_never_enabled_by_context_alone() {
    let parse = |values: &[&str]| {
        let mut args = values.iter().map(OsString::from).collect();
        Mode::take(&mut args)
    };
    assert!(parse(&["--learning-context"]).expect("v2") == Mode::SourceLinked);
    assert!(
        parse(&["--learning-context", "--learning-proposal-recovery"]).expect("v3")
            == Mode::SourceLinkedRecovery
    );
    for values in [
        vec!["--learning-proposal-recovery"],
        vec![
            "--learning-context",
            "--learning-proposal-recovery",
            "--learning-proposal-recovery",
        ],
        vec![
            "--learning-context",
            "--learning-context",
            "--learning-proposal-recovery",
        ],
    ] {
        assert!(parse(&values).is_err());
    }
    let args = [
        "/missing-worker",
        "deepseek",
        "fixture-model",
        "--learning-context",
        "--learning-proposal-recovery",
    ]
    .into_iter()
    .map(OsString::from);
    assert!(
        super::super::run(args)
            .expect_err("recording before credential/worker")
            .to_string()
            .contains("requires an explicit model record")
    );
}

#[test]
fn document_read_mode_is_explicit_unique_and_never_implicitly_upgrades_evidence() {
    let required = [
        "--learning-document-evidence",
        "--learning-evidence",
        "--learning-context",
        "--learning-proposal-recovery",
    ];
    let mut args = required.iter().map(OsString::from).collect();
    let mode = Mode::take(&mut args).expect("explicit v5");
    assert!(mode.research() && mode.evidence() && mode.recovery() && mode.enabled());
    assert!(args.is_empty());
    for missing in 1..required.len() {
        let mut args = required
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != missing)
            .map(|(_, s)| OsString::from(s))
            .collect();
        assert!(Mode::take(&mut args).is_err());
    }
    let mut duplicate = required.iter().map(OsString::from).collect::<Vec<_>>();
    duplicate.push(OsString::from(required[0]));
    assert!(Mode::take(&mut duplicate).is_err());
    let mut old = required[1..].iter().map(OsString::from).collect();
    let old = Mode::take(&mut old).expect("old Evidence");
    assert!(old.evidence() && !old.research());
}

#[test]
fn full_v5_cli_options_reach_worker_validation_without_starting_worker_or_provider() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    let path = std::env::temp_dir().join(format!("kinetra-v5-preflight-{nonce}"));
    let arguments = vec![
        OsString::from("/missing-worker"),
        OsString::from("openai"),
        OsString::from("fixture-model"),
        OsString::from("original goal"),
        OsString::from("--record-directory"),
        path.clone().into_os_string(),
        OsString::from("--learning-context"),
        OsString::from("--learning-proposal-recovery"),
        OsString::from("--learning-evidence"),
        OsString::from("--learning-document-evidence"),
        OsString::from("--memory-repository"),
        std::env::temp_dir()
            .canonicalize()
            .expect("canonical existing repository")
            .into_os_string(),
        OsString::from("--context-robot"),
        OsString::from("0000000000000000000000000000004d"),
    ];
    assert_eq!(arguments.len(), 14);
    let error = super::super::run(arguments.clone().into_iter())
        .expect_err("no actual Worker/provider start")
        .to_string();
    assert!(
        error.contains("worker must be an existing absolute path"),
        "{error}"
    );
    assert!(!path.exists());
    let mut too_many = arguments;
    too_many.push(OsString::from("unexpected"));
    assert!(
        super::super::run(too_many.into_iter())
            .expect_err("bounded CLI")
            .to_string()
            .contains("usage:")
    );
    let old = (0..14).map(|_| OsString::from("unexpected"));
    assert!(
        super::super::run(old)
            .expect_err("old thirteen argument bound retained")
            .to_string()
            .contains("usage:")
    );
}

#[test]
fn reference_selection_requires_every_explicit_parent_mode_and_unique_flag() {
    let complete = [
        "--learning-reference-selection",
        "--learning-document-evidence",
        "--learning-evidence",
        "--learning-context",
        "--learning-proposal-recovery",
    ];
    let mut args = complete.map(OsString::from).to_vec();
    assert!(Mode::take(&mut args).expect("explicit v6") == Mode::SourceLinkedReference);
    assert!(args.is_empty());
    for missing in 1..complete.len() {
        let mut args = complete
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != missing)
            .map(|(_, s)| OsString::from(s))
            .collect();
        assert!(Mode::take(&mut args).is_err());
    }
    let mut duplicate = complete.map(OsString::from).to_vec();
    duplicate.push(OsString::from(complete[0]));
    assert!(Mode::take(&mut duplicate).is_err());
}

#[test]
fn full_reference_selection_entry_accepts_fifteen_arguments_and_rejects_excess_before_launch() {
    let root = std::env::temp_dir().join(format!(
        "kinetra-v6-entry-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    std::fs::create_dir(&root).expect("fixture root");
    let root = root.canonicalize().expect("canonical fixture root");
    let record = root.join("new-record");
    let repository = root.join("repository");
    std::fs::create_dir(&repository).expect("fixture repository");
    let args = vec![
        OsString::from("/missing/kinetra-v6-entry-worker"),
        OsString::from("deepseek"),
        OsString::from("fixture-model"),
        OsString::from("controlled entry parse"),
        OsString::from("--record-directory"),
        record.into_os_string(),
        OsString::from("--learning-context"),
        OsString::from("--learning-proposal-recovery"),
        OsString::from("--learning-evidence"),
        OsString::from("--learning-document-evidence"),
        OsString::from("--learning-reference-selection"),
        OsString::from("--memory-repository"),
        repository.into_os_string(),
        OsString::from("--context-robot"),
        OsString::from("0000000000000000000000000000004d"),
    ];
    assert_eq!(args.len(), 15);
    assert!(
        super::super::run(args.clone().into_iter())
            .expect_err("no provider or worker launched")
            .to_string()
            .contains("worker must be an existing absolute path")
    );
    let mut excess = args;
    excess.push(OsString::from("unexpected"));
    assert!(
        super::super::run(excess.into_iter())
            .expect_err("excess bounded before launch")
            .to_string()
            .starts_with("usage:")
    );
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn v7_review_requires_parent_modes_and_accepts_complete_sixteen_argument_entry() {
    let flags = [
        "--learning-reference-review",
        "--learning-reference-selection",
        "--learning-document-evidence",
        "--learning-evidence",
        "--learning-context",
        "--learning-proposal-recovery",
    ];
    let mut all = flags.map(OsString::from).to_vec();
    assert!(Mode::take(&mut all).expect("v7") == Mode::SourceLinkedReferenceReview);
    assert!(all.is_empty());
    for missing in 1..flags.len() {
        let mut args = flags
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != missing)
            .map(|(_, s)| OsString::from(s))
            .collect();
        assert!(Mode::take(&mut args).is_err());
    }
    let root = std::env::temp_dir().join(format!(
        "kinetra-v7-entry-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    std::fs::create_dir(&root).expect("root");
    let root = root.canonicalize().expect("canonical");
    let repo = root.join("repository");
    std::fs::create_dir(&repo).expect("repo");
    let mut args = vec![
        OsString::from("/missing/kinetra-v7-worker"),
        OsString::from("deepseek"),
        OsString::from("fixture-model"),
        OsString::from("literal goal"),
        OsString::from("--record-directory"),
        root.join("new-record").into_os_string(),
        OsString::from("--memory-repository"),
        repo.into_os_string(),
        OsString::from("--context-robot"),
        OsString::from("0000000000000000000000000000004d"),
    ];
    args.extend(flags.map(OsString::from));
    assert_eq!(args.len(), 16);
    let error =
        super::super::run(args.clone().into_iter()).expect_err("stops before worker/provider");
    assert!(
        error
            .to_string()
            .contains("worker must be an existing absolute path"),
        "{error}"
    );
    args.push(OsString::from("excess"));
    assert!(
        super::super::run(args.into_iter())
            .expect_err("bounded entry")
            .to_string()
            .starts_with("usage:")
    );
    std::fs::remove_dir_all(root).expect("cleanup");
}
