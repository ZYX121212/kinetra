//! Actual trusted publication and actual Worker queries; no new provider call or motion.
use super::*;
use std::os::unix::fs::PermissionsExt;
const EPISODE: &[u8] = include_bytes!("../../../kinetra-agent/tests/memory_stopped_episode.pb");
const BINDING: &[u8] = include_bytes!("stopped_independent_binding.pb");
const STEM: &str = "6eb62cc2a695ea40a7e536e1ccfb9b801f0796befa71704c79c850d354745913";
struct Published {
    repository: SharedMemory,
    inputs: SharedMemory,
}
fn private_write(path: &std::path::Path, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("original fixture bytes");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).expect("private input");
}
impl Published {
    fn new() -> Self {
        let repository = SharedMemory::new();
        let inputs = SharedMemory::new();
        private_write(&inputs.0.join("binding.pb"), BINDING);
        private_write(&inputs.0.join("episode.pb"), EPISODE);
        let scope = kinetra_protocol::MemoryArchive::decode(BINDING)
            .expect("independent association")
            .snapshot()
            .scope();
        let snapshot = kinetra_runtime::MemoryIndex::new(scope)
            .snapshot()
            .expect("empty snapshot");
        drop(
            kinetra_platform::process::MemoryArchiveStore::create(&repository.0, &snapshot)
                .expect("explicit existing repository"),
        );
        Self { repository, inputs }
    }
    fn run(&self, generation: &str) -> std::process::Output {
        std::process::Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
            .arg("--memory-publish-stopped")
            .arg(&self.repository.0)
            .args([
                "00000000000000000000000000000003",
                "0000000000000000000000000000004d",
                generation,
            ])
            .arg(self.inputs.0.join("binding.pb"))
            .arg(self.inputs.0.join("episode.pb"))
            .args([
                "0000000000000000b54eb2377ac8f66a",
                "00000000000018deb54eb2377ac8f66a",
                "000000000438ad25cf21320e86ad02c0",
            ])
            .output()
            .expect("actual operator process")
    }
    fn publish(&self) {
        let result = self.run("1");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let receipt: serde_json::Value = serde_json::from_slice(&result.stdout).expect("receipt");
        private_write(&self.inputs.0.join("publication.json"), &result.stdout);
        assert_eq!(receipt["generation"], 2);
        assert_eq!(receipt["historical_only"], true);
        assert_eq!(receipt["new_execution"], false);
        assert_eq!(receipt["original_recorded_at_nanos"], 8_505_413_665_u64);
    }
    fn path(&self, suffix: &str) -> std::path::PathBuf {
        self.repository.0.join(format!("source-{STEM}.{suffix}.pb"))
    }
}
fn stop(mut reader: Recorded) {
    reader.session.send("stop");
    let result = reader.session.read();
    assert!(result.contains("\"steps\":0"));
    reader.session.close();
}
#[test]
fn registered_stopped_memory_actual_operator_and_foreign_task_query_keep_original_failure() {
    let fixture = Published::new();
    fixture.publish();
    let snapshot = fixture.repository.snapshot();
    let record = &snapshot.records()[0];
    assert_eq!(
        record.evidence(),
        kinetra_core::MemoryEvidence::VerifiedFailure
    );
    let mut reader = memory_reader(&fixture.repository);
    assert_ne!(
        reader.prefix(0).origin().declaration().identity(),
        record.sources()[0].task()
    );
    let query = delivered_memory_query(&mut reader, "stopped-motion-v1");
    assert_eq!(
        response(&query)
            .hits()
            .expect("actual original replay")
            .records(),
        snapshot.records()
    );
    assert_eq!(
        std::fs::read(fixture.path("stopped")).expect("registered original"),
        EPISODE
    );
    if let Some(dest) = std::env::var_os("KINETRA_REGISTERED_STOPPED_EVIDENCE") {
        let dest = std::path::PathBuf::from(dest);
        std::fs::create_dir_all(&dest).expect("evidence");
        std::fs::copy(
            fixture.inputs.0.join("publication.json"),
            dest.join("publication.json"),
        )
        .expect("this publication receipt");
        for suffix in ["binding", "stopped-root", "stopped"] {
            std::fs::copy(
                fixture.path(suffix),
                dest.join(format!("source.{suffix}.pb")),
            )
            .expect("original source");
        }
        std::fs::write(
            dest.join("memory.pb"),
            kinetra_protocol::MemoryArchive::new(snapshot.clone())
                .encode()
                .expect("archive"),
        )
        .expect("snapshot");
        std::fs::write(dest.join("query.pb"), query.encode().expect("query")).expect("query bytes");
        std::fs::write(
            dest.join("task-origin.pb"),
            reader.prefix(0).origin().encode().expect("origin"),
        )
        .expect("origin bytes");
    }
    stop(reader);
    assert_eq!(fixture.repository.snapshot(), snapshot);
}
#[test]
fn registered_stopped_memory_cache_withdraws_each_missing_corrupt_or_ambiguous_source() {
    let fixture = Published::new();
    fixture.publish();
    let snapshot = fixture.repository.snapshot();
    let mut reader = memory_reader(&fixture.repository);
    for suffix in ["binding", "stopped-root", "stopped"] {
        let path = fixture.path(suffix);
        let bytes = std::fs::read(&path).expect("current source");
        std::fs::remove_file(&path).expect("source lost");
        let missing = delivered_memory_query(&mut reader, "stopped-motion-v1");
        assert_eq!(
            response(&missing).exclusions().source_missing,
            1,
            "{suffix}"
        );
        private_write(&path, b"corrupt original source");
        let corrupt = delivered_memory_query(&mut reader, "stopped-motion-v1");
        assert_eq!(
            response(&corrupt).exclusions().source_corrupt,
            1,
            "{suffix}"
        );
        private_write(&path, &bytes);
        let restored = delivered_memory_query(&mut reader, "stopped-motion-v1");
        assert_eq!(
            response(&restored).hits().expect("fresh recheck").records(),
            snapshot.records()
        );
    }
    private_write(&fixture.path("world"), b"ambiguous format");
    let ambiguous = delivered_memory_query(&mut reader, "stopped-motion-v1");
    assert_eq!(response(&ambiguous).exclusions().source_corrupt, 1);
    std::fs::remove_file(fixture.path("world")).expect("remove ambiguity");
    stop(reader);
}
#[test]
fn registered_stopped_memory_publication_refuses_writer_stale_duplicate_and_damaged_input() {
    let fixture = Published::new();
    let initial = fixture.repository.snapshot();
    let writer =
        kinetra_platform::process::MemoryArchiveStore::open(&fixture.repository.0, initial.scope())
            .expect("sole writer");
    assert!(!fixture.run("1").status.success());
    drop(writer);
    assert!(!fixture.run("2").status.success());
    private_write(
        &fixture.inputs.0.join("episode.pb"),
        &EPISODE[..EPISODE.len() - 1],
    );
    assert!(!fixture.run("1").status.success());
    assert_eq!(fixture.repository.snapshot(), initial);
    assert!(!fixture.path("binding").exists());
    private_write(&fixture.inputs.0.join("episode.pb"), EPISODE);
    fixture.publish();
    let published = fixture.repository.snapshot();
    assert!(!fixture.run("1").status.success());
    assert!(!fixture.run("2").status.success());
    assert_eq!(fixture.repository.snapshot(), published);
}
#[test]
fn registered_stopped_memory_tombstone_survives_cold_query_and_refuses_reinsertion() {
    let fixture = Published::new();
    fixture.publish();
    let snapshot = fixture.repository.snapshot();
    let mut reader = memory_reader(&fixture.repository);
    let record = &snapshot.records()[0];
    let mut index = kinetra_runtime::MemoryIndex::from_snapshot(&snapshot);
    index
        .remove(record.id(), record.revision(), record.created_at())
        .expect("explicit removal");
    let removed = index.snapshot().expect("tombstone");
    let mut store = kinetra_platform::process::MemoryArchiveStore::open(
        &fixture.repository.0,
        snapshot.scope(),
    )
    .expect("trusted writer");
    store
        .publish(snapshot.generation(), &removed)
        .expect("atomic deletion");
    drop(store);
    let query = delivered_memory_query(&mut reader, "stopped-motion-v1");
    assert!(
        response(&query)
            .hits()
            .expect("current removal")
            .records()
            .is_empty()
    );
    stop(reader);
    let mut cold = memory_reader(&fixture.repository);
    let query = delivered_memory_query(&mut cold, "stopped-motion-v1");
    assert!(
        response(&query)
            .hits()
            .expect("cold removal")
            .records()
            .is_empty()
    );
    stop(cold);
    assert!(!fixture.run("3").status.success());
    assert_eq!(fixture.repository.snapshot(), removed);
    assert_eq!(
        std::fs::read(fixture.path("stopped")).expect("source not rewritten"),
        EPISODE
    );
}

#[test]
fn registered_stopped_memory_operator_refuses_unsafe_input_and_pending_recovery() {
    let fixture = Published::new();
    let initial = fixture.repository.snapshot();
    let input = fixture.inputs.0.join("episode.pb");
    std::fs::set_permissions(&input, std::fs::Permissions::from_mode(0o644)).expect("unsafe mode");
    assert!(!fixture.run("1").status.success());
    std::fs::remove_file(&input).expect("replace by link");
    std::os::unix::fs::symlink(fixture.inputs.0.join("binding.pb"), &input).expect("input link");
    assert!(!fixture.run("1").status.success());
    std::fs::remove_file(&input).expect("remove link");
    private_write(&input, EPISODE);
    for name in [".memory.pending", ".memory.knowledge-gc.pending"] {
        let marker = fixture.repository.0.join(name);
        private_write(&marker, b"unresolved recovery");
        assert!(!fixture.run("1").status.success());
        assert_eq!(
            std::fs::read(&marker).expect("unmodified failure"),
            b"unresolved recovery"
        );
        std::fs::remove_file(marker).expect("fixture explicit recovery");
    }
    assert_eq!(fixture.repository.snapshot(), initial);
    assert!(!fixture.path("stopped-root").exists());
}
