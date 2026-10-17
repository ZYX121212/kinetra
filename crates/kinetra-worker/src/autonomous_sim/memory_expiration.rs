//! Explicit bounded retention maintenance, outside control and model tools.
use crate::autonomous_sim::{OwnerError, setup};
use kinetra_core::{MemoryRevision, MemoryScope, PrincipalId, RobotId};
use kinetra_platform::process::MemoryArchiveStore;
use kinetra_runtime::MemoryIndex;
use std::{ffi::OsString, path::PathBuf};
pub(super) struct Input {
    pub(super) repository: PathBuf,
    pub(super) scope: MemoryScope,
    pub(super) expected: MemoryRevision,
}
fn identity(raw: &OsString) -> Result<u128, OwnerError> {
    let text = raw.to_str().ok_or(OwnerError::Scope)?;
    if text.len() != 32
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(OwnerError::Scope);
    }
    u128::from_str_radix(text, 16).map_err(|_| OwnerError::Scope)
}
impl Input {
    pub(super) fn parse(args: impl Iterator<Item = OsString>) -> Result<Self, OwnerError> {
        let args: Vec<_> = args.take(5).collect();
        let [repository, principal, robot, expected] = args.as_slice() else {
            return Err(OwnerError::Scope);
        };
        let text = expected.to_str().ok_or(OwnerError::Scope)?;
        let value = text.parse::<u64>().map_err(|_| OwnerError::Scope)?;
        if text != value.to_string() {
            return Err(OwnerError::Scope);
        }
        Ok(Self {
            repository: PathBuf::from(repository),
            scope: setup::build(
                "operator retention scope",
                MemoryScope::new(
                    PrincipalId::from_u128(identity(principal)?),
                    setup::build("operator robot", RobotId::new(identity(robot)?))?,
                ),
            )?,
            expected: setup::build("exact retention generation", MemoryRevision::new(value))?,
        })
    }
}
/// Clears expired Memory bodies in an existing warehouse; original sources are retained.
/// Arguments: canonical private repository, principal32, robot32, expected generation.
/// No default warehouse, clock argument, model mutation tool or actuator is created.
pub(crate) fn run(args: impl Iterator<Item = OsString>) -> Result<String, OwnerError> {
    let input = Input::parse(args)?;
    let mut store = setup::build(
        "open original retention warehouse",
        MemoryArchiveStore::open(&input.repository, input.scope),
    )?;
    let initial = setup::build("current retention snapshot", store.load())?;
    if initial.generation() != input.expected {
        return Err(OwnerError::Scope);
    }
    let before = store.committed().ok_or(OwnerError::Scope)?;
    let checked_at = super::retention_now()?.anchor();
    let mut index = MemoryIndex::from_snapshot(&initial);
    let count = setup::build(
        "atomic bounded retention edits",
        index.expire(Some(checked_at)),
    )?;
    let next = setup::build("complete retention snapshot", index.snapshot())?;
    let rechecked_at = super::retention_now()?.anchor();
    if rechecked_at.checked_duration_since(checked_at).is_err()
        || setup::build("unchanged retention warehouse", store.load())? != initial
    {
        return Err(OwnerError::Scope);
    }
    let commit = if count == 0 {
        before
    } else {
        setup::build(
            "atomic expired-body publication",
            store.publish(input.expected, &next),
        )?
    };
    if setup::build("cold retention publication", store.load())? != next {
        return Err(OwnerError::Scope);
    }
    Ok(serde_json::json!({
        "operation":"expire", "committed":count>0,
        "causal_id":format!("{:032x}",checked_at.as_nanos()),
        "checked_at":{"clock":"realtime","epoch":1,"nanos":checked_at.as_nanos()},
        "expired_records":count,"retained_records":next.records().len(),
        "tombstones":next.tombstones().len(),"identity_slots_reclaimed":0,
        "previous_generation":input.expected.get(),"generation":commit.generation().get(),
        "previous_archive_sha256":before.sha256(),"archive_sha256":commit.sha256(),
        "source_files_changed":false,"execution_authority":false,"new_execution":false
    })
    .to_string())
}
