use kinetra_core::{
    BoundMotionChildEvidence, BoundMotionPlanStepEvidence, CancellationSupport, ChildRole,
    ExecutionEvent, ExecutionEventKind, ExecutionEventPayload, ExecutionId, IntentProposal,
    InvocationId, MotionIntent, ParentStopCause, PlanStepCount, PlanStepIndex, PrincipalId,
    SessionId, SkillId, SkillProgressVersion, SkillRevision, SkillRunOutcome, SkillRunPhase,
    SkillRunProgress, Timestamp,
};

use super::super::plan::MotionChildSettlementAdapter;
use super::{SkillReplayError, SkillReplayField, SkillReplaySummary};

#[derive(Debug, Clone, Copy)]
struct PlanHeader {
    cancellation_support: CancellationSupport,
    deadline: Timestamp,
    executable_child_count: usize,
    invocation_id: InvocationId,
    invoked_at: Timestamp,
    principal_id: PrincipalId,
    primary_count: PlanStepCount,
    revision: SkillRevision,
    session_id: SessionId,
    skill_id: SkillId,
}

#[derive(Debug, Clone, Copy)]
struct ActiveChild {
    child: BoundMotionChildEvidence,
    proposal_seen: bool,
}

#[derive(Debug)]
pub(super) struct SkillReplayMachine {
    active: Option<ActiveChild>,
    completed: usize,
    events_replayed: usize,
    expected_progress: Option<SkillRunProgress>,
    failed_primary: Option<PlanStepIndex>,
    header: Option<PlanHeader>,
    last_parent_evidence_at: Option<Timestamp>,
    lease_valid_until: Option<Timestamp>,
    mappings: Option<Box<[Option<BoundMotionPlanStepEvidence>]>>,
    next_primary: usize,
    outcome: Option<SkillRunOutcome>,
    phase: Option<SkillRunPhase>,
    root_execution_id: ExecutionId,
    sealed: bool,
    version: SkillProgressVersion,
}

impl SkillReplayMachine {
    pub(super) const fn new(root_execution_id: ExecutionId) -> Self {
        Self {
            active: None,
            completed: 0,
            events_replayed: 0,
            expected_progress: None,
            failed_primary: None,
            header: None,
            last_parent_evidence_at: None,
            lease_valid_until: None,
            mappings: None,
            next_primary: 0,
            outcome: None,
            phase: None,
            root_execution_id,
            sealed: false,
            version: SkillProgressVersion::INITIAL,
        }
    }

    pub(super) fn apply_parent(
        &mut self,
        event: &ExecutionEvent,
        all_events: &[ExecutionEvent],
    ) -> Result<(), SkillReplayError> {
        if let Some(previous) = self.last_parent_evidence_at {
            event
                .evidence_at()
                .checked_duration_since(previous)
                .map_err(SkillReplayError::InvalidEvidenceTime)?;
        }
        self.last_parent_evidence_at = Some(event.evidence_at());
        self.events_replayed += 1;
        let payload = event.payload_ref();
        match payload {
            ExecutionEventPayload::SkillPlanProposed { .. }
            | ExecutionEventPayload::SkillPlanStepBound { .. }
            | ExecutionEventPayload::SkillPlanSealed { .. } => self.apply_plan_event(payload),
            ExecutionEventPayload::SkillRunLeaseIssued { .. }
            | ExecutionEventPayload::SkillRunLeaseRenewed { .. }
            | ExecutionEventPayload::SkillRunLeaseExpired { .. }
            | ExecutionEventPayload::SkillRunDeadlineReached { .. } => {
                self.apply_lifetime_event(payload)
            }
            ExecutionEventPayload::SkillChildActivated { .. }
            | ExecutionEventPayload::SkillChildSettled { .. }
            | ExecutionEventPayload::SkillRunCancellationRequested { .. } => {
                self.apply_child_event(payload, all_events)
            }
            ExecutionEventPayload::SkillProgressed { progress } => self.apply_progress(*progress),
            ExecutionEventPayload::SkillRunTerminal {
                invocation_id,
                outcome,
                completed_primary_steps,
                ..
            } => self.apply_terminal(*invocation_id, *outcome, *completed_primary_steps),
            payload => Err(SkillReplayError::InvalidTransition((*payload).kind())),
        }
    }

    fn apply_plan_event(
        &mut self,
        payload: &ExecutionEventPayload,
    ) -> Result<(), SkillReplayError> {
        match payload {
            ExecutionEventPayload::SkillPlanProposed {
                invocation_id,
                skill_id,
                revision,
                principal_id,
                session_id,
                invoked_at,
                cancellation_support,
                primary_count,
                executable_child_count,
                deadline,
                proposed_at,
            } => self.apply_proposed(
                PlanHeader {
                    cancellation_support: *cancellation_support,
                    deadline: *deadline,
                    executable_child_count: *executable_child_count,
                    invocation_id: *invocation_id,
                    invoked_at: *invoked_at,
                    principal_id: *principal_id,
                    primary_count: *primary_count,
                    revision: *revision,
                    session_id: *session_id,
                    skill_id: *skill_id,
                },
                *proposed_at,
            ),
            ExecutionEventPayload::SkillPlanStepBound { evidence, .. } => {
                self.apply_mapping(evidence)
            }
            ExecutionEventPayload::SkillPlanSealed { invocation_id, .. } => {
                self.apply_sealed(*invocation_id)
            }
            _ => unreachable!("caller routes only plan events"),
        }
    }

    fn apply_lifetime_event(
        &mut self,
        payload: &ExecutionEventPayload,
    ) -> Result<(), SkillReplayError> {
        match payload {
            ExecutionEventPayload::SkillRunLeaseIssued {
                invocation_id,
                principal_id,
                session_id,
                valid_until,
                issued_at,
            } => self.apply_lease_issued(
                *invocation_id,
                *principal_id,
                *session_id,
                *valid_until,
                *issued_at,
            ),
            ExecutionEventPayload::SkillRunLeaseRenewed {
                invocation_id,
                principal_id,
                session_id,
                valid_until,
                received_at,
            } => self.apply_lease_renewed(
                *invocation_id,
                *principal_id,
                *session_id,
                *valid_until,
                *received_at,
            ),
            ExecutionEventPayload::SkillRunLeaseExpired {
                invocation_id,
                valid_until,
                detected_at,
            } => self.apply_stop(
                *invocation_id,
                ParentStopCause::LeaseExpired,
                *valid_until,
                *detected_at,
            ),
            ExecutionEventPayload::SkillRunDeadlineReached {
                invocation_id,
                deadline,
                detected_at,
            } => self.apply_stop(
                *invocation_id,
                ParentStopCause::DeadlineReached,
                *deadline,
                *detected_at,
            ),
            _ => unreachable!("caller routes only lifetime events"),
        }
    }

    fn apply_child_event(
        &mut self,
        payload: &ExecutionEventPayload,
        all_events: &[ExecutionEvent],
    ) -> Result<(), SkillReplayError> {
        match payload {
            ExecutionEventPayload::SkillChildActivated {
                invocation_id,
                step,
                role,
                child_execution_id,
                child_intent_id,
                activated_at,
            } => self.apply_activation(
                *invocation_id,
                *step,
                *role,
                *child_execution_id,
                *child_intent_id,
                *activated_at,
            ),
            ExecutionEventPayload::SkillChildSettled {
                invocation_id,
                step,
                role,
                child_execution_id,
                child_intent_id,
                settlement,
                settled_at,
            } => self.apply_settlement(
                *invocation_id,
                *step,
                *role,
                *child_execution_id,
                *child_intent_id,
                *settlement,
                *settled_at,
                all_events,
            ),
            ExecutionEventPayload::SkillRunCancellationRequested {
                invocation_id,
                principal_id,
                session_id,
                reason,
                requested_at,
            } => self.apply_cancellation(
                *invocation_id,
                *principal_id,
                *session_id,
                *reason,
                *requested_at,
            ),
            _ => unreachable!("caller routes only child lifecycle events"),
        }
    }

    fn apply_proposed(
        &mut self,
        header: PlanHeader,
        proposed_at: Timestamp,
    ) -> Result<(), SkillReplayError> {
        if self.header.is_some()
            || header.primary_count.get() == 0
            || header.executable_child_count < header.primary_count.get()
        {
            return Err(SkillReplayError::InvalidTransition(
                ExecutionEventKind::SkillPlanProposed,
            ));
        }
        proposed_at
            .checked_duration_since(header.invoked_at)
            .map_err(SkillReplayError::InvalidEvidenceTime)?;
        let duration = header
            .deadline
            .checked_duration_since(proposed_at)
            .map_err(SkillReplayError::InvalidEvidenceTime)?;
        if duration.is_zero() {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Deadline,
            ));
        }
        self.mappings = Some((0..header.primary_count.get()).map(|_| None).collect());
        self.header = Some(header);
        Ok(())
    }

    fn apply_mapping(
        &mut self,
        evidence: &BoundMotionPlanStepEvidence,
    ) -> Result<(), SkillReplayError> {
        if self.sealed || evidence.root_execution_id() != self.root_execution_id {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::RootExecution,
            ));
        }
        let mappings = self
            .mappings
            .as_mut()
            .ok_or(SkillReplayError::InvalidTransition(
                ExecutionEventKind::SkillPlanStepBound,
            ))?;
        let index = evidence.step().get();
        if index >= mappings.len()
            || mappings[index].is_some()
            || mappings[..index].iter().any(Option::is_none)
        {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::ChildPosition,
            ));
        }
        for existing in mappings.iter().flatten() {
            if mapping_conflicts(existing, evidence) {
                return Err(SkillReplayError::EvidenceMismatch(
                    SkillReplayField::ChildExecution,
                ));
            }
        }
        if evidence.primary().reservation().step() != evidence.step()
            || evidence.primary().reservation().role() != ChildRole::Primary
        {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::ChildPosition,
            ));
        }
        if let Some(recovery) = evidence.recovery() {
            if recovery.reservation().step() != evidence.step()
                || recovery.reservation().role() != ChildRole::Recovery
            {
                return Err(SkillReplayError::EvidenceMismatch(
                    SkillReplayField::ChildPosition,
                ));
            }
        }
        mappings[index] = Some(*evidence);
        Ok(())
    }

    fn apply_sealed(&mut self, invocation_id: InvocationId) -> Result<(), SkillReplayError> {
        self.require_invocation(invocation_id)?;
        let header = self.header()?;
        let mappings = self
            .mappings
            .as_ref()
            .ok_or(SkillReplayError::InvalidTransition(
                ExecutionEventKind::SkillPlanSealed,
            ))?;
        if self.sealed || mappings.iter().any(Option::is_none) {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::PlanCount,
            ));
        }
        let executable = mappings
            .iter()
            .flatten()
            .map(|mapping| 1 + usize::from(mapping.recovery().is_some()))
            .sum::<usize>();
        if executable != header.executable_child_count {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::PlanCount,
            ));
        }
        self.sealed = true;
        self.phase = Some(SkillRunPhase::Ready);
        Ok(())
    }

    fn apply_lease_issued(
        &mut self,
        invocation_id: InvocationId,
        principal_id: PrincipalId,
        session_id: SessionId,
        valid_until: Timestamp,
        issued_at: Timestamp,
    ) -> Result<(), SkillReplayError> {
        self.require_owner(invocation_id, principal_id, session_id)?;
        let header = self.header()?;
        if !self.sealed || self.lease_valid_until.is_some() {
            return Err(SkillReplayError::InvalidTransition(
                ExecutionEventKind::SkillRunLeaseIssued,
            ));
        }
        let validity = valid_until
            .checked_duration_since(issued_at)
            .map_err(SkillReplayError::InvalidEvidenceTime)?;
        if validity.is_zero() || header.deadline.checked_duration_since(valid_until).is_err() {
            return Err(SkillReplayError::EvidenceMismatch(SkillReplayField::Lease));
        }
        self.lease_valid_until = Some(valid_until);
        Ok(())
    }

    fn apply_lease_renewed(
        &mut self,
        invocation_id: InvocationId,
        principal_id: PrincipalId,
        session_id: SessionId,
        valid_until: Timestamp,
        received_at: Timestamp,
    ) -> Result<(), SkillReplayError> {
        self.require_owner(invocation_id, principal_id, session_id)?;
        let header = self.header()?;
        let current = self
            .lease_valid_until
            .ok_or(SkillReplayError::InvalidTransition(
                ExecutionEventKind::SkillRunLeaseRenewed,
            ))?;
        if received_at.as_nanos() >= current.as_nanos()
            || valid_until.as_nanos() <= current.as_nanos()
            || header.deadline.checked_duration_since(valid_until).is_err()
        {
            return Err(SkillReplayError::EvidenceMismatch(SkillReplayField::Lease));
        }
        self.lease_valid_until = Some(valid_until);
        Ok(())
    }

    fn apply_activation(
        &mut self,
        invocation_id: InvocationId,
        step: PlanStepIndex,
        role: ChildRole,
        child_execution_id: ExecutionId,
        child_intent_id: kinetra_core::IntentId,
        activated_at: Timestamp,
    ) -> Result<(), SkillReplayError> {
        self.require_invocation(invocation_id)?;
        self.require_no_pending_progress()?;
        let header = self.header()?;
        let lease = self
            .lease_valid_until
            .ok_or(SkillReplayError::EvidenceMismatch(SkillReplayField::Lease))?;
        if activated_at.as_nanos() >= lease.as_nanos()
            || activated_at.as_nanos() >= header.deadline.as_nanos()
            || self.active.is_some()
        {
            return Err(SkillReplayError::InvalidTransition(
                ExecutionEventKind::SkillChildActivated,
            ));
        }
        match (role, self.phase) {
            (ChildRole::Primary, Some(SkillRunPhase::Ready)) if step.get() == self.next_primary => {
            }
            (ChildRole::Recovery, Some(SkillRunPhase::RecoveryPending { failed_step }))
                if step == failed_step => {}
            _ => {
                return Err(SkillReplayError::EvidenceMismatch(
                    SkillReplayField::ChildPosition,
                ));
            }
        }
        let child = self.mapped(step, role)?;
        if child.reservation().execution_id() != child_execution_id {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::ChildExecution,
            ));
        }
        if child.reservation().intent_id() != child_intent_id {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::ChildIntent,
            ));
        }
        self.active = Some(ActiveChild {
            child,
            proposal_seen: false,
        });
        let phase = match role {
            ChildRole::Primary => SkillRunPhase::Executing {
                step,
                child: child_execution_id,
            },
            ChildRole::Recovery => SkillRunPhase::Recovering {
                failed_step: step,
                child: child_execution_id,
            },
        };
        self.set_phase(phase, activated_at)
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_settlement(
        &mut self,
        invocation_id: InvocationId,
        step: PlanStepIndex,
        role: ChildRole,
        child_execution_id: ExecutionId,
        child_intent_id: kinetra_core::IntentId,
        settlement: kinetra_core::SkillChildSettlementKind,
        settled_at: Timestamp,
        all_events: &[ExecutionEvent],
    ) -> Result<(), SkillReplayError> {
        self.require_invocation(invocation_id)?;
        self.require_no_pending_progress()?;
        let active = self.active.ok_or(SkillReplayError::InvalidTransition(
            ExecutionEventKind::SkillChildSettled,
        ))?;
        if !active.proposal_seen
            || active.child.reservation().step() != step
            || active.child.reservation().role() != role
            || active.child.reservation().execution_id() != child_execution_id
            || active.child.reservation().intent_id() != child_intent_id
        {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::ChildPosition,
            ));
        }
        let derived =
            MotionChildSettlementAdapter::from_events(child_execution_id, all_events, None)
                .map_err(SkillReplayError::ChildSettlement)?;
        if derived.intent_id() != child_intent_id
            || derived.kind() != settlement
            || derived.settled_at() != settled_at
        {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Settlement,
            ));
        }
        self.active = None;
        if settlement == kinetra_core::SkillChildSettlementKind::PhysicalStateUncertain {
            return self.set_phase(SkillRunPhase::NeedsIntervention, settled_at);
        }
        if let Some(SkillRunPhase::Cancelling { cause, .. }) = self.phase {
            let terminal = match cause {
                ParentStopCause::Requested(_) => SkillRunPhase::Cancelled,
                ParentStopCause::LeaseExpired => SkillRunPhase::LeaseExpired,
                ParentStopCause::DeadlineReached => SkillRunPhase::DeadlineReached,
            };
            return self.set_phase(terminal, settled_at);
        }
        match (role, settlement) {
            (ChildRole::Primary, kinetra_core::SkillChildSettlementKind::VerifiedSuccess) => {
                self.completed += 1;
                self.next_primary += 1;
                if self.next_primary == self.header()?.primary_count.get() {
                    self.set_phase(SkillRunPhase::Succeeded, settled_at)
                } else {
                    self.set_phase(SkillRunPhase::Ready, settled_at)
                }
            }
            (ChildRole::Primary, _) => {
                self.failed_primary = Some(step);
                if self.mapped_optional(step, ChildRole::Recovery).is_some() {
                    self.set_phase(
                        SkillRunPhase::RecoveryPending { failed_step: step },
                        settled_at,
                    )
                } else {
                    self.set_phase(SkillRunPhase::Failed, settled_at)
                }
            }
            (ChildRole::Recovery, kinetra_core::SkillChildSettlementKind::VerifiedSuccess) => {
                self.set_phase(SkillRunPhase::FailedRecovered, settled_at)
            }
            (ChildRole::Recovery, _) => self.set_phase(SkillRunPhase::RecoveryFailed, settled_at),
        }
    }

    pub(super) fn apply_child_proposal(
        &mut self,
        proposal: &IntentProposal<MotionIntent>,
    ) -> Result<(), SkillReplayError> {
        let Some(mut active) = self.active else {
            return Ok(());
        };
        if proposal.execution_id() != active.child.reservation().execution_id() {
            return Ok(());
        }
        self.require_no_pending_progress()?;
        if active.proposal_seen {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::ChildIntent,
            ));
        }
        let header = self.header()?;
        if proposal.invocation_id() != header.invocation_id {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Invocation,
            ));
        }
        if proposal.skill_id() != header.skill_id {
            return Err(SkillReplayError::EvidenceMismatch(SkillReplayField::Skill));
        }
        if proposal.revision() != header.revision {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::SkillRevision,
            ));
        }
        if proposal.principal_id() != header.principal_id {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Principal,
            ));
        }
        if proposal.session_id() != header.session_id {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Session,
            ));
        }
        if proposal.deadline() != header.deadline {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Deadline,
            ));
        }
        if proposal.intent_id() != active.child.reservation().intent_id() {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::ChildIntent,
            ));
        }
        if proposal.capability_id() != active.child.capability_id() {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Capability,
            ));
        }
        if *proposal.intent() != active.child.intent() {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::TypedIntent,
            ));
        }
        active.proposal_seen = true;
        self.active = Some(active);
        Ok(())
    }

    fn apply_cancellation(
        &mut self,
        invocation_id: InvocationId,
        principal_id: PrincipalId,
        session_id: SessionId,
        reason: kinetra_core::CancellationReason,
        requested_at: Timestamp,
    ) -> Result<(), SkillReplayError> {
        self.require_owner(invocation_id, principal_id, session_id)?;
        self.require_no_pending_progress()?;
        let header = self.header()?;
        if header.cancellation_support != CancellationSupport::Supported {
            return Err(SkillReplayError::InvalidTransition(
                ExecutionEventKind::SkillRunCancellationRequested,
            ));
        }
        let lease = self
            .lease_valid_until
            .ok_or(SkillReplayError::EvidenceMismatch(SkillReplayField::Lease))?;
        if requested_at.as_nanos() >= lease.as_nanos() {
            return Err(SkillReplayError::EvidenceMismatch(SkillReplayField::Lease));
        }
        match self.active {
            Some(active) => self.set_phase(
                SkillRunPhase::Cancelling {
                    active_child: Some(active.child.reservation().execution_id()),
                    cause: ParentStopCause::Requested(reason),
                },
                requested_at,
            ),
            None => self.set_phase(SkillRunPhase::Cancelled, requested_at),
        }
    }

    fn apply_stop(
        &mut self,
        invocation_id: InvocationId,
        cause: ParentStopCause,
        boundary: Timestamp,
        detected_at: Timestamp,
    ) -> Result<(), SkillReplayError> {
        self.require_invocation(invocation_id)?;
        self.require_no_pending_progress()?;
        let expected = match cause {
            ParentStopCause::LeaseExpired => self
                .lease_valid_until
                .ok_or(SkillReplayError::EvidenceMismatch(SkillReplayField::Lease))?,
            ParentStopCause::DeadlineReached => self.header()?.deadline,
            ParentStopCause::Requested(_) => unreachable!("stop event is runtime-owned"),
        };
        if boundary != expected || detected_at.as_nanos() < boundary.as_nanos() {
            return Err(SkillReplayError::EvidenceMismatch(SkillReplayField::Lease));
        }
        match self.active {
            Some(active) => self.set_phase(
                SkillRunPhase::Cancelling {
                    active_child: Some(active.child.reservation().execution_id()),
                    cause,
                },
                detected_at,
            ),
            None => self.set_phase(
                match cause {
                    ParentStopCause::LeaseExpired => SkillRunPhase::LeaseExpired,
                    ParentStopCause::DeadlineReached => SkillRunPhase::DeadlineReached,
                    ParentStopCause::Requested(_) => unreachable!("runtime stop"),
                },
                detected_at,
            ),
        }
    }

    fn apply_progress(&mut self, progress: SkillRunProgress) -> Result<(), SkillReplayError> {
        let expected = self
            .expected_progress
            .take()
            .ok_or(SkillReplayError::InvalidTransition(
                ExecutionEventKind::SkillProgressed,
            ))?;
        if progress != expected {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Progress,
            ));
        }
        Ok(())
    }

    fn apply_terminal(
        &mut self,
        invocation_id: InvocationId,
        outcome: SkillRunOutcome,
        completed: PlanStepCount,
    ) -> Result<(), SkillReplayError> {
        self.require_invocation(invocation_id)?;
        self.require_no_pending_progress()?;
        if self.active.is_some()
            || completed.get() != self.completed
            || phase_outcome(self.phase) != Some(outcome)
        {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::TerminalOutcome,
            ));
        }
        self.outcome = Some(outcome);
        Ok(())
    }

    fn set_phase(&mut self, phase: SkillRunPhase, at: Timestamp) -> Result<(), SkillReplayError> {
        self.require_no_pending_progress()?;
        self.version = self
            .version
            .checked_next()
            .map_err(|_| SkillReplayError::ProgressVersionOverflow)?;
        self.phase = Some(phase);
        let current = match phase {
            SkillRunPhase::Executing { step, .. } => Some(step),
            SkillRunPhase::RecoveryPending { failed_step }
            | SkillRunPhase::Recovering { failed_step, .. } => Some(failed_step),
            _ => None,
        };
        let header = self.header()?;
        self.expected_progress = Some(SkillRunProgress::new(
            self.root_execution_id,
            header.invocation_id,
            self.version,
            at,
            header.primary_count,
            PlanStepCount::new(self.completed),
            current,
            self.failed_primary,
            phase,
        ));
        Ok(())
    }

    fn mapped(
        &self,
        step: PlanStepIndex,
        role: ChildRole,
    ) -> Result<BoundMotionChildEvidence, SkillReplayError> {
        self.mapped_optional(step, role)
            .ok_or(SkillReplayError::EvidenceMismatch(
                SkillReplayField::ChildPosition,
            ))
    }

    fn mapped_optional(
        &self,
        step: PlanStepIndex,
        role: ChildRole,
    ) -> Option<BoundMotionChildEvidence> {
        let mapping = self.mappings.as_ref()?.get(step.get())?.as_ref().copied()?;
        match role {
            ChildRole::Primary => Some(mapping.primary()),
            ChildRole::Recovery => mapping.recovery(),
        }
    }

    fn header(&self) -> Result<PlanHeader, SkillReplayError> {
        self.header.ok_or(SkillReplayError::MissingPlan)
    }

    fn require_invocation(&self, invocation_id: InvocationId) -> Result<(), SkillReplayError> {
        if self.header()?.invocation_id == invocation_id {
            Ok(())
        } else {
            Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Invocation,
            ))
        }
    }

    fn require_owner(
        &self,
        invocation_id: InvocationId,
        principal_id: PrincipalId,
        session_id: SessionId,
    ) -> Result<(), SkillReplayError> {
        self.require_invocation(invocation_id)?;
        let header = self.header()?;
        if header.principal_id != principal_id {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Principal,
            ));
        }
        if header.session_id != session_id {
            return Err(SkillReplayError::EvidenceMismatch(
                SkillReplayField::Session,
            ));
        }
        Ok(())
    }

    fn require_no_pending_progress(&self) -> Result<(), SkillReplayError> {
        if self.expected_progress.is_some() {
            Err(SkillReplayError::MissingProgress)
        } else {
            Ok(())
        }
    }

    pub(super) fn finish(self) -> Result<SkillReplaySummary, SkillReplayError> {
        if self.expected_progress.is_some() {
            return Err(SkillReplayError::MissingProgress);
        }
        let header = self.header.ok_or(SkillReplayError::MissingPlan)?;
        let phase = self.phase.ok_or(SkillReplayError::UnsealedPlan)?;
        if phase.is_terminal() && self.outcome.is_none() {
            return Err(SkillReplayError::MissingTerminal);
        }
        Ok(SkillReplaySummary {
            completed_primary_steps: PlanStepCount::new(self.completed),
            events_replayed: self.events_replayed,
            invocation_id: header.invocation_id,
            outcome: self.outcome,
            phase,
            root_execution_id: self.root_execution_id,
        })
    }
}

fn mapping_conflicts(
    left: &BoundMotionPlanStepEvidence,
    right: &BoundMotionPlanStepEvidence,
) -> bool {
    let left_children = [Some(left.primary()), left.recovery()];
    let right_children = [Some(right.primary()), right.recovery()];
    left_children.into_iter().flatten().any(|left| {
        right_children.into_iter().flatten().any(|right| {
            left.reservation().execution_id() == right.reservation().execution_id()
                || left.reservation().intent_id() == right.reservation().intent_id()
        })
    })
}

fn phase_outcome(phase: Option<SkillRunPhase>) -> Option<SkillRunOutcome> {
    match phase? {
        SkillRunPhase::Succeeded => Some(SkillRunOutcome::Succeeded),
        SkillRunPhase::Failed => Some(SkillRunOutcome::Failed),
        SkillRunPhase::FailedRecovered => Some(SkillRunOutcome::FailedRecovered),
        SkillRunPhase::RecoveryFailed => Some(SkillRunOutcome::RecoveryFailed),
        SkillRunPhase::Cancelled => Some(SkillRunOutcome::Cancelled),
        SkillRunPhase::LeaseExpired => Some(SkillRunOutcome::LeaseExpired),
        SkillRunPhase::DeadlineReached => Some(SkillRunOutcome::DeadlineReached),
        SkillRunPhase::NeedsIntervention => Some(SkillRunOutcome::NeedsIntervention),
        _ => None,
    }
}
