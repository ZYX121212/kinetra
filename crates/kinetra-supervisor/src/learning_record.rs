//! Explicit non-control model records; identities are caller bindings, not authority.
use super::Result;
use kinetra_core::{ClockId, SessionId, TaskId};
use kinetra_openai::{BrainCallJournal, BrainConfig, BrainConversation, BrainRecordScope};
use serde_json::Value;
use std::{
    ffi::OsString,
    path::PathBuf,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
pub(super) fn take(args: &mut Vec<OsString>) -> Result<Option<PathBuf>> {
    let Some(index) = args.iter().position(|a| a == "--record-directory") else {
        return Ok(None);
    };
    let path = PathBuf::from(
        args.get(index + 1)
            .ok_or("missing learning record directory")?,
    );
    args.drain(index..=index + 1);
    if args.iter().any(|a| a == "--record-directory") || !path.is_absolute() || path.exists() {
        return Err("learning record directory must be unique, new and absolute".into());
    }
    Ok(Some(path))
}
fn identity(value: &Value, name: &str) -> Result<u128> {
    let text = value[name]
        .as_str()
        .ok_or("missing original learning identity")?;
    if text.len() != 32
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("invalid original learning identity".into());
    }
    Ok(u128::from_str_radix(text, 16)?)
}
pub(super) async fn begin(
    path: Option<PathBuf>,
    config: &BrainConfig,
    context: &str,
    original: &str,
    deadline: Instant,
    memory: bool,
    context_mode: super::context::Mode,
) -> Result<Option<BrainCallJournal>> {
    let Some(path) = path else {
        return Ok(None);
    };
    let bootstrap: Value = serde_json::from_str(original)?;
    if bootstrap["session"] != "learning_simulation_v1" {
        return Err("original learning bootstrap differs".into());
    }
    let scope = BrainRecordScope::new(
        TaskId::from_u128(identity(&bootstrap, "task_id")?),
        SessionId::from_u128(identity(&bootstrap, "session_id")?),
    )?;
    let clock = ClockId::new(SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos())
        .ok_or("invalid recorder clock")?;
    Ok(Some(if context_mode.reference_review() {
        BrainCallJournal::create_learning_reference_review(
            scope, clock, config, context, deadline, &path,
        )
        .await?
    } else if context_mode.reference_selection() {
        BrainCallJournal::create_learning_reference(scope, clock, config, context, deadline, &path)
            .await?
    } else if context_mode.research() {
        BrainCallJournal::create_learning_research(scope, clock, config, context, deadline, &path)
            .await?
    } else if context_mode.evidence() {
        BrainCallJournal::create_learning_evidence(scope, clock, config, context, deadline, &path)
            .await?
    } else if context_mode.recovery() {
        BrainCallJournal::create_learning_context_recovery(
            scope, clock, config, context, deadline, &path,
        )
        .await?
    } else if context_mode.enabled() {
        BrainCallJournal::create_learning_context_window(
            scope, clock, config, context, deadline, &path,
        )
        .await?
    } else if memory {
        BrainCallJournal::create_learning_memory_compact(
            scope, clock, config, context, deadline, &path,
        )
        .await?
    } else {
        BrainCallJournal::create_learning(scope, clock, config, context, deadline, &path).await?
    }))
}
pub(super) async fn feedback(
    conversation: &mut BrainConversation,
    journal: Option<&mut BrainCallJournal>,
    call: &str,
    result: &str,
) -> Result<()> {
    if let Some(journal) = journal {
        conversation
            .submit_tool_result_recorded(journal, call, result)
            .await?;
    } else {
        conversation.submit_tool_result(call, result)?;
    }
    Ok(())
}
/// Reads a closed original model history only; neither replays devices nor proves learning.
pub(crate) fn replay(args: impl Iterator<Item = OsString>) -> Result<()> {
    use kinetra_openai::{BrainClosedHistory, BrainRecord};
    let args: Vec<_> = args.take(7).collect();
    let [task, session, clock, root, close, directory] = args.as_slice() else {
        return Err("usage: --learning-model-replay TASK32 SESSION32 CLOCK32 ABS_ROOT ABS_CLOSE ABS_DIRECTORY".into());
    };
    let parse = |text: &OsString| -> Result<u128> {
        identity(
            &serde_json::json!({"id":text.to_str().ok_or("non-UTF8 identity")?}),
            "id",
        )
    };
    let scope = BrainRecordScope::new(
        TaskId::from_u128(parse(task)?),
        SessionId::from_u128(parse(session)?),
    )?;
    let clock = ClockId::new(parse(clock)?).ok_or("invalid recorder clock")?;
    let root = PathBuf::from(root);
    let close = PathBuf::from(close);
    let directory = PathBuf::from(directory);
    if !root.is_absolute() || !close.is_absolute() || !directory.is_absolute() {
        return Err("explicit original model sources must be absolute".into());
    }
    let root = BrainRecord::read(&root, scope, clock)?;
    let close = BrainRecord::read(&close, scope, clock)?;
    if ![
        serde_json::json!({"name":"bounded-learning-v1","maximum_tokens":250_000}),
        serde_json::json!({"name":"bounded-learning-memory-v1","maximum_tokens":250_000}),
        serde_json::json!({"name":"bounded-learning-memory-v2","maximum_tokens":250_000}),
    ]
    .contains(&root.payload()["conversation_profile"])
    {
        return Err("original learning model profile required".into());
    }
    let history = BrainClosedHistory::read_from(&root, &close, &directory, scope, clock)?;
    let evidence = history.verify()?;
    println!(
        "learning_model_history=closed original_attempts={} reserved_tokens={} original_feedback=true physical_feedback=not_evaluated task_success=not_evaluated real_provider=not_evaluated historical_replay=true new_execution=unavailable",
        evidence.admissions(),
        evidence.reserved_tokens()
    );
    Ok(())
}
/// Independently selected original source association; no provider, Worker or action replay.
pub(crate) fn replay_memory(args: impl Iterator<Item = OsString>) -> Result<()> {
    use kinetra_openai::{BrainClosedHistory, BrainRecord, LearningMemoryBinding};
    let args: Vec<_> = args.take(10).collect();
    let [
        task,
        session,
        clock,
        root,
        close,
        directory,
        bootstrap,
        logical_robot,
        replies,
    ] = args.as_slice()
    else {
        return Err("usage: --learning-memory-model-replay TASK32 SESSION32 CLOCK32 ABS_ROOT ABS_CLOSE ABS_MODEL_DIR ABS_BOOTSTRAP ROBOT32 ABS_REPLIES_DIR".into());
    };
    let parse = |value: &OsString| {
        identity(
            &serde_json::json!({"id":value.to_str().ok_or("non-UTF8 identity")?}),
            "id",
        )
    };
    let scope = BrainRecordScope::new(
        TaskId::from_u128(parse(task)?),
        SessionId::from_u128(parse(session)?),
    )?;
    let clock = ClockId::new(parse(clock)?).ok_or("invalid recorder clock")?;
    let paths: [PathBuf; 5] = [root, close, directory, bootstrap, replies].map(PathBuf::from);
    if paths.iter().any(|p| !p.is_absolute()) {
        return Err("explicit absolute original sources required".into());
    }
    let root = BrainRecord::read(&paths[0], scope, clock)?;
    let close = BrainRecord::read(&paths[1], scope, clock)?;
    let history = BrainClosedHistory::read_from(&root, &close, &paths[2], scope, clock)?;
    let bootstrap = finite_text(&paths[3])?;
    let binding = LearningMemoryBinding::from_bootstrap(
        &bootstrap,
        kinetra_core::RobotId::new(parse(logical_robot)?)?,
    )?;
    let mut count = 0usize;
    for item in std::fs::read_dir(&paths[4])?.take(25) {
        let item = item?;
        if !item.file_type()?.is_file() {
            return Err("regular original replies required".into());
        }
        count += 1;
    }
    if !(1..=24).contains(&count) {
        return Err("bounded closed reply extent required".into());
    }
    let replies = (0..count)
        .map(|index| finite_text(&paths[4].join(format!("memory-{index}.json"))))
        .collect::<Result<Vec<_>>>()?;
    let count =
        history.verify_learning_memory_feedback(binding.original(), binding.scope(), &replies)?;
    println!(
        "learning_memory_model_association=verified confirmed_reads={count} original_dance_goal=true original_model_query_charges=true next_normalized_request_contains_history=true source_authentication=not_evaluated real_provider=not_evaluated physical_truth=not_evaluated task_success=not_evaluated new_execution=unavailable"
    );
    Ok(())
}
fn finite_text(path: &std::path::Path) -> Result<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)?
        .take(16385)
        .read_to_string(&mut text)?;
    if text.len() > 16384 {
        return Err("original reply exceeds bound".into());
    }
    Ok(text)
}

/// Reopens independently selected v2/v3 Context model sources; no provider or device call.
pub(crate) fn replay_context(args: impl Iterator<Item = OsString>) -> Result<()> {
    use kinetra_openai::{BrainClosedHistory, BrainRecord};
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};
    let (args, logical_robot) = context_replay_options(args)?;
    let fields = args.as_slice();
    let [
        task,
        session,
        clock,
        root,
        close,
        directory,
        bootstrap,
        wires,
    ] = fields
    else {
        return Err("usage: --learning-context-model-replay TASK32 SESSION32 CLOCK32 ABS_ROOT ABS_CLOSE ABS_MODEL_DIR ABS_BOOTSTRAP ABS_WIRE_DIR".into());
    };
    let parse = |text: &OsString| {
        identity(
            &serde_json::json!({"id":text.to_str().ok_or("non-UTF8 identity")?}),
            "id",
        )
    };
    let scope = BrainRecordScope::new(
        TaskId::from_u128(parse(task)?),
        SessionId::from_u128(parse(session)?),
    )?;
    let clock = ClockId::new(parse(clock)?).ok_or("invalid independent clock")?;
    for path in [root, close, directory, bootstrap, wires] {
        if !Path::new(path).is_absolute() {
            return Err("absolute original sources required".into());
        }
    }
    let root = BrainRecord::read(Path::new(root), scope, clock)?;
    let close = BrainRecord::read(Path::new(close), scope, clock)?;
    let history = BrainClosedHistory::read_from(&root, &close, Path::new(directory), scope, clock)?;
    let original =
        kinetra_openai::learning_context_declaration(&finite_text(Path::new(bootstrap))?)?;
    let metadata = fs::symlink_metadata(wires)?;
    if !metadata.is_dir() || metadata.permissions().mode() & 0o777 != 0o700 {
        return Err("private original wire directory required".into());
    }
    let replies = read_context_sources(Path::new(wires), scope)?;
    if matches!(
        root.payload()["conversation_profile"]["name"].as_str(),
        Some(
            "bounded-learning-context-v4"
                | "bounded-learning-context-v5"
                | "bounded-learning-context-v6"
                | "bounded-learning-context-v7"
        )
    ) {
        let evidence = read_kind_sources(Path::new(wires), scope, "evidence")?;
        let memory = read_kind_sources(Path::new(wires), scope, "memory")?;
        let binding = logical_memory_scope(&original, logical_robot)?;
        if !memory.is_empty() && binding.is_none() {
            return Err("v4 Memory verification needs independent --context-robot".into());
        }
        let consumed = history.verify_learning_evidence_results(
            &original,
            &replies,
            &evidence,
            binding.map(|scope| (scope, memory.as_slice())),
        )?;
        verify_research_profiles(
            root.payload()["conversation_profile"]["name"]
                .as_str()
                .ok_or("profile missing")?,
            &history,
            &original,
            Path::new(directory),
            Path::new(wires),
            scope,
        )?;
        println!(
            "learning_evidence_model_association=verified contexts={} reads={} available_slices={} direct_memory_reads={} complete_source_consumption=false real_provider=not_evaluated physical_truth=not_evaluated new_execution=unavailable",
            consumed.contexts(),
            consumed.reads(),
            consumed.available_slices(),
            consumed.memory_reads()
        );
        return Ok(());
    }
    if logical_robot.is_some() {
        return Err("robot option requires explicit v4 evidence history".into());
    }
    let count = if root.payload()["conversation_profile"]["name"] == "bounded-learning-context-v3" {
        history.verify_learning_context_recovery_results(&original, &replies)?
    } else {
        history.verify_learning_context_results(&original, &replies)?
    };
    println!(
        "learning_context_model_association=verified confirmed_outcomes={count} original_dance_task=true original_charges=true next_accepted_normalized_request=true real_provider=not_evaluated physical_truth=not_evaluated task_success=not_evaluated new_execution=unavailable"
    );
    Ok(())
}

fn read_context_sources(wires: &std::path::Path, scope: BrainRecordScope) -> Result<Vec<String>> {
    read_kind_sources(wires, scope, "context")
}
fn read_kind_sources(
    wires: &std::path::Path,
    scope: BrainRecordScope,
    kind: &str,
) -> Result<Vec<String>> {
    use std::fs;
    let mut replies = std::collections::BTreeMap::new();
    for (index, entry) in fs::read_dir(wires)?
        .take(2 * kinetra_openai::MAX_MODEL_ATTEMPTS + 3)
        .enumerate()
    {
        if index >= 2 * kinetra_openai::MAX_MODEL_ATTEMPTS + 2 {
            return Err("learning source file capacity".into());
        }
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().ok_or("original source filename")?;
        let Some(attempt) = name
            .strip_prefix(&format!("{kind}-"))
            .and_then(|s| s.strip_suffix(".wire.json"))
        else {
            continue;
        };
        let attempt: u16 = attempt.parse()?;
        if attempt == 0
            || usize::from(attempt) > kinetra_openai::MAX_MODEL_ATTEMPTS
            || name != format!("{kind}-{attempt:02}.wire.json")
        {
            return Err("canonical model attempt required".into());
        }
        let raw = read_context_source(
            &entry.path(),
            &wires.join(format!("{kind}-{attempt:02}.pin.json")),
            name,
            attempt,
            scope,
            kind,
        )?;
        if replies.insert(attempt, raw).is_some() {
            return Err("duplicate original model attempt".into());
        }
    }
    Ok(replies.into_values().collect())
}

fn read_context_source(
    path: &std::path::Path,
    pin_path: &std::path::Path,
    name: &str,
    attempt: u16,
    scope: BrainRecordScope,
    kind: &str,
) -> Result<String> {
    use std::{
        fs,
        io::Read,
        os::unix::fs::{MetadataExt, PermissionsExt},
    };
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.permissions().mode() & 0o777 != 0o600
    {
        return Err("private original wire file required".into());
    }
    let mut raw = String::new();
    fs::File::open(path)?
        .take((kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES + 2) as u64)
        .read_to_string(&mut raw)?;
    if raw.len() > kinetra_protocol::MAX_LEARNING_CONTEXT_REPLY_BYTES + 1 || !raw.ends_with('\n') {
        return Err("complete bounded original wire required".into());
    }
    let metadata = fs::symlink_metadata(pin_path)?;
    if !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.permissions().mode() & 0o777 != 0o600
    {
        return Err("private original source pin required".into());
    }
    let pin_text = finite_text(pin_path)?;
    let pin: Value = serde_json::from_str(&pin_text)?;
    if pin.as_object().is_none_or(|v| v.len() != 11) || serde_json::to_string(&pin)? != pin_text {
        return Err("canonical closed original source pin required".into());
    }
    if pin["version"] != 1
        || pin["file"] != name
        || pin["kind"] != kind
        || pin["model_attempt"] != attempt
        || pin["task_id"] != format!("{:032x}", scope.task_id().as_u128())
        || pin["session_id"] != format!("{:032x}", scope.session_id().as_u128())
        || pin["bytes"] != raw.len()
        || pin["sha256"] != kinetra_protocol::learning_content_digest(&raw)
        || pin["source_authenticated"] != false
        || pin["execution_authority"] != false
        || pin["saved_at_unix_nanos"].as_u64().is_none()
    {
        return Err("original wire pin differs".into());
    }
    let wire: Value = serde_json::from_str(&raw)?;
    if wire["status"]["model_calls"] != attempt {
        return Err("original wire model charge differs".into());
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn learning_record_options_refuse_missing_relative_duplicate_and_existing_destinations() {
        for args in [
            vec!["--record-directory"],
            vec!["--record-directory", "relative"],
            vec![
                "--record-directory",
                "/tmp/one",
                "--record-directory",
                "/tmp/two",
            ],
            vec!["--record-directory", "/tmp"],
        ] {
            assert!(take(&mut args.into_iter().map(OsString::from).collect()).is_err());
        }
        let mut absent = vec![OsString::from("goal")];
        assert!(take(&mut absent).expect("optional").is_none());
        assert_eq!(absent.len(), 1);
    }
}

#[path = "learning_research_replay.rs"]
mod research_replay;

fn context_replay_options(
    args: impl Iterator<Item = OsString>,
) -> Result<(Vec<OsString>, Option<u128>)> {
    let mut args: Vec<_> = args.take(11).collect();
    let logical_robot = if args.len() == 10 && args[8] == "--context-robot" {
        Some(identity(
            &serde_json::json!({"id":args[9].to_str().ok_or("robot encoding")?}),
            "id",
        )?)
    } else {
        None
    };

    if logical_robot.is_some() {
        args.truncate(8);
    }
    Ok((args, logical_robot))
}

fn logical_memory_scope(
    original: &kinetra_core::DanceTaskDeclaration,
    logical_robot: Option<u128>,
) -> Result<Option<kinetra_core::MemoryScope>> {
    use kinetra_core::TaskBudgetContract;
    Ok(logical_robot
        .map(|id| {
            kinetra_core::MemoryScope::new(
                original.identity().principal(),
                kinetra_core::RobotId::new(id)?,
            )
        })
        .transpose()?)
}

#[path = "learning_reference_replay.rs"]
mod reference_replay;

fn verify_research_profiles(
    profile: &str,
    history: &kinetra_openai::BrainClosedHistory,
    original: &kinetra_core::DanceTaskDeclaration,
    directory: &std::path::Path,
    wires: &std::path::Path,
    scope: BrainRecordScope,
) -> Result<()> {
    if matches!(
        Some(profile),
        Some(
            "bounded-learning-context-v5"
                | "bounded-learning-context-v6"
                | "bounded-learning-context-v7"
        )
    ) {
        let research = research_replay::verify(history, original, directory, wires, scope)?;
        println!(
            "learning_research_model_association=verified reads={} available_slices={} complete_document_consumption=false semantic_relevance=false reference_activation=false new_execution=unavailable",
            research.reads(),
            research.available_slices()
        );
    }
    if matches!(
        profile,
        "bounded-learning-context-v6" | "bounded-learning-context-v7"
    ) {
        let selected = reference_replay::verify(history, original, directory, wires, scope)?;
        println!(
            "learning_reference_selection_association=verified selections={} retained={} semantic_understanding=false execution_authority=false",
            selected.selections(),
            selected.retained()
        );
    }

    Ok(())
}
