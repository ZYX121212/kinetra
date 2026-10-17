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
    Ok(Some(if memory {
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
