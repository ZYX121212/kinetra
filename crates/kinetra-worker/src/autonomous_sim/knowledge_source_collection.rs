//! One explicitly requested expired Knowledge source removal, outside control/model tools.
use super::{expiration::Input, lookup, sources};
use crate::autonomous_sim::{OwnerError, setup};
use kinetra_core::{
    MemoryId, MemoryRetention, MemoryRetentionStatus, MemoryRevision, MemoryScope, MemorySnapshot,
    Timestamp,
};
use kinetra_platform::process::MemoryArchiveStore;
use kinetra_protocol::{
    KNOWLEDGE_ARCHIVE_MAGIC, KnowledgeSourceArchive, MAX_KNOWLEDGE_ARCHIVE_BYTES,
};
use std::{
    ffi::OsString,
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
const PENDING: &str = ".memory.knowledge-gc.pending";
#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}
impl Identity {
    fn capture(meta: &Metadata, uid: u32) -> Result<Self, OwnerError> {
        if !meta.is_file()
            || meta.uid() != uid
            || meta.nlink() != 1
            || meta.permissions().mode() & 0o777 != 0o600
        {
            return Err(OwnerError::Scope);
        }
        Ok(Self {
            device: meta.dev(),
            inode: meta.ino(),
            size: meta.len(),
            modified: (meta.mtime(), meta.mtime_nsec()),
            changed: (meta.ctime(), meta.ctime_nsec()),
        })
    }
}
struct Candidate {
    path: PathBuf,
    identity: Identity,
    digest: [u8; 32],
    id: MemoryId,
    revision: MemoryRevision,
    retention: MemoryRetention,
    scope: MemoryScope,
}
fn header(path: &Path, uid: u32) -> Result<([u8; 8], Identity), OwnerError> {
    let before = Identity::capture(
        &setup::build("source entry metadata", fs::symlink_metadata(path))?,
        uid,
    )?;
    let mut file = setup::build("source header open", File::open(path))?;
    if Identity::capture(
        &setup::build("opened source identity", file.metadata())?,
        uid,
    )? != before
    {
        return Err(OwnerError::Scope);
    }
    let mut magic = [0; 8];
    setup::build("bounded source magic", file.read_exact(&mut magic))?;
    if Identity::capture(
        &setup::build("current source identity", fs::symlink_metadata(path))?,
        uid,
    )? != before
    {
        return Err(OwnerError::Scope);
    }
    Ok((magic, before))
}
impl Candidate {
    fn read(path: PathBuf, identity: Identity, uid: u32) -> Result<Self, OwnerError> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(OwnerError::Scope)?;
        let bytes = setup::build(
            "complete private Knowledge source",
            lookup::current_file(
                path.parent().ok_or(OwnerError::Scope)?,
                name,
                MAX_KNOWLEDGE_ARCHIVE_BYTES,
                uid,
                None,
            ),
        )?;
        let (archive, digest) = setup::build(
            "canonical Knowledge collection source",
            KnowledgeSourceArchive::decode_with_digest(&bytes),
        )?;
        if name != format!("source-{}.task.pb", sources::stem(digest)?)
            || Identity::capture(
                &setup::build("stable Knowledge source", fs::symlink_metadata(&path))?,
                uid,
            )? != identity
        {
            return Err(OwnerError::Scope);
        }
        Ok(Self {
            path,
            identity,
            digest,
            id: archive.id(),
            revision: archive.revision(),
            retention: archive.retention(),
            scope: archive
                .statements()
                .last()
                .ok_or(OwnerError::Scope)?
                .1
                .scope(),
        })
    }
    fn eligible(&self, snapshot: &MemorySnapshot, now: Timestamp) -> Result<bool, OwnerError> {
        if self.scope != snapshot.scope() {
            return Err(OwnerError::Scope);
        }
        if snapshot
            .records()
            .iter()
            .any(|r| r.id() == self.id || r.sources().iter().any(|s| s.digest() == self.digest))
        {
            return Ok(false);
        }
        let Some(deletion) = snapshot.tombstones().iter().find(|t| t.id() == self.id) else {
            return Ok(false);
        };
        if deletion.revision() <= self.revision {
            return Ok(false);
        }
        if deletion
            .removed_at()
            .checked_duration_since(self.retention.anchor())
            .is_err()
            || now.checked_duration_since(deletion.removed_at()).is_err()
        {
            return Err(OwnerError::Scope);
        }
        match self.retention.status(Some(now)) {
            MemoryRetentionStatus::Expired => Ok(true),
            MemoryRetentionStatus::Retained => Ok(false),
            MemoryRetentionStatus::ClockUncertain => Err(OwnerError::Scope),
        }
    }
    fn recheck(&self, uid: u32) -> Result<(), OwnerError> {
        let (magic, identity) = header(&self.path, uid)?;
        if magic != *KNOWLEDGE_ARCHIVE_MAGIC || identity != self.identity {
            return Err(OwnerError::Scope);
        }
        let current = Self::read(self.path.clone(), identity, uid)?;
        if current.digest != self.digest
            || current.id != self.id
            || current.revision != self.revision
            || current.retention != self.retention
            || current.scope != self.scope
        {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
}
fn catalog(directory: &Path, uid: u32) -> Result<Vec<Candidate>, OwnerError> {
    let entries = setup::build("bounded collection catalog", fs::read_dir(directory))?;
    let mut names = Vec::with_capacity(sources::MAX_SOURCE_DIRECTORY_ENTRIES);
    for entry in entries.take(sources::MAX_SOURCE_DIRECTORY_ENTRIES + 1) {
        names.push(setup::build("source catalog entry", entry)?.path());
    }
    if names.len() > sources::MAX_SOURCE_DIRECTORY_ENTRIES {
        return Err(OwnerError::Scope);
    }
    names.sort();
    let mut candidates = Vec::new();
    for path in names {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(OwnerError::Scope)?;
        if !name.starts_with("source-") || !name.ends_with(".task.pb") {
            continue;
        }
        let (magic, identity) = header(&path, uid)?;
        if magic == *KNOWLEDGE_ARCHIVE_MAGIC {
            candidates.push(Candidate::read(path, identity, uid)?);
        }
    }
    Ok(candidates)
}
fn no_pending(directory: &Path) -> Result<(), OwnerError> {
    for name in [PENDING, ".memory.pending"] {
        match fs::symlink_metadata(directory.join(name)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(OwnerError::Scope),
        }
    }
    Ok(())
}

fn sync(directory: &Path, stage: &'static str) -> Result<(), OwnerError> {
    setup::build(
        stage,
        File::open(directory).and_then(|file| file.sync_all()),
    )
}
/// Collects at most one expired, tombstoned, unreferenced Knowledge source.
/// Arguments match explicit retention maintenance: repository, principal32, robot32,
/// expected generation. Original physical/Task sources, live references and orphans stay.
/// A fixed durable pending record precedes unlink; crashes/orphans require operator review.
/// Assumes no malicious concurrent same-user directory modification, like the store API.
pub(crate) fn run(args: impl Iterator<Item = OsString>) -> Result<String, OwnerError> {
    let input = Input::parse(args)?;
    let store = setup::build(
        "open original collection warehouse",
        MemoryArchiveStore::open(&input.repository, input.scope),
    )?;
    no_pending(&input.repository)?;
    let initial = setup::build("original collection snapshot", store.load())?;
    if initial.generation() != input.expected {
        return Err(OwnerError::Scope);
    }
    let commit = store.committed().ok_or(OwnerError::Scope)?;
    let uid = setup::build(
        "collection directory owner",
        fs::symlink_metadata(&input.repository),
    )?
    .uid();
    let checked_at = super::retention_now()?.anchor();
    let candidates = catalog(&input.repository, uid)?;
    let mut eligible = Vec::new();
    for candidate in &candidates {
        if candidate.eligible(&initial, checked_at)? {
            eligible.push(candidate);
        }
    }
    let mut receipt = serde_json::json!({"operation":"collect-expired-knowledge-source",
        "causal_id":format!("{:032x}",checked_at.as_nanos()),
        "checked_at":{"clock":"realtime","epoch":1,"nanos":checked_at.as_nanos()},
        "generation":commit.generation().get(),"archive_sha256":commit.sha256(),
        "eligible_sources":eligible.len(),"eligible_sources_remaining":eligible.len(),"removed_sources":0,"removed_bytes":0,
        "memory_archive_changed":false,"physical_sources_changed":false,
        "identity_slots_reclaimed":0,"execution_authority":false,"new_execution":false});
    let Some(candidate) = eligible.first() else {
        return Ok(receipt.to_string());
    };
    let rechecked = super::retention_now()?.anchor();
    if rechecked.checked_duration_since(checked_at).is_err()
        || setup::build("unchanged collection snapshot", store.load())? != initial
    {
        return Err(OwnerError::Scope);
    }
    for source in &candidates {
        source.recheck(uid)?;
    }
    no_pending(&input.repository)?;
    receipt["source_digest"] = serde_json::json!(candidate.digest);
    receipt["memory_id"] = serde_json::json!(format!("{:032x}", candidate.id.get()));
    receipt["source_revision"] = serde_json::json!(candidate.revision.get());
    receipt["source_bytes"] = serde_json::json!(candidate.identity.size);
    let context = Collection {
        store: &store,
        snapshot: &initial,
        directory: &input.repository,
        uid,
        checked_at,
    };
    context.remove(candidate, &receipt)?;
    receipt["removed_sources"] = serde_json::json!(1);
    receipt["removed_bytes"] = serde_json::json!(candidate.identity.size);
    receipt["eligible_sources_remaining"] = serde_json::json!(eligible.len() - 1);
    Ok(receipt.to_string())
}

struct Intent {
    path: PathBuf,
    file: File,
    identity: Identity,
    uid: u32,
}
impl Intent {
    fn create(directory: &Path, receipt: &serde_json::Value, uid: u32) -> Result<Self, OwnerError> {
        let path = directory.join(PENDING);
        let mut file = setup::build(
            "exclusive collection intent",
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path),
        )?;
        setup::build(
            "bounded collection intent write",
            file.write_all(receipt.to_string().as_bytes()),
        )?;
        setup::build("collection intent sync", file.sync_all())?;
        let identity = Identity::capture(
            &setup::build("written intent identity", file.metadata())?,
            uid,
        )?;
        let intent = Self {
            path,
            file,
            identity,
            uid,
        };
        intent.check()?;
        sync(directory, "collection intent directory sync")?;
        Ok(intent)
    }
    fn check(&self) -> Result<(), OwnerError> {
        if Identity::capture(
            &setup::build("intent handle identity", self.file.metadata())?,
            self.uid,
        )? != self.identity
            || Identity::capture(
                &setup::build("current intent identity", fs::symlink_metadata(&self.path))?,
                self.uid,
            )? != self.identity
        {
            return Err(OwnerError::Scope);
        }
        Ok(())
    }
    fn complete(self, directory: &Path) -> Result<(), OwnerError> {
        self.check()?;
        drop(self.file);
        setup::build(
            "completed collection intent removal",
            fs::remove_file(self.path),
        )?;
        sync(
            directory,
            "source removed; intent cleanup durability unknown",
        )
    }
}
struct Collection<'a> {
    store: &'a MemoryArchiveStore,
    snapshot: &'a MemorySnapshot,
    directory: &'a Path,
    uid: u32,
    checked_at: Timestamp,
}
impl Collection<'_> {
    fn remove(&self, candidate: &Candidate, receipt: &serde_json::Value) -> Result<(), OwnerError> {
        let intent = Intent::create(self.directory, receipt, self.uid)?;
        candidate.recheck(self.uid)?;
        let now = super::retention_now()?.anchor();
        if now.checked_duration_since(self.checked_at).is_err()
            || setup::build("final collection snapshot", self.store.load())? != *self.snapshot
            || !candidate.eligible(self.snapshot, now)?
        {
            return Err(OwnerError::Scope);
        }
        intent.check()?;
        setup::build(
            "Knowledge source unlink; intent retained on failure",
            fs::remove_file(&candidate.path),
        )?;
        sync(
            self.directory,
            "Knowledge source removed; directory durability unknown",
        )?;
        match fs::symlink_metadata(&candidate.path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(OwnerError::Scope),
        }
        if setup::build("unchanged post-collection archive", self.store.load())? != *self.snapshot {
            return Err(OwnerError::Scope);
        }
        intent.complete(self.directory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::BufRead,
        process::{Command, Stdio},
    };
    #[test]
    fn durable_collection_intent_survives_child_kill_and_blocks_retry() {
        const CHILD: &str = "KINETRA_COLLECTION_INTENT_CHILD";
        if let Some(path) = std::env::var_os(CHILD) {
            let path = PathBuf::from(path);
            let uid = fs::metadata(&path).expect("private fixture").uid();
            let intent=Intent::create(&path,&serde_json::json!({"operation":"synthetic collection crash fixture","causal_id":1,"removed_sources":0}),uid).expect("actual durable pending intent");
            if std::env::var_os("KINETRA_COLLECTION_AFTER_UNLINK").is_some() {
                fs::remove_file(path.join("synthetic-source")).expect("fixture-only unlink");
                sync(&path, "fixture-only source sync").expect("fixture sync");
            }
            println!("collection_intent_ready");
            std::io::stdout().flush().expect("sentinel");
            let mut byte = [0];
            let _ = std::io::stdin().read(&mut byte);
            drop(intent);
            return;
        }
        for after in [false, true] {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("nonce")
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "kinetra-collection-intent-{}-{nonce}",
                std::process::id()
            ));
            fs::create_dir(&directory).expect("exclusive fixture");
            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).expect("private");
            fs::write(
                directory.join("synthetic-source"),
                b"synthetic crash marker, not physical evidence",
            )
            .expect("fixture");
            let mut command = Command::new(std::env::current_exe().expect("test process"));
            command
                .args([
                    "--exact",
                    &format!(
                        "{}::durable_collection_intent_survives_child_kill_and_blocks_retry",
                        module_path!()
                            .split_once("::")
                            .expect("test crate prefix")
                            .1
                    ),
                    "--nocapture",
                ])
                .env(CHILD, &directory)
                .env_remove("OPENAI_API_KEY")
                .env_remove("DEEPSEEK_API_KEY")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            if after {
                command.env("KINETRA_COLLECTION_AFTER_UNLINK", "1");
            } else {
                command.env_remove("KINETRA_COLLECTION_AFTER_UNLINK");
            }
            let mut child = command.spawn().expect("actual child");
            let mut reader = std::io::BufReader::new(child.stdout.take().expect("sentinel stream"));
            let mut ready = false;
            for _ in 0..8 {
                let mut line = String::new();
                if reader.read_line(&mut line).expect("child output") == 0 {
                    break;
                }
                if line.contains("collection_intent_ready") {
                    ready = true;
                    break;
                }
            }
            if ready {
                child.kill().expect("kill prepared child");
            }
            let status = child.wait().expect("reap even failed child setup");
            assert!(ready, "child must durably prepare intent before kill");
            assert!(!status.success());
            let bytes = fs::read(directory.join(PENDING)).expect("durable intent survived kill");
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&bytes).expect("intent")["causal_id"],
                1
            );
            assert_eq!(directory.join("synthetic-source").exists(), !after);
            assert!(no_pending(&directory).is_err());
            let uid = fs::metadata(&directory).expect("owner").uid();
            assert!(
                Intent::create(&directory, &serde_json::json!({"replacement":true}), uid).is_err()
            );
            assert_eq!(
                fs::read(directory.join(PENDING)).expect("not overwritten"),
                bytes
            );
            fs::remove_dir_all(directory).expect("owned fixture cleanup");
        }
        println!(
            "knowledge_collection_crash actual_child_killed=true before_unlink_intent_retained=true after_unlink_intent_retained=true retry_refused=true intent_not_overwritten=true reaped=true no_physical_execution=true"
        );
    }
}
