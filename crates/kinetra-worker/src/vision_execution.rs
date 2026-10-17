//! Finite local simulation execution within the sole World/device owner.
//! All storage is allocated before admission. Control ticks do bounded domain
//! work only; sleeping is ordinary OS pacing, not a hard real-time guarantee.
use super::{
    BootstrapError, CalibrationSourceArchive, CausalReplay, Device, DeviceId, Duration, File,
    MotionDevice, MotionExecutionPhase, MotionVerificationConfig, MotionVerifier, Path, PlanarPose,
    PrincipalId, SessionId, StateVersion, Timestamp, VisionWorldOwner, WORLD_CAPABILITY,
    WORLD_SKILL, WorldMotionProfile, WorldMotionSkillRequest, WorldSourceArchive,
};
use kinetra_core::{
    ActionId, AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationReason,
    OrphanBehavior, PermitUseLimit, PermitValidity, StateSnapshot, StateSourceId,
};
use kinetra_protocol::{EpisodeArchive, VisualEpisodeArchive, WorldEpisodeArchive};
use kinetra_runtime::{
    CalibrationSourceHistory, MotionAdmissionConfig, MotionCancellationRequest, MotionCycleTiming,
    MotionFallbackTiming, MotionPolicyDeadline, MotionVerificationTiming, SessionLease,
    WorldMotionProjection, WorldReplayConfig, WorldSourceHistory,
};

// At most 400 dispatched cycles, plus independently reserved Stop settlement.
// A World cycle retains at most nine events; 4096 is also the archive bound.
pub(super) const EVENT_CAPACITY: usize = 4096;
const MAX_CYCLES: u32 = 400;
const LOCAL_PRINCIPAL: PrincipalId = PrincipalId::from_u128(0xfd63);
const LOCAL_SESSION: SessionId = SessionId::from_u128(0xfd64);
const STATE_SOURCE: StateSourceId = StateSourceId::from_u128(0xfd65);

#[path = "vision_session.rs"]
mod session;
pub(crate) use session::{WorldControlInbox, WorldControlSignal, WorldSessionScope};

#[derive(Clone, Copy)]
pub(super) struct SessionEvidenceScope {
    scope: WorldSessionScope,
    heartbeat_window: Duration,
}

#[path = "vision_transfer.rs"]
mod transfer;

type Archive = VisualEpisodeArchive<EVENT_CAPACITY, 3, 4, 1>;

#[derive(Debug)]
#[allow(clippy::large_enum_variant)] // Keep fault evidence inline until Stop settlement.
pub(super) enum RunFailure {
    Scope,
    AcceptancePublication,
    CycleLimit,
    NonSuccess,
    Incomplete,
    Runtime(kinetra_runtime::MotionExecutionError),
    Device(kinetra_sim::SimMobileBaseError),
    State(kinetra_core::StateSnapshotError),
    Timing(kinetra_runtime::MotionTimingError),
}
impl std::fmt::Display for RunFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "finite visual simulation execution failed: {self:?}")
    }
}
impl std::error::Error for RunFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Runtime(error) => Some(error),
            Self::Device(error) => Some(error),
            Self::State(error) => Some(error),
            Self::Timing(error) => Some(error),
            _ => None,
        }
    }
}

#[allow(clippy::result_large_err)] // Control faults remain inline; reporting allocates only after settlement.
impl VisionWorldOwner {
    /// Admits only this explicit local simulation caller. This is an application
    /// authority rule, never an external Agent authentication assertion. The model
    /// supplies neither identity nor grant; authority remains finite and scoped.
    pub(crate) fn run_local(
        &mut self,
        request: &WorldMotionSkillRequest,
        mut now: impl FnMut() -> Timestamp,
        pace: impl FnMut(),
    ) -> Result<(), BootstrapError> {
        let at = now();
        let until = self.selected(at)?.record().valid_until();
        let scope = WorldSessionScope::new(
            AuthorityEvaluation::new(
                AuthorityId::from_u128(0xfd66),
                LOCAL_PRINCIPAL,
                WORLD_CAPABILITY,
                self.device.id(),
                at,
                until,
            )
            .map_err(BootstrapError::contract)?,
            SessionLease::new(LOCAL_SESSION, at, until).map_err(BootstrapError::contract)?,
        )?;
        let mut first = Some(at);
        self.run_controlled(
            request,
            scope,
            || first.take().unwrap_or_else(&mut now),
            pace,
            |_| WorldControlSignal::Continue,
        )
    }

    /// Consume the trusted ingress scope and its bounded lanes as one unit.
    #[cfg(test)]
    pub(crate) fn run_ingress_controlled(
        &mut self,
        request: &WorldMotionSkillRequest,
        mut inbox: WorldControlInbox,
        now: impl FnMut() -> Timestamp,
        pace: impl FnMut(),
    ) -> Result<(), BootstrapError> {
        if self.admitted.is_some() || self.saved_session.is_some() {
            return Err(BootstrapError::contract(RunFailure::Scope));
        }
        self.saved_session = Some(SessionEvidenceScope {
            scope: inbox.scope,
            heartbeat_window: inbox.heartbeat_window,
        });
        // Explicit test clock stages a signal at a chosen physical transition.
        // Live ingress and its regression test use run_ingress_accepted instead.
        self.run_sampled(request, inbox.scope, now, pace, |clock| {
            let at = clock();
            (inbox.poll(), at)
        })
    }

    /// Accepted publication is one nonblocking lane push, after admission and
    /// before any policy command. Failure still takes the trusted Stop path.
    pub(crate) fn run_ingress_accepted(
        &mut self,
        request: &WorldMotionSkillRequest,
        inbox: &mut WorldControlInbox,
        now: impl FnMut() -> Timestamp,
        pace: impl FnMut(),
        accepted: impl FnMut() -> bool,
    ) -> Result<(), BootstrapError> {
        self.run_ingress_with_admission(request, inbox, now, pace, accepted, |world, scope, at| {
            world.admit(request, scope, at)
        })
    }

    /// Uses the SDK's original pending invocation and explicit tighter watchdog;
    /// no entity-only proposal or coordinate conversion can bypass admission.
    pub(crate) fn run_agent_ingress_accepted(
        &mut self,
        request: &WorldMotionSkillRequest,
        service: &mut kinetra_agent::LocalAgentService<super::agent::WorldAgentEvidence>,
        inbox: &mut WorldControlInbox,
        now: impl FnMut() -> Timestamp,
        pace: impl FnMut(),
        accepted: impl FnMut() -> bool,
    ) -> Result<(), BootstrapError> {
        self.run_ingress_with_admission(request, inbox, now, pace, accepted, |world, scope, at| {
            let retained = service
                .pending_world_request(request.proposal().invocation_id(), at)
                .map_err(BootstrapError::contract)?;
            if retained != *request {
                return Err(BootstrapError::contract(RunFailure::Scope));
            }
            world.admit_with(
                request,
                scope,
                at,
                |owner, authority, snapshot, config, current| {
                    service
                        .begin_world_owner_with_control_lease(
                            request.proposal().invocation_id(),
                            owner,
                            authority,
                            snapshot,
                            *config,
                            current,
                        )
                        .map_err(BootstrapError::contract)
                },
            )
        })
    }

    fn run_ingress_with_admission(
        &mut self,
        request: &WorldMotionSkillRequest,
        inbox: &mut WorldControlInbox,
        now: impl FnMut() -> Timestamp,
        pace: impl FnMut(),
        mut accepted: impl FnMut() -> bool,
        admit: impl FnOnce(&mut Self, WorldSessionScope, Timestamp) -> Result<(), BootstrapError>,
    ) -> Result<(), BootstrapError> {
        if self.admitted.is_some() || self.saved_session.is_some() {
            return Err(BootstrapError::contract(RunFailure::Scope));
        }
        self.saved_session = Some(SessionEvidenceScope {
            scope: inbox.scope,
            heartbeat_window: inbox.heartbeat_window,
        });
        let mut first = true;
        self.run_sampled_with_admission(
            request,
            inbox.scope,
            now,
            pace,
            |clock| {
                let signal = if first {
                    first = false;
                    if accepted() {
                        inbox.poll()
                    } else {
                        WorldControlSignal::AcceptanceUnavailable
                    }
                } else {
                    inbox.poll()
                };
                // Receipt can arrive concurrently with the previous clock read.
                // Dequeue first; the decision stamp must include the signal we use.
                (signal, clock())
            },
            admit,
        )
    }

    /// Trusted composition only: one nonblocking signal is polled per transition.
    /// Scope must come from independent startup/endpoint composition, not a request.
    /// Reporting and archival remain outside this bounded private device owner.
    pub(crate) fn run_controlled(
        &mut self,
        request: &WorldMotionSkillRequest,
        scope: WorldSessionScope,
        now: impl FnMut() -> Timestamp,
        pace: impl FnMut(),
        mut signal: impl FnMut(Timestamp) -> WorldControlSignal,
    ) -> Result<(), BootstrapError> {
        self.run_sampled(request, scope, now, pace, |clock| {
            let at = clock();
            (signal(at), at)
        })
    }

    fn run_sampled<N: FnMut() -> Timestamp>(
        &mut self,
        request: &WorldMotionSkillRequest,
        scope: WorldSessionScope,
        now: N,
        pace: impl FnMut(),
        signal: impl FnMut(&mut N) -> (WorldControlSignal, Timestamp),
    ) -> Result<(), BootstrapError> {
        self.run_sampled_with_admission(request, scope, now, pace, signal, |world, scope, at| {
            world.admit(request, scope, at)
        })
    }

    fn run_sampled_with_admission<N: FnMut() -> Timestamp>(
        &mut self,
        request: &WorldMotionSkillRequest,
        scope: WorldSessionScope,
        mut now: N,
        mut pace: impl FnMut(),
        mut signal: impl FnMut(&mut N) -> (WorldControlSignal, Timestamp),
        admit: impl FnOnce(&mut Self, WorldSessionScope, Timestamp) -> Result<(), BootstrapError>,
    ) -> Result<(), BootstrapError> {
        admit(self, scope, now())?;

        let result = self.execute(request, scope, &mut now, &mut pace, &mut signal);
        if result.is_err()
            && matches!(
                self.execution.phase(),
                MotionExecutionPhase::Active
                    | MotionExecutionPhase::AwaitingObservation
                    | MotionExecutionPhase::AwaitingVerification
            )
        {
            let recovery = self.stop_and_settle(&mut now);
            return match (result, recovery) {
                (Err(primary), Err(cleanup)) => Err(BootstrapError::Cleanup {
                    primary: Box::new(BootstrapError::contract(primary)),
                    cleanup: Box::new(BootstrapError::contract(cleanup)),
                }),
                (Err(primary), Ok(())) => Err(BootstrapError::contract(primary)),
                (Ok(()), _) => unreachable!("recovery only follows a failed execution"),
            };
        }
        result.map_err(BootstrapError::contract)
    }

    fn admit(
        &mut self,
        request: &WorldMotionSkillRequest,
        scope: WorldSessionScope,
        at: Timestamp,
    ) -> Result<(), BootstrapError> {
        self.admit_with(
            request,
            scope,
            at,
            |owner, authority, snapshot, config, current| {
                owner
                    .begin(*request, authority, snapshot, *config, current)
                    .map_err(BootstrapError::contract)
            },
        )
    }

    fn admit_with(
        &mut self,
        request: &WorldMotionSkillRequest,
        scope: WorldSessionScope,
        at: Timestamp,
        begin: impl FnOnce(
            &mut kinetra_runtime::WorldMotionExecutionOrchestrator,
            AuthorityDecision,
            &StateSnapshot<PlanarPose>,
            &MotionAdmissionConfig,
            WorldMotionProjection,
        ) -> Result<kinetra_runtime::MotionStepOutcome<()>, BootstrapError>,
    ) -> Result<(), BootstrapError> {
        let proposal = request.proposal();
        if proposal.principal_id() != scope.authority.principal_id()
            || proposal.session_id() != scope.lease.session_id()
            || proposal.capability_id() != WORLD_CAPABILITY
            || proposal.skill_id() != WORLD_SKILL
            || request.device_id() != DeviceId::from_u128(0xfd01)
        {
            return Err(BootstrapError::contract(RunFailure::Scope));
        }
        let selected = self.selected(at)?;
        if at
            .checked_duration_since(scope.authority.evaluated_at())
            .is_err()
            || scope
                .lease
                .is_expired_at(at)
                .map_err(BootstrapError::contract)?
        {
            return Err(BootstrapError::contract(RunFailure::Scope));
        }
        let source_until = selected.record().valid_until();
        let until = if source_until
            .checked_duration_since(scope.authority.valid_until())
            .is_ok()
        {
            scope.authority.valid_until()
        } else {
            source_until
        };
        // Leave a real, bounded interval for fallback after the task deadline.
        if !until
            .checked_duration_since(proposal.deadline())
            .is_ok_and(|remaining| remaining >= Duration::from_millis(100))
        {
            return Err(BootstrapError::contract(RunFailure::Scope));
        }
        let authority = AuthorityDecision::Allow {
            evaluation: AuthorityEvaluation::new(
                scope.authority.authority_id(),
                scope.authority.principal_id(),
                WORLD_CAPABILITY,
                self.device.id(),
                at,
                until,
            )
            .map_err(BootstrapError::contract)?,
        };
        let snapshot = self
            .snapshot(at, StateVersion::new(1))
            .map_err(BootstrapError::contract)?;
        let permit = PermitValidity::new(
            at,
            until,
            PermitUseLimit::new(MAX_CYCLES + 2).map_err(BootstrapError::contract)?,
        )
        .map_err(BootstrapError::contract)?;
        let admission =
            MotionAdmissionConfig::new(at, permit, OrphanBehavior::ControlledStop, scope.lease);
        begin(
            &mut self.execution,
            authority,
            &snapshot,
            &admission,
            WorldMotionProjection::from_catalog(&self.catalog, self.trust.visual.entity),
        )?;
        self.admitted = Some(*request);
        Ok(())
    }

    fn execute<N: FnMut() -> Timestamp>(
        &mut self,
        request: &WorldMotionSkillRequest,
        scope: WorldSessionScope,
        now: &mut N,
        pace: &mut impl FnMut(),
        signal: &mut impl FnMut(&mut N) -> (WorldControlSignal, Timestamp),
    ) -> Result<(), RunFailure> {
        let proposal = request.proposal();
        let mut cycles = 0_u32;
        let mut stopping = false;
        for _ in 0..(MAX_CYCLES * 2 + 6) {
            let consuming = !stopping
                && matches!(
                    self.execution.phase(),
                    MotionExecutionPhase::Active
                        | MotionExecutionPhase::AwaitingObservation
                        | MotionExecutionPhase::AwaitingVerification
                );
            let (incoming, at) = if consuming {
                signal(now)
            } else {
                (WorldControlSignal::Continue, now())
            };
            if consuming {
                stopping = self.apply_control(request, scope, incoming, at, cycles)?;
            }
            match self.execution.phase() {
                MotionExecutionPhase::Active => {
                    if cycles == MAX_CYCLES {
                        return Err(RunFailure::CycleLimit);
                    }
                    let snapshot = self.snapshot(at, StateVersion::new(u64::from(cycles) + 2))?;
                    let action = ActionId::from_u128(0x10000 + u128::from(cycles) * 2);
                    self.execution
                        .dispatch(
                            action,
                            ActionId::from_u128(action.as_u128() + 1),
                            &snapshot,
                            MotionPolicyDeadline::new(proposal.deadline()),
                            MotionCycleTiming::new(at, at, at, at).map_err(RunFailure::Timing)?,
                            WorldMotionProjection::from_catalog(
                                &self.catalog,
                                self.trust.visual.entity,
                            ),
                            &mut self.device,
                        )
                        .map_err(RunFailure::Runtime)?;
                    cycles += 1;
                }
                MotionExecutionPhase::AwaitingObservation => {
                    self.device.advance_to(at).map_err(RunFailure::Device)?;
                    self.execution
                        .observe(&self.device, at)
                        .map_err(RunFailure::Runtime)?;
                    if self.execution.phase() == MotionExecutionPhase::Active {
                        pace();
                    }
                }
                MotionExecutionPhase::AwaitingVerification => self.verify_stop(at, cycles)?,
                MotionExecutionPhase::Completed => {
                    let receipt = self
                        .execution
                        .completed_receipt()
                        .ok_or(RunFailure::Incomplete)?;
                    if receipt.verification().mismatch().is_some()
                        || !receipt.observation().velocity().is_stationary()
                    {
                        return Err(RunFailure::NonSuccess);
                    }
                    return Ok(());
                }
                _ => return Err(RunFailure::NonSuccess),
            }
        }
        Err(RunFailure::CycleLimit)
    }

    pub(super) fn snapshot(
        &mut self,
        at: Timestamp,
        version: StateVersion,
    ) -> Result<StateSnapshot<PlanarPose>, RunFailure> {
        self.device.advance_to(at).map_err(RunFailure::Device)?;
        let feedback = self.device.observe().map_err(RunFailure::Device)?;
        StateSnapshot::with_ttl(
            feedback.pose(),
            version,
            STATE_SOURCE,
            feedback.observed_at(),
            Duration::from_millis(50),
        )
        .map_err(RunFailure::State)
    }

    fn verify_stop(&mut self, at: Timestamp, cycles: u32) -> Result<(), RunFailure> {
        let snapshot = self.snapshot(at, StateVersion::new(u64::from(cycles) + 2))?;
        self.execution
            .verify(
                WorldMotionProjection::from_catalog(&self.catalog, self.trust.visual.entity),
                MotionVerificationTiming::new(at, at).map_err(RunFailure::Timing)?,
                ActionId::from_u128(0x20000 + u128::from(cycles)),
                &snapshot,
                MotionFallbackTiming::new(at, at, at, at).map_err(RunFailure::Timing)?,
                &mut self.device,
            )
            .map_err(RunFailure::Runtime)?;
        Ok(())
    }

    fn stop_and_settle(&mut self, now: &mut impl FnMut() -> Timestamp) -> Result<(), RunFailure> {
        let at = now();
        let snapshot = self.snapshot(at, StateVersion::new(1000))?;
        self.execution
            .cancel(
                MotionCancellationRequest::new(
                    CancellationReason::Shutdown,
                    at,
                    ActionId::from_u128(0x30000),
                    MotionFallbackTiming::new(at, at, at, at).map_err(RunFailure::Timing)?,
                ),
                &snapshot,
                &mut self.device,
            )
            .map_err(RunFailure::Runtime)?;
        // Cancellation either adopts an existing Stop or dispatches a new one.
        // Two bounded transitions settle its real feedback and terminal receipt.
        if self.execution.phase() == MotionExecutionPhase::AwaitingObservation {
            let at = now();
            self.device.advance_to(at).map_err(RunFailure::Device)?;
            self.execution
                .observe(&self.device, at)
                .map_err(RunFailure::Runtime)?;
        }
        if self.execution.phase() == MotionExecutionPhase::AwaitingVerification {
            self.verify_stop(now(), 1000)?;
        }
        if self.execution.phase() != MotionExecutionPhase::Terminal
            || self.execution.terminal_receipt().is_none()
            || !self
                .device
                .observe()
                .map_err(RunFailure::Device)?
                .velocity()
                .is_stationary()
        {
            return Err(RunFailure::Incomplete);
        }
        Ok(())
    }

    /// Copies the completed outcome into the transport's validated receipt type.
    /// Reporting only, after control; this exposes no device or new authority.
    pub(crate) fn retained_receipt(
        &self,
    ) -> Result<kinetra_protocol::VerifiedMotionReceipt, BootstrapError> {
        use kinetra_core::VerificationEvidence;
        let receipt = self
            .execution
            .completed_receipt()
            .ok_or_else(|| BootstrapError::contract(RunFailure::Incomplete))?;
        let v = *receipt.verification();
        if v.mismatch().is_some() {
            return Err(BootstrapError::contract(RunFailure::NonSuccess));
        }
        let verification = kinetra_protocol::VerifiedMotionEvidence::new(
            v.target(),
            v.observed(),
            *receipt.observation(),
            v.position_error_meters(),
            v.heading_error_radians(),
            v.linear_speed_meters_per_second(),
            v.yaw_speed_radians_per_second(),
            v.verified_at(),
        )
        .map_err(BootstrapError::contract)?;
        kinetra_core::ExecutionReceipt::new(
            receipt.action_evidence(),
            receipt.acknowledgement(),
            *receipt.observation(),
            verification,
            receipt.recorded_at(),
        )
        .map_err(BootstrapError::contract)
    }

    /// Reports the original complete success history after Stop. Called only
    /// after successful save/reopen validation; ACK waiting is outside control.
    pub(crate) fn transfer_success(
        &self,
        correlation: kinetra_core::CorrelationId,
        output: &mut kinetra_platform::process::LaneProducer<crate::transport::EvidenceEnvelope>,
        statuses: &mut kinetra_platform::process::LaneConsumer<crate::transport::EvidenceStatus>,
    ) -> Result<(), BootstrapError> {
        if self.execution.phase() != MotionExecutionPhase::Completed
            || self.execution.event_loss().is_some()
        {
            return Err(BootstrapError::contract(RunFailure::Incomplete));
        }
        let events: Vec<_> = self.execution.events().copied().collect();
        transfer::send(
            &events,
            &crate::transport::EvidenceCompletion::VerifiedMotion(self.retained_receipt()?),
            correlation,
            output,
            statuses,
        )
    }

    /// Original owner terminal proof only; does not assert delivery, authority
    /// from a peer or successful task completion. Used after control has ended.
    pub(crate) fn terminal_delivery_receipt(
        &self,
    ) -> Result<kinetra_core::ExecutionTerminalReceipt, BootstrapError> {
        if self.execution.phase() != MotionExecutionPhase::Terminal
            || self.execution.event_loss().is_some()
        {
            return Err(BootstrapError::contract(RunFailure::Incomplete));
        }
        let receipt = self
            .execution
            .terminal_receipt()
            .ok_or_else(|| BootstrapError::contract(RunFailure::Incomplete))?;
        let events: Vec<_> = self
            .execution
            .events()
            .copied()
            .map(|event| kinetra_platform::process::RetainedExecutionEvent { event })
            .collect();
        let cause = match receipt.termination() {
            kinetra_core::ExecutionTermination::Cancelled { reason, .. } => {
                if events.iter().any(|e| {
                    matches!(
                        e.event.payload(),
                        kinetra_core::ExecutionEventPayload::WatchdogExpired { .. }
                    )
                }) {
                    kinetra_platform::process::WorldSessionStopCause::WatchdogExpired
                } else {
                    kinetra_platform::process::WorldSessionStopCause::Cancellation(reason)
                }
            }
            kinetra_core::ExecutionTermination::Failed {
                reason: kinetra_core::ExecutionFailureReason::DeadlineExceeded,
                ..
            } => kinetra_platform::process::WorldSessionStopCause::TaskDeadlineExceeded,
            _ => return Err(BootstrapError::contract(RunFailure::Incomplete)),
        };
        let saved = self
            .saved_session
            .ok_or_else(|| BootstrapError::contract(RunFailure::Incomplete))?;
        let expected = kinetra_platform::process::WorldSessionEvidenceExpectation {
            world: self.world_evidence_expectation()?,
            authority: saved.scope.authority,
            heartbeat_at: saved.scope.lease.heartbeat_at(),
            lease_until: saved.scope.lease.valid_until(),
            heartbeat_window: saved.heartbeat_window,
        };
        kinetra_platform::process::validate_terminal_world_session_evidence(
            &events, &expected, cause, receipt,
        )
        .map_err(BootstrapError::contract)?;
        Ok(receipt)
    }

    /// Sends all original strictly validated terminal evidence after archive
    /// save/reopen. Only ordinary stopped-owner work may wait for exact ACKs.
    pub(crate) fn transfer_terminal(
        &self,
        correlation: kinetra_core::CorrelationId,
        output: &mut kinetra_platform::process::LaneProducer<crate::transport::EvidenceEnvelope>,
        statuses: &mut kinetra_platform::process::LaneConsumer<crate::transport::EvidenceStatus>,
    ) -> Result<(), BootstrapError> {
        let receipt = self.terminal_delivery_receipt()?;
        let events: Vec<_> = self.execution.events().copied().collect();
        transfer::send(
            &events,
            &crate::transport::EvidenceCompletion::Terminal(receipt),
            correlation,
            output,
            statuses,
        )
    }
    fn world_evidence_expectation(
        &self,
    ) -> Result<kinetra_platform::process::WorldEvidenceExpectation, BootstrapError> {
        let super::Preparation::Ready(publication) = self.preparation else {
            return Err(BootstrapError::contract(RunFailure::Incomplete));
        };
        let request = self
            .admitted
            .ok_or_else(|| BootstrapError::contract(RunFailure::Incomplete))?;
        let calibration_source = self
            .execution
            .visual_calibration_source()
            .ok_or_else(|| BootstrapError::contract(RunFailure::Incomplete))?;
        let calibration = calibration_source
            .history()
            .at(publication.published_at())
            .map_err(BootstrapError::contract)?
            .ok_or_else(|| BootstrapError::contract(RunFailure::Incomplete))?;
        let calibration_recorded_at = calibration_source
            .events()
            .next()
            .ok_or_else(|| BootstrapError::contract(RunFailure::Incomplete))?
            .recorded_at();
        Ok(kinetra_platform::process::WorldEvidenceExpectation {
            proposal: request.proposal(),
            publication,
            calibration: *calibration,
            calibration_recorded_at,
            trust: self.trust,
            device: self.device.id(),
            body_frame: crate::motion::BODY,
            clock: self.clock,
            permit_use_limit: PermitUseLimit::new(MAX_CYCLES + 2)
                .map_err(BootstrapError::contract)?,
        })
    }

    fn validate_completed_parent(
        &self,
        events: &[kinetra_core::ExecutionEvent],
    ) -> Result<(), BootstrapError> {
        if self
            .execution
            .completed_receipt()
            .is_some_and(|receipt| receipt.verification().mismatch().is_none())
        {
            let expected = self.world_evidence_expectation()?;
            let retained: Vec<_> = events
                .iter()
                .copied()
                .map(|event| kinetra_platform::process::RetainedExecutionEvent { event })
                .collect();
            let receipt = self.retained_receipt()?;
            if let Some(saved) = self.saved_session {
                let session = kinetra_platform::process::WorldSessionEvidenceExpectation {
                    world: expected,
                    authority: saved.scope.authority,
                    heartbeat_at: saved.scope.lease.heartbeat_at(),
                    lease_until: saved.scope.lease.valid_until(),
                    heartbeat_window: saved.heartbeat_window,
                };
                kinetra_platform::process::validate_verified_world_session_evidence(
                    &retained, &session, &receipt,
                )
                .map_err(BootstrapError::contract)?;
            } else {
                kinetra_platform::process::validate_verified_world_evidence(
                    &retained, &expected, &receipt,
                )
                .map_err(BootstrapError::contract)?;
            }
        }
        Ok(())
    }

    /// Offline-only complete three-stream save/reopen and causal assessment.
    /// Native input/output verification precedes control; this adds physical
    /// evidence without replacing original World/calibration timestamps.
    pub(crate) fn persist_execution(&self, root: &Path) -> Result<(), BootstrapError> {
        if self.execution.event_loss().is_some() {
            return Err(BootstrapError::contract(RunFailure::Incomplete));
        }
        let events: Vec<_> = self.execution.events().copied().collect();
        self.validate_completed_parent(&events)?;
        let physical = EpisodeArchive::<EVENT_CAPACITY, 1>::new(
            self.trust.runtime,
            self.trust.generation,
            events.clone(),
            events.len() as u64,
            None,
        )
        .map_err(BootstrapError::contract)?;
        let world = WorldSourceArchive::<3>::read_from(
            &mut File::open(root.join("world-source.pb")).map_err(BootstrapError::Io)?,
        )
        .map_err(BootstrapError::contract)?;
        let calibration = CalibrationSourceArchive::<4>::read_from(
            &mut File::open(root.join("calibration-source.pb")).map_err(BootstrapError::Io)?,
            self.trust.owner,
        )
        .map_err(BootstrapError::contract)?;
        let archive = Archive::new(
            WorldEpisodeArchive::new(physical, world).map_err(BootstrapError::contract)?,
            calibration,
        )
        .map_err(BootstrapError::contract)?;
        let path = root.join("visual-episode.pb");
        let mut file = File::create_new(&path).map_err(BootstrapError::Io)?;
        archive
            .write_to(&mut file)
            .map_err(BootstrapError::contract)?;
        file.sync_all().map_err(BootstrapError::Io)?;
        drop(file);
        File::open(root)
            .and_then(|f| f.sync_all())
            .map_err(BootstrapError::Io)?;
        let reopened = Archive::read_from(
            &mut File::open(path).map_err(BootstrapError::Io)?,
            self.trust.owner,
        )
        .map_err(BootstrapError::contract)?;
        if reopened.world().execution().events() != events
            || reopened.world().source().events() != archive.world().source().events()
            || reopened.calibration().events() != archive.calibration().events()
        {
            return Err(BootstrapError::contract(RunFailure::Incomplete));
        }
        let [position, heading, linear, yaw] = self.trust.verification_tolerances;
        let summary = CausalReplay::replay_world_with_visual_sources::<1>(
            reopened.world().execution().execution_id(),
            reopened.world().execution().events(),
            None,
            WorldSourceHistory::new(reopened.world().source().events(), 3, None)
                .map_err(BootstrapError::contract)?,
            &CalibrationSourceHistory::new(
                reopened.calibration().events(),
                1,
                None,
                self.trust.owner,
            )
            .map_err(BootstrapError::contract)?,
            WorldReplayConfig::new(
                WorldMotionProfile::new(self.trust.control_frame, self.trust.minimum_confidence),
                MotionVerifier::new(
                    MotionVerificationConfig::new(position, heading, linear, yaw)
                        .map_err(BootstrapError::contract)?,
                ),
            )
            .with_visual_publication(self.trust.visual),
        )
        .map_err(BootstrapError::contract)?;
        let consistent = match self.execution.phase() {
            MotionExecutionPhase::Completed => {
                summary.phase() == kinetra_runtime::ReplayPhase::Completed
            }
            MotionExecutionPhase::Terminal => {
                summary.phase() == kinetra_runtime::ReplayPhase::Terminal
            }
            _ => false,
        };
        if !consistent {
            return Err(BootstrapError::contract(RunFailure::Incomplete));
        }
        Ok(())
    }
}
