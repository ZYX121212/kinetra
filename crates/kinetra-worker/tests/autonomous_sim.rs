//! Actual host-clock worker mechanism qualification, explicitly without a model.
#![cfg(not(feature = "mujoco-worker-shared"))]
use std::{
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};
struct OwnedCheck(Option<Child>);
impl Drop for OwnedCheck {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
fn run(args: &[&str]) -> Output {
    let child = Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--autonomous-sim-check")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("owned qualification worker");
    let mut owned = OwnedCheck(Some(child));
    let started = Instant::now();
    loop {
        if owned
            .0
            .as_mut()
            .expect("owned child")
            .try_wait()
            .expect("bounded observation")
            .is_some()
        {
            return owned
                .0
                .take()
                .expect("terminal child")
                .wait_with_output()
                .expect("original output");
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "mechanism qualification exceeded test harness limit"
        );
        thread::sleep(Duration::from_millis(10));
    }
}
#[test]
fn actual_worker_preserves_device_across_three_steps_and_cancel_is_not_goal_acceptance() {
    let normal = run(&[]);
    assert!(
        normal.status.success(),
        "{}",
        String::from_utf8_lossy(&normal.stderr)
    );
    assert!(normal.stderr.is_empty());
    assert_eq!(
        String::from_utf8(normal.stdout).expect("UTF8"),
        "autonomous_sim_check=completed persistent_device=true steps=3 original_home=true original_world=true original_outcomes=true stationary=true monotonic=true model=none task_acceptance=false\n"
    );
    let cancelled = run(&["--cancel"]);
    assert!(
        cancelled.status.success(),
        "{}",
        String::from_utf8_lossy(&cancelled.stderr)
    );
    assert!(cancelled.stderr.is_empty());
    assert_eq!(
        String::from_utf8(cancelled.stdout).expect("UTF8"),
        "autonomous_sim_check=cancelled persistent_device=true original_outcome=true stationary=true task_goal=false model=none task_acceptance=false\n"
    );
    for args in [&["--unknown"][..], &["--cancel", "extra"][..]] {
        let rejected = run(args);
        assert_eq!(rejected.status.code(), Some(2));
        assert!(rejected.stdout.is_empty());
    }
}

#[test]
fn actual_worker_archives_original_measured_home_before_motion_and_refuses_overwrite() {
    use kinetra_protocol::TaskOriginArchive;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };
    struct Directory(std::path::PathBuf);
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let path = std::env::temp_dir().join(format!(
        "kinetra-worker-task-origin-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("fixture epoch")
            .as_nanos()
    ));
    fs::create_dir(&path).expect("exclusive fixture directory");
    let dir = Directory(path);
    let file = dir.0.join("origin.pb");
    let path = file.to_str().expect("fixture UTF8 path");
    let result = run(&["--origin-archive", path]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    let output = String::from_utf8(result.stdout).expect("UTF8 output");
    assert_eq!(
        output,
        "task_origin_archive=true original_home=true synced_closed_reopened=true task_journal=false\nautonomous_sim_check=completed persistent_device=true steps=3 original_home=true original_world=true original_outcomes=true stationary=true monotonic=true model=none task_acceptance=false\n"
    );
    let bytes = fs::read(&file).expect("original file");
    let origin =
        TaskOriginArchive::read_from(&mut fs::File::open(&file).expect("independent open"))
            .expect("original archive");
    assert_eq!(origin.encode().expect("canonical original"), bytes);
    let observation = origin.home().state();
    assert_eq!(observation.pose().x_meters().to_bits(), 0.0f64.to_bits());
    assert_eq!(observation.pose().y_meters().to_bits(), 0.0f64.to_bits());
    assert!(observation.velocity().is_stationary());
    assert_eq!(
        origin.home().observed_at(),
        origin.declaration().identity().declared_at()
    );
    assert_eq!(
        origin
            .home()
            .valid_until()
            .checked_duration_since(origin.home().observed_at())
            .expect("original home window"),
        Duration::from_millis(50)
    );
    assert_eq!(origin.declaration().goal().targets().len(), 2);
    assert_eq!(origin.declaration().limits().motion_attempts(), 6);
    let overwrite = run(&["--origin-archive", path]);
    assert_eq!(overwrite.status.code(), Some(2));
    assert!(overwrite.stdout.is_empty());
    assert_eq!(fs::read(&file).expect("unchanged original"), bytes);
    let malformed = run(&["--origin-archive"]);
    assert_eq!(malformed.status.code(), Some(2));
    assert!(malformed.stdout.is_empty());
}

mod original_child_evidence {
    use super::run;
    use kinetra_core::{ExecutionEvent, FrameId, Timestamp, WorldEntityConfidence};
    use kinetra_protocol::{
        EpisodeArchive, TaskOriginArchive, WorldEpisodeArchive, WorldSourceArchive,
    };
    use kinetra_runtime::{
        ChildSettlementKind, MotionVerificationConfig, MotionVerifier, WorldChildOutcome,
        WorldChildSettlementAdapter, WorldMotionProfile, WorldReplayConfig, WorldSourceHistory,
    };
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };
    type Archive = WorldEpisodeArchive<4096, 256, 1>;
    struct Directory(std::path::PathBuf);
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn replay(
        archive: &Archive,
        config: &WorldReplayConfig,
    ) -> Result<WorldChildOutcome, kinetra_runtime::ChildSettlementError> {
        WorldChildSettlementAdapter::world_outcome::<3>(
            archive.execution().execution_id(),
            archive.execution().events(),
            None,
            WorldSourceHistory::new(
                archive.source().events(),
                archive.source().events().len() as u64,
                None,
            )
            .expect("complete source"),
            *config,
        )
    }
    fn config(frame: FrameId) -> WorldReplayConfig {
        WorldReplayConfig::new(
            WorldMotionProfile::new(
                frame,
                WorldEntityConfidence::new(0.9).expect("independent confidence"),
            ),
            MotionVerifier::new(
                MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("independent limits"),
            ),
        )
    }
    fn check_child(
        archive: &Archive,
        origin: &TaskOriginArchive,
        slot: usize,
        prior_terminal: Timestamp,
    ) -> Timestamp {
        assert_eq!(archive.execution().runtime_id(), origin.runtime_id());
        assert_eq!(archive.execution().generation(), origin.generation());
        assert_eq!(archive.source().events().len(), (slot + 1) * 4);
        let outcome = replay(archive, &config(origin.home().state().pose().frame()))
            .expect("original causal outcome");
        assert_eq!(
            outcome.settlement().kind(),
            ChildSettlementKind::VerifiedSuccess
        );
        assert_eq!(
            outcome.proposal().principal_id(),
            origin.declaration().identity().principal()
        );
        assert_eq!(
            outcome.proposal().session_id(),
            origin.declaration().identity().session()
        );
        assert!(
            outcome
                .proposal()
                .proposed_at()
                .checked_duration_since(prior_terminal)
                .is_ok()
        );
        let observed = outcome.observation().expect("actual feedback");
        assert_eq!(observed.device_id(), origin.home().state().device_id());
        assert!(observed.velocity().is_stationary());
        assert!(
            origin
                .declaration()
                .identity()
                .deadline()
                .checked_duration_since(outcome.settlement().settled_at())
                .expect("original window")
                > Duration::ZERO
        );
        let entity = outcome.intent().selection().record().entity_id();
        let expected = match slot {
            0 => origin.declaration().goal().targets()[1],
            1 => origin.declaration().goal().targets()[0],
            _ => origin.declaration().goal().home(),
        };
        assert_eq!(entity, expected);
        if slot == 2 {
            assert_eq!(
                outcome.intent().selection().record().geometry().pose(),
                origin.home().state().pose()
            );
        }
        outcome.settlement().settled_at()
    }
    fn check_substitution(children: &[Archive], origin: &TaskOriginArchive) {
        // Shape/checksum is valid, but version 2 used by the second physical
        // decision is absent from the first World source prefix.
        let wrong = WorldEpisodeArchive::new(
            EpisodeArchive::<4096, 1>::new(
                origin.runtime_id(),
                origin.generation(),
                children[1].execution().events().to_vec(),
                children[1].execution().events().len() as u64,
                None,
            )
            .expect("physical shape"),
            WorldSourceArchive::<256>::new(
                origin.runtime_id(),
                origin.generation(),
                children[0].source().events().to_vec(),
                4,
            )
            .expect("source shape"),
        )
        .expect("same identity structural join");
        let wrong = Archive::decode(&wrong.encode().expect("rehashed shape"))
            .expect("structural integrity is insufficient");
        assert!(replay(&wrong, &config(origin.home().state().pose().frame())).is_err());
        assert!(replay(&children[0], &config(FrameId::from_u128(999))).is_err());
    }
    #[test]
    fn actual_worker_reopens_each_original_world_physical_child_and_rejects_source_substitution() {
        let dir = Directory(std::env::temp_dir().join(format!(
                "kinetra-task-children-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("epoch")
                    .as_nanos()
            )));
        let path = dir.0.to_str().expect("UTF8 fixture");
        let output = run(&["--evidence-directory", path]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        let text = String::from_utf8(output.stdout).expect("UTF8");
        assert_eq!(text.lines().count(), 4);
        assert!(text.contains("task_transition_archive=true actual_accepted_records=true prefixes=3 full_bytes=true synced_closed_reopened=true independent_original_physics=true model=none full_task_journal=false task_acceptance=false"));
        assert!(text.contains("task_physical_archives=true steps=3 original_sources=true synced_closed_reopened=true causal_replay=true model=none task_journal=false task_acceptance=false"));
        assert_eq!(
            fs::metadata(&dir.0)
                .expect("directory")
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(fs::read_dir(&dir.0).expect("complete directory").count(), 7);
        let origin = TaskOriginArchive::read_from(
            &mut fs::File::open(dir.0.join("origin.pb")).expect("original open"),
        )
        .expect("original root");
        let mut prior_source: Vec<ExecutionEvent> = Vec::new();
        let mut prior_terminal = origin.declaration().identity().declared_at();
        let mut children = Vec::new();
        let mut original_files = Vec::new();
        for slot in 0..3 {
            let file = dir.0.join(format!("step-{slot}.pb"));
            assert_eq!(
                fs::metadata(&file).expect("file").permissions().mode() & 0o777,
                0o600
            );
            let bytes = fs::read(&file).expect("original bytes");
            let archive = Archive::read_from(&mut fs::File::open(&file).expect("independent open"))
                .expect("original child");
            assert_eq!(archive.encode().expect("canonical child"), bytes);
            assert!(archive.source().events().starts_with(&prior_source));
            prior_terminal = check_child(&archive, &origin, slot, prior_terminal);
            assert!(
                children
                    .iter()
                    .all(|a: &Archive| a.execution().execution_id()
                        != archive.execution().execution_id())
            );
            prior_source = archive.source().events().to_vec();
            let mut corrupt = bytes.clone();
            let last = corrupt.len() - 1;
            corrupt[last] ^= 1;
            assert!(Archive::decode(&corrupt).is_err());
            assert!(Archive::decode(&bytes[..bytes.len() - 1]).is_err());
            original_files.push((file, bytes));
            let task_file = dir.0.join(format!("task-prefix-{slot}.pb"));
            assert_eq!(
                fs::metadata(&task_file)
                    .expect("task file")
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
            let task_bytes = fs::read(&task_file).expect("original task bytes");
            let task = kinetra_protocol::TaskTransitionArchive::read_from(
                &mut fs::File::open(&task_file).expect("independent task open"),
            )
            .expect("complete task prefix");
            assert_eq!(task.produced_count(), (slot + 1) * 5);
            assert_eq!(
                task.origin().encode().expect("task origin"),
                origin.encode().expect("original origin")
            );
            assert_eq!(task.encode().expect("canonical task prefix"), task_bytes);
            assert!(task.records().all(|record| record.starts_with(b"KTR1")));
            original_files.push((task_file, task_bytes));
            children.push(archive);
        }
        check_substitution(&children, &origin);
        let overwrite = run(&["--evidence-directory", path]);
        assert_eq!(overwrite.status.code(), Some(2));
        assert!(overwrite.stdout.is_empty());
        for (file, bytes) in original_files {
            assert_eq!(fs::read(file).expect("unchanged archive"), bytes);
        }
        let malformed = run(&["--evidence-directory"]);
        assert_eq!(malformed.status.code(), Some(2));
        assert!(malformed.stdout.is_empty());
    }
}
