//! Host-clock composition inside the existing motion application boundary.

use super::{
    ACTUATOR_RESOURCE, AUTHORITY, ActiveMotion, ActiveMotionConfig, AuthorityDecision,
    AuthorityEvaluation, CAPABILITY, CancellationReason, CapabilityEvidence, CapabilityRegistry,
    ClockId, ConfigurationRevision, ControlSimDevice, DEVICE, Duration, EVENT_CAPACITY,
    ExecutionEvent, FALLBACK_ACTION, Health, HealthStatus, INTENT, LifecycleState, MAX_EVENT_DELTA,
    MOVE_ACTION, MotionAdmissionConfig, MotionAdvance, MotionControlCycle, MotionControlLoop,
    MotionControlOperation, MotionError, MotionExecutionPhase, MotionFallbackTiming,
    MotionInterruption, MotionPolicyDeadline, MotionSkillBridge, MotionSkillInvocation,
    MotionStart, MotionStepOutcome, MotionSupervisor, MotionSupervisorCadence,
    MotionSupervisorTick, MotionTerminalOutcome, MotionVerificationTiming, MoveToSkill, NextAction,
    OperatingMode, OrphanBehavior, PRINCIPAL, PermitUseLimit, PermitValidity,
    SESSION_HEARTBEAT_TTL, SKILL, SOURCE, SessionLease, Skill, SkillContext, SkillRevision,
    StateSnapshot, StateVersion, Timestamp, capacity, copy_events, orchestrator,
    worker_capability_descriptor, worker_skill_descriptor,
};
use crate::app::InferenceClient;
use kinetra_core::{InferenceId, ModelDescriptor, MotionModelInput, MotionModelReceipt};
use kinetra_platform::process::ExchangeError;
use std::time::Instant;

const MODEL_INTERVAL: Duration = Duration::from_millis(200);
const MODEL_BUDGET: Duration = Duration::from_millis(50);
const RETENTION_RESERVE: usize = MAX_EVENT_DELTA + 13;

pub(super) struct LiveMotionState {
    origin: Instant,
    clock: ClockId,
    descriptor: ModelDescriptor,
    pending: Option<MotionModelInput>,
    in_flight: Option<InferenceId>,
    next_inference: u128,
    next_request_at: Timestamp,
    shutdown: bool,
}

impl LiveMotionState {
    pub(super) fn now(&self) -> Timestamp {
        crate::app::control_timestamp(self.origin, self.clock)
    }

    fn poll(&mut self, client: &mut InferenceClient) -> Option<MotionModelReceipt> {
        match client.try_take_response() {
            Ok(Some((input, result))) => {
                if self.in_flight.take() != Some(input.inference_id()) {
                    self.shutdown = true;
                    return None;
                }
                match result {
                    Ok(receipt) if self.pending == Some(input) => Some(receipt),
                    Ok(_) => None, // Retire, never reuse, a locally abandoned flight.
                    Err(_) => {
                        self.shutdown = true;
                        None
                    }
                }
            }
            Ok(None) => None,
            Err(_) => {
                self.shutdown = true;
                None
            }
        }
    }
}

impl ActiveMotion {
    #[allow(clippy::too_many_arguments)]
    #[expect(
        clippy::too_many_lines,
        reason = "host admission preserves the visible trusted Skill-to-permit order"
    )]
    pub(crate) fn start_live_prepared(
        config: ActiveMotionConfig,
        mut events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
        prepared: crate::motion_support::PreparedDevice,
        origin: Instant,
        descriptor: &ModelDescriptor,
        client: &mut InferenceClient,
    ) -> Result<MotionStart, MotionError> {
        let clock = config.lease_checked_at.domain().id();
        let now = || crate::app::control_timestamp(origin, clock);
        let initial = prepared.live_observation()?;
        let snapshot = StateSnapshot::with_ttl(
            initial.pose(),
            StateVersion::new(1),
            SOURCE,
            initial.observed_at(),
            Duration::from_secs(2),
        )
        .map_err(MotionError::stage("host state"))?;
        let deadline = config
            .lease_heartbeat_at
            .checked_add(Duration::from_nanos(config.max_duration_nanos))
            .map_err(MotionError::stage("host invocation deadline"))?;
        let expires = deadline
            .checked_add(Duration::from_secs(1))
            .map_err(MotionError::stage("stop reserve deadline"))?;
        let mut capabilities = CapabilityRegistry::new(capacity(1)?);
        capabilities
            .register(worker_capability_descriptor())
            .map_err(MotionError::stage("capability registration"))?;
        let evidence = CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, initial.observed_at()),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            expires,
        )
        .map_err(MotionError::stage("host capability evidence"))?;
        let availability = capabilities
            .evaluate(CAPABILITY, evidence, now())
            .map_err(MotionError::stage("host capability evaluation"))?;
        let context = SkillContext::new(
            config.invocation_id,
            config.execution_id,
            INTENT,
            SKILL,
            SkillRevision::new(1).map_err(MotionError::stage("skill revision"))?,
            PRINCIPAL,
            config.session_id,
            CAPABILITY,
            config.lease_heartbeat_at,
            deadline,
            availability,
        )
        .map_err(MotionError::stage("host skill context"))?;
        let proposal = MoveToSkill::new(worker_skill_descriptor()?)
            .propose(&MotionSkillInvocation::move_to(config.target), context)
            .map_err(MotionError::stage("host skill proposal"))?;
        let request = MotionSkillBridge::bridge(proposal, &capabilities, now())
            .map_err(MotionError::stage("host skill bridge"))?;
        let authority = AuthorityDecision::Allow {
            evaluation: AuthorityEvaluation::new(
                AUTHORITY,
                PRINCIPAL,
                CAPABILITY,
                DEVICE,
                now(),
                expires,
            )
            .map_err(MotionError::stage("host authority"))?,
        };
        let evaluated_at = now();
        let validity = PermitValidity::new(
            now(),
            expires,
            PermitUseLimit::new(64).map_err(MotionError::stage("host permit uses"))?,
        )
        .map_err(MotionError::stage("host permit validity"))?;
        let lease = SessionLease::new(
            config.session_id,
            config.lease_heartbeat_at,
            config
                .lease_heartbeat_at
                .checked_add(SESSION_HEARTBEAT_TTL)
                .map_err(MotionError::stage("host lease expiry"))?,
        )
        .map_err(MotionError::stage("host session lease"))?;
        let resource = crate::motion_support::acquire_actuator_lease(
            ACTUATOR_RESOURCE,
            config.execution_id,
            validity.issued_at(),
            validity.expires_at(),
        )
        .map_err(MotionError::stage("host actuator lease"))?;
        let mut runtime = orchestrator(EVENT_CAPACITY)?;
        let admission = runtime
            .begin_skill(
                request,
                authority,
                &snapshot,
                MotionAdmissionConfig::new_with_lease_check(
                    evaluated_at,
                    validity,
                    OrphanBehavior::ControlledStop,
                    lease,
                    now(),
                )
                .with_resource_lease(resource),
            )
            .map_err(MotionError::stage("host admission"))?;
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
            initial.pose(),
            initial.observed_at(),
            Duration::from_millis(1),
        )?;
        let supervisor = MotionSupervisor::new(
            now(),
            MotionSupervisorCadence::new(Duration::from_millis(200))
                .map_err(MotionError::stage("host cadence"))?,
        )
        .map_err(MotionError::stage("host supervisor"))?;
        let control = MotionControlLoop::new(runtime, supervisor, device)
            .map_err(MotionError::stage("host control owner"))?;
        let mut active = Self {
            control,
            control_lease: lease,
            emitted_event_count: 0,
            retention_watermark: super::retention_watermark(EVENT_CAPACITY),
            events,
            next_action: NextAction::Move,
            next_time_nanos: 0,
            next_state_version: 2,
            policy_deadline: deadline,
            settled: None,
            snapshot,
            target: config.target,
            live: Some(LiveMotionState {
                origin,
                clock,
                descriptor: *descriptor,
                pending: None,
                in_flight: None,
                next_inference: 1,
                next_request_at: now(),
                shutdown: false,
            }),
        };
        active.request_live_model(client)?;
        Ok(MotionStart::Active(active))
    }

    pub(crate) fn is_live(&self) -> bool {
        self.live.is_some()
    }

    pub(crate) fn live_stopping(&self) -> bool {
        self.is_live() && self.control.orchestrator().fallback_active()
    }

    fn request_live_model(&mut self, client: &mut InferenceClient) -> Result<(), MotionError> {
        let live = self
            .live
            .as_mut()
            .ok_or(MotionError::Contract("host motion state missing"))?;
        let at = live.now();
        if live.shutdown
            || live.in_flight.is_some()
            || live.pending.is_some()
            || at.as_nanos() < live.next_request_at.as_nanos()
            || at.as_nanos() >= self.policy_deadline.as_nanos()
            || self.control.orchestrator().event_count() + RETENTION_RESERVE >= EVENT_CAPACITY
        {
            return Ok(());
        }
        let deadline = at
            .checked_add(MODEL_BUDGET)
            .map_err(MotionError::stage("model request deadline"))?;
        let deadline = if deadline.as_nanos() < self.policy_deadline.as_nanos() {
            deadline
        } else {
            self.policy_deadline
        };
        let id = InferenceId::from_u128(live.next_inference);
        live.next_inference = live
            .next_inference
            .checked_add(1)
            .ok_or(MotionError::Contract("inference identity exhausted"))?;
        let input = self
            .control
            .request_model_inference(id, &live.descriptor, &self.snapshot, at, deadline, None)
            .map_err(MotionError::stage("host model request"))?;
        live.pending = Some(input);
        live.next_request_at = at
            .checked_add(MODEL_INTERVAL)
            .map_err(MotionError::stage("model cadence"))?;
        match client.try_submit(&input) {
            Ok(()) => live.in_flight = Some(id),
            Err(ExchangeError::Busy | ExchangeError::Disconnected | ExchangeError::NoRequest) => {
                live.shutdown = true;
            }
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one bounded phase operation and its terminal handoff remain visible together"
    )]
    pub(crate) fn advance_live(
        mut self,
        interruption: Option<MotionInterruption>,
        client: &mut InferenceClient,
    ) -> Result<(MotionAdvance, Option<Self>), MotionError> {
        let live = self
            .live
            .as_mut()
            .ok_or(MotionError::Contract("host motion state missing"))?;
        let candidate = live.poll(client);
        let origin = live.origin;
        let clock = live.clock;
        let now = || crate::app::control_timestamp(origin, clock);
        let at = now();
        let stopping = self.control.orchestrator().fallback_active();
        // Preserve the original Stop and its measured settlement when the
        // transport's bounded-window pressure arrives after local fallback.
        let interruption = interruption
            .filter(|cause| !matches!(cause, MotionInterruption::RecordingDegraded) || !stopping)
            .or_else(|| {
                if stopping {
                    None
                } else if live.shutdown {
                    Some(MotionInterruption::Cancellation(
                        CancellationReason::Shutdown,
                    ))
                } else if self.control.orchestrator().event_count() + RETENTION_RESERVE
                    >= EVENT_CAPACITY
                {
                    Some(MotionInterruption::RecordingDegraded)
                } else {
                    None
                }
            });
        let tick = MotionSupervisorTick::new(
            at,
            FALLBACK_ACTION,
            MotionFallbackTiming::new(at, at, at, at)
                .map_err(MotionError::stage("host stop entry"))?,
            None,
        );
        let outcome = if let Some(interruption) = interruption {
            let operation = match interruption {
                MotionInterruption::Cancellation(reason) => MotionControlOperation::Cancel {
                    reason,
                    occurred_at: at,
                },
                MotionInterruption::RecordingDegraded => {
                    MotionControlOperation::RecordingDegraded { detected_at: at }
                }
            };
            live.pending = None;
            self.control
                .cycle(MotionControlCycle::new(tick, operation), &self.snapshot)
        } else {
            match self.control.phase() {
                MotionExecutionPhase::Active => {
                    if live.pending.take().is_some() {
                        match candidate {
                            Some(receipt) => self.control.cycle_with_observed_model_result(
                                tick,
                                MOVE_ACTION,
                                MotionPolicyDeadline::new(self.policy_deadline),
                                &live.descriptor,
                                &receipt,
                                &self.snapshot,
                                now,
                            ),
                            None => self.control.cycle_observed_without_model_result(
                                tick,
                                MOVE_ACTION,
                                MotionPolicyDeadline::new(self.policy_deadline),
                                &live.descriptor,
                                &self.snapshot,
                                now,
                            ),
                        }
                    } else {
                        self.control.cycle_with_observed_dispatch(
                            tick,
                            MOVE_ACTION,
                            MotionPolicyDeadline::new(self.policy_deadline),
                            &self.snapshot,
                            now,
                        )
                    }
                }
                MotionExecutionPhase::AwaitingObservation => self
                    .control
                    .cycle_with_observed_observation(tick, &self.snapshot, now),
                MotionExecutionPhase::AwaitingVerification => self.control.cycle(
                    MotionControlCycle::new(
                        tick,
                        MotionControlOperation::Verify {
                            timing: MotionVerificationTiming::new(at, at)
                                .map_err(MotionError::stage("host verification entry"))?,
                        },
                    ),
                    &self.snapshot,
                ),
                _ => {
                    return Err(MotionError::Contract(
                        "host execution has no phase-matched operation",
                    ));
                }
            }
        }
        .map_err(MotionError::stage("host control cycle"))?;
        match outcome {
            MotionStepOutcome::Terminated(receipt) => {
                let delta = self.take_pending_events()?;
                Ok((
                    MotionAdvance::Terminated {
                        delta,
                        outcome: self.finish_terminal(receipt)?,
                    },
                    None,
                ))
            }
            MotionStepOutcome::Advanced(status) => {
                self.apply_status(status)?;
                if self.control.phase() == MotionExecutionPhase::Active {
                    self.request_live_model(client)?;
                }
                let delta = self.take_pending_events()?;
                if self.control.phase() == MotionExecutionPhase::Completed {
                    Ok((
                        MotionAdvance::Completed {
                            delta,
                            outcome: self.finish_success()?,
                        },
                        None,
                    ))
                } else {
                    Ok((MotionAdvance::Running(delta), Some(self)))
                }
            }
        }
    }
}
