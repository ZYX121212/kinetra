//! Read-only selected model association plus independent worker causal replay.
use super::{Result, parse_original_id};
use kinetra_core::ClockId;
use kinetra_openai::{BrainActionBinding, BrainRecord, BrainRecordScope};
use kinetra_protocol::{
    TaskCommandCloseRecord, TaskCommandRecord, TaskCommandScope, TaskOriginArchive,
};
use std::{
    ffi::OsString,
    fs::File,
    path::PathBuf,
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::{io::BufReader, process::Command};
#[path = "brain_memory_replay.rs"]
mod memory;
const USAGE: &str = "usage: kinetra-supervisor --brain-sim-replay ABS_WORKER ABS_TASK_ROOT ABS_MODEL_ROOT MODEL_CLOCK32 ATTEMPT ABS_RECORD_DIRECTORY INPUT_INDEX [--model-close ABS_MODEL_CLOSE [--planning-observations [--memory-robot ROBOT_HEX]]]";

pub(crate) fn run(args: impl Iterator<Item = OsString>) -> Result<()> {
    let mut args: Vec<_> = args.take(13).collect();
    if args.len() == 13 {
        return Err(USAGE.into());
    }
    let memory = memory::Options::take(&mut args)?;
    let (selected, tail) = args.split_at(args.len().min(7));
    let (whole_close, planning) = selected_history(tail)?;
    if memory.is_some() && !planning {
        return Err(
            "Memory association requires full model close and planning observations".into(),
        );
    }
    let [
        worker,
        task_root,
        model_root,
        model_clock,
        attempt,
        directory,
        input,
    ] = selected
    else {
        return Err(USAGE.into());
    };
    let worker = PathBuf::from(worker);
    let task_root = PathBuf::from(task_root);
    let model_root = PathBuf::from(model_root);
    let directory = PathBuf::from(directory);
    require_sources(&worker, &task_root, &model_root, &directory)?;
    let clock =
        ClockId::new(parse_original_id(model_clock.to_str().ok_or(USAGE)?)?).ok_or(USAGE)?;
    let attempt: u16 = attempt.to_str().ok_or(USAGE)?.parse()?;
    let input: u16 = input.to_str().ok_or(USAGE)?.parse()?;
    if attempt >= 24 || input >= 64 {
        return Err("selected original index exceeds finite scope".into());
    }
    // Ordinary synchronous entry thread: no model client, control or executor IO.
    let origin = TaskOriginArchive::read_from(&mut File::open(&task_root)?)?;
    let identity = origin.declaration().identity();
    let scope = BrainRecordScope::new(identity.id(), identity.session())?;
    let root = BrainRecord::read(&model_root, scope, clock)?;
    let read = |suffix: &str| {
        BrainRecord::read(
            &directory.join(format!("attempt-{attempt:02}-{suffix}.json")),
            scope,
            clock,
        )
    };
    let action = BrainActionBinding::verify(
        &root,
        &read("request")?,
        &read("response")?,
        &read("decision")?,
        &read("action-binding")?,
    )?;
    let worker_directory = directory.join("worker");
    let (close, records) = original_commands(identity, &worker_directory)?;
    action.verify_worker_feedback(
        &close,
        &records,
        input,
        &read("tool-result")?,
        &read("tool-result-decision")?,
    )?;
    let whole_actions = if let Some(path) = whole_close {
        let end = BrainRecord::read(&path, scope, clock)?;
        let history =
            kinetra_openai::BrainClosedHistory::read_from(&root, &end, &directory, scope, clock)?;
        Some((
            if planning {
                if let Some(memory) = &memory {
                    memory.verify(
                        &history,
                        &close,
                        &records,
                        origin.declaration(),
                        &worker_directory,
                    )?
                } else {
                    history.verify_worker_observations(&close, &records)?
                }
            } else {
                history.verify_worker_feedback(&close, &records)?
            },
            history.closure(),
        ))
    } else {
        None
    };
    let output = replay_worker(worker, task_root, worker_directory)?;
    report_association(whole_actions, attempt, input, &output);
    report_projection_modes(planning, memory.is_some());
    if memory.is_some() && records.iter().any(|r|matches!(r.event(),kinetra_protocol::TaskCommandEvent::Input {bytes,..} if bytes.as_slice()==b"context\n")) {
        println!("context_history=original_query_archives_worker_delivery_nested_memory_fresh_state historical_only=true execution_authority=false");
    }
    Ok(())
}
fn report_projection_modes(planning: bool, memory: bool) {
    if memory {
        println!(
            "memory_history=original_query_archives_worker_delivery_fresh_state historical_only=true execution_authority=false"
        );
    }
    if planning {
        println!(
            "planning_observations=original_worker_bytes_consumed_context observation_authority=not_evaluated"
        );
    }
}
fn require_sources(
    worker: &std::path::Path,
    task_root: &std::path::Path,
    model_root: &std::path::Path,
    directory: &std::path::Path,
) -> Result<()> {
    if ![worker, task_root, model_root, directory]
        .iter()
        .all(|p| p.is_absolute())
        || !worker.is_file()
    {
        return Err("replay requires explicit absolute original sources and worker".into());
    }
    Ok(())
}
fn original_commands(
    identity: kinetra_core::TaskIdentity,
    worker_directory: &std::path::Path,
) -> Result<(TaskCommandCloseRecord, Vec<TaskCommandRecord>)> {
    let command_scope = TaskCommandScope::new(
        identity.id(),
        identity.session(),
        identity.declared_at().domain().id(),
    )?;
    let close = TaskCommandCloseRecord::read_from(
        &mut File::open(worker_directory.join("command-close.pb"))?,
        command_scope,
    )?;
    let records = (0..close.extent()?.record_count())
        .map(|i| {
            Ok(TaskCommandRecord::read_from(
                &mut File::open(worker_directory.join(format!("command-{i}.pb")))?,
                command_scope,
            )?)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((close, records))
}
fn selected_history(tail: &[OsString]) -> Result<(Option<PathBuf>, bool)> {
    let planning = tail.last().is_some_and(|s| s == "--planning-observations");
    let tail = if planning {
        &tail[..tail.len() - 1]
    } else {
        tail
    };
    let close = selected_model_close(tail)?;
    if planning && close.is_none() {
        return Err(USAGE.into());
    }
    Ok((close, planning))
}
fn report_association(
    whole_actions: Option<(u16, kinetra_openai::BrainJournalClose)>,
    attempt: u16,
    input: u16,
    output: &str,
) {
    if let Some((actions, closure)) = whole_actions {
        println!(
            "whole_model_history=closed_admissions_message_continuity original_model_worker_actions={actions} original_model_end={:?} original_model_tail={:?} planning_state_authority=not_evaluated real_provider=not_evaluated",
            closure.end(),
            closure.tail()
        );
    }
    println!(
        "selected_model_action=associated selected_model_feedback=associated selected_attempt={attempt} selected_input={input} whole_model_history={}",
        if whole_actions.is_some() {
            "closed_admissions_message_continuity"
        } else {
            "not_evaluated"
        }
    );
    println!("{output}");
}

fn selected_model_close(tail: &[OsString]) -> Result<Option<PathBuf>> {
    Ok(match tail {
        [] => None,
        [flag, path] if flag == "--model-close" => {
            let path = PathBuf::from(path);
            if !path.is_absolute() {
                return Err(USAGE.into());
            }
            Some(path)
        }
        _ => return Err(USAGE.into()),
    })
}

fn replay_worker(worker: PathBuf, task_root: PathBuf, worker_directory: PathBuf) -> Result<String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let replay = runtime.block_on(async {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut child = Command::new(worker)
            .arg("--brain-sim-replay")
            .arg(task_root)
            .arg(worker_directory)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .env_remove("OPENAI_API_KEY")
            .env_remove("DEEPSEEK_API_KEY")
            .kill_on_drop(true)
            .spawn()?;
        let result: Result<String> = async {
            let mut reader =
                BufReader::new(child.stdout.take().ok_or("missing offline worker output")?);
            let output = super::read(&mut reader, deadline).await?;
            let status = tokio::time::timeout_at(deadline.into(), child.wait()).await??;
            if !status.success() || !valid_output(&output) {
                return Err("independent worker causal replay failed".into());
            }
            Ok(output)
        }
        .await;
        if result.is_err() {
            // Reap this owned read-only process even after a bounded observation timeout.
            let _ = child.start_kill();
            tokio::time::timeout(Duration::from_secs(5), child.wait()).await??;
        }
        result
    });
    runtime.shutdown_timeout(Duration::from_secs(5));
    replay
}

fn valid_output(output: &str) -> bool {
    let fields: Vec<_> = output.split_ascii_whitespace().collect();
    matches!(fields.as_slice(), [phase, goal, children,
        "original_commands=closed", "original_bytes=verified", "historical_replay=true",
        "new_execution=unavailable", "model_decisions=not_evaluated"]
        if matches!(*phase,"task_phase=Ready"|"task_phase=RecoveryReady"|"task_phase=Bound"|"task_phase=Executing"|"task_phase=Stopping"|"task_phase=Stopped"|"task_phase=NeedsIntervention"|"task_phase=Completed") && matches!(*goal,"task_goal_verified=true"|"task_goal_verified=false")
            && children.strip_prefix("physical_children=").and_then(|n| n.parse::<u16>().ok()).is_some_and(|n|n<=6))
}

/// Independently selected complete model sources; never creates a model or worker.
pub(crate) fn run_model(args: impl Iterator<Item = OsString>) -> Result<()> {
    const HELP: &str = "usage: kinetra-supervisor --brain-model-replay ABS_TASK_ROOT ABS_MODEL_ROOT ABS_MODEL_CLOSE MODEL_CLOCK32 ABS_RECORD_DIRECTORY";
    let args: Vec<_> = args.take(6).collect();
    let [task, root, close, clock, directory] = args.as_slice() else {
        return Err(HELP.into());
    };
    let task = PathBuf::from(task);
    let root = PathBuf::from(root);
    let close = PathBuf::from(close);
    let directory = PathBuf::from(directory);
    if ![&task, &root, &close, &directory]
        .iter()
        .all(|p| p.is_absolute())
    {
        return Err("model replay requires independent absolute original sources".into());
    }
    let clock = ClockId::new(parse_original_id(clock.to_str().ok_or(HELP)?)?).ok_or(HELP)?;
    let origin = TaskOriginArchive::read_from(&mut File::open(task)?)?;
    let identity = origin.declaration().identity();
    let scope = BrainRecordScope::new(identity.id(), identity.session())?;
    let root = BrainRecord::read(&root, scope, clock)?;
    let close = BrainRecord::read(&close, scope, clock)?;
    let history =
        kinetra_openai::BrainClosedHistory::read_from(&root, &close, &directory, scope, clock)?;
    let evidence = history.verify()?;
    println!(
        "original_model_sources=closed original_objects={} original_admissions={} accepted_decisions={} confirmed_feedback={} reserved_tokens={} reported_tokens={} original_tool_snapshot={} original_end={:?} original_tail={:?} tail_decisions=not_evaluated state_authority=not_evaluated physical_feedback=not_evaluated real_provider=not_evaluated historical_replay=true new_execution=unavailable",
        evidence.closure().records(),
        evidence.admissions(),
        evidence.accepted_decisions(),
        evidence.confirmed_feedback(),
        evidence.reserved_tokens(),
        evidence.reported_tokens(),
        if evidence.original_tools_recorded() {
            "recorded_consistent"
        } else {
            "unknown"
        },
        evidence.closure().end(),
        evidence.closure().tail()
    );
    Ok(())
}
