//! Deterministic gripper actuator owner for the portable worker.
//!
//! The worker keeps the gripper device, permit, policy, and verifier in one
//! control owner.  Callers exchange only typed invocation data and retained
//! evidence; no device handle crosses this module boundary.

use std::{error::Error, fmt, time::Duration};

use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationReason,
    CancellationSupport, CapabilityDescriptor, CapabilityEvidence, CapabilityId,
    ConfigurationRevision, DeviceId, EpisodeId, EventId, ExecutionEvent, ExecutionId, GripperForce,
    GripperIntent, GripperObservation, GripperVelocity, GripperWidth, Health, HealthStatus,
    IntentId, InvocationId, LifecycleState, OperatingMode, OrphanBehavior, PermitUseLimit,
    PermitValidity, PrincipalId, ResourceId, SessionId, Skill, SkillContext, SkillDescriptor,
    SkillId, SkillRequirementLimit, SkillRevision, StateSnapshot, StateSourceId, StateVersion,
    Timestamp, VerificationEvidence,
};
use kinetra_protocol::{
    GripperBoundStatus, GripperInvocationRequest, GripperMismatchEvidence, VerifiedGripperEvidence,
    VerifiedGripperReceipt,
};
use kinetra_runtime::{
    CapabilityRegistry, EventBufferCapacity, GripperAdmissionConfig, GripperCancellationRequest,
    GripperDispatchTiming, GripperExecutionError, GripperExecutionOrchestrator,
    GripperFallbackTiming, GripperSafetyRuntime, GripperSkill, GripperSkillBridge,
    GripperSkillInvocation, GripperStepOutcome, GripperVerificationConfig,
    GripperVerificationTiming, GripperVerifier, SessionLease,
};
use kinetra_sim::{SimGripper, SimGripperError};

use crate::motion_support::simulation_time;

pub(crate) const DEVICE: DeviceId = DeviceId::from_u128(12);
pub(crate) const CAPABILITY: CapabilityId = CapabilityId::from_u128(13);
pub(crate) const SKILL: SkillId = SkillId::from_u128(14);
const INTENT: IntentId = IntentId::from_u128(15);
const PRINCIPAL: PrincipalId = PrincipalId::from_u128(4);
const AUTHORITY: AuthorityId = AuthorityId::from_u128(16);
pub(crate) const POLICY: kinetra_core::PolicyId = kinetra_core::PolicyId::from_u128(17);
pub(crate) const SOURCE: StateSourceId = StateSourceId::from_u128(18);
pub(crate) const EPISODE: EpisodeId = EpisodeId::from_u128(19);
const ACTION: ActionId = ActionId::from_u128(20);
const FALLBACK_ACTION: ActionId = ActionId::from_u128(21);
const ACTUATOR_RESOURCE: ResourceId = ResourceId::from_u128(31);
pub(crate) const EVENT_CAPACITY: usize = 64;
pub(crate) const MAX_EVENT_DELTA: usize = 13;
const SESSION_HEARTBEAT_TTL: Duration = Duration::from_secs(2);
const INITIAL_WIDTH_MILLIMETRES: f64 = 40.0;
const MAX_WIDTH_MILLIMETRES: f64 = 80.0;
const MAX_FORCE_NEWTONS: f64 = 10.0;
const MAX_VELOCITY_MILLIMETRES_PER_SECOND: f64 = 50.0;

/// Returns the gripper capability exposed by the portable worker.
pub(crate) fn capability_descriptor() -> CapabilityDescriptor {
    CapabilityDescriptor::new(
        CAPABILITY,
        DEVICE,
        LifecycleState::Running,
        OperatingMode::Autonomous,
        true,
    )
}

/// Returns the typed gripper Skill exposed by the portable worker.
pub(crate) fn skill_descriptor() -> Result<SkillDescriptor, GripperError> {
    SkillDescriptor::new(
        SKILL,
        SkillRevision::new(1).map_err(|_| GripperError::Contract("skill revision"))?,
        &[CAPABILITY],
        SkillRequirementLimit::new(1).map_err(|_| GripperError::Contract("skill limit"))?,
        CancellationSupport::Supported,
    )
    .map_err(|_| GripperError::Contract("skill descriptor"))
}

/// Configuration supplied by the single actuator-owning control loop.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ActiveGripperConfig {
    pub(crate) invocation: GripperInvocationRequest,
    pub(crate) invocation_id: InvocationId,
    pub(crate) execution_id: ExecutionId,
    pub(crate) session_id: SessionId,
    pub(crate) simulation_clock_id: kinetra_core::ClockId,
    pub(crate) lease_heartbeat_at: Timestamp,
    pub(crate) lease_checked_at: Timestamp,
}

/// A bounded evidence delta emitted by the gripper owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GripperEventDelta {
    pub(crate) event_count: usize,
    pub(crate) events: [Option<ExecutionEvent>; MAX_EVENT_DELTA],
}

impl GripperEventDelta {
    pub(crate) fn first(self) -> Option<ExecutionEvent> {
        self.events.first().copied().flatten()
    }

    pub(crate) fn last(self) -> Option<ExecutionEvent> {
        self.events
            .get(self.event_count.checked_sub(1)?)
            .copied()
            .flatten()
    }
}

/// Terminal result retained by a gripper execution.
pub(crate) struct GripperOutcome {
    pub(crate) event_count: usize,
    pub(crate) events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
    pub(crate) receipt: VerifiedGripperReceipt,
}

/// Non-success result retained by a gripper execution.
pub(crate) struct GripperTerminalOutcome {
    pub(crate) event_count: usize,
    pub(crate) events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
    pub(crate) receipt: kinetra_core::ExecutionTerminalReceipt,
}

/// One bounded control-cycle result.
#[allow(clippy::large_enum_variant)]
pub(crate) enum GripperAdvance {
    Running(GripperEventDelta),
    Completed {
        delta: GripperEventDelta,
        outcome: GripperOutcome,
    },
    Terminated {
        delta: GripperEventDelta,
        outcome: GripperTerminalOutcome,
    },
}

/// Gripper state owned by the worker control thread.
pub(crate) struct ActiveGripper {
    device: SimGripper,
    emitted_event_count: usize,
    event_storage: Option<Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>>,
    next_time_nanos: u64,
    execution_deadline_nanos: u64,
    needs_deadline_stop: bool,
    runtime: GripperExecutionOrchestrator,
    session_lease: SessionLease,
    snapshot: StateSnapshot<GripperObservation>,
}

impl ActiveGripper {
    /// Creates and admits one typed gripper invocation.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn start(
        config: ActiveGripperConfig,
        events: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
    ) -> Result<Self, GripperError> {
        let ActiveGripperConfig {
            invocation,
            invocation_id,
            execution_id,
            session_id,
            simulation_clock_id,
            lease_heartbeat_at,
            lease_checked_at,
        } = config;
        if !(100_000_000..=5_000_000_000).contains(&invocation.max_duration_nanos()) {
            return Err(GripperError::Contract("gripper invocation duration"));
        }
        let time = simulation_time(simulation_clock_id);
        let width =
            GripperWidth::new(INITIAL_WIDTH_MILLIMETRES).map_err(GripperError::ContractValue)?;
        let zero_force = GripperForce::new(0.0).map_err(GripperError::ContractValue)?;
        let zero_velocity = GripperVelocity::new(0.0).map_err(GripperError::ContractValue)?;
        let initial_observation =
            GripperObservation::new(DEVICE, time(0), width, zero_force, zero_velocity, false);
        let snapshot = StateSnapshot::with_ttl(
            initial_observation,
            StateVersion::new(1),
            SOURCE,
            time(0),
            Duration::from_secs(2),
        )
        .map_err(|_| GripperError::Contract("initial gripper snapshot"))?;
        let mut capabilities = CapabilityRegistry::new(
            kinetra_runtime::RegistryCapacity::new(1)
                .map_err(|_| GripperError::Contract("gripper registry capacity"))?,
        );
        capabilities
            .register(capability_descriptor())
            .map_err(|_| GripperError::Contract("gripper capability registration"))?;
        let descriptor = skill_descriptor()?;
        let capability_evidence = CapabilityEvidence::new(
            Health::new(HealthStatus::Healthy, time(500_000)),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            Some(ConfigurationRevision::new(1)),
            time(2_000_000_000),
        )
        .map_err(|_| GripperError::Contract("gripper capability evidence"))?;
        let availability = capabilities
            .evaluate(CAPABILITY, capability_evidence, time(1_500_000))
            .map_err(|_| GripperError::Contract("gripper capability evaluation"))?;
        let context = SkillContext::new(
            invocation_id,
            execution_id,
            INTENT,
            SKILL,
            SkillRevision::new(1).map_err(|_| GripperError::Contract("skill revision"))?,
            PRINCIPAL,
            session_id,
            CAPABILITY,
            time(1_000_000),
            time(invocation.max_duration_nanos()),
            availability,
        )
        .map_err(|_| GripperError::Contract("gripper skill context"))?;
        let skill_invocation = to_skill_invocation(invocation.intent());
        let proposal = GripperSkill::new(descriptor)
            .propose(&skill_invocation, context)
            .map_err(|_| GripperError::Contract("gripper skill proposal"))?;
        let request = GripperSkillBridge::bridge(proposal, &capabilities, time(2_500_000))
            .map_err(|_| GripperError::Contract("gripper skill bridge"))?;
        let safety = GripperSafetyRuntime::new(
            kinetra_core::SafetyRuleId::from_u128(22),
            kinetra_core::SafetyRuleId::from_u128(23),
            MAX_WIDTH_MILLIMETRES,
            MAX_FORCE_NEWTONS,
            MAX_VELOCITY_MILLIMETRES_PER_SECOND,
            2.0,
        )
        .map_err(|_| GripperError::Contract("gripper safety"))?;
        let verification = GripperVerificationConfig::new(0.01, 0.01, 0.01)
            .map_err(|_| GripperError::Contract("gripper verification"))?;
        let mut runtime = GripperExecutionOrchestrator::new(
            EPISODE,
            EventBufferCapacity::new(EVENT_CAPACITY)
                .map_err(|_| GripperError::Contract("gripper event capacity"))?,
            EventId::from_u128(1),
            POLICY,
            safety,
            GripperVerifier::new(verification),
        );
        let authority = AuthorityDecision::Allow {
            evaluation: AuthorityEvaluation::new(
                AUTHORITY,
                PRINCIPAL,
                CAPABILITY,
                DEVICE,
                time(5_000_000),
                time(invocation.max_duration_nanos() + 100_000_000),
            )
            .map_err(|_| GripperError::Contract("gripper authority"))?,
        };
        let permit_validity = PermitValidity::new(
            time(12_500_000),
            time(invocation.max_duration_nanos() + 100_000_000),
            PermitUseLimit::new(10).map_err(|_| GripperError::Contract("gripper permit limit"))?,
        )
        .map_err(|_| GripperError::Contract("gripper permit validity"))?;
        let lease_valid_until = lease_heartbeat_at
            .checked_add(SESSION_HEARTBEAT_TTL)
            .map_err(|_| GripperError::Contract("gripper lease deadline"))?;
        let session_lease = SessionLease::new(session_id, lease_heartbeat_at, lease_valid_until)
            .map_err(|_| GripperError::Contract("gripper session lease"))?;
        if session_lease
            .is_expired_at(lease_checked_at)
            .map_err(|_| GripperError::Contract("gripper lease check"))?
        {
            return Err(GripperError::Contract("gripper session lease expired"));
        }
        let resource_lease = crate::motion_support::acquire_actuator_lease(
            ACTUATOR_RESOURCE,
            execution_id,
            permit_validity.issued_at(),
            permit_validity.expires_at(),
        )
        .map_err(|_| GripperError::Contract("gripper actuator resource admission"))?;
        match runtime
            .begin_skill(
                request,
                authority,
                &snapshot,
                GripperAdmissionConfig::new(
                    time(10_000_000),
                    permit_validity,
                    OrphanBehavior::ControlledStop,
                )
                .with_session_lease(session_lease)
                .with_resource_lease(resource_lease),
            )
            .map_err(GripperError::Runtime)?
        {
            GripperStepOutcome::Advanced(()) => {}
            GripperStepOutcome::Terminated(_) => {
                return Err(GripperError::Contract("gripper admission terminated"));
            }
        }
        let device = SimGripper::new(
            DEVICE,
            width,
            GripperWidth::new(MAX_WIDTH_MILLIMETRES).map_err(GripperError::ContractValue)?,
            GripperForce::new(MAX_FORCE_NEWTONS).map_err(GripperError::ContractValue)?,
            time(0),
        )
        .map_err(GripperError::Simulator)?;
        Ok(Self {
            device,
            emitted_event_count: 0,
            event_storage: Some(events),
            next_time_nanos: 15_000_000,
            execution_deadline_nanos: invocation.max_duration_nanos(),
            needs_deadline_stop: false,
            runtime,
            session_lease,
            snapshot,
        })
    }

    pub(crate) fn take_pending_events(&mut self) -> Result<GripperEventDelta, GripperError> {
        let total = self.runtime.events().len();
        let count = total
            .checked_sub(self.emitted_event_count)
            .ok_or(GripperError::Contract("gripper event count regressed"))?;
        if count == 0 || count > MAX_EVENT_DELTA {
            return Err(GripperError::Contract("gripper event delta capacity"));
        }
        #[allow(
            clippy::large_stack_arrays,
            reason = "fixed evidence batch avoids allocation in the control path"
        )]
        let mut delta = [None; MAX_EVENT_DELTA];
        for (slot, event) in delta
            .iter_mut()
            .zip(self.runtime.events().skip(self.emitted_event_count))
        {
            *slot = Some(*event);
        }
        self.emitted_event_count = total;
        Ok(GripperEventDelta {
            event_count: count,
            events: delta,
        })
    }

    pub(crate) fn heartbeat(
        &mut self,
        session_id: SessionId,
        received_at: Timestamp,
    ) -> Result<GripperEventDelta, GripperError> {
        if received_at.domain() != self.session_lease.valid_until().domain()
            || received_at.as_nanos() >= self.session_lease.valid_until().as_nanos()
        {
            return Err(GripperError::Contract("gripper heartbeat outside lease"));
        }
        let valid_until = received_at
            .checked_add(SESSION_HEARTBEAT_TTL)
            .map_err(|_| GripperError::Contract("gripper heartbeat deadline"))?;
        self.runtime
            .heartbeat_observed(
                session_id,
                received_at,
                valid_until,
                simulation_time(self.snapshot.state().observed_at().domain().id())(
                    self.next_time_nanos,
                ),
            )
            .map_err(GripperError::Runtime)?;
        self.session_lease = SessionLease::new(session_id, received_at, valid_until)
            .map_err(|_| GripperError::Contract("gripper heartbeat lease"))?;
        self.take_pending_events()
    }

    pub(crate) fn advance(
        &mut self,
        cancellation: Option<CancellationReason>,
    ) -> Result<GripperAdvance, GripperError> {
        let time = simulation_time(self.snapshot.state().observed_at().domain().id());
        let started = time(self.next_time_nanos);
        let command = time(
            self.next_time_nanos
                .checked_add(1_000_000)
                .ok_or(GripperError::Contract("gripper time exhausted"))?,
        );
        let permit = time(
            self.next_time_nanos
                .checked_add(2_000_000)
                .ok_or(GripperError::Contract("gripper time exhausted"))?,
        );
        let dispatched = time(
            self.next_time_nanos
                .checked_add(3_000_000)
                .ok_or(GripperError::Contract("gripper time exhausted"))?,
        );
        self.next_time_nanos = self
            .next_time_nanos
            .checked_add(10_000_000)
            .ok_or(GripperError::Contract("gripper time exhausted"))?;
        if let Some(reason) = cancellation {
            let outcome = self
                .runtime
                .cancel(
                    GripperCancellationRequest::new(
                        reason,
                        started,
                        FALLBACK_ACTION,
                        GripperFallbackTiming::new(started, command, permit, dispatched)
                            .map_err(GripperError::RuntimeTiming)?,
                    ),
                    &self.snapshot,
                    &mut self.device,
                )
                .map_err(GripperError::Runtime)?;
            return self.finish_step(&outcome);
        }
        match self.runtime.phase() {
            kinetra_runtime::GripperExecutionPhase::Active => {
                let outcome = self
                    .runtime
                    .dispatch(
                        ACTION,
                        &self.snapshot,
                        GripperDispatchTiming::new(started, command, permit, dispatched)
                            .map_err(GripperError::RuntimeTiming)?,
                        &mut self.device,
                    )
                    .map_err(GripperError::Runtime)?;
                self.next_time_nanos = self.execution_deadline_nanos - 20_000_000;
                self.finish_step(&outcome)
            }
            kinetra_runtime::GripperExecutionPhase::AwaitingObservation => {
                self.device
                    .advance_to(started)
                    .map_err(GripperError::Simulator)?;
                let outcome = self
                    .runtime
                    .observe(&self.device, started)
                    .map_err(GripperError::Runtime)?;
                if let GripperStepOutcome::Advanced(observation) = &outcome {
                    self.needs_deadline_stop =
                        observation.velocity().millimetres_per_second() != 0.0;
                    if self.needs_deadline_stop {
                        self.next_time_nanos = self.execution_deadline_nanos;
                    }
                }
                self.finish_step(&outcome)
            }
            kinetra_runtime::GripperExecutionPhase::AwaitingVerification => {
                if self.needs_deadline_stop {
                    let outcome = self
                        .runtime
                        .expire_observed_execution(
                            time(self.execution_deadline_nanos),
                            started,
                            FALLBACK_ACTION,
                            &self.snapshot,
                            GripperFallbackTiming::new(started, command, permit, dispatched)
                                .map_err(GripperError::RuntimeTiming)?,
                            &mut self.device,
                        )
                        .map_err(GripperError::Runtime)?;
                    self.needs_deadline_stop = false;
                    return self.finish_step(&outcome);
                }
                let outcome = self
                    .runtime
                    .verify(
                        GripperVerificationTiming::new(command, dispatched)
                            .map_err(GripperError::RuntimeTiming)?,
                    )
                    .map_err(GripperError::Runtime)?;
                self.finish_step(&outcome)
            }
            _ => Err(GripperError::Contract("gripper phase cannot advance")),
        }
    }

    fn finish_step<T>(
        &mut self,
        outcome: &GripperStepOutcome<T>,
    ) -> Result<GripperAdvance, GripperError> {
        let delta = self.take_pending_events()?;
        match outcome {
            GripperStepOutcome::Advanced(_) => {
                if self.runtime.phase() == kinetra_runtime::GripperExecutionPhase::Completed {
                    let receipt = self
                        .runtime
                        .completed_receipt()
                        .ok_or(GripperError::Contract("missing gripper receipt"))?;
                    let receipt = retained_receipt(receipt)?;
                    return Ok(GripperAdvance::Completed {
                        delta,
                        outcome: GripperOutcome {
                            event_count: self.runtime.events().len(),
                            events: copy_all_events(
                                &self.runtime,
                                self.event_storage.take().ok_or(GripperError::Contract(
                                    "gripper event storage already transferred",
                                ))?,
                            )?,
                            receipt,
                        },
                    });
                }
                Ok(GripperAdvance::Running(delta))
            }
            GripperStepOutcome::Terminated(receipt) => Ok(GripperAdvance::Terminated {
                delta,
                outcome: GripperTerminalOutcome {
                    event_count: self.runtime.events().len(),
                    events: copy_all_events(
                        &self.runtime,
                        self.event_storage.take().ok_or(GripperError::Contract(
                            "gripper event storage already transferred",
                        ))?,
                    )?,
                    receipt: *receipt,
                },
            }),
        }
    }
}

fn copy_all_events(
    runtime: &GripperExecutionOrchestrator,
    mut values: Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>,
) -> Result<Box<[Option<ExecutionEvent>; EVENT_CAPACITY]>, GripperError> {
    if runtime.event_loss().is_some() || runtime.events().len() > EVENT_CAPACITY {
        return Err(GripperError::Contract("gripper event recorder loss"));
    }
    values.fill(None);
    for (slot, event) in values.iter_mut().zip(runtime.events()) {
        *slot = Some(*event);
    }
    Ok(values)
}

fn retained_receipt(
    receipt: &kinetra_runtime::GripperExecutionReceipt,
) -> Result<VerifiedGripperReceipt, GripperError> {
    let verification = *receipt.verification();
    let mismatch = verification.mismatch().map(|value| {
        GripperMismatchEvidence::new(
            map_bound(value.force()),
            map_bound(value.velocity()),
            value.width().map(map_bound),
        )
    });
    let evidence = VerifiedGripperEvidence::new(
        verification.observed(),
        verification.target_width_millimetres(),
        verification.width_error_millimetres(),
        verification.force_error_newtons(),
        verification.velocity_millimetres_per_second(),
        mismatch,
        verification.conclusion(),
        verification.verified_at(),
    )
    .map_err(|_| GripperError::Contract("gripper receipt evidence"))?;
    kinetra_core::ExecutionReceipt::new(
        receipt.action_evidence(),
        receipt.acknowledgement(),
        *receipt.observation(),
        evidence,
        receipt.recorded_at(),
    )
    .map_err(|_| GripperError::Contract("gripper receipt"))
}

fn map_bound(value: kinetra_runtime::GripperBoundStatus) -> GripperBoundStatus {
    match value {
        kinetra_runtime::GripperBoundStatus::WithinTolerance => GripperBoundStatus::WithinTolerance,
        kinetra_runtime::GripperBoundStatus::Exceeded => GripperBoundStatus::Exceeded,
    }
}

/// Errors raised while constructing or advancing a worker-owned gripper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum GripperError {
    Contract(&'static str),
    ContractValue(kinetra_core::GripperValueError),
    Runtime(GripperExecutionError),
    RuntimeTiming(kinetra_runtime::GripperTimingError),
    Simulator(SimGripperError),
}

impl fmt::Display for GripperError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Contract(message) => formatter.write_str(message),
            Self::ContractValue(error) => write!(formatter, "invalid gripper value: {error}"),
            Self::Runtime(error) => write!(formatter, "{error}"),
            Self::RuntimeTiming(error) => write!(formatter, "{error}"),
            Self::Simulator(error) => write!(formatter, "{error}"),
        }
    }
}

impl Error for GripperError {}

fn to_skill_invocation(intent: GripperIntent) -> GripperSkillInvocation {
    match intent {
        GripperIntent::Open => GripperSkillInvocation::Open,
        GripperIntent::CloseToWidth { width } => GripperSkillInvocation::CloseToWidth { width },
        GripperIntent::Hold { force } => GripperSkillInvocation::Hold { force },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_runtime::{CausalReplay, ReplayPhase};

    fn config() -> ActiveGripperConfig {
        let clock = kinetra_core::ClockDomain::simulation(51).expect("clock");
        ActiveGripperConfig {
            invocation: GripperInvocationRequest::new(GripperIntent::Open, 1_000_000_000)
                .expect("request"),
            invocation_id: InvocationId::from_u128(52),
            execution_id: ExecutionId::from_u128(53),
            session_id: SessionId::from_u128(54),
            simulation_clock_id: clock.id(),
            lease_heartbeat_at: Timestamp::from_nanos(clock, 0),
            lease_checked_at: Timestamp::from_nanos(clock, 1),
        }
    }

    #[test]
    fn completion_and_cancellation_transfer_original_preallocated_evidence() {
        for cancelled in [false, true] {
            let storage = crate::motion::new_event_storage_with_capacity::<EVENT_CAPACITY>();
            let original_address = storage.as_ptr();
            let config = config();
            let mut active = ActiveGripper::start(config, storage).expect("start");
            assert_eq!(
                active
                    .event_storage
                    .as_ref()
                    .expect("owned storage")
                    .as_ptr(),
                original_address
            );
            // Seed an unused slot to prove terminal transfer clears stale data.
            let first_event = *active.runtime.events().next().expect("admission evidence");
            active.event_storage.as_mut().expect("storage")[EVENT_CAPACITY - 1] = Some(first_event);
            active.take_pending_events().expect("emit admission");
            let mut terminal = None;
            for step in 0..4 {
                let cancellation =
                    (cancelled && step == 0).then_some(CancellationReason::CallerRequested);
                match active.advance(cancellation).expect("bounded advancement") {
                    GripperAdvance::Running(_) => {}
                    GripperAdvance::Completed { outcome, .. } => {
                        assert!(!cancelled);
                        terminal =
                            Some((outcome.events, outcome.event_count, ReplayPhase::Completed));
                        break;
                    }
                    GripperAdvance::Terminated { outcome, .. } => {
                        assert!(cancelled);
                        assert!(matches!(
                            outcome.receipt.termination(),
                            kinetra_core::ExecutionTermination::Cancelled {
                                reason: CancellationReason::CallerRequested,
                                ..
                            }
                        ));
                        terminal =
                            Some((outcome.events, outcome.event_count, ReplayPhase::Terminal));
                        break;
                    }
                }
            }
            let (events, count, phase) = terminal.expect("three-step settlement");
            assert_eq!(events.as_ptr(), original_address);
            assert!(active.event_storage.is_none());
            assert_eq!(count, active.runtime.events().len());
            assert!(events[count..].iter().all(Option::is_none));
            assert!(
                events[..count]
                    .iter()
                    .zip(active.runtime.events())
                    .all(|(actual, expected)| actual.as_ref() == Some(expected))
            );
            assert_eq!(
                CausalReplay::replay(config.execution_id, events[..count].iter().flatten(), None)
                    .expect("retained evidence replays")
                    .phase(),
                phase
            );
            assert!(active.advance(None).is_err());
            assert!(active.event_storage.is_none());
        }
    }
    #[test]
    fn independent_initial_width_proves_movement_hold_and_budget_stop() {
        for (intent, budget, target, timed_out) in [
            (GripperIntent::Open, 1_000_000_000, 80.0, false),
            (
                GripperIntent::CloseToWidth {
                    width: GripperWidth::new(0.0).expect("width"),
                },
                1_000_000_000,
                0.0,
                false,
            ),
            (
                GripperIntent::Hold {
                    force: GripperForce::new(2.0).expect("force"),
                },
                100_000_000,
                40.0,
                false,
            ),
            (GripperIntent::Open, 100_000_000, 80.0, true),
        ] {
            let mut config = config();
            config.invocation = GripperInvocationRequest::new(intent, budget).expect("request");
            let storage = crate::motion::new_event_storage_with_capacity::<EVENT_CAPACITY>();
            let mut active = ActiveGripper::start(config, storage).expect("start");
            assert_eq!(
                active.snapshot.state().width(),
                GripperWidth::new(40.0).expect("initial width")
            );
            active.take_pending_events().expect("admission");
            let mut settled = false;
            for _ in 0..6 {
                match active.advance(None).expect("advance") {
                    GripperAdvance::Running(_) => {}
                    GripperAdvance::Completed { outcome, .. } => {
                        assert!(!timed_out);
                        assert_eq!(
                            outcome.receipt.observation().width(),
                            GripperWidth::new(target).expect("target width")
                        );
                        assert_eq!(
                            outcome.receipt.observation().velocity(),
                            GripperVelocity::ZERO
                        );
                        assert_eq!(
                            outcome.receipt.conclusion(),
                            kinetra_core::VerificationConclusion::Verified
                        );
                        assert!(outcome.receipt.recorded_at().as_nanos() < budget);
                        settled = true;
                        break;
                    }
                    GripperAdvance::Terminated { outcome, .. } => {
                        assert!(timed_out);
                        assert!(
                            matches!(outcome.receipt.termination(), kinetra_core::ExecutionTermination::Failed {
                            stage: kinetra_core::ExecutionStage::Policy, reason: kinetra_core::ExecutionFailureReason::DeadlineExceeded, occurred_at,
                        } if occurred_at.as_nanos() == budget)
                        );
                        let observations: Vec<_> = outcome
                            .events
                            .iter()
                            .flatten()
                            .filter_map(|event| {
                                if let kinetra_core::ExecutionEventPayload::GripperObserved {
                                    observation,
                                } = event.payload()
                                {
                                    Some(observation)
                                } else {
                                    None
                                }
                            })
                            .collect();
                        assert_eq!(observations.len(), 2);
                        assert!(observations[0].width().millimetres() > 40.0);
                        assert!(observations[0].width().millimetres() < target);
                        assert!(observations[0].velocity().millimetres_per_second() > 0.0);
                        assert_eq!(observations[1].velocity(), GripperVelocity::ZERO);
                        assert!(observations[1].width().millimetres() < target);
                        assert_eq!(
                            CausalReplay::replay(
                                config.execution_id,
                                outcome.events[..outcome.event_count].iter().flatten(),
                                None
                            )
                            .expect("timeout replay")
                            .phase(),
                            ReplayPhase::Terminal
                        );
                        settled = true;
                        break;
                    }
                }
            }
            assert!(settled);
        }
    }
}
