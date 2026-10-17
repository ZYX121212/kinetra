//! Single-writer blocking IO stays entirely on the dedicated ordinary thread.
use super::super::{MemoryArchiveStore, MemoryStoreError, Stage, path::Directory};
use super::{
    Hook, MEMORY_IO_SOURCE_SLOTS, MemoryIoBudget, MemoryIoConfig, MemoryIoError, MemoryIoId,
    MemoryIoOpen, MemoryIoOperation, MemoryIoReceipt, MemoryIoSource, MemoryIoValue, Request,
};
use crate::process::{LaneConsumer, LaneProducer};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub(super) fn run(
    config: MemoryIoConfig,
    id: MemoryIoId,
    budget: MemoryIoBudget,
    stop: &AtomicBool,
    input: &mut LaneConsumer<Request>,
    output: &mut LaneProducer<Box<MemoryIoReceipt>>,
    hook: &mut impl FnMut(MemoryIoId, Hook),
) {
    let mut sources = Vec::with_capacity(MEMORY_IO_SOURCE_SLOTS);
    sources.extend(config.sources);
    hook(id, Hook::BeforeOperation);
    let mut source_buffer = vec![0; 64 * 1024].into_boxed_slice();
    let mut store = None;
    let creating = matches!(config.open, MemoryIoOpen::Create(_));
    let initial = allowed(budget, stop).and_then(|()| {
        let opened = match config.open {
            MemoryIoOpen::Existing => MemoryArchiveStore::open(&config.directory, config.scope),
            MemoryIoOpen::Create(snapshot) => {
                MemoryArchiveStore::create_guarded(&config.directory, &snapshot, |stage| {
                    gate(stage, id, budget, stop, hook)
                })
            }
        }
        .map_err(store_error)?;
        store = Some(opened);
        let current = store.as_ref().ok_or(MemoryIoError::NotReady)?;
        let commit = current.committed().ok_or(MemoryIoError::NotReady)?;
        if creating {
            Ok(MemoryIoValue::Committed(commit))
        } else {
            allowed(budget, stop)?;
            Ok(MemoryIoValue::Loaded {
                snapshot: current.load().map_err(store_error)?,
                commit,
            })
        }
    });
    if !deliver(output, id, budget, initial) {
        return;
    }
    loop {
        if let Some(request) = input.pop() {
            hook(request.id, Hook::BeforeOperation);
            let result = allowed(request.budget, stop).and_then(|()| {
                let current = store.as_mut().ok_or(MemoryIoError::NotReady)?;
                match request.operation {
                    MemoryIoOperation::Load => {
                        let snapshot = current.load().map_err(store_error)?;
                        let commit = current.committed().ok_or(MemoryIoError::NotReady)?;
                        allowed(request.budget, stop)?;
                        Ok(MemoryIoValue::Loaded { snapshot, commit })
                    }
                    MemoryIoOperation::Publish { expected, snapshot } => current
                        .publish_guarded(expected, &snapshot, |stage| {
                            gate(stage, request.id, request.budget, stop, hook)
                        })
                        .map(MemoryIoValue::Committed)
                        .map_err(store_error),
                    MemoryIoOperation::Source(reference) => {
                        let source = sources
                            .iter()
                            .find(|s| s.reference == reference)
                            .ok_or(MemoryIoError::SourceMissing)?;
                        let bytes = capture(source, request.budget, stop, &mut source_buffer)?;
                        Ok(MemoryIoValue::Source { reference, bytes })
                    }
                    MemoryIoOperation::ForgetSource(reference) => {
                        let index = sources
                            .iter()
                            .position(|s| s.reference == reference)
                            .ok_or(MemoryIoError::SourceMissing)?;
                        sources.remove(index);
                        Ok(MemoryIoValue::Forgotten(reference))
                    }
                    MemoryIoOperation::RegisterSource(source) => {
                        if sources.iter().any(|s| s.reference == source.reference) {
                            return Err(MemoryIoError::Configuration);
                        }
                        if sources.len() == MEMORY_IO_SOURCE_SLOTS {
                            return Err(MemoryIoError::Capacity);
                        }
                        let reference = source.reference;
                        sources.push(source);
                        Ok(MemoryIoValue::Registered(reference))
                    }
                }
            });
            if !deliver(output, request.id, request.budget, result) {
                break;
            }
        } else if stop.load(Ordering::Acquire) || input.is_abandoned() {
            break;
        } else {
            thread::sleep(Duration::from_millis(1));
        }
    }
    // Store (and lock cleanup) drops here on the ordinary worker, never on caller Drop.
}
fn allowed(budget: MemoryIoBudget, stop: &AtomicBool) -> Result<(), MemoryIoError> {
    if stop.load(Ordering::Acquire) {
        Err(MemoryIoError::Cancelled)
    } else if budget.is_expired() {
        Err(MemoryIoError::Expired)
    } else {
        Ok(())
    }
}
fn gate(
    stage: Stage,
    id: MemoryIoId,
    budget: MemoryIoBudget,
    stop: &AtomicBool,
    hook: &mut impl FnMut(MemoryIoId, Hook),
) -> io::Result<()> {
    match stage {
        Stage::BeforeRename => hook(id, Hook::BeforeRename),
        Stage::AfterRename => {
            hook(id, Hook::AfterRename);
            return Ok(());
        }
        Stage::BeforeFileSync => {}
    }
    match allowed(budget, stop) {
        Ok(()) => Ok(()),
        Err(MemoryIoError::Cancelled) => Err(io::Error::new(
            io::ErrorKind::Interrupted,
            GateFailure::Cancelled,
        )),
        Err(_) => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            GateFailure::Expired,
        )),
    }
}
#[derive(Debug)]
enum GateFailure {
    Expired,
    Cancelled,
}
impl std::fmt::Display for GateFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "memory IO gate: {self:?}")
    }
}
impl std::error::Error for GateFailure {}
fn store_error(error: MemoryStoreError) -> MemoryIoError {
    if let MemoryStoreError::Io(e) = &error {
        match e.get_ref().and_then(|e| e.downcast_ref::<GateFailure>()) {
            Some(GateFailure::Expired) => return MemoryIoError::Expired,
            Some(GateFailure::Cancelled) => return MemoryIoError::Cancelled,
            None => {}
        }
    }
    MemoryIoError::Store(error)
}

fn deliver(
    output: &mut LaneProducer<Box<MemoryIoReceipt>>,
    id: MemoryIoId,
    budget: MemoryIoBudget,
    mut result: Result<MemoryIoValue, MemoryIoError>,
) -> bool {
    let completed = Instant::now();
    // Never place late raw bytes/snapshots in the output queue. Mutation completion
    // remains an actual late storage fact and must be explicitly reconciled.
    if budget.is_expired()
        && matches!(
            &result,
            Ok(MemoryIoValue::Loaded { .. } | MemoryIoValue::Source { .. })
        )
    {
        result = Err(MemoryIoError::Expired);
    }
    output
        .push(Box::new(MemoryIoReceipt {
            id,
            budget,
            completed,
            delivered: completed,
            result,
        }))
        .is_ok()
}
fn capture(
    source: &MemoryIoSource,
    budget: MemoryIoBudget,
    stop: &AtomicBool,
    buffer: &mut [u8],
) -> Result<Vec<u8>, MemoryIoError> {
    allowed(budget, stop)?;
    let directory = Directory::new(&source.directory).map_err(source_error)?;
    let path = directory.path.join(&source.name);
    let identity = directory
        .check_file(&path)
        .map_err(source_error)?
        .ok_or(MemoryIoError::SourceMissing)?;
    let mut file = directory.open(&path).map_err(source_error)?;
    let length = file
        .metadata()
        .map_err(|e| MemoryIoError::Store(MemoryStoreError::Io(e)))?
        .len();
    let maximum = source.format.maximum_bytes();
    if length > maximum as u64 {
        return Err(MemoryIoError::SourceTooLarge);
    }
    let mut bytes =
        Vec::with_capacity(usize::try_from(length).map_err(|_| MemoryIoError::SourceTooLarge)?);
    let mut digest = Sha256::new();
    loop {
        allowed(budget, stop)?;
        let limit = buffer.len().min(maximum + 1 - bytes.len());
        let count = file
            .read(&mut buffer[..limit])
            .map_err(|e| MemoryIoError::Store(MemoryStoreError::Io(e)))?;
        if count == 0 {
            break;
        }
        if bytes.len() + count > maximum {
            return Err(MemoryIoError::SourceTooLarge);
        }
        bytes.extend_from_slice(&buffer[..count]);
        digest.update(&buffer[..count]);
    }
    if directory.check_file(&path).map_err(source_error)? != Some(identity) {
        return Err(MemoryIoError::SourceChanged);
    }
    let digest: [u8; 32] = digest.finalize().into();
    if digest != source.reference.digest() {
        return Err(MemoryIoError::SourceChanged);
    }
    allowed(budget, stop)?;
    Ok(bytes)
}
fn source_error(error: MemoryStoreError) -> MemoryIoError {
    match error {
        MemoryStoreError::Missing => MemoryIoError::SourceMissing,
        MemoryStoreError::Io(e) if e.kind() == io::ErrorKind::NotFound => {
            MemoryIoError::SourceMissing
        }
        other => MemoryIoError::Store(other),
    }
}
