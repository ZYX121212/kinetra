use std::time::Duration;

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationReason,
    CancellationSupport, CapabilityDescriptor, CapabilityEvidence, CapabilityId, ClockId,
    ConfigurationRevision, DeviceId, EpisodeId, ExecutionEvent, ExecutionId,
    ExecutionTerminalReceipt, FrameId, Health, HealthStatus, IntentId, InvocationId,
    LifecycleState, MotionObservation, OperatingMode, OrphanBehavior, PermitUseLimit,
    PermitValidity, PlanarPose, PolicyId, PrincipalId, ResourceId, SessionId, Skill, SkillContext,
    SkillDescriptor, SkillId, SkillRequirementLimit, SkillRevision, StateSnapshot, StateSourceId,
    StateVersion, Timestamp, VerificationConclusion, VerificationEvidence,
};
use kinetra_protocol::{CapabilityManifestSnapshot, VerifiedMotionEvidence, VerifiedMotionReceipt};
use kinetra_runtime::{
    CapabilityRegistry, MotionAdmissionConfig, MotionCancellationStatus, MotionControlCycle,
    MotionControlCycleStatus, MotionControlLoop, MotionControlOperation, MotionControlProgress,
    MotionCycleTiming, MotionExecutionPhase, MotionExecutionReceipt, MotionFallbackTiming,
    MotionObservationProgress, MotionPolicyDeadline, MotionSkillBridge, MotionSkillInvocation,
    MotionStepOutcome, MotionSupervisor, MotionSupervisorCadence, MotionSupervisorTick,
    MotionVerificationTiming, MoveToSkill, SessionLease,
};

pub(crate) const BODY: FrameId = FrameId::from_u128(1);
pub(crate) const MAP: FrameId = FrameId::from_u128(2);
pub(crate) const DEVICE: DeviceId = DeviceId::from_u128(3);
const CAPABILITY: CapabilityId = CapabilityId::from_u128(4);
const SKILL: SkillId = SkillId::from_u128(5);
const INTENT: IntentId = IntentId::from_u128(3);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(4);
const AUTHORITY: AuthorityId = AuthorityId::from_u128(5);
pub(crate) const POLICY: PolicyId = PolicyId::from_u128(6);
pub(crate) const SOURCE: StateSourceId = StateSourceId::from_u128(7);
pub(crate) const EPISODE: EpisodeId = EpisodeId::from_u128(8);
const MOVE_ACTION: ActionId = ActionId::from_u128(9);
const STOP_ACTION: ActionId = ActionId::from_u128(10);
const FALLBACK_ACTION: ActionId = ActionId::from_u128(11);
const ACTUATOR_RESOURCE: ResourceId = ResourceId::from_u128(30);
pub(crate) const EVENT_CAPACITY: usize = 256;
const DETERMINISTIC_EVENT_CAPACITY: usize = 64;
pub(crate) const MAX_EVENT_DELTA: usize = 13;
const SESSION_HEARTBEAT_TTL: Duration = Duration::from_secs(2);

pub(crate) fn new_event_storage() -> Box<[Option<ExecutionEvent>; EVENT_CAPACITY]> {
    new_event_storage_with_capacity()
}

#[allow(
    clippy::unnecessary_box_returns,
    reason = "startup allocates fixed evidence storage on the heap, never the control stack"
)]
pub(crate) fn new_event_storage_with_capacity<const N: usize>() -> Box<[Option<ExecutionEvent>; N]>
{
    match vec![None; N].into_boxed_slice().try_into() {
        Ok(storage) => storage,
        Err(_) => unreachable!("vector length equals the fixed event capacity"),
    }
}

pub(crate) fn capability_snapshot() -> Result<CapabilityManifestSnapshot, MotionError> {
    let capability = worker_capability_descriptor();
    let skill = worker_skill_descriptor()?;
    let snapshot = {
        #[cfg(not(feature = "mujoco-worker-shared"))]
        {
            let gripper_capability = crate::gripper::capability_descriptor();
            let gripper_skill = crate::gripper::skill_descriptor()
                .map_err(|_| MotionError::Contract("gripper skill descriptor"))?;
            CapabilityManifestSnapshot::new(
                &[capability, gripper_capability],
                &[skill, gripper_skill],
            )
        }
        #[cfg(feature = "mujoco-worker-shared")]
        {
            CapabilityManifestSnapshot::new(&[capability], &[skill])
        }
    }
    .map_err(MotionError::stage("capability manifest"))?;
    Ok(snapshot)
}

fn worker_capability_descriptor() -> CapabilityDescriptor {
    CapabilityDescriptor::new(
        CAPABILITY,
        DEVICE,
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    )
}

fn worker_skill_descriptor() -> Result<SkillDescriptor, MotionError> {
    SkillDescriptor::new(
        SKILL,
        SkillRevision::new(1).map_err(MotionError::stage("skill revision"))?,
        &[CAPABILITY],
        SkillRequirementLimit::new(1).map_err(MotionError::stage("skill requirement limit"))?,
        CancellationSupport::Supported,
    )
    .map_err(MotionError::stage("skill descriptor"))
}

pub(crate) struct MotionOutcome {
    pub event_count: usize,
    pub events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
    pub final_pose: PlanarPose,
    pub receipt: MotionExecutionReceipt,
}

impl MotionOutcome {
    pub(crate) fn retained_receipt(&self) -> Result<VerifiedMotionReceipt, MotionError> {
        if self.receipt.observation().pose() != self.final_pose {
            return Err(MotionError::Contract(
                "final pose differs from verified receipt",
            ));
        }
        let runtime_verification = *self.receipt.verification();
        let verification = VerifiedMotionEvidence::new(
            runtime_verification.target(),
            runtime_verification.observed(),
            *self.receipt.observation(),
            runtime_verification.position_error_meters(),
            runtime_verification.heading_error_radians(),
            runtime_verification.linear_speed_meters_per_second(),
            runtime_verification.yaw_speed_radians_per_second(),
            runtime_verification.verified_at(),
        )
        .map_err(MotionError::stage("verified receipt evidence"))?;
        kinetra_core::ExecutionReceipt::new(
            self.receipt.action_evidence(),
            self.receipt.acknowledgement(),
            *self.receipt.observation(),
            verification,
            self.receipt.recorded_at(),
        )
        .map_err(MotionError::stage("verified receipt"))
    }
}

// One normal dispatch and its later observation must leave the complete
// RecordingDegraded + controlled Stop + verification + terminal reserve intact.
const fn retention_watermark(capacity: usize) -> usize {
    capacity.saturating_sub(
        crate::evidence_window::MAXIMUM_CONTROL_CYCLE_EVENT_BURST
            + 1
            + crate::evidence_window::RECORDING_DEGRADED_MARKER_EVENTS
            + crate::evidence_window::MAXIMUM_CONTROLLED_STOP_TERMINAL_EVENT_BURST,
    )
}

pub(crate) struct ActiveMotion {
    #[cfg(not(feature = "mujoco-worker-shared"))]
    live: Option<live::LiveMotionState>,
    control: MotionControlLoop<ControlSimDevice>,
    control_lease: SessionLease,
    emitted_event_count: usize,
    retention_watermark: usize,
    events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
    next_action: NextAction,
    next_time_nanos: u64,
    next_state_version: u64,
    policy_deadline: Timestamp,
    settled: Option<MotionObservation>,
    snapshot: StateSnapshot<PlanarPose>,
    target: PlanarPose,
}

#[derive(Clone, Copy)]
pub(crate) struct ActiveMotionConfig {
    pub(crate) target: PlanarPose,
    pub(crate) max_duration_nanos: u64,
    pub(crate) invocation_id: InvocationId,
    pub(crate) execution_id: ExecutionId,
    pub(crate) session_id: SessionId,
    pub(crate) simulation_clock_id: ClockId,
    pub(crate) lease_heartbeat_at: Timestamp,
    pub(crate) lease_checked_at: Timestamp,
}

#[allow(clippy::large_enum_variant)] // Avoid control-cycle heap allocation for retained evidence.
pub(crate) enum MotionAdvance {
    Running(MotionEventDelta),
    Completed {
        delta: MotionEventDelta,
        outcome: MotionOutcome,
    },
    Terminated {
        delta: MotionEventDelta,
        outcome: MotionTerminalOutcome,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MotionInterruption {
    Cancellation(CancellationReason),
    RecordingDegraded,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MotionEventDelta {
    pub(crate) event_count: usize,
    pub(crate) events: [Option<ExecutionEvent>; MAX_EVENT_DELTA],
}

impl MotionEventDelta {
    pub(crate) fn first(&self) -> Option<ExecutionEvent> {
        self.events.first().copied().flatten()
    }

    pub(crate) fn last(&self) -> Option<ExecutionEvent> {
        self.events
            .get(self.event_count.checked_sub(1)?)
            .copied()
            .flatten()
    }

    pub(crate) fn retained(&self) -> &[Option<ExecutionEvent>] {
        &self.events[..self.event_count]
    }
}

pub(crate) struct MotionTerminalOutcome {
    pub event_count: usize,
    pub events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
    pub receipt: ExecutionTerminalReceipt,
}

/// Admission may settle before any device/controller is created.
#[allow(clippy::large_enum_variant)] // Keep startup bounded without another control-thread allocation.
pub(crate) enum MotionStart {
    Active(ActiveMotion),
    Terminated(MotionTerminalOutcome),
}

impl MotionStart {
    #[cfg(all(test, not(feature = "mujoco-worker-shared")))]
    fn require_active(self) -> Result<ActiveMotion, MotionError> {
        match self {
            Self::Active(active) => Ok(active),
            Self::Terminated(_) => Err(MotionError::Contract(
                "test fixture expected active admission",
            )),
        }
    }
}

impl MotionTerminalOutcome {
    pub(crate) fn admission_delta(&self) -> Result<MotionEventDelta, MotionError> {
        if self.event_count == 0 || self.event_count > MAX_EVENT_DELTA {
            return Err(MotionError::Contract(
                "admission terminal exceeds bounded evidence delta",
            ));
        }
        #[allow(clippy::large_stack_arrays)] // Same preallocated delta bound as active execution.
        let mut events = [None; MAX_EVENT_DELTA];
        events[..self.event_count].copy_from_slice(&self.events[..self.event_count]);
        Ok(MotionEventDelta {
            events,
            event_count: self.event_count,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NextAction {
    Move,
    Stop,
}

impl ActiveMotion {
    #[cfg(all(test, not(feature = "mujoco-worker-shared")))]
    pub(crate) fn start(
        config: ActiveMotionConfig,
        events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
    ) -> Result<Self, MotionError> {
        let prepared = crate::motion_support::prepare_device(config.simulation_clock_id)?;
        Self::start_with_event_capacity(config, events, DETERMINISTIC_EVENT_CAPACITY, prepared)?
            .require_active()
    }

    pub(crate) fn start_prepared(
        config: ActiveMotionConfig,
        events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
        prepared: crate::motion_support::PreparedDevice,
    ) -> Result<MotionStart, MotionError> {
        Self::start_with_event_capacity(config, events, DETERMINISTIC_EVENT_CAPACITY, prepared)
    }

    #[cfg(all(test, not(feature = "mujoco-worker-shared")))]
    pub(crate) fn start_with_test_event_capacity(
        config: ActiveMotionConfig,
        events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
        event_capacity: usize,
    ) -> Result<Self, MotionError> {
        let prepared = crate::motion_support::prepare_device(config.simulation_clock_id)?;
        Self::start_with_event_capacity(config, events, event_capacity, prepared)?.require_active()
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one admission constructor keeps the audited Skill-to-permit stage order visible"
    )]
    fn start_with_event_capacity(
        config: ActiveMotionConfig,
        mut events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
        event_capacity: usize,
        prepared: crate::motion_support::PreparedDevice,
    ) -> Result<MotionStart, MotionError> {
        let ActiveMotionConfig {
            target,
            max_duration_nanos,
            invocation_id,
            execution_id,
            session_id,
            simulation_clock_id,
            lease_heartbeat_at,
            lease_checked_at,
        } = config;
        if max_duration_nanos < 1_220_000_000 {
            return Err(MotionError::Contract(
                "invocation deadline is shorter than the deterministic execution",
            ));
        }
        if target.frame() != MAP {
            return Err(MotionError::Contract(
                "target frame is not the worker map frame",
            ));
        }
        let time = simulation_time(simulation_clock_id);
        let initial_pose =
            PlanarPose::new(MAP, 0.0, 0.0, 0.0).map_err(MotionError::stage("initial pose"))?;
        let initial_snapshot = StateSnapshot::with_ttl(
            initial_pose,
            StateVersion::new(1),
            SOURCE,
            time(0),
            Duration::from_secs(2),
        )
        .map_err(MotionError::stage("initial snapshot"))?;
        let mut capabilities = CapabilityRegistry::new(capacity(1)?);
        capabilities
            .register(worker_capability_descriptor())
            .map_err(MotionError::stage("capability registration"))?;
        let descriptor = worker_skill_descriptor()?;
        let capability_evidence = CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(5_000_000)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            time(2_000_000_000),
        )
        .map_err(MotionError::stage("capability evidence"))?;
        let availability = capabilities
            .evaluate(CAPABILITY, capability_evidence, time(15_000_000))
            .map_err(MotionError::stage("capability evaluation"))?;
        let context = SkillContext::new(
            invocation_id,
            execution_id,
            INTENT,
            SKILL,
            SkillRevision::new(1).map_err(MotionError::stage("skill revision"))?,
            PRINCIPAL,
            session_id,
            CAPABILITY,
            time(10_000_000),
            time(max_duration_nanos),
            availability,
        )
        .map_err(MotionError::stage("skill context"))?;
        let proposal = MoveToSkill::new(descriptor)
            .propose(&MotionSkillInvocation::move_to(target), context)
            .map_err(MotionError::stage("skill proposal"))?;
        let request = MotionSkillBridge::bridge(proposal, &capabilities, time(25_000_000))
            .map_err(MotionError::stage("skill bridge"))?;

        let mut runtime = orchestrator(event_capacity)?;
        let authority = AuthorityDecision::Allow {
            evaluation: AuthorityEvaluation::new(
                AUTHORITY,
                PRINCIPAL,
                CAPABILITY,
                DEVICE,
                time(50_000_000),
                time(3_000_000_000),
            )
            .map_err(MotionError::stage("authority"))?,
        };
        let validity = PermitValidity::new(
            time(125_000_000),
            time(3_000_000_000),
            PermitUseLimit::new(10).map_err(MotionError::stage("permit use limit"))?,
        )
        .map_err(MotionError::stage("permit validity"))?;
        let lease_valid_until = lease_heartbeat_at
            .checked_add(SESSION_HEARTBEAT_TTL)
            .map_err(MotionError::stage("session lease deadline"))?;
        let lease = SessionLease::new(session_id, lease_heartbeat_at, lease_valid_until)
            .map_err(MotionError::stage("session lease"))?;
        let resource_lease = crate::motion_support::acquire_actuator_lease(
            ACTUATOR_RESOURCE,
            execution_id,
            validity.issued_at(),
            validity.expires_at(),
        )
        .map_err(MotionError::stage("motion actuator resource admission"))?;
        let admission = runtime
            .begin_skill(
                request,
                authority,
                &initial_snapshot,
                MotionAdmissionConfig::new_with_lease_check(
                    time(100_000_000),
                    validity,
                    OrphanBehavior::ControlledStop,
                    lease,
                    lease_checked_at,
                )
                .with_resource_lease(resource_lease),
            )
            .map_err(MotionError::stage("trusted admission"))?;
        if let MotionStepOutcome::Terminated(receipt) = admission {
            let event_count = copy_events(&runtime, &mut events)?;
            return Ok(MotionStart::Terminated(MotionTerminalOutcome {
                event_count,
                events,
                receipt,
            }));
        }

        let device = ControlSimDevice::new(
            prepared,
            initial_pose,
            time(0),
            Duration::from_nanos(crate::motion_support::movement_step_nanos()),
        )?;
        let cadence = MotionSupervisorCadence::new(Duration::from_secs(2))
            .map_err(MotionError::stage("supervisor cadence"))?;
        let supervisor = MotionSupervisor::new(time(125_000_000), cadence)
            .map_err(MotionError::stage("supervisor"))?;
        let control = MotionControlLoop::new(runtime, supervisor, device)
            .map_err(MotionError::stage("control loop"))?;
        Ok(MotionStart::Active(Self {
            #[cfg(not(feature = "mujoco-worker-shared"))]
            live: None,
            control,
            control_lease: lease,
            emitted_event_count: 0,
            retention_watermark: retention_watermark(event_capacity),
            events,
            next_action: NextAction::Move,
            next_time_nanos: 150_000_000,
            next_state_version: 2,
            policy_deadline: time(max_duration_nanos),
            settled: None,
            snapshot: initial_snapshot,
            target,
        }))
    }

    pub(crate) fn take_pending_events(&mut self) -> Result<MotionEventDelta, MotionError> {
        crate::motion_support::copy_event_delta(
            self.control.orchestrator(),
            &mut self.emitted_event_count,
        )
    }

    pub(crate) fn heartbeat(
        &mut self,
        session_id: SessionId,
        received_at: Timestamp,
    ) -> Result<Option<MotionEventDelta>, MotionError> {
        // ACKs release only transport-window slots, never local history.
        // Do not extend a lease without room to record its renewal and Stop.
        if self.control.orchestrator().fallback_active()
            || self.control.orchestrator().event_count() >= self.retention_watermark
        {
            return Ok(None);
        }
        if received_at.domain() != self.control_lease.valid_until().domain()
            || received_at.as_nanos() >= self.control_lease.valid_until().as_nanos()
        {
            return Ok(None);
        }
        let valid_until = received_at
            .checked_add(SESSION_HEARTBEAT_TTL)
            .map_err(MotionError::stage("heartbeat deadline"))?;
        let renewed = self
            .control_lease
            .renewed(session_id, received_at, valid_until)
            .map_err(MotionError::stage("control-clock heartbeat"))?;
        let applied_at = Timestamp::from_nanos(self.policy_deadline.domain(), self.next_time_nanos);
        #[cfg(not(feature = "mujoco-worker-shared"))]
        let applied_at = self
            .live
            .as_ref()
            .map_or(applied_at, live::LiveMotionState::now);
        self.control
            .heartbeat_observed(session_id, received_at, valid_until, applied_at)
            .map_err(MotionError::stage("runtime heartbeat"))?;
        self.control_lease = renewed;
        self.take_pending_events().map(Some)
    }

    pub(crate) fn advance(
        mut self,
        interruption: Option<MotionInterruption>,
        watchdog_checked_at: Timestamp,
    ) -> Result<(MotionAdvance, Option<Self>), MotionError> {
        let time = simulation_time(self.policy_deadline.domain().id());
        let checked_at = time(self.next_time_nanos);
        let fallback_timing = MotionFallbackTiming::new(
            checked_at,
            time(checked_add(self.next_time_nanos, 1_000_000)?),
            time(checked_add(self.next_time_nanos, 2_000_000)?),
            time(checked_add(self.next_time_nanos, 3_000_000)?),
        )
        .map_err(MotionError::stage("fallback timing"))?;
        let tick = MotionSupervisorTick::new_with_watchdog_check(
            checked_at,
            watchdog_checked_at,
            FALLBACK_ACTION,
            fallback_timing,
            None,
        );
        // A delayed transport-pressure notification cannot replace an already
        // dispatched fallback or consume another reserved permit use.
        let interruption = interruption
            .filter(|cause| {
                !matches!(cause, MotionInterruption::RecordingDegraded)
                    || !self.control.orchestrator().fallback_active()
            })
            .or_else(|| {
                (self.control.phase() == MotionExecutionPhase::Active
                    && self.control.orchestrator().event_count() > self.retention_watermark)
                    .then_some(MotionInterruption::RecordingDegraded)
            });
        let operation = match interruption {
            Some(MotionInterruption::Cancellation(reason)) => MotionControlOperation::Cancel {
                reason,
                occurred_at: checked_at,
            },
            Some(MotionInterruption::RecordingDegraded) => {
                MotionControlOperation::RecordingDegraded {
                    detected_at: checked_at,
                }
            }
            None => self.normal_operation(time, checked_at)?,
        };
        let outcome = self
            .control
            .cycle(MotionControlCycle::new(tick, operation), &self.snapshot)
            .map_err(MotionError::stage("control cycle"))?;
        match outcome {
            MotionStepOutcome::Terminated(receipt) => {
                let delta = self.take_pending_events()?;
                let terminal = self.finish_terminal(receipt)?;
                Ok((
                    MotionAdvance::Terminated {
                        delta,
                        outcome: terminal,
                    },
                    None,
                ))
            }
            MotionStepOutcome::Advanced(status) => {
                self.apply_status(status)?;
                let delta = self.take_pending_events()?;
                if self.control.phase() == MotionExecutionPhase::Completed {
                    let completed = self.finish_success()?;
                    Ok((
                        MotionAdvance::Completed {
                            delta,
                            outcome: completed,
                        },
                        None,
                    ))
                } else {
                    Ok((MotionAdvance::Running(delta), Some(self)))
                }
            }
        }
    }

    fn normal_operation(
        &self,
        time: impl Fn(u64) -> Timestamp,
        checked_at: Timestamp,
    ) -> Result<MotionControlOperation, MotionError> {
        match self.control.phase() {
            MotionExecutionPhase::Active => {
                let (action_id, timing) = match self.next_action {
                    NextAction::Move => (
                        MOVE_ACTION,
                        MotionCycleTiming::new(
                            checked_at,
                            time(checked_add(self.next_time_nanos, 25_000_000)?),
                            time(checked_add(self.next_time_nanos, 40_000_000)?),
                            time(checked_add(self.next_time_nanos, 50_000_000)?),
                        ),
                    ),
                    NextAction::Stop => (
                        STOP_ACTION,
                        MotionCycleTiming::new(checked_at, checked_at, checked_at, checked_at),
                    ),
                };
                Ok(MotionControlOperation::Dispatch {
                    action_id,
                    policy_deadline: MotionPolicyDeadline::new(self.policy_deadline),
                    timing: timing.map_err(MotionError::stage("cycle timing"))?,
                })
            }
            MotionExecutionPhase::AwaitingObservation => Ok(MotionControlOperation::Observe {
                recorded_at: checked_at,
            }),
            MotionExecutionPhase::AwaitingVerification => Ok(MotionControlOperation::Verify {
                timing: MotionVerificationTiming::new(
                    checked_at,
                    time(checked_add(self.next_time_nanos, 10_000_000)?),
                )
                .map_err(MotionError::stage("verification timing"))?,
            }),
            _ => Err(MotionError::Contract(
                "active worker execution has no phase-matched operation",
            )),
        }
    }

    fn apply_status(&mut self, status: MotionControlCycleStatus) -> Result<(), MotionError> {
        let progress = match status {
            MotionControlCycleStatus::SupervisorHealthy { progress, .. }
            | MotionControlCycleStatus::FallbackRecovery { progress, .. } => Some(progress),
            MotionControlCycleStatus::SupervisorFallbackDispatched {
                acknowledgement, ..
            } => {
                self.next_time_nanos = checked_add(
                    acknowledgement.acknowledged_at().as_nanos(),
                    crate::motion_support::fallback_observation_delay_nanos(),
                )?;
                None
            }
        };
        match progress {
            Some(MotionControlProgress::ActionDispatched(acknowledgement)) => {
                match self.next_action {
                    NextAction::Move => {
                        self.next_time_nanos = checked_add(
                            acknowledgement.acknowledged_at().as_nanos(),
                            crate::motion_support::move_observation_delay_nanos(),
                        )?;
                    }
                    NextAction::Stop => {
                        self.next_time_nanos = checked_add(
                            acknowledgement.acknowledged_at().as_nanos(),
                            crate::motion_support::stop_observation_delay_nanos(),
                        )?;
                    }
                }
            }
            Some(MotionControlProgress::ObservationRecorded(observation)) => {
                let observation = match observation {
                    MotionObservationProgress::Continue(observation)
                    | MotionObservationProgress::ReadyToVerify(observation) => observation,
                };
                self.snapshot = StateSnapshot::with_ttl(
                    observation.pose(),
                    StateVersion::new(self.next_state_version),
                    SOURCE,
                    observation.observed_at(),
                    Duration::from_secs(1),
                )
                .map_err(MotionError::stage("observed snapshot"))?;
                self.next_state_version = self
                    .next_state_version
                    .checked_add(1)
                    .ok_or(MotionError::Contract("state version exhausted"))?;
                if observation.velocity().is_stationary() {
                    self.settled = Some(observation);
                    self.next_time_nanos = checked_add(self.next_time_nanos, 10_000_000)?;
                } else if observation.pose() == self.target {
                    self.next_action = NextAction::Stop;
                }
            }
            Some(MotionControlProgress::Cancellation(
                MotionCancellationStatus::FallbackDispatched(acknowledgement),
            )) => {
                self.next_time_nanos = checked_add(
                    acknowledgement.acknowledged_at().as_nanos(),
                    crate::motion_support::fallback_observation_delay_nanos(),
                )?;
            }
            Some(
                MotionControlProgress::Cancellation(
                    MotionCancellationStatus::ExistingStopAdopted { .. }
                    | MotionCancellationStatus::AlreadyStopping,
                )
                | MotionControlProgress::ExecutionVerified { .. },
            )
            | None => {}
        }
        Ok(())
    }

    fn finish_success(mut self) -> Result<MotionOutcome, MotionError> {
        let settled = self
            .settled
            .ok_or(MotionError::Contract("stationary observation is absent"))?;
        if !settled.velocity().is_stationary() {
            return Err(MotionError::Contract("final observation is moving"));
        }
        let (runtime, _, _) = self.control.into_parts();
        let receipt = runtime
            .completed_receipt()
            .cloned()
            .ok_or(MotionError::Contract("verified success receipt is absent"))?;
        if receipt.conclusion() != VerificationConclusion::Verified {
            return Err(MotionError::Contract("motion verification did not succeed"));
        }
        let event_count = copy_events(&runtime, &mut self.events)?;
        Ok(MotionOutcome {
            event_count,
            events: self.events,
            final_pose: settled.pose(),
            receipt,
        })
    }

    fn finish_terminal(
        mut self,
        receipt: ExecutionTerminalReceipt,
    ) -> Result<MotionTerminalOutcome, MotionError> {
        let (runtime, _, _) = self.control.into_parts();
        let event_count = copy_events(&runtime, &mut self.events)?;
        Ok(MotionTerminalOutcome {
            event_count,
            events: self.events,
            receipt,
        })
    }
}

#[cfg(all(test, not(feature = "mujoco-worker-shared")))]
pub(crate) fn execute(
    target: PlanarPose,
    max_duration_nanos: u64,
    invocation_id: InvocationId,
    execution_id: ExecutionId,
    session_id: SessionId,
    clock_id: ClockId,
    events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
) -> Result<MotionOutcome, MotionError> {
    let lease_at = simulation_time(clock_id)(25_000_000);
    let mut active = ActiveMotion::start(
        ActiveMotionConfig {
            target,
            max_duration_nanos,
            invocation_id,
            execution_id,
            session_id,
            simulation_clock_id: clock_id,
            lease_heartbeat_at: lease_at,
            lease_checked_at: lease_at,
        },
        events,
    )?;
    loop {
        let (progress, next) = active.advance(None, simulation_time(clock_id)(150_000_000))?;
        match progress {
            MotionAdvance::Running(_) => {
                active = next.ok_or(MotionError::Contract("active motion state is absent"))?;
            }
            MotionAdvance::Completed { outcome, .. } => return Ok(outcome),
            MotionAdvance::Terminated { .. } => {
                return Err(MotionError::Contract(
                    "deterministic success execution terminated",
                ));
            }
        }
    }
}

pub(crate) use crate::motion_support::MotionError;
use crate::motion_support::{
    ControlSimDevice, capacity, checked_add, copy_events, orchestrator, simulation_time,
};

#[cfg(all(test, not(feature = "mujoco-worker-shared")))]
#[path = "motion_tests.rs"]
mod tests;

#[cfg(not(feature = "mujoco-worker-shared"))]
#[path = "live_motion.rs"]
mod live;
