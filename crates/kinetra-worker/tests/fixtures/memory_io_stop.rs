//! Actual independent storage faults alongside a running host-clock simulation Worker.
//! Fixed stimuli; no provider/model acceptance, `ContextPacket` or production integration.
use super::Recorded;
use kinetra_core::{MemoryRevision, MemoryScope, MemorySnapshot, RobotId, Timestamp};
use kinetra_platform::process::{
    MemoryArchiveStore, MemoryIoBudget, MemoryIoConfig, MemoryIoError, MemoryIoOpen,
    MemoryIoOperation, MemoryIoPoll, MemoryIoService, MemoryIoTask, MemoryIoValue,
    MemoryStoreError, spawn_memory_io,
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    thread,
    time::{Duration, Instant},
};

struct IoOwner {
    service: MemoryIoService,
    worker: MemoryIoTask,
}
impl IoOwner {
    fn collect(
        &mut self,
        id: kinetra_platform::process::MemoryIoId,
    ) -> kinetra_platform::process::MemoryIoReceipt {
        let limit = Instant::now() + Duration::from_secs(5);
        loop {
            if let MemoryIoPoll::Complete(receipt) =
                self.service.try_poll(id).expect("same live service")
            {
                return *receipt;
            }
            assert!(
                Instant::now() < limit,
                "specific memory operation has not completed"
            );
            thread::sleep(Duration::from_millis(1));
        }
    }
    fn finish(&mut self) {
        self.service.close();
        let limit = Instant::now() + Duration::from_secs(5);
        while !self
            .worker
            .try_join()
            .expect("actual healthy IO-thread termination")
        {
            assert!(Instant::now() < limit);
            thread::sleep(Duration::from_millis(1));
        }
    }
}
impl Drop for IoOwner {
    fn drop(&mut self) {
        self.service.close();
        let limit = Instant::now() + Duration::from_secs(5);
        while matches!(self.worker.try_join(), Ok(false)) && Instant::now() < limit {
            thread::sleep(Duration::from_millis(1));
        }
    }
}
#[test]
fn actual_storage_corruption_and_permissions_do_not_bypass_stop_or_original_task() {
    for corrupt in [true, false] {
        let mut recorded = Recorded::new();
        let root = recorded.prefix(0).origin().clone();
        let original_bytes = root.encode().expect("independent original root");
        let identity = root.declaration().identity();
        recorded.session.send("state");
        let state: serde_json::Value =
            serde_json::from_str(&recorded.session.read()).expect("actual owner state");
        let evaluated = state["observation"]["evaluated_at_nanos"]
            .as_u64()
            .expect("original host-clock check time");
        let anchor = Timestamp::from_nanos(identity.declared_at().domain(), evaluated);
        let received = Instant::now();
        // Host-clock bridge uses real elapsed time. Preserve original domain/deadline;
        // this local request clock is never written into a historical observation.
        let budget = || {
            MemoryIoBudget::new(
                identity,
                anchor
                    .checked_add(received.elapsed())
                    .expect("bounded host elapsed"),
            )
            .expect("original task still has budget")
        };
        let (mut io, directory) = start_io(&recorded.directory, budget());
        let version = state["scene_revision"]
            .as_u64()
            .expect("actual current scene version");
        recorded
            .session
            .send(&format!("invoke {:032x} {version}", 4));
        thread::sleep(Duration::from_millis(80));
        let path = directory.join("memory.archive");
        if corrupt {
            fs::write(&path, b"actual corrupt archive during live motion")
                .expect("actual file corruption");
        } else {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644))
                .expect("actual permission violation");
        }
        let id = io
            .service
            .try_submit(budget(), MemoryIoOperation::Load)
            .expect("one bounded read; no healthy-empty substitution");
        let failure = io.collect(id);
        assert_eq!(failure.id(), id);
        assert_eq!(failure.budget().task(), identity);
        assert!(matches!(
            (corrupt, failure.into_result()),
            (
                true,
                Err(MemoryIoError::Store(MemoryStoreError::Archive(_)))
            ) | (
                false,
                Err(MemoryIoError::Store(MemoryStoreError::UnsafePath))
            )
        ));
        recorded.session.send("stop");
        let stopped = recorded.session.read();
        assert!(stopped.contains("\"stationary\":true"));
        assert!(stopped.contains("\"stopped\":true"));
        assert!(stopped.contains("\"verified\":false"));
        assert!(stopped.contains("\"task_completed\":false"));
        recorded.session.close();
        io.finish();
        verify_original_stop(&recorded, &root, &stopped, &original_bytes);
        // The actual failed memory file is neither overwritten nor made healthy-empty.
        if corrupt {
            assert_eq!(
                fs::read(&path).expect("retained corrupt bytes"),
                b"actual corrupt archive during live motion"
            );
        } else {
            assert_eq!(
                fs::metadata(&path)
                    .expect("retained fault")
                    .permissions()
                    .mode()
                    & 0o777,
                0o644
            );
        }
        println!(
            "memory_io_live_fault={} actual_worker=true actual_stop=true stationary=true goal_success=false original_task_unchanged=true independent_child_reopened=true provider=none",
            if corrupt {
                "corrupt_archive"
            } else {
                "unsafe_permissions"
            }
        );
    }
}

fn verify_original_stop(
    recorded: &Recorded,
    root: &kinetra_protocol::TaskOriginArchive,
    stopped: &str,
    original_bytes: &[u8],
) {
    let identity = root.declaration().identity();
    let child = kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::read_from(
        &mut fs::File::open(recorded.directory.join("step-0.pb"))
            .expect("actual original cancellation child"),
    )
    .expect("original physical archive reopens");
    assert_eq!(child.execution().runtime_id(), root.runtime_id());
    assert_eq!(child.execution().generation(), root.generation());
    let original_stop: serde_json::Value =
        serde_json::from_str(stopped).expect("original producer result");
    let source_count = original_stop["world_source_count"]
        .as_u64()
        .expect("actual original World producer extent");
    let history =
        kinetra_runtime::WorldSourceHistory::new(child.source().events(), source_count, None)
            .expect("complete original World history");
    // Independently commissioned original host-clock body profile from setup.rs.
    let frame = identity
        .id()
        .as_u128()
        .checked_mul(1_000_000)
        .and_then(|base| base.checked_add(11))
        .expect("original validated namespace");
    let profile = kinetra_runtime::WorldMotionProfile::new(
        kinetra_core::FrameId::from_u128(frame),
        kinetra_core::WorldEntityConfidence::new(0.9).expect("original confidence limit"),
    );
    let verifier = kinetra_runtime::MotionVerifier::new(
        kinetra_runtime::MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01)
            .expect("original independent physical outcome limits"),
    );
    let replay = kinetra_runtime::CausalReplay::replay_world_with_source::<3>(
        child.execution().execution_id(),
        child.execution().events(),
        None,
        history,
        kinetra_runtime::WorldReplayConfig::new(profile, verifier),
    )
    .expect("independent original World and stop causality");
    assert!(matches!(
        replay.termination(),
        Some(kinetra_core::ExecutionTermination::Cancelled { .. })
    ));
    assert_eq!(
        recorded
            .prefix(0)
            .origin()
            .encode()
            .expect("original root unchanged"),
        original_bytes
    );
}

fn start_io(parent: &std::path::Path, budget: MemoryIoBudget) -> (IoOwner, std::path::PathBuf) {
    let identity = budget.task();
    let scope = MemoryScope::new(
        identity.principal(),
        RobotId::new(1).expect("operator logical simulation robot"),
    )
    .expect("bound scope");
    let directory = parent.join("memory");
    fs::create_dir(&directory).expect("explicit private test repository");
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).expect("private owner");
    let directory = directory.canonicalize().expect("canonical operator path");
    let initial = MemorySnapshot::new(scope, MemoryRevision::FIRST, &[], &[])
        .expect("bounded storage fixture");
    drop(MemoryArchiveStore::create(&directory, &initial).expect("ordinary setup outside control"));
    let config = MemoryIoConfig::new(directory.clone(), scope, MemoryIoOpen::Existing, vec![])
        .expect("scope from original task, not model");
    let (service, startup, worker) =
        spawn_memory_io(config, budget).expect("ordinary storage worker");
    let mut io = IoOwner { service, worker };
    assert!(matches!(
        io.collect(startup).into_result(),
        Ok(MemoryIoValue::Loaded { .. })
    ));

    (io, directory)
}
