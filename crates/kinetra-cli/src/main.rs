//! Command-line entry point for Kinetra.

use std::{
    error::Error,
    fmt,
    io::{self, Write},
    process::ExitCode,
    time::Duration,
};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationSupport,
    CapabilityDescriptor, CapabilityEvidence, CapabilityId, ClockDomain, DeviceId, EpisodeId,
    EventId, ExecutionEvent, ExecutionId, FrameId, GripperForce, GripperObservation,
    GripperVelocity, GripperWidth, Health, HealthStatus, IntentId, LifecycleState, MotionIntent,
    MotionObservation, OperatingMode, OrphanBehavior, PermitUseLimit, PermitValidity, PlanarPose,
    PolicyId, PrincipalId, SafetyRuleId, SessionId, Skill, SkillContext, SkillDescriptor,
    SkillRequirementLimit, SkillRevision, StateSnapshot, StateSourceId, StateVersion, Timestamp,
    VerificationConclusion,
};
use kinetra_runtime::{
    AngularControllerConfig, CapabilityRegistry, CausalReplay, EventBufferCapacity,
    GripperAdmissionConfig, GripperDispatchTiming, GripperExecutionOrchestrator, GripperSkill,
    GripperSkillBridge, GripperSkillInvocation, GripperSkillRequest, GripperStepOutcome,
    GripperVerificationConfig, GripperVerificationTiming, GripperVerifier, LinearControllerConfig,
    MotionAdmissionConfig, MotionCycleTiming, MotionExecutionOrchestrator, MotionExecutionRequest,
    MotionObservationProgress, MotionPolicyDeadline, MotionSafetyRuntime, MotionStepOutcome,
    MotionVerificationConfig, MotionVerificationTiming, MotionVerifier, MoveToPolicy,
    RegistryCapacity, ReplayPhase, SessionLease, VelocityLimitRule, WorkspaceLimitRule,
};
use kinetra_sim::{SimGripper, SimMobileBase};

const MOVE_ACTION: ActionId = ActionId::from_u128(1);
const BODY: FrameId = FrameId::from_u128(2);
const DEVICE: DeviceId = DeviceId::from_u128(3);
const MAP: FrameId = FrameId::from_u128(4);
const POLICY: PolicyId = PolicyId::from_u128(5);
const SOURCE: StateSourceId = StateSourceId::from_u128(6);
const WORKSPACE_RULE: SafetyRuleId = SafetyRuleId::from_u128(7);
const VELOCITY_RULE: SafetyRuleId = SafetyRuleId::from_u128(8);
const SAFETY_RUNTIME: SafetyRuleId = SafetyRuleId::from_u128(9);
const STOP_ACTION: ActionId = ActionId::from_u128(10);
const AUTHORITY: AuthorityId = AuthorityId::from_u128(11);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(12);
const EXECUTION: ExecutionId = ExecutionId::from_u128(13);
const INTENT: IntentId = IntentId::from_u128(14);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(15);
const EPISODE: EpisodeId = EpisodeId::from_u128(16);
const SESSION: SessionId = SessionId::from_u128(17);
const FALLBACK_ACTION: ActionId = ActionId::from_u128(18);
const GRIPPER_DEVICE: DeviceId = DeviceId::from_u128(19);
const GRIPPER_CAPABILITY: CapabilityId = CapabilityId::from_u128(20);
const GRIPPER_SKILL: kinetra_core::SkillId = kinetra_core::SkillId::from_u128(21);
const GRIPPER_INTENT: IntentId = IntentId::from_u128(22);
const GRIPPER_EXECUTION: ExecutionId = ExecutionId::from_u128(28);
const GRIPPER_AUTHORITY: AuthorityId = AuthorityId::from_u128(23);
const GRIPPER_POLICY: PolicyId = PolicyId::from_u128(24);
const GRIPPER_SOURCE: StateSourceId = StateSourceId::from_u128(25);
const GRIPPER_EPISODE: EpisodeId = EpisodeId::from_u128(26);
const GRIPPER_ACTION: ActionId = ActionId::from_u128(27);
const MAX_GRIPPER_WIDTH: f64 = 80.0;
const MAX_GRIPPER_FORCE: f64 = 10.0;
const MAX_GRIPPER_VELOCITY: f64 = 50.0;
const GRIPPER_OBSERVATION_NANOS: u64 = 1_300_000_000;

#[derive(Debug)]
enum CliError {
    Demo {
        stage: &'static str,
        message: String,
    },
    Output(io::Error),
    UnknownCommand(String),
    UnexpectedArguments(String),
    UnexpectedProgress(&'static str),
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Demo { stage, message } => {
                write!(formatter, "demo failed during {stage}: {message}")
            }
            Self::Output(error) => write!(formatter, "cannot write command output: {error}"),
            Self::UnknownCommand(command) => write!(formatter, "unknown command: {command}"),
            Self::UnexpectedArguments(command) => {
                write!(
                    formatter,
                    "command {command} does not accept additional arguments"
                )
            }
            Self::UnexpectedProgress(stage) => {
                write!(formatter, "demo reached an unexpected state during {stage}")
            }
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Output(error) => Some(error),
            Self::Demo { .. }
            | Self::UnknownCommand(_)
            | Self::UnexpectedArguments(_)
            | Self::UnexpectedProgress(_) => None,
        }
    }
}

impl From<io::Error> for CliError {
    fn from(error: io::Error) -> Self {
        Self::Output(error)
    }
}

fn main() -> ExitCode {
    let mut output = io::stdout().lock();
    match run(std::env::args().skip(1), &mut output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("kinetra: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run<I, S, W>(arguments: I, output: &mut W) -> Result<(), CliError>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
    W: Write,
{
    let arguments = arguments.into_iter().map(Into::into).collect::<Vec<_>>();
    let Some(command) = arguments.first().map(String::as_str) else {
        return write_help(output);
    };
    if command == "replay" {
        let Some(target) = arguments.get(1) else {
            return Err(CliError::UnexpectedArguments(command.to_owned()));
        };
        if arguments.len() != 2 {
            return Err(CliError::UnexpectedArguments(command.to_owned()));
        }
        return run_replay(target, output);
    }
    if command == "run" {
        let Some(skill) = arguments.get(1) else {
            return Err(CliError::UnexpectedArguments(command.to_owned()));
        };
        if arguments.len() != 2 {
            return Err(CliError::UnexpectedArguments(command.to_owned()));
        }
        return run_skill(skill, output);
    }
    if arguments.len() > 1 {
        return Err(CliError::UnexpectedArguments(command.to_owned()));
    }

    match command {
        "help" | "--help" | "-h" => write_help(output),
        "version" | "--version" | "-V" => {
            writeln!(output, "kinetra {}", env!("CARGO_PKG_VERSION"))?;
            Ok(())
        }
        "demo-motion" => run_motion_demo(output),
        "demo-gripper" => run_gripper_demo(output),
        "skills" => write_skills(output),
        _ => Err(CliError::UnknownCommand(command.to_owned())),
    }
}

fn write_help<W: Write>(output: &mut W) -> Result<(), CliError> {
    writeln!(
        output,
        "Kinetra — AI-native Physical AI runtime\n\n\
         Usage:\n  kinetra skills\n  kinetra demo-motion\n  kinetra demo-gripper\n  kinetra run <skill>\n  kinetra replay demo-motion|demo-gripper\n  kinetra --version\n  kinetra --help\n\n\
         Commands:\n  skills       List capability-limited semantic skills\n  demo-motion  Run and causally replay the deterministic motion slice\n  demo-gripper Run and causally replay the deterministic gripper slice\n  run          Execute one capability-limited semantic skill\n  replay       Print the retained deterministic episode timeline"
    )?;
    Ok(())
}

fn write_skills<W: Write>(output: &mut W) -> Result<(), CliError> {
    writeln!(output, "capabilities:")?;
    writeln!(output, "  mobility")?;
    writeln!(output, "    move_to")?;
    writeln!(output, "  manipulation")?;
    writeln!(output, "    open_gripper")?;
    writeln!(output, "    close_gripper")?;
    writeln!(output, "    hold_gripper")?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct GripperDemoSummary {
    events: usize,
    events_replayed: usize,
    final_force_newtons: f64,
    final_width_millimetres: f64,
    outcome: VerificationConclusion,
    replay_phase: ReplayPhase,
    contact: bool,
}

#[derive(Debug)]
struct GripperDemoTrace {
    summary: GripperDemoSummary,
    events: Box<[ExecutionEvent]>,
}

fn run_gripper_demo<W: Write>(output: &mut W) -> Result<(), CliError> {
    let summary = execute_gripper_demo()?;
    write_gripper_summary(output, summary)
}

fn run_skill<W: Write>(skill: &str, output: &mut W) -> Result<(), CliError> {
    let summary = match skill {
        "move_to" => {
            writeln!(output, "skill=move_to")?;
            return run_motion_demo(output);
        }
        "open_gripper" => execute_gripper_skill(GripperSkillInvocation::Open)?,
        "close_gripper" => execute_gripper_skill(GripperSkillInvocation::CloseToWidth {
            width: demo("close gripper width", GripperWidth::new(30.0))?,
        })?,
        "hold_gripper" => execute_gripper_demo()?,
        _ => return Err(CliError::UnknownCommand(format!("run {skill}"))),
    };
    writeln!(output, "skill={skill}")?;
    write_gripper_summary(output, summary)
}

fn write_gripper_summary<W: Write>(
    output: &mut W,
    summary: GripperDemoSummary,
) -> Result<(), CliError> {
    writeln!(output, "execution={GRIPPER_EXECUTION}")?;
    writeln!(output, "outcome={:?}", summary.outcome)?;
    writeln!(output, "events={}", summary.events)?;
    writeln!(output, "replay_phase={:?}", summary.replay_phase)?;
    writeln!(output, "events_replayed={}", summary.events_replayed)?;
    writeln!(
        output,
        "final_width_millimetres={:.3}",
        summary.final_width_millimetres
    )?;
    writeln!(
        output,
        "final_force_newtons={:.3}",
        summary.final_force_newtons
    )?;
    writeln!(output, "contact={}", summary.contact)?;
    Ok(())
}

fn run_replay<W: Write>(target: &str, output: &mut W) -> Result<(), CliError> {
    match target {
        "demo-gripper" => {
            let trace = execute_gripper_demo_trace(GripperSkillInvocation::Hold {
                force: demo("gripper hold force", GripperForce::new(2.0))?,
            })?;
            write_replay_timeline(
                output,
                GRIPPER_EPISODE,
                trace.summary.replay_phase,
                &trace.events,
            )
        }
        "demo-motion" => {
            let trace = execute_motion_demo_trace()?;
            write_replay_timeline(output, EPISODE, trace.summary.replay_phase, &trace.events)
        }
        _ => Err(CliError::UnknownCommand(format!("replay {target}"))),
    }
}

fn write_replay_timeline<W: Write>(
    output: &mut W,
    episode: EpisodeId,
    replay_phase: ReplayPhase,
    events: &[ExecutionEvent],
) -> Result<(), CliError> {
    writeln!(output, "episode={episode}")?;
    writeln!(output, "replay_phase={replay_phase:?}")?;
    for event in events {
        writeln!(
            output,
            "sequence={} time_nanos={} kind={:?}",
            event.sequence().get(),
            event.evidence_at().as_nanos(),
            event.kind()
        )?;
    }
    Ok(())
}

fn execute_gripper_demo() -> Result<GripperDemoSummary, CliError> {
    execute_gripper_skill(GripperSkillInvocation::Hold {
        force: demo("gripper hold force", GripperForce::new(2.0))?,
    })
}

fn execute_gripper_skill(
    invocation: GripperSkillInvocation,
) -> Result<GripperDemoSummary, CliError> {
    Ok(execute_gripper_demo_trace(invocation)?.summary)
}

fn execute_gripper_demo_trace(
    invocation: GripperSkillInvocation,
) -> Result<GripperDemoTrace, CliError> {
    let (snapshot, initial_width, initial_time) = gripper_initial_state()?;
    let request = gripper_skill_request(invocation)?;
    let (mut runtime, authority, admission) = gripper_runtime_contract()?;
    require_gripper_advance(
        "gripper admission",
        demo(
            "gripper admission",
            runtime.begin_skill(
                request,
                AuthorityDecision::Allow {
                    evaluation: authority,
                },
                &snapshot,
                admission,
            ),
        )?,
    )?;
    let mut device = gripper_device(initial_width, initial_time)?;
    require_gripper_advance(
        "gripper dispatch",
        demo(
            "gripper dispatch",
            runtime.dispatch(
                GRIPPER_ACTION,
                &snapshot,
                demo(
                    "gripper dispatch timing",
                    GripperDispatchTiming::new(
                        time(150_000_000),
                        time(175_000_000),
                        time(190_000_000),
                        time(200_000_000),
                    ),
                )?,
                &mut device,
            ),
        )?,
    )?;
    demo(
        "gripper simulation advance",
        device.advance_to(time(GRIPPER_OBSERVATION_NANOS)),
    )?;
    require_gripper_advance(
        "gripper observation",
        demo(
            "gripper observation",
            runtime.observe(&device, time(GRIPPER_OBSERVATION_NANOS)),
        )?,
    )?;
    let receipt = require_gripper_advance(
        "gripper verification",
        demo(
            "gripper verification",
            runtime.verify(demo(
                "gripper verification timing",
                GripperVerificationTiming::new(
                    time(GRIPPER_OBSERVATION_NANOS + 10_000_000),
                    time(GRIPPER_OBSERVATION_NANOS + 20_000_000),
                ),
            )?),
        )?,
    )?;
    let replay = demo(
        "gripper causal replay",
        CausalReplay::replay(GRIPPER_EXECUTION, runtime.events(), runtime.event_loss()),
    )?;
    if receipt.conclusion() != VerificationConclusion::Verified
        || replay.phase() != ReplayPhase::Completed
    {
        return Err(CliError::UnexpectedProgress("gripper receipt validation"));
    }
    let summary = GripperDemoSummary {
        events: runtime.events().len(),
        events_replayed: replay.events_replayed(),
        final_force_newtons: receipt.observation().force().newtons(),
        final_width_millimetres: receipt.observation().width().millimetres(),
        outcome: receipt.conclusion(),
        replay_phase: replay.phase(),
        contact: receipt.observation().contact(),
    };
    let events = runtime
        .events()
        .copied()
        .collect::<Vec<_>>()
        .into_boxed_slice();
    Ok(GripperDemoTrace { summary, events })
}

fn gripper_initial_state()
-> Result<(StateSnapshot<GripperObservation>, GripperWidth, Timestamp), CliError> {
    let initial_time = time(0);
    let initial_width = demo(
        "gripper initial width",
        GripperWidth::new(MAX_GRIPPER_WIDTH),
    )?;
    let initial_observation = GripperObservation::new(
        GRIPPER_DEVICE,
        initial_time,
        initial_width,
        demo("gripper initial force", GripperForce::new(0.0))?,
        demo("gripper initial velocity", GripperVelocity::new(0.0))?,
        false,
    );
    let snapshot = demo(
        "gripper initial snapshot",
        StateSnapshot::with_ttl(
            initial_observation,
            StateVersion::new(1),
            GRIPPER_SOURCE,
            initial_time,
            Duration::from_secs(2),
        ),
    )?;
    Ok((snapshot, initial_width, initial_time))
}

fn gripper_skill_request(
    invocation: GripperSkillInvocation,
) -> Result<GripperSkillRequest, CliError> {
    let mut capabilities = CapabilityRegistry::new(demo(
        "gripper capability capacity",
        RegistryCapacity::new(1),
    )?);
    capabilities
        .register(CapabilityDescriptor::new(
            GRIPPER_CAPABILITY,
            GRIPPER_DEVICE,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        ))
        .map_err(|error| CliError::Demo {
            stage: "gripper capability registration",
            message: error.to_string(),
        })?;
    let descriptor = demo(
        "gripper skill descriptor",
        SkillDescriptor::new(
            GRIPPER_SKILL,
            demo("gripper skill revision", SkillRevision::new(1))?,
            &[GRIPPER_CAPABILITY],
            demo("gripper skill requirement", SkillRequirementLimit::new(1))?,
            CancellationSupport::Supported,
        ),
    )?;
    let availability = demo(
        "gripper capability evaluation",
        capabilities.evaluate(
            GRIPPER_CAPABILITY,
            demo(
                "gripper capability evidence",
                CapabilityEvidence::new(
                    Health::new(HealthStatus::Healthy, time(5_000_000)),
                    LifecycleState::Running,
                    OperatingMode::Autonomous,
                    Some(kinetra_core::ConfigurationRevision::new(1)),
                    time(2_000_000_000),
                ),
            )?,
            time(15_000_000),
        ),
    )?;
    let context = demo(
        "gripper skill context",
        SkillContext::new(
            kinetra_core::InvocationId::from_u128(28),
            GRIPPER_EXECUTION,
            GRIPPER_INTENT,
            GRIPPER_SKILL,
            demo("gripper context revision", SkillRevision::new(1))?,
            PRINCIPAL,
            SESSION,
            GRIPPER_CAPABILITY,
            time(10_000_000),
            time(2_000_000_000),
            availability,
        ),
    )?;
    let proposal = demo(
        "gripper skill proposal",
        GripperSkill::new(descriptor).propose(&invocation, context),
    )?;
    demo(
        "gripper skill bridge",
        GripperSkillBridge::bridge(proposal, &capabilities, time(25_000_000)),
    )
}

fn gripper_runtime_contract() -> Result<
    (
        GripperExecutionOrchestrator,
        AuthorityEvaluation,
        GripperAdmissionConfig,
    ),
    CliError,
> {
    let safety = demo(
        "gripper safety configuration",
        kinetra_runtime::GripperSafetyRuntime::new(
            SafetyRuleId::from_u128(29),
            SafetyRuleId::from_u128(30),
            MAX_GRIPPER_WIDTH,
            MAX_GRIPPER_FORCE,
            MAX_GRIPPER_VELOCITY,
            2.0,
        ),
    )?;
    let verifier = GripperVerifier::new(demo(
        "gripper verification configuration",
        GripperVerificationConfig::new(0.01, 0.01, 0.01),
    )?);
    let runtime = GripperExecutionOrchestrator::new(
        GRIPPER_EPISODE,
        demo("gripper event capacity", EventBufferCapacity::new(20))?,
        EventId::from_u128(1),
        GRIPPER_POLICY,
        safety,
        verifier,
    );
    let authority = demo(
        "gripper authority",
        AuthorityEvaluation::new(
            GRIPPER_AUTHORITY,
            PRINCIPAL,
            GRIPPER_CAPABILITY,
            GRIPPER_DEVICE,
            time(50_000_000),
            time(3_000_000_000),
        ),
    )?;
    let permit_validity = demo(
        "gripper permit validity",
        PermitValidity::new(
            time(125_000_000),
            time(3_000_000_000),
            demo("gripper permit limit", PermitUseLimit::new(2))?,
        ),
    )?;
    let session_lease = demo(
        "gripper session lease",
        SessionLease::new(SESSION, time(25_000_000), time(2_500_000_000)),
    )?;
    let admission = GripperAdmissionConfig::new(
        time(100_000_000),
        permit_validity,
        OrphanBehavior::ControlledStop,
    )
    .with_session_lease(session_lease);
    Ok((runtime, authority, admission))
}

fn gripper_device(
    initial_width: GripperWidth,
    initial_time: Timestamp,
) -> Result<SimGripper, CliError> {
    demo(
        "gripper simulator construction",
        SimGripper::new(
            GRIPPER_DEVICE,
            initial_width,
            demo(
                "gripper maximum width",
                GripperWidth::new(MAX_GRIPPER_WIDTH),
            )?,
            demo(
                "gripper maximum force",
                GripperForce::new(MAX_GRIPPER_FORCE),
            )?,
            initial_time,
        ),
    )
}

fn require_gripper_advance<T>(
    stage: &'static str,
    outcome: GripperStepOutcome<T>,
) -> Result<T, CliError> {
    match outcome {
        GripperStepOutcome::Advanced(value) => Ok(value),
        GripperStepOutcome::Terminated(receipt) => Err(CliError::Demo {
            stage,
            message: format!("execution terminated: {:?}", receipt.termination()),
        }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct MotionDemoSummary {
    events: usize,
    events_replayed: usize,
    final_x_meters: f64,
    outcome: VerificationConclusion,
    replay_phase: ReplayPhase,
    stationary: bool,
}

#[derive(Debug)]
struct MotionDemoTrace {
    summary: MotionDemoSummary,
    events: Box<[ExecutionEvent]>,
}

fn run_motion_demo<W: Write>(output: &mut W) -> Result<(), CliError> {
    let summary = execute_motion_demo()?;
    writeln!(output, "execution={EXECUTION}")?;
    writeln!(output, "outcome={:?}", summary.outcome)?;
    writeln!(output, "events={}", summary.events)?;
    writeln!(output, "replay_phase={:?}", summary.replay_phase)?;
    writeln!(output, "events_replayed={}", summary.events_replayed)?;
    writeln!(output, "final_x_meters={:.6}", summary.final_x_meters)?;
    writeln!(output, "stationary={}", summary.stationary)?;
    Ok(())
}

fn execute_motion_demo() -> Result<MotionDemoSummary, CliError> {
    Ok(execute_motion_demo_trace()?.summary)
}

fn execute_motion_demo_trace() -> Result<MotionDemoTrace, CliError> {
    let initial_time = time(0);
    let target = pose(0.25)?;
    let initial_snapshot = demo(
        "initial state",
        StateSnapshot::with_ttl(
            pose(0.0)?,
            StateVersion::new(1),
            SOURCE,
            initial_time,
            Duration::from_secs(2),
        ),
    )?;
    let mut runtime = admitted_orchestrator(target, &initial_snapshot)?;
    let mut device = demo(
        "simulator construction",
        SimMobileBase::new(DEVICE, MAP, BODY, pose(0.0)?, initial_time),
    )?;
    let moving_observation = dispatch_initial_move(&mut runtime, &mut device, &initial_snapshot)?;
    let (settled_observation, outcome) = dispatch_stop_and_verify(
        &mut runtime,
        &mut device,
        moving_observation,
        time(1_200_000_000),
    )?;
    let replay = demo(
        "causal replay",
        CausalReplay::replay(EXECUTION, runtime.events(), runtime.event_loss()),
    )?;

    if outcome != VerificationConclusion::Verified || replay.phase() != ReplayPhase::Completed {
        return Err(CliError::UnexpectedProgress("receipt validation"));
    }
    let summary = MotionDemoSummary {
        events: runtime.event_count(),
        events_replayed: replay.events_replayed(),
        final_x_meters: settled_observation.pose().x_meters(),
        outcome,
        replay_phase: replay.phase(),
        stationary: settled_observation.velocity().is_stationary(),
    };
    let events = runtime
        .events()
        .copied()
        .collect::<Vec<_>>()
        .into_boxed_slice();
    Ok(MotionDemoTrace { summary, events })
}

fn dispatch_initial_move(
    runtime: &mut MotionExecutionOrchestrator,
    device: &mut SimMobileBase,
    initial_snapshot: &StateSnapshot<PlanarPose>,
) -> Result<MotionObservation, CliError> {
    advance(
        "initial dispatch",
        demo(
            "initial dispatch",
            runtime.dispatch(
                MOVE_ACTION,
                FALLBACK_ACTION,
                initial_snapshot,
                policy_deadline(),
                initial_move_timing()?,
                &mut *device,
            ),
        )?,
    )?;

    let arrival_time = time(1_200_000_000);
    demo("simulation advance", device.advance_to(arrival_time))?;
    let moving_observation = match advance(
        "moving observation",
        demo(
            "moving observation",
            runtime.observe(&*device, arrival_time),
        )?,
    )? {
        MotionObservationProgress::Continue(observation) => observation,
        MotionObservationProgress::ReadyToVerify(_) => {
            return Err(CliError::UnexpectedProgress("moving observation"));
        }
    };
    Ok(moving_observation)
}

fn dispatch_stop_and_verify(
    runtime: &mut MotionExecutionOrchestrator,
    device: &mut SimMobileBase,
    moving_observation: MotionObservation,
    arrival_time: Timestamp,
) -> Result<(MotionObservation, VerificationConclusion), CliError> {
    let arrival_snapshot = demo(
        "arrival state",
        StateSnapshot::with_ttl(
            moving_observation.pose(),
            StateVersion::new(2),
            SOURCE,
            arrival_time,
            Duration::from_secs(1),
        ),
    )?;
    let stop_timing = demo(
        "stop timing",
        MotionCycleTiming::new(arrival_time, arrival_time, arrival_time, arrival_time),
    )?;
    advance(
        "stop dispatch",
        demo(
            "stop dispatch",
            runtime.dispatch(
                STOP_ACTION,
                FALLBACK_ACTION,
                &arrival_snapshot,
                policy_deadline(),
                stop_timing,
                &mut *device,
            ),
        )?,
    )?;
    let settled_observation = match advance(
        "settled observation",
        demo(
            "settled observation",
            runtime.observe(&*device, arrival_time),
        )?,
    )? {
        MotionObservationProgress::ReadyToVerify(observation) => observation,
        MotionObservationProgress::Continue(_) => {
            return Err(CliError::UnexpectedProgress("settled observation"));
        }
    };
    let verification_timing = demo(
        "verification timing",
        MotionVerificationTiming::new(time(1_210_000_000), time(1_220_000_000)),
    )?;
    let receipt = advance(
        "verification",
        demo("verification", runtime.verify(verification_timing))?,
    )?;
    Ok((settled_observation, receipt.conclusion()))
}

fn admitted_orchestrator(
    target: PlanarPose,
    initial_snapshot: &StateSnapshot<PlanarPose>,
) -> Result<MotionExecutionOrchestrator, CliError> {
    let authority = demo(
        "authority construction",
        AuthorityEvaluation::new(
            AUTHORITY,
            PRINCIPAL,
            CAPABILITY,
            DEVICE,
            time(50_000_000),
            time(3_000_000_000),
        ),
    )?;
    let validity = demo(
        "permit validity",
        PermitValidity::new(
            time(125_000_000),
            time(3_000_000_000),
            demo("permit use limit", PermitUseLimit::new(2))?,
        ),
    )?;
    let lease = demo(
        "session lease",
        SessionLease::new(SESSION, time(25_000_000), time(2_500_000_000)),
    )?;
    let admission = MotionAdmissionConfig::new(
        time(100_000_000),
        validity,
        OrphanBehavior::ControlledStop,
        lease,
    );
    let request = MotionExecutionRequest::new(
        EXECUTION,
        INTENT,
        PRINCIPAL,
        CAPABILITY,
        DEVICE,
        time(25_000_000),
        MotionIntent::MoveTo { target },
    );
    let mut runtime = execution_orchestrator()?;
    advance(
        "admission",
        demo(
            "admission",
            runtime.begin(
                request,
                AuthorityDecision::Allow {
                    evaluation: authority,
                },
                initial_snapshot,
                admission,
            ),
        )?,
    )?;
    Ok(runtime)
}

fn execution_orchestrator() -> Result<MotionExecutionOrchestrator, CliError> {
    let linear = demo(
        "linear policy configuration",
        LinearControllerConfig::new(1.0, 1.0, 0.01),
    )?;
    let angular = demo(
        "angular policy configuration",
        AngularControllerConfig::new(0.5, 1.0, 0.01),
    )?;
    let policy = MoveToPolicy::new(POLICY, BODY, linear, angular);
    let workspace = demo(
        "workspace safety configuration",
        WorkspaceLimitRule::new(WORKSPACE_RULE, MAP, -5.0, 5.0, -5.0, 5.0),
    )?;
    let velocity = demo(
        "velocity safety configuration",
        VelocityLimitRule::new(VELOCITY_RULE, BODY, 0.25, 0.25, 0.25),
    )?;
    let safety = MotionSafetyRuntime::new(SAFETY_RUNTIME, workspace, velocity);
    let verification = demo(
        "verification configuration",
        MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01),
    )?;
    let capacity = demo("event capacity", EventBufferCapacity::new(20))?;
    Ok(MotionExecutionOrchestrator::new(
        EPISODE,
        capacity,
        EventId::from_u128(1),
        policy,
        safety,
        MotionVerifier::new(verification),
    ))
}

fn initial_move_timing() -> Result<MotionCycleTiming, CliError> {
    demo(
        "move timing",
        MotionCycleTiming::new(
            time(150_000_000),
            time(175_000_000),
            time(190_000_000),
            time(200_000_000),
        ),
    )
}

fn policy_deadline() -> MotionPolicyDeadline {
    MotionPolicyDeadline::new(time(2_400_000_000))
}

fn pose(x_meters: f64) -> Result<PlanarPose, CliError> {
    demo(
        "pose construction",
        PlanarPose::new(MAP, x_meters, 0.0, 0.0),
    )
}

const fn time(nanos: u64) -> Timestamp {
    Timestamp::from_nanos(
        ClockDomain::simulation(1).expect("clock identity is non-zero"),
        nanos,
    )
}

fn demo<T, E>(stage: &'static str, result: Result<T, E>) -> Result<T, CliError>
where
    E: fmt::Display,
{
    result.map_err(|error| CliError::Demo {
        stage,
        message: error.to_string(),
    })
}

fn advance<T>(stage: &'static str, outcome: MotionStepOutcome<T>) -> Result<T, CliError> {
    match outcome {
        MotionStepOutcome::Advanced(value) => Ok(value),
        MotionStepOutcome::Terminated(receipt) => Err(CliError::Demo {
            stage,
            message: format!("execution terminated: {:?}", receipt.termination()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(arguments: &[&str]) -> Result<String, CliError> {
        let mut output = Vec::new();
        run(arguments.iter().copied(), &mut output)?;
        String::from_utf8(output).map_err(|error| CliError::Demo {
            stage: "test output decoding",
            message: error.to_string(),
        })
    }

    #[test]
    fn test_help_exposes_the_runnable_vertical_slice() {
        let text = output(&[]).expect("help output is valid UTF-8");

        assert!(text.contains("kinetra demo-motion"));
        assert!(text.contains("kinetra demo-gripper"));
        assert!(text.contains("kinetra run <skill>"));
        assert!(text.contains("kinetra replay demo-motion|demo-gripper"));
        assert!(text.contains("AI-native Physical AI runtime"));
    }

    #[test]
    fn test_skills_lists_capability_limited_semantic_surface() {
        let text = output(&["skills"]).expect("skills output is valid UTF-8");

        assert!(text.contains("mobility"));
        assert!(text.contains("manipulation"));
        assert!(text.contains("hold_gripper"));
        assert!(!text.contains("motor"));
    }

    #[test]
    fn test_version_uses_workspace_package_version() {
        assert_eq!(
            output(&["--version"]).expect("version output is valid"),
            format!("kinetra {}\n", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn test_demo_motion_reaches_verified_replayable_outcome() {
        let text = output(&["demo-motion"]).expect("motion demo completes");

        assert!(text.contains("outcome=Verified"));
        assert!(text.contains("events=18"));
        assert!(text.contains("replay_phase=Completed"));
        assert!(text.contains("events_replayed=18"));
        assert!(text.contains("final_x_meters=0.250000"));
        assert!(text.contains("stationary=true"));
    }

    #[test]
    fn test_demo_gripper_reaches_verified_replayable_outcome() {
        let text = output(&["demo-gripper"]).expect("gripper demo completes");

        assert!(text.contains("outcome=Verified"));
        assert!(text.contains("events=12"));
        assert!(text.contains("replay_phase=Completed"));
        assert!(text.contains("events_replayed=12"));
        assert!(text.contains("final_force_newtons=2.000"));
        assert!(text.contains("contact=true"));
    }

    #[test]
    fn test_run_dispatches_named_semantic_gripper_skills() {
        let open = output(&["run", "open_gripper"]).expect("open skill completes");
        assert!(open.contains("skill=open_gripper"));
        assert!(open.contains("outcome=Verified"));
        assert!(open.contains("final_width_millimetres=80.000"));

        let close = output(&["run", "close_gripper"]).expect("close skill completes");
        assert!(close.contains("skill=close_gripper"));
        assert!(close.contains("outcome=Verified"));
        assert!(close.contains("final_width_millimetres=30.000"));

        let hold = output(&["run", "hold_gripper"]).expect("hold skill completes");
        assert!(hold.contains("skill=hold_gripper"));
        assert!(hold.contains("outcome=Verified"));
        assert!(hold.contains("final_force_newtons=2.000"));

        let move_to = output(&["run", "move_to"]).expect("move skill completes");
        assert!(move_to.contains("skill=move_to"));
        assert!(move_to.contains("outcome=Verified"));
    }

    #[test]
    fn test_replay_prints_causal_gripper_timeline() {
        let text = output(&["replay", "demo-gripper"]).expect("replay output is valid");

        assert!(text.contains("episode=episode:"));
        assert!(text.contains("replay_phase=Completed"));
        assert!(text.contains("sequence=0 time_nanos=25000000 kind=Requested"));
        assert!(text.contains("sequence=10 time_nanos=1300000000 kind=GripperObserved"));
        assert!(text.contains("sequence=11 time_nanos=1310000000 kind=VerificationCompleted"));
    }

    #[test]
    fn test_replay_prints_causal_motion_timeline() {
        let text = output(&["replay", "demo-motion"]).expect("replay output is valid");

        assert!(text.contains("episode=episode:"));
        assert!(text.contains("sequence=0 time_nanos=25000000 kind=Requested"));
        assert!(text.contains("sequence=17 time_nanos=1210000000 kind=VerificationCompleted"));
    }

    #[test]
    fn test_replay_rejects_unknown_episode_fixture() {
        assert!(matches!(
            run(["replay", "unknown"], &mut Vec::new()),
            Err(CliError::UnknownCommand(command)) if command == "replay unknown"
        ));
    }

    #[test]
    fn test_unknown_command_is_typed_failure() {
        assert!(matches!(
            run(["unknown"], &mut Vec::new()),
            Err(CliError::UnknownCommand(command)) if command == "unknown"
        ));
    }
}
