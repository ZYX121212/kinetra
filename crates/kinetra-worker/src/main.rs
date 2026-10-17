//! Process-isolated deterministic Kinetra worker entrypoint.

pub(crate) const WORKER_ROLE: &str = "deterministic-sim-worker";

mod app;
#[cfg(not(feature = "mujoco-worker-shared"))]
mod autonomous_sim;
mod evidence_window;
#[cfg(not(feature = "mujoco-worker-shared"))]
mod gripper;
mod motion;
mod motion_support;
mod qualification;
mod transport;
#[cfg(not(feature = "mujoco-worker-shared"))]
mod vision_bootstrap;

#[cfg(not(feature = "mujoco-worker-shared"))]
mod vision_motion;

#[expect(
    clippy::too_many_lines,
    reason = "entrypoint dispatch keeps existing qualification modes together"
)]
fn main() {
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--task-progress-source-replay") {
        match autonomous_sim::replay_task_progress_source(std::env::args_os().skip(2)) {
            Ok(facts) => println!("{facts}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--memory-publish-stopped") {
        match autonomous_sim::publish_stopped_memory(std::env::args_os().skip(2)) {
            Ok(receipt) => println!("{receipt}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--memory-publish-knowledge") {
        match autonomous_sim::publish_knowledge(std::env::args_os().skip(2)) {
            Ok(receipt) => println!("{receipt}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--memory-collect-expired-knowledge-sources") {
        match autonomous_sim::collect_knowledge_sources(std::env::args_os().skip(2)) {
            Ok(receipt) => println!("{receipt}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--memory-expire") {
        match autonomous_sim::expire_memory(std::env::args_os().skip(2)) {
            Ok(receipt) => println!("{receipt}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--memory-remove") {
        match autonomous_sim::remove_memory(std::env::args_os().skip(2)) {
            Ok(receipt) => println!("{receipt}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--memory-correct-world") {
        match autonomous_sim::correct_world_memory(std::env::args_os().skip(2)) {
            Ok(receipt) => println!("{receipt}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--brain-sim-replay") {
        match autonomous_sim::replay_brain_session(std::env::args_os().skip(2)) {
            Ok(result) => println!(
                "task_phase={:?} task_goal_verified={} physical_children={} original_commands=closed original_bytes=verified historical_replay=true new_execution=unavailable model_decisions=not_evaluated",
                result.phase(),
                result.completion().is_some(),
                result.physical_outcomes_replayed()
            ),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--learning-sim-session") {
        if let Err(error) = autonomous_sim::run_learning_session() {
            eprintln!("{error}");
            std::process::exit(2);
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--dance-trial-check") {
        if std::env::args().len() != 2 {
            eprintln!("dance trial qualification accepts no additional arguments");
            std::process::exit(2);
        }
        if let Err(error) = autonomous_sim::check_dance_trial() {
            eprintln!("{error}");
            std::process::exit(2);
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--brain-sim-session") {
        if let Err(error) = autonomous_sim::run_brain_session(std::env::args().skip(2)) {
            eprintln!("{error}");
            std::process::exit(2);
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--autonomous-sim-check") {
        if let Err(error) = autonomous_sim::check(std::env::args().skip(2)) {
            eprintln!("{error}");
            std::process::exit(2);
        }
        return;
    }

    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--vision-check") {
        match vision_bootstrap::check(std::env::args().skip(2)) {
            Ok(()) => {
                println!("visual_model=validated native_unload=confirmed execution=unavailable");
            }
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--vision-sim-file-check") {
        if let Err(error) = vision_bootstrap::check_file(std::env::args().skip(2)) {
            eprintln!("{error}");
            std::process::exit(2);
        }
        println!(
            "visual_file=verified simulation_calibration=explicit input_output=reopened native_unload=confirmed execution=unavailable"
        );
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--vision-sim-run") {
        if let Err(error) = vision_bootstrap::run_file(std::env::args().skip(2)) {
            eprintln!("{error}");
            std::process::exit(2);
        }
        println!(
            "visual_run=verified simulation_calibration=explicit native_unload=confirmed stationary=true archive=reopened causal_replay=verified"
        );
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--vision-sim-session") {
        if let Err(error) = vision_bootstrap::run_session(std::env::args().skip(2)) {
            eprintln!("{error}");
            std::process::exit(2);
        }
        println!(
            "visual_session=verified stationary=true archive=reopened archive_profile=local-validator evidence_ack=unavailable"
        );
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--vision-sim-session-stream") {
        if let Err(error) = vision_bootstrap::run_stream_session(std::env::args().skip(2)) {
            eprintln!("{error}");
            std::process::exit(2);
        }
        println!(
            "visual_session=verified stationary=true archive=reopened archive_profile=local-validator evidence_ack=confirmed"
        );
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--vision-agent-sim") {
        if let Err(error) = vision_bootstrap::run_agent_session(std::env::args().skip(2)) {
            eprintln!("{error}");
            std::process::exit(2);
        }
        println!(
            "visual_agent_session=verified public_call=original_sdk stationary=true archive=reopened evidence_ack=confirmed public_receipt=confirmed"
        );
        return;
    }
    #[cfg(not(feature = "mujoco-worker-shared"))]
    if std::env::args().nth(1).as_deref() == Some("--vision-sim-replay") {
        match vision_bootstrap::replay_files(std::env::args().skip(2)) {
            Ok(phase) => println!(
                "native_replay=verified raw_input=verified raw_output=verified complete_probability_bits=4096 projection=verified historical_time=preserved archived_physical_phase={phase:?} model_deployment=not_evaluated native_unload=confirmed new_execution=unavailable"
            ),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
        return;
    }
    if let Err(error) = app::run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}
