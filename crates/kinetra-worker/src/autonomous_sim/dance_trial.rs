//! Shared bounded execution for isolated trials and separately authorized formal simulation.
use super::{OwnerError, dance_trial_fixture::fixture, setup::build};
use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationReason,
    CancellationSupport, CapabilityDescriptor, CapabilityEvidence, CapabilityId,
    ConfigurationRevision, DeviceId, EpisodeId, EventId, ExecutionId, FrameId, Health,
    HealthStatus, IntentId, InvocationId, LifecycleState, MotionDevice, MotionIntent,
    OperatingMode, OrphanBehavior, PermitUseLimit, PermitValidity, PolicyId, SafetyRuleId, Skill,
    SkillContext, SkillDescriptor, SkillId, SkillRequirementLimit, StateSnapshot, StateSourceId,
    StateVersion, TaskBudgetContract, Timestamp,
};
use kinetra_runtime::{
    CapabilityRegistry, CausalReplay, CompiledDance, DanceTrialCueIdentity, DanceTrialEvaluator,
    DanceTrialReport, EventBufferCapacity, MotionAdmissionConfig, MotionCancellationRequest,
    MotionCycleTiming, MotionExecutionOrchestrator, MotionExecutionPhase, MotionFallbackTiming,
    MotionPolicyDeadline, MotionSafetyRuntime, MotionSkillBridge, MotionSkillInvocation,
    MotionVerificationTiming, MoveToSkill, RegistryCapacity, ReplayPhase, SessionLease,
    TaskWorkBudget, TaskWorkKind, VelocityLimitRule, WorkspaceLimitRule,
};
use kinetra_sim::SimMobileBase;
use std::time::Duration;

#[path = "dance_execution_profile.rs"]
mod profile;
use profile::STEP;
pub(super) use profile::{
    ANGULAR_MILLIRADIANS_PER_SECOND, ExecutionProfile, LINEAR_MM_PER_SECOND, RADIUS_MM,
};
const MAX_EVENT_BURST: usize = 13;

#[derive(Debug)]
pub(super) struct IsolatedTrial {
    pub(super) report: DanceTrialReport,
    pub(super) episodes: Box<[MotionExecutionOrchestrator]>,
}

/// Non-control admission and bounded control transitions. Simulation-clock time
/// is advanced explicitly; this is accelerated simulation, not wall-clock RT.
pub(super) fn run<D: TaskBudgetContract>(
    compiled: &CompiledDance,
    budget: &mut TaskWorkBudget<D>,
    cancelled: &mut impl FnMut(Timestamp) -> bool,
) -> Result<IsolatedTrial, OwnerError> {
    if budget.declaration().identity() != compiled.candidate().scope().task() {
        return Err(OwnerError::Scope);
    }
    let reservation = build(
        "original trial budget",
        budget.reserve(TaskWorkKind::SimulationTrial, compiled.compiled_at()),
    )?;
    let base = compiled
        .candidate()
        .scope()
        .task()
        .id()
        .as_u128()
        .checked_mul(100_000_000)
        .and_then(|value| {
            value.checked_add(10_000_000 + u128::from(reservation.ordinal()) * 1_000_000)
        })
        .filter(|value| value.checked_add(1_000_000).is_some())
        .ok_or(OwnerError::Scope)?;
    let trial_device = DeviceId::from_u128(base);
    if trial_device == compiled.candidate().scope().device() {
        return Err(OwnerError::Scope);
    }
    let anchor = compiled.origin().state();
    let map = anchor.pose().frame();
    let body = anchor.velocity().frame();
    let at = compiled.compiled_at();
    let mut device = build(
        "isolated trial device",
        SimMobileBase::new(trial_device, map, body, anchor.pose(), at),
    )?;
    drive(compiled, budget, &mut device, base, None, cancelled)
}

/// Formal execution owns the persistent original device and fresh permits.
pub(super) fn execute<D: TaskBudgetContract>(
    compiled: &CompiledDance,
    trial: &DanceTrialReport,
    budget: &mut TaskWorkBudget<D>,
    device: &mut SimMobileBase,
    cancelled: &mut impl FnMut(Timestamp) -> bool,
) -> Result<IsolatedTrial, OwnerError> {
    if budget.declaration().identity() != compiled.candidate().scope().task() {
        return Err(OwnerError::Scope);
    }
    let base = compiled
        .candidate()
        .scope()
        .task()
        .id()
        .as_u128()
        .checked_mul(100_000_000)
        .and_then(|v| {
            v.checked_add(
                90_000_000 + u128::from(compiled.candidate().scope().revision().get()) * 1_000_000,
            )
        })
        .filter(|v| v.checked_add(1_000_000).is_some())
        .ok_or(OwnerError::Scope)?;
    drive(compiled, budget, device, base, Some(trial), cancelled)
}

#[expect(
    clippy::too_many_lines,
    reason = "bounded admission, control and cancellation evidence share one lifecycle"
)]
fn drive<D: TaskBudgetContract>(
    compiled: &CompiledDance,
    budget: &mut TaskWorkBudget<D>,
    device: &mut SimMobileBase,
    base: u128,
    trial: Option<&DanceTrialReport>,
    cancelled: &mut impl FnMut(Timestamp) -> bool,
) -> Result<IsolatedTrial, OwnerError> {
    let trial_device = kinetra_core::Device::id(device);
    let map = compiled.origin().state().pose().frame();
    let body = compiled.origin().state().velocity().frame();
    let mut at = compiled.compiled_at();
    let identities: Vec<_> = compiled
        .cues()
        .iter()
        .enumerate()
        .map(|(i, _)| {
            DanceTrialCueIdentity::new(
                ExecutionId::from_u128(base + 1 + i as u128),
                EpisodeId::from_u128(base + 100 + i as u128),
            )
        })
        .collect();
    let mut evaluator = build(
        "trial evaluator",
        match trial {
            Some(proof) => DanceTrialEvaluator::for_execution(
                compiled.clone(),
                proof,
                &identities,
                Duration::from_millis(100),
            ),
            None => DanceTrialEvaluator::new(
                compiled.clone(),
                trial_device,
                &identities,
                Duration::from_millis(100),
            ),
        },
    )?;
    // All control recorders and policies are allocated before any dispatch.
    let mut runtimes = identities
        .iter()
        .enumerate()
        .map(|(index, identity)| {
            let start = if index == 0 {
                compiled.compiled_at()
            } else {
                compiled.cues()[index - 1].release_at()
            };
            let window = build(
                "bounded trial segment window",
                compiled.cues()[index]
                    .arrive_by()
                    .checked_duration_since(start),
            )?;
            // Worst-case event burst on every 10ms transition, plus eight Stop
            // transitions and admission. All capacities are fixed before motion.
            let ticks = usize::try_from(window.as_nanos().div_ceil(STEP.as_nanos()))
                .map_err(|_| OwnerError::Scope)?;
            let capacity = (ticks + 8) * MAX_EVENT_BURST + 64;
            runtime(*identity, base, map, body, capacity)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let outcome = (|| {
        let mut version = 1_u64;
        for (index, cue) in compiled.cues().iter().enumerate() {
            if cancelled(at) {
                return Err(OwnerError::Scope);
            }
            build(
                "original motion budget",
                budget.reserve(TaskWorkKind::MotionAttempt, at),
            )?;
            let execution = &mut runtimes[index];
            let identity = identities[index];
            let until = compiled.candidate().scope().task().deadline();
            let snapshot = pose_snapshot(device, at, version, base)?;
            let request = skill_request(
                compiled,
                cue.intent(),
                identity,
                trial_device,
                base,
                at,
                until,
            )?;
            let authority = AuthorityDecision::Allow {
                evaluation: build(
                    "trial local authority",
                    AuthorityEvaluation::new(
                        AuthorityId::from_u128(base + 200 + index as u128),
                        compiled.candidate().scope().task().principal(),
                        CapabilityId::from_u128(base + 40),
                        trial_device,
                        at,
                        until,
                    ),
                )?,
            };
            let permit = build(
                "trial finite permit",
                PermitValidity::new(
                    at,
                    until,
                    build("trial permit uses", PermitUseLimit::new(6_002))?,
                ),
            )?;
            let resource = build(
                "trial exclusive resource",
                crate::motion_support::acquire_actuator_lease(
                    kinetra_core::ResourceId::from_u128(base + 42),
                    identity.execution(),
                    at,
                    until,
                ),
            )?;
            build(
                "trial trusted admission",
                execution.begin_skill(
                    request,
                    authority,
                    &snapshot,
                    MotionAdmissionConfig::new(
                        at,
                        permit,
                        OrphanBehavior::ControlledStop,
                        build(
                            "trial owner lease",
                            SessionLease::new(
                                compiled.candidate().scope().task().session(),
                                at,
                                until,
                            ),
                        )?,
                    )
                    .with_resource_lease(resource),
                ),
            )?;
            let mut stopping = false;
            let controlled = (|| -> Result<(), OwnerError> {
                for cycle in 0_u32..6_003 {
                    version += 1;
                    let snapshot = pose_snapshot(device, at, version, base)?;
                    let action = ActionId::from_u128(
                        base + 1_000 + index as u128 * 20_000 + u128::from(cycle),
                    );
                    if !stopping && cancelled(at) {
                        build(
                            "trial independent stop",
                            execution.cancel(
                                MotionCancellationRequest::new(
                                    CancellationReason::CallerRequested,
                                    at,
                                    action,
                                    build(
                                        "trial stop timing",
                                        MotionFallbackTiming::new(at, at, at, at),
                                    )?,
                                ),
                                &snapshot,
                                device,
                            ),
                        )?;
                        stopping = true;
                    }
                    match execution.phase() {
                        MotionExecutionPhase::Active => {
                            build(
                                "trial policy and command safety",
                                execution.dispatch(
                                    action,
                                    ActionId::from_u128(action.as_u128() + 10_000),
                                    &snapshot,
                                    MotionPolicyDeadline::new(cue.arrive_by()),
                                    build(
                                        "trial cycle timing",
                                        MotionCycleTiming::new(at, at, at, at),
                                    )?,
                                    device,
                                ),
                            )?;
                        }
                        MotionExecutionPhase::AwaitingObservation => {
                            build("trial actual observation", execution.observe(device, at))?;
                        }
                        MotionExecutionPhase::AwaitingVerification => {
                            build(
                                "trial outcome verification",
                                execution.verify(build(
                                    "trial verification timing",
                                    MotionVerificationTiming::new(at, at),
                                )?),
                            )?;
                        }
                        MotionExecutionPhase::Completed | MotionExecutionPhase::Terminal => break,
                        _ => return Err(OwnerError::Scope),
                    }
                    at = build("trial clock advance", at.checked_add(STEP))?;
                    build("trial integration", device.advance_to(at))?;
                }
                Ok(())
            })();
            if let Err(error) = controlled {
                stop_failed_execution(execution, device, base, at, version)?;
                return Err(error);
            }
            if stopping {
                let replay = build(
                    "cancelled trial episode replay",
                    CausalReplay::replay(
                        identity.execution(),
                        execution.events(),
                        execution.event_loss(),
                    ),
                )?;
                let observed = build("cancelled trial stationary feedback", device.observe())?;
                if replay.phase() != ReplayPhase::Terminal || !observed.velocity().is_stationary() {
                    return Err(OwnerError::Scope);
                }
                let receipt = execution.terminal_receipt().ok_or(OwnerError::Scope)?;
                return Err(OwnerError::Setup {
                    stage: "trial cancelled with stationary evidence",
                    source: Box::new(StoppedTrial {
                        receipt,
                        observation: observed,
                    }),
                });
            }
            if execution.phase() != MotionExecutionPhase::Completed {
                let actual = build("failed timed cue feedback", device.observe())?;
                stop_failed_execution(execution, device, base, at, version)?;
                return Err(OwnerError::Setup {
                    stage: "timed dance cue failed",
                    source: Box::new(TimedCueFailure {
                        index,
                        actual,
                        deadline: cue.arrive_by(),
                    }),
                });
            }
            let replay = build(
                "trial original episode replay",
                CausalReplay::replay(
                    identity.execution(),
                    execution.events(),
                    execution.event_loss(),
                ),
            )?;
            if replay.phase() != ReplayPhase::Completed
                || execution.episode_id() != identity.episode()
            {
                return Err(OwnerError::Scope);
            }
            let receipt = execution
                .completed_receipt()
                .ok_or(OwnerError::Scope)?
                .clone();
            // Hold evidence begins at the actual arrival receipt, not after a reset.
            build("trial timed arrival", evaluator.arrive(receipt))?;
            loop {
                if cancelled(at) {
                    return Err(OwnerError::Scope);
                } // device already stationary
                version += 1;
                let feedback = build("trial hold observation", device.observe())?;
                let snapshot = build(
                    "trial hold lineage",
                    StateSnapshot::with_ttl(
                        feedback,
                        StateVersion::new(version),
                        StateSourceId::from_u128(base + 41),
                        feedback.observed_at(),
                        STEP,
                    ),
                )?;
                if build(
                    "trial sampled stationary hold",
                    evaluator.observe_hold(&snapshot, at),
                )? {
                    break;
                }
                at = build("trial hold clock", at.checked_add(STEP))?;
                build("trial hold integration", device.advance_to(at))?;
            }
        }
        build("complete trial evidence", evaluator.finish())
    })();
    match outcome {
        Ok(report) => Ok(IsolatedTrial {
            report,
            episodes: runtimes.into_boxed_slice(),
        }),
        Err(cause) => Err(OwnerError::Setup {
            stage: "failed dance attempt with original evidence",
            source: Box::new(failure::FailedDanceAttempt::capture(
                compiled,
                trial_device,
                device.observe().ok(),
                trial.is_some(),
                &identities,
                &runtimes,
                cause,
            )),
        }),
    }
}

/// An unexpected control failure cannot leave the persistent owner moving.
fn stop_failed_execution(
    execution: &mut MotionExecutionOrchestrator,
    device: &mut SimMobileBase,
    base: u128,
    mut at: Timestamp,
    version: u64,
) -> Result<(), OwnerError> {
    let snapshot = pose_snapshot(device, at, version, base)?;
    if matches!(
        execution.phase(),
        MotionExecutionPhase::Active
            | MotionExecutionPhase::AwaitingObservation
            | MotionExecutionPhase::AwaitingVerification
    ) {
        build(
            "failed execution trusted stop",
            execution.cancel(
                MotionCancellationRequest::new(
                    CancellationReason::CallerRequested,
                    at,
                    ActionId::from_u128(base + 900_000),
                    build(
                        "failure stop timing",
                        MotionFallbackTiming::new(at, at, at, at),
                    )?,
                ),
                &snapshot,
                device,
            ),
        )?;
        for _ in 0..8 {
            match execution.phase() {
                MotionExecutionPhase::AwaitingObservation => {
                    build("failure stop observation", execution.observe(device, at))?;
                }
                MotionExecutionPhase::AwaitingVerification => {
                    build(
                        "failure stop verification",
                        execution.verify(build(
                            "failure verification timing",
                            MotionVerificationTiming::new(at, at),
                        )?),
                    )?;
                }
                MotionExecutionPhase::Terminal | MotionExecutionPhase::Completed => break,
                _ => return Err(OwnerError::Scope),
            }
            at = build("failure stop clock", at.checked_add(STEP))?;
            build("failure stop integration", device.advance_to(at))?;
        }
    }
    if !build("failure stationary feedback", device.observe())?
        .velocity()
        .is_stationary()
    {
        return Err(OwnerError::Scope);
    }
    Ok(())
}

#[derive(Debug)]
struct TimedCueFailure {
    index: usize,
    actual: kinetra_core::MotionObservation,
    deadline: Timestamp,
}
impl std::fmt::Display for TimedCueFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "cue {} did not settle by {} ns; actual pose ({:.4},{:.4},{:.4}), stationary={}; reduce movement or allow more settling time",
            self.index,
            self.deadline.as_nanos(),
            self.actual.pose().x_meters(),
            self.actual.pose().y_meters(),
            self.actual.pose().heading_radians(),
            self.actual.velocity().is_stationary()
        )
    }
}
impl std::error::Error for TimedCueFailure {}

#[derive(Debug)]
struct StoppedTrial {
    receipt: kinetra_core::ExecutionTerminalReceipt,
    observation: kinetra_core::MotionObservation,
}
impl std::fmt::Display for StoppedTrial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "trial execution {} cancelled; observed stationary={} at {:?}",
            self.receipt.execution_id().as_u128(),
            self.observation.velocity().is_stationary(),
            self.observation.observed_at()
        )
    }
}
impl std::error::Error for StoppedTrial {}

fn pose_snapshot(
    device: &SimMobileBase,
    at: Timestamp,
    version: u64,
    base: u128,
) -> Result<StateSnapshot<kinetra_core::PlanarPose>, OwnerError> {
    let observation = build("trial current pose", device.observe())?;
    build(
        "trial pose freshness",
        StateSnapshot::with_ttl(
            observation.pose(),
            StateVersion::new(version),
            StateSourceId::from_u128(base + 41),
            at,
            STEP,
        ),
    )
}
fn runtime(
    identity: DanceTrialCueIdentity,
    base: u128,
    map: FrameId,
    body: FrameId,
    capacity: usize,
) -> Result<MotionExecutionOrchestrator, OwnerError> {
    Ok(MotionExecutionOrchestrator::new(
        identity.episode(),
        build("trial event capacity", EventBufferCapacity::new(capacity))?,
        EventId::from_u128(1),
        ExecutionProfile::policy(PolicyId::from_u128(base + 45), body)?,
        MotionSafetyRuntime::new(
            SafetyRuleId::from_u128(base + 46),
            build(
                "trial workspace safety",
                WorkspaceLimitRule::new(
                    SafetyRuleId::from_u128(base + 47),
                    map,
                    -5.0,
                    5.0,
                    -5.0,
                    5.0,
                ),
            )?,
            build(
                "trial command safety",
                VelocityLimitRule::new(
                    SafetyRuleId::from_u128(base + 48),
                    body,
                    f64::from(LINEAR_MM_PER_SECOND) / 1000.0,
                    f64::from(LINEAR_MM_PER_SECOND) / 1000.0,
                    f64::from(ANGULAR_MILLIRADIANS_PER_SECOND) / 1000.0,
                ),
            )?,
        ),
        super::setup::verifier()?,
    ))
}
fn skill_request(
    compiled: &CompiledDance,
    intent: MotionIntent,
    identity: DanceTrialCueIdentity,
    device: DeviceId,
    base: u128,
    at: Timestamp,
    until: Timestamp,
) -> Result<kinetra_runtime::MotionSkillRequest, OwnerError> {
    let capability = CapabilityId::from_u128(base + 40);
    let mut registry = CapabilityRegistry::new(build("trial registry", RegistryCapacity::new(1))?);
    build(
        "trial capability",
        registry.register(CapabilityDescriptor::new(
            capability,
            device,
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        )),
    )?;
    let availability = build(
        "trial capability evidence",
        registry.evaluate(
            capability,
            build(
                "trial health",
                CapabilityEvidence::new(
                    Health::new(HealthStatus::Healthy, at),
                    LifecycleState::Running,
                    OperatingMode::Autonomous,
                    Some(ConfigurationRevision::new(1)),
                    until,
                ),
            )?,
            at,
        ),
    )?;
    let descriptor = build(
        "trial interpreted skill",
        SkillDescriptor::new(
            SkillId::from_u128(base + 43),
            compiled.candidate().scope().revision(),
            &[capability],
            build("trial requirements", SkillRequirementLimit::new(1))?,
            CancellationSupport::Supported,
        ),
    )?;
    let task = compiled.candidate().scope().task();
    let context = build(
        "trial skill context",
        SkillContext::new(
            InvocationId::from_u128(identity.execution().as_u128() + 300),
            identity.execution(),
            IntentId::from_u128(identity.execution().as_u128() + 400),
            descriptor.skill_id(),
            descriptor.revision(),
            task.principal(),
            task.session(),
            capability,
            at,
            until,
            availability,
        ),
    )?;
    let MotionIntent::MoveTo { target } = intent else {
        return Err(OwnerError::Scope);
    };
    let proposal = build(
        "trial typed proposal",
        MoveToSkill::new(descriptor).propose(&MotionSkillInvocation::move_to(target), context),
    )?;
    build(
        "trial skill bridge",
        MotionSkillBridge::bridge(proposal, &registry, at),
    )
}

/// Explicit fixed-stimulus qualification, not autonomous learning or search.
pub(crate) fn check() -> Result<(), OwnerError> {
    let (compiled, mut budget) = fixture()?;
    let trial = run(&compiled, &mut budget, &mut |_| false)?;
    let report = &trial.report;
    println!(
        "dance_trial=verified device=isolated cues={} stationary={} episodes=replayed events={} hold_samples={} timing=sampled model=none search=none formal_execution=false",
        report.receipts().len(),
        report.final_feedback().state().velocity().is_stationary(),
        trial
            .episodes
            .iter()
            .map(MotionExecutionOrchestrator::event_count)
            .sum::<usize>(),
        report.hold_samples().len()
    );
    Ok(())
}

#[cfg(test)]
#[path = "dance_trial_tests.rs"]
mod tests;

#[path = "dance_failure.rs"]
mod failure;
pub(super) use failure::{FailedDanceAttempt, attempt as failed_attempt};
