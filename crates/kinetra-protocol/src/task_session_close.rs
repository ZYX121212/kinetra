//! Original session-object binding; byte consistency is not physical task proof.
use crate::{
    TaskCommandCloseRecord, TaskCommandHistory, TaskCommandRecord, TaskCommandScope,
    TaskOriginArchive, TaskTransitionArchive, WorldEpisodeArchive, WorldSourceArchive,
    episode_wire::SealedArchive,
};
use prost::Message;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{error::Error, fmt, io::Read};
#[cfg(unix)]
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::Path,
};
const MAX_BYTES: usize = 16 * 1024;
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    version: u16,
    close: Vec<u8>,
    origin: [u8; 32],
    prefix: u16,
    task: [u8; 32],
    task_count: usize,
    world: Option<[u8; 32]>,
    world_count: usize,
    children: Vec<[u8; 32]>,
}
/// Finite binding of original close, root, final task/World prefix and physical children.
/// Requires independent producer/root trust and causal replay for task success.
#[derive(Debug, Clone)]
pub struct TaskSessionCloseRecord {
    frame: Frame,
}
impl TaskSessionCloseRecord {
    /// Binds the complete original byte objects outside a control path.
    /// Input closure may remain explicitly unknown; no complete-history claim is made here.
    /// # Errors
    /// Rejects wrong root/runtime/generation, missing World data, non-prefix child sources,
    /// extra children or conflicting original byte objects.
    pub fn new<const E: usize, const W: usize, const M: usize>(
        close: &TaskCommandCloseRecord,
        prefix: u16,
        origin: &TaskOriginArchive,
        task: &TaskTransitionArchive,
        world: Option<&WorldSourceArchive<W>>,
        children: &[WorldEpisodeArchive<E, W, M>],
    ) -> Result<Self, TaskSessionCloseError> {
        if prefix >= 66
            || children.len() > 6
            || children.len() > usize::from(origin.declaration().limits().motion_attempts())
        {
            return Err(TaskSessionCloseError::Bounds);
        }
        if digest(source(task.origin().encode())?) != digest(source(origin.encode())?) {
            return Err(TaskSessionCloseError::Objects);
        }
        let scope = scope(origin)?;
        let closed = close.encode().map_err(boxed)?;
        source(TaskCommandCloseRecord::read_from(
            &mut closed.as_slice(),
            scope,
        ))?;
        validate_world(origin, world, children)?;
        Ok(Self {
            frame: Frame {
                version: 1,
                close: closed,
                origin: digest(source(origin.encode())?),
                prefix,
                task: digest(source(task.encode())?),
                task_count: task.produced_count(),
                world: world.map(|s| source(s.encode()).map(digest)).transpose()?,
                world_count: world.map_or(0, |s| s.events().len()),
                children: children
                    .iter()
                    .map(|child| source(child.encode()).map(digest))
                    .collect::<Result<_, _>>()?,
            },
        })
    }
    /// Returns the producer's exact final session prefix ordinal; not directory discovery.
    #[must_use]
    pub const fn final_prefix_index(&self) -> u16 {
        self.frame.prefix
    }
    /// Returns original physical-child extent; each child still requires causal verification.
    #[must_use]
    pub fn child_count(&self) -> usize {
        self.frame.children.len()
    }
    /// Returns original final World producer count; zero requires no World object.
    #[must_use]
    pub const fn world_count(&self) -> usize {
        self.frame.world_count
    }
    /// Borrows no actuator and verifies exact original component bytes and command closure.
    /// This does not interpret task codec payloads, seal a physical outcome or grant permission.
    /// # Errors
    /// Rejects substituted/omitted/reordered objects, incomplete input/output, or foreign root.
    pub fn verify_components<'a, const E: usize, const W: usize, const M: usize>(
        &self,
        origin: &TaskOriginArchive,
        records: impl IntoIterator<Item = &'a TaskCommandRecord>,
        task: &TaskTransitionArchive,
        world: Option<&WorldSourceArchive<W>>,
        children: &[WorldEpisodeArchive<E, W, M>],
    ) -> Result<TaskCommandHistory, TaskSessionCloseError> {
        let close = source(TaskCommandCloseRecord::read_from(
            &mut self.frame.close.as_slice(),
            scope(origin)?,
        ))?;
        let compared = Self::new(&close, self.frame.prefix, origin, task, world, children)?;
        if compared.encode()? != self.encode()? {
            return Err(TaskSessionCloseError::Objects);
        }
        source(close.require_closed_history(records))
    }
    /// Encodes canonical bounded original binding data.
    /// # Errors
    /// Preserves serialization failure and refuses oversized source data.
    pub fn encode(&self) -> Result<Vec<u8>, TaskSessionCloseError> {
        let body = source(serde_json::to_vec(&self.frame))?;
        let bytes = SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        if bytes.len() > MAX_BYTES {
            return Err(TaskSessionCloseError::Bounds);
        }
        Ok(bytes)
    }
    /// Reads exact bounded objects' binding against a separately retained original root.
    /// Digests and root matching are integrity checks, never producer authentication.
    /// # Errors
    /// Rejects scope, corruption, version, noncanonical/duplicate fields or fixed limits.
    pub fn read_from(
        reader: &mut impl Read,
        origin: &TaskOriginArchive,
    ) -> Result<Self, TaskSessionCloseError> {
        let mut bytes = Vec::new();
        source(reader.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes))?;
        if bytes.len() > MAX_BYTES {
            return Err(TaskSessionCloseError::Bounds);
        }
        let outer = source(SealedArchive::decode(bytes.as_slice()))?;
        if outer.encode_to_vec() != bytes || outer.sha256 != Sha256::digest(&outer.body).as_slice()
        {
            return Err(TaskSessionCloseError::Objects);
        }
        let frame: Frame = source(serde_json::from_slice(&outer.body))?;
        if frame.version != 1
            || frame.prefix >= 66
            || frame.children.len() > 6
            || frame.children.len() > usize::from(origin.declaration().limits().motion_attempts())
            || (frame.world.is_none() && !frame.children.is_empty())
            || frame.close.len() > 2048
            || frame.world_count > 256
            || frame.task_count > crate::MAX_TASK_TRANSITION_RECORDS
            || (frame.world_count == 0) != frame.world.is_none()
            || frame.origin != digest(source(origin.encode())?)
        {
            return Err(TaskSessionCloseError::Objects);
        }
        source(TaskCommandCloseRecord::read_from(
            &mut frame.close.as_slice(),
            scope(origin)?,
        ))?;
        let record = Self { frame };
        if record.encode()? != bytes {
            return Err(TaskSessionCloseError::Objects);
        }
        Ok(record)
    }
    /// Exclusively saves, syncs, closes and reopens the original binding.
    /// # Errors
    /// Keeps existing/partial files and returns the original IO or source failure.
    #[cfg(unix)]
    pub fn publish_new(
        &self,
        path: &Path,
        origin: &TaskOriginArchive,
    ) -> Result<(), TaskSessionCloseError> {
        use std::os::unix::fs::OpenOptionsExt;
        let bytes = self.encode()?;
        let mut file = source(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path),
        )?;
        source(file.write_all(&bytes))?;
        source(file.sync_all())?;
        source(
            File::open(
                path.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            )
            .and_then(|f| f.sync_all()),
        )?;
        drop(file);
        let reopened = Self::read_from(&mut source(File::open(path))?, origin)?;
        if reopened.encode()? != bytes {
            return Err(TaskSessionCloseError::Objects);
        }
        Ok(())
    }
}
fn scope(origin: &TaskOriginArchive) -> Result<TaskCommandScope, TaskSessionCloseError> {
    let identity = origin.declaration().identity();
    source(TaskCommandScope::new(
        identity.id(),
        identity.session(),
        identity.declared_at().domain().id(),
    ))
}
fn validate_world<const E: usize, const W: usize, const M: usize>(
    origin: &TaskOriginArchive,
    world: Option<&WorldSourceArchive<W>>,
    children: &[WorldEpisodeArchive<E, W, M>],
) -> Result<(), TaskSessionCloseError> {
    let Some(world) = world else {
        return if children.is_empty() {
            Ok(())
        } else {
            Err(TaskSessionCloseError::Objects)
        };
    };
    if world.events().is_empty()
        || world.events().len() > 256
        || world.runtime_id() != origin.runtime_id()
        || world.generation() != origin.generation()
    {
        return Err(TaskSessionCloseError::Objects);
    }
    for child in children {
        if child.execution().runtime_id() != origin.runtime_id()
            || child.execution().generation() != origin.generation()
            || child.source().events().len() > world.events().len()
        {
            return Err(TaskSessionCloseError::Objects);
        }
        let n = child.source().events().len();
        let prefix = source(WorldSourceArchive::<W>::new(
            origin.runtime_id(),
            origin.generation(),
            world.events()[..n].to_vec(),
            n as u64,
        ))?;
        if source(prefix.encode())? != source(child.source().encode())? {
            return Err(TaskSessionCloseError::Objects);
        }
    }
    Ok(())
}
fn digest(bytes: Vec<u8>) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
fn boxed(error: impl Error + Send + Sync + 'static) -> TaskSessionCloseError {
    TaskSessionCloseError::Source(Box::new(error))
}
fn source<T>(
    result: Result<T, impl Error + Send + Sync + 'static>,
) -> Result<T, TaskSessionCloseError> {
    result.map_err(boxed)
}
/// Original bounded object-binding failure; never constitutes a receipt.
#[derive(Debug)]
pub enum TaskSessionCloseError {
    /// Fixed byte, prefix, child or producer bound exceeded.
    Bounds,
    /// Original objects, source-prefix relation or canonical encoding differs.
    Objects,
    /// Original codec, archive, command-history or IO cause remains available.
    Source(Box<dyn Error + Send + Sync>),
}
impl fmt::Display for TaskSessionCloseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task session close rejected: {self:?}")
    }
}
impl Error for TaskSessionCloseError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        if let Self::Source(e) = self {
            Some(e.as_ref())
        } else {
            None
        }
    }
}
