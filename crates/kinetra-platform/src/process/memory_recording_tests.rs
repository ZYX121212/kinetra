//! Actual files plus explicit pre/post-publication fault injection; no control handles.
use super::{ARCHIVE, LOCK, MemoryArchiveStore, MemoryStoreError, Stage};
use kinetra_core::{
    ClockDomain, MemoryId, MemoryRevision, MemoryScope, MemorySnapshot, MemoryTombstone,
    PrincipalId, RobotId, Timestamp,
};
use kinetra_protocol::MemoryArchive;
use std::{
    fs::{self, File},
    io,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let mut nonce = [0_u8; 16];
        getrandom::fill(&mut nonce).expect("fixture random");
        let p = std::env::temp_dir().join(format!(
            "kinetra-memory-store-{:032x}",
            u128::from_be_bytes(nonce)
        ));
        fs::create_dir(&p).expect("unique fixture directory");
        fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).expect("private directory");
        Self(p.canonicalize().expect("canonical fixture directory"))
    }
    fn file(&self, name: &str, bytes: &[u8]) {
        fs::write(self.0.join(name), bytes).expect("fixture bytes");
        fs::set_permissions(self.0.join(name), fs::Permissions::from_mode(0o600))
            .expect("private file");
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn scope(robot: u128) -> MemoryScope {
    MemoryScope::new(
        PrincipalId::from_u128(1),
        RobotId::new(robot).expect("robot"),
    )
    .expect("scope")
}
fn snapshot(generation: u64) -> MemorySnapshot {
    let tombstones = if generation > 1 {
        vec![
            MemoryTombstone::new(
                MemoryId::new(5).expect("id"),
                MemoryRevision::new(2).expect("revision"),
                Timestamp::from_nanos(ClockDomain::realtime(1).expect("epoch"), 9),
            )
            .expect("tombstone"),
        ]
    } else {
        vec![]
    };
    MemorySnapshot::new(
        scope(1),
        MemoryRevision::new(generation).expect("generation"),
        &[],
        &tombstones,
    )
    .expect("snapshot")
}

#[test]
fn actual_atomic_publish_preserves_open_reader_then_reopens_original_tombstone() {
    let dir = Fixture::new();
    let mut store = MemoryArchiveStore::create(&dir.0, &snapshot(1)).expect("first publication");
    let mut old_reader = File::open(dir.0.join(ARCHIVE)).expect("independent original reader");
    let commit = store
        .publish(MemoryRevision::FIRST, &snapshot(2))
        .expect("new publication");
    assert_eq!(commit.generation().get(), 2);
    assert_eq!(store.committed(), Some(commit));
    assert_eq!(
        MemoryArchive::read_from(&mut old_reader)
            .expect("old complete inode")
            .snapshot(),
        &snapshot(1)
    );
    assert_eq!(store.load().expect("new complete inode"), snapshot(2));
    assert!(!dir.0.join(".memory.pending").exists());
    drop(store);
    assert!(!dir.0.join(LOCK).exists());
    let reopened =
        MemoryArchiveStore::open(&dir.0, scope(1)).expect("new writer after explicit drop");
    assert_eq!(reopened.load().expect("cold reopen"), snapshot(2));
}

#[test]
fn single_writer_conflicts_cannot_remove_first_lock_and_crash_lock_is_not_stolen() {
    let dir = Fixture::new();
    let first = MemoryArchiveStore::create(&dir.0, &snapshot(1)).expect("first");
    assert!(matches!(
        MemoryArchiveStore::open(&dir.0, scope(1)),
        Err(MemoryStoreError::Locked)
    ));
    assert!(dir.0.join(LOCK).is_file());
    let child = std::process::Command::new(std::env::current_exe().expect("test executable"))
        .args([
            "--exact",
            "process::memory_recording::tests::child_writer_probe",
            "--nocapture",
        ])
        .env("KINETRA_MEMORY_STORE_LOCK_PROBE", &dir.0)
        .output()
        .expect("independent process lock probe");
    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );

    assert!(matches!(
        MemoryArchiveStore::create(&dir.0, &snapshot(1)),
        Err(MemoryStoreError::Locked)
    ));
    assert_eq!(first.load().expect("original writer retained"), snapshot(1));
    drop(first);
    dir.file(LOCK, b"operator must verify crashed writer is gone");
    assert!(matches!(
        MemoryArchiveStore::open(&dir.0, scope(1)),
        Err(MemoryStoreError::Locked)
    ));
    assert_eq!(
        fs::read(dir.0.join(LOCK)).expect("untouched lock"),
        b"operator must verify crashed writer is gone"
    );
}

#[test]
fn explicit_create_open_scope_and_expected_generation_never_overwrite_existing_data() {
    let dir = Fixture::new();
    assert!(matches!(
        MemoryArchiveStore::open(&dir.0, scope(1)),
        Err(MemoryStoreError::Missing)
    ));
    let mut store = MemoryArchiveStore::create(&dir.0, &snapshot(1)).expect("create");
    assert!(matches!(
        store.publish(MemoryRevision::new(2).expect("revision"), &snapshot(3)),
        Err(MemoryStoreError::RevisionConflict)
    ));
    assert!(matches!(
        store.publish(MemoryRevision::FIRST, &snapshot(1)),
        Err(MemoryStoreError::RevisionConflict)
    ));
    let foreign = MemorySnapshot::new(
        scope(2),
        MemoryRevision::new(2).expect("revision"),
        &[],
        &[],
    )
    .expect("foreign");
    assert!(matches!(
        store.publish(MemoryRevision::FIRST, &foreign),
        Err(MemoryStoreError::Scope)
    ));
    let original = fs::read(dir.0.join(ARCHIVE)).expect("original");
    drop(store);
    assert!(matches!(
        MemoryArchiveStore::open(&dir.0, scope(2)),
        Err(MemoryStoreError::Scope)
    ));
    assert!(matches!(
        MemoryArchiveStore::create(&dir.0, &snapshot(1)),
        Err(MemoryStoreError::Exists)
    ));
    assert_eq!(fs::read(dir.0.join(ARCHIVE)).expect("unmodified"), original);
}

#[test]
fn failures_before_sync_or_rename_preserve_old_bytes_and_clean_the_only_pending_slot() {
    let dir = Fixture::new();
    let mut store = MemoryArchiveStore::create(&dir.0, &snapshot(1)).expect("create");
    let original = fs::read(dir.0.join(ARCHIVE)).expect("original");
    for fault in [Stage::BeforeFileSync, Stage::BeforeRename] {
        let result = store.publish_inner(&snapshot(2), |stage| {
            if stage == fault {
                Err(io::Error::other("injected pre-publication IO failure"))
            } else {
                Ok(())
            }
        });
        assert!(matches!(result, Err(MemoryStoreError::Io(_))));
        assert_eq!(
            fs::read(dir.0.join(ARCHIVE)).expect("old unchanged"),
            original
        );
        assert_eq!(store.load().expect("old still usable"), snapshot(1));
        assert!(!dir.0.join(".memory.pending").exists());
    }
    store
        .publish(MemoryRevision::FIRST, &snapshot(2))
        .expect("retry after failed preparation");
}

#[test]
fn post_rename_sync_failure_is_uncertain_poisoned_and_never_claims_old_bytes_survived() {
    let dir = Fixture::new();
    let mut store = MemoryArchiveStore::create(&dir.0, &snapshot(1)).expect("create");
    let original = store.committed();
    let result = store.publish_inner(&snapshot(2), |stage| {
        if stage == Stage::AfterRename {
            Err(io::Error::other("injected directory sync failure"))
        } else {
            Ok(())
        }
    });
    assert!(matches!(result, Err(MemoryStoreError::DurabilityUnknown)));
    assert_eq!(store.committed(), original); // Last confirmed commit, not current bytes.
    assert!(matches!(
        store.load(),
        Err(MemoryStoreError::DurabilityUnknown)
    ));
    assert!(matches!(
        store.publish(MemoryRevision::FIRST, &snapshot(3)),
        Err(MemoryStoreError::DurabilityUnknown)
    ));
    let actual = MemoryArchive::decode(&fs::read(dir.0.join(ARCHIVE)).expect("renamed bytes"))
        .expect("whole new archive");
    assert_eq!(actual.snapshot(), &snapshot(2));
    drop(store);
    assert_eq!(
        MemoryArchiveStore::open(&dir.0, scope(1))
            .expect("explicit reopen")
            .load()
            .expect("validated current version"),
        snapshot(2)
    );
}

#[test]
fn corrupted_changed_or_missing_archive_never_becomes_empty_or_overwritten() {
    let dir = Fixture::new();
    let mut store = MemoryArchiveStore::create(&dir.0, &snapshot(1)).expect("create");
    dir.file(ARCHIVE, b"corrupt complete repository");
    assert!(matches!(store.load(), Err(MemoryStoreError::Archive(_))));
    assert!(matches!(
        store.publish(MemoryRevision::FIRST, &snapshot(2)),
        Err(MemoryStoreError::Archive(_))
    ));
    drop(store);
    assert!(matches!(
        MemoryArchiveStore::open(&dir.0, scope(1)),
        Err(MemoryStoreError::Archive(_))
    ));
    assert_eq!(
        fs::read(dir.0.join(ARCHIVE)).expect("no replacement"),
        b"corrupt complete repository"
    );
    fs::remove_file(dir.0.join(ARCHIVE)).expect("fixture explicit reset");
    let mut store = MemoryArchiveStore::create(&dir.0, &snapshot(1)).expect("new fixture");
    dir.file(
        ARCHIVE,
        &MemoryArchive::new(snapshot(2))
            .encode()
            .expect("valid external change"),
    );
    assert!(matches!(store.load(), Err(MemoryStoreError::Changed)));
    assert!(matches!(
        store.publish(MemoryRevision::FIRST, &snapshot(3)),
        Err(MemoryStoreError::Changed)
    ));
    fs::remove_file(dir.0.join(ARCHIVE)).expect("fixture external removal");
    assert!(matches!(store.load(), Err(MemoryStoreError::Missing)));
}

#[test]
fn symlinks_hardlinks_public_permissions_and_crash_pending_files_are_refused() {
    let dir = Fixture::new();
    let outside = Fixture::new();
    outside.file("target", b"outside data");
    for name in [ARCHIVE, LOCK, ".memory.pending"] {
        symlink(outside.0.join("target"), dir.0.join(name)).expect("fixture symlink");
        assert!(matches!(
            MemoryArchiveStore::create(&dir.0, &snapshot(1)),
            Err(MemoryStoreError::UnsafePath)
        ));
        fs::remove_file(dir.0.join(name)).expect("fixture reset");
    }
    fs::hard_link(outside.0.join("target"), dir.0.join(ARCHIVE)).expect("fixture hardlink");
    assert!(matches!(
        MemoryArchiveStore::create(&dir.0, &snapshot(1)),
        Err(MemoryStoreError::UnsafePath)
    ));
    fs::remove_file(dir.0.join(ARCHIVE)).expect("fixture reset");
    assert_eq!(
        fs::read(outside.0.join("target")).expect("outside preserved"),
        b"outside data"
    );
    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o755)).expect("public directory");
    assert!(matches!(
        MemoryArchiveStore::create(&dir.0, &snapshot(1)),
        Err(MemoryStoreError::UnsafePath)
    ));
    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).expect("private again");
    dir.file(".memory.pending", b"original crash orphan");
    assert!(matches!(
        MemoryArchiveStore::create(&dir.0, &snapshot(1)),
        Err(MemoryStoreError::Exists)
    ));
    assert_eq!(
        fs::read(dir.0.join(".memory.pending")).expect("orphan untouched"),
        b"original crash orphan"
    );
}

#[test]
fn directory_or_lock_substitution_is_detected_and_drop_does_not_delete_replacement() {
    let dir = Fixture::new();
    let mut store = MemoryArchiveStore::create(&dir.0, &snapshot(1)).expect("create");
    fs::rename(dir.0.join(LOCK), dir.0.join("original-lock")).expect("retain original inode");
    dir.file(LOCK, b"replacement lock must survive");
    assert!(matches!(store.load(), Err(MemoryStoreError::UnsafePath)));
    assert!(matches!(
        store.publish(MemoryRevision::FIRST, &snapshot(2)),
        Err(MemoryStoreError::UnsafePath)
    ));
    drop(store);
    assert_eq!(
        fs::read(dir.0.join(LOCK)).expect("replacement preserved"),
        b"replacement lock must survive"
    );
    fs::remove_file(dir.0.join(LOCK)).expect("fixture reset");
    let store = MemoryArchiveStore::open(&dir.0, scope(1)).expect("valid writer");
    let moved = dir.0.with_extension("moved");
    fs::rename(&dir.0, &moved).expect("directory replacement fixture");
    fs::create_dir(&dir.0).expect("replacement directory");
    fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o700)).expect("private replacement");
    assert!(matches!(store.load(), Err(MemoryStoreError::UnsafePath)));
    drop(store);
    fs::remove_dir_all(moved).expect("fixture cleanup");
}

#[test]
fn child_writer_probe() {
    if let Some(directory) = std::env::var_os("KINETRA_MEMORY_STORE_LOCK_PROBE") {
        assert!(matches!(
            MemoryArchiveStore::open(std::path::Path::new(&directory), scope(1)),
            Err(MemoryStoreError::Locked)
        ));
    }
}
