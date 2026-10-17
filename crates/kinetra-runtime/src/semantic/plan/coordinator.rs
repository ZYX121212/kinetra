use std::{error::Error, fmt};

use kinetra_core::{
    CancellationSupport, CapabilityAvailability, CapabilityId, ChildIdentityReservation,
    ChildLedgerEntry, ChildRole, ChildStatus, ExecutionEventPayload, ExecutionId, IntentProposal,
    IntentProposalError, ParentStopCause, PlanStepCount, PlanStepIndex, PrincipalId, SessionId,
    SkillContext, SkillContextError, SkillProgressError, SkillProgressVersion, SkillRunOutcome,
    SkillRunPhase, SkillRunProgress, SkillRunReceipt, TimeError, Timestamp,
};

use super::{
    BoundChild, BoundSkillPlan, ChildSettlement, ChildSettlementKind, SkillPlanCancellationRequest,
    SkillRunLease, SkillRunLeaseError,
};

#[derive(Debug, Clone, Copy)]
struct ActiveChild {
    reservation: ChildIdentityReservation,
}

/// Fixed-capacity synchronous coordinator for one sealed ordered plan.
#[derive(Debug)]
pub struct SkillPlanCoordinator<I> {
    active: Option<ActiveChild>,
    bound: BoundSkillPlan<I>,
    completed_primary: usize,
    failed_primary: Option<PlanStepIndex>,
    last_transition_at: Timestamp,
    lease: SkillRunLease,
    ledger: Box<[ChildLedgerEntry]>,
    next_primary: usize,
    phase: SkillRunPhase,
    version: SkillProgressVersion,
}

impl<I: Copy> SkillPlanCoordinator<I> {
    /// Creates a ready coordinator after matching the lease to the bound root.
    ///
    /// # Errors
    ///
    /// Rejects a lease for another parent or a lease not live at `now`.
    pub fn new(
        bound: BoundSkillPlan<I>,
        lease: SkillRunLease,
        now: Timestamp,
    ) -> Result<Self, SkillCoordinatorError> {
        if lease.identity() != bound.identity() {
            return Err(SkillCoordinatorError::LeaseIdentityMismatch);
        }
        if !lease
            .is_live_at(now)
            .map_err(SkillCoordinatorError::Lease)?
        {
            return Err(SkillCoordinatorError::ParentLeaseExpired);
        }
        if now.as_nanos() >= bound.identity().deadline().as_nanos() {
            return Err(SkillCoordinatorError::ParentDeadlineReached);
        }
        let ledger = bound
            .reservations()
            .iter()
            .copied()
            .map(|reservation| ChildLedgerEntry::new(reservation, ChildStatus::NotStarted))
            .collect();
        Ok(Self {
            active: None,
            bound,
            completed_primary: 0,
            failed_primary: None,
            last_transition_at: now,
            lease,
            ledger,
            next_primary: 0,
            phase: SkillRunPhase::Ready,
            version: SkillProgressVersion::INITIAL,
        })
    }

    /// Activates the next primary after fresh capability admission.
    ///
    /// # Errors
    ///
    /// Rejects an illegal phase, expired parent lifetime, missing binding, or
    /// unavailable/mismatched child admission evidence without activation.
    pub fn activate_next(
        &mut self,
        availability: CapabilityAvailability,
        activated_at: Timestamp,
    ) -> Result<IntentProposal<I>, SkillCoordinatorError> {
        if self.phase != SkillRunPhase::Ready || self.active.is_some() {
            return Err(SkillCoordinatorError::InvalidPhase(self.phase));
        }
        self.require_lifetime(activated_at)?;
        let step = PlanStepIndex::new(self.next_primary);
        let child = self.bound.child(step, ChildRole::Primary).ok_or(
            SkillCoordinatorError::MissingBoundChild {
                step,
                role: ChildRole::Primary,
            },
        )?;
        let proposal = self.propose_child(child, availability, activated_at)?;
        self.mark_active(
            child.reservation(),
            SkillRunPhase::Executing {
                step,
                child: child.reservation().execution_id(),
            },
            activated_at,
        )?;
        Ok(proposal)
    }

    /// Activates the declared recovery after fresh capability admission.
    ///
    /// # Errors
    ///
    /// Rejects an illegal phase, expired parent lifetime, missing recovery, or
    /// unavailable/mismatched child admission evidence without activation.
    pub fn activate_recovery(
        &mut self,
        availability: CapabilityAvailability,
        activated_at: Timestamp,
    ) -> Result<IntentProposal<I>, SkillCoordinatorError> {
        let SkillRunPhase::RecoveryPending { failed_step } = self.phase else {
            return Err(SkillCoordinatorError::InvalidPhase(self.phase));
        };
        self.require_lifetime(activated_at)?;
        let child = self.bound.child(failed_step, ChildRole::Recovery).ok_or(
            SkillCoordinatorError::MissingBoundChild {
                step: failed_step,
                role: ChildRole::Recovery,
            },
        )?;
        let proposal = self.propose_child(child, availability, activated_at)?;
        self.mark_active(
            child.reservation(),
            SkillRunPhase::Recovering {
                failed_step,
                child: child.reservation().execution_id(),
            },
            activated_at,
        )?;
        Ok(proposal)
    }

    /// Applies trusted physical settlement to the only active child.
    ///
    /// # Errors
    ///
    /// Rejects absent/mismatched active identity or incoherent settlement time
    /// without advancing another child.
    pub fn settle_active(
        &mut self,
        settlement: ChildSettlement,
    ) -> Result<(), SkillCoordinatorError> {
        let active = self.active.ok_or(SkillCoordinatorError::NoActiveChild)?;
        if active.reservation.execution_id() != settlement.execution_id() {
            return Err(SkillCoordinatorError::SettlementExecutionMismatch);
        }
        if active.reservation.intent_id() != settlement.intent_id() {
            return Err(SkillCoordinatorError::SettlementIntentMismatch);
        }
        settlement
            .settled_at()
            .checked_duration_since(self.last_transition_at)
            .map_err(SkillCoordinatorError::InvalidTransitionTime)?;
        let role = active.reservation.role();
        let step = active.reservation.step();
        if matches!(
            settlement.kind(),
            ChildSettlementKind::PhysicalStateUncertain
        ) {
            self.set_ledger(active.reservation, ChildStatus::Uncertain)?;
            return self.finish(SkillRunPhase::NeedsIntervention, settlement.settled_at());
        }
        if let SkillRunPhase::Cancelling { cause, .. } = self.phase {
            let status = if matches!(settlement.kind(), ChildSettlementKind::VerifiedSuccess) {
                ChildStatus::Succeeded
            } else {
                ChildStatus::Cancelled
            };
            self.set_ledger(active.reservation, status)?;
            let terminal = match cause {
                ParentStopCause::Requested(_) => SkillRunPhase::Cancelled,
                ParentStopCause::LeaseExpired => SkillRunPhase::LeaseExpired,
                ParentStopCause::DeadlineReached => SkillRunPhase::DeadlineReached,
            };
            return self.finish(terminal, settlement.settled_at());
        }
        match (role, settlement.kind()) {
            (ChildRole::Primary, ChildSettlementKind::VerifiedSuccess) => {
                self.set_ledger(active.reservation, ChildStatus::Succeeded)?;
                self.completed_primary += 1;
                self.next_primary += 1;
                if self.next_primary == self.bound.primary_count().get() {
                    self.finish(SkillRunPhase::Succeeded, settlement.settled_at())
                } else {
                    self.transition(SkillRunPhase::Ready, settlement.settled_at())
                }
            }
            (
                ChildRole::Primary,
                ChildSettlementKind::VerifiedSafeFailure
                | ChildSettlementKind::FailedBeforePhysicalEffect
                | ChildSettlementKind::VerifiedFallback,
            ) => {
                self.set_ledger(active.reservation, ChildStatus::Failed)?;
                self.failed_primary = Some(step);
                if self.bound.has_recovery(step) {
                    self.transition(
                        SkillRunPhase::RecoveryPending { failed_step: step },
                        settlement.settled_at(),
                    )
                } else {
                    self.finish(SkillRunPhase::Failed, settlement.settled_at())
                }
            }
            (ChildRole::Recovery, ChildSettlementKind::VerifiedSuccess) => {
                self.set_ledger(active.reservation, ChildStatus::Succeeded)?;
                self.finish(SkillRunPhase::FailedRecovered, settlement.settled_at())
            }
            (
                ChildRole::Recovery,
                ChildSettlementKind::VerifiedSafeFailure
                | ChildSettlementKind::FailedBeforePhysicalEffect
                | ChildSettlementKind::VerifiedFallback,
            ) => {
                self.set_ledger(active.reservation, ChildStatus::Failed)?;
                self.finish(SkillRunPhase::RecoveryFailed, settlement.settled_at())
            }
            (_, ChildSettlementKind::PhysicalStateUncertain) => unreachable!("handled above"),
        }
    }

    /// Accepts an authenticated owner cancellation and closes future admission.
    ///
    /// # Errors
    ///
    /// Rejects wrong ownership, stale lease, unsupported cancellation, or an
    /// illegal phase without mutating the active run.
    pub fn request_cancellation(
        &mut self,
        request: SkillPlanCancellationRequest,
    ) -> Result<Option<ExecutionId>, SkillCoordinatorError> {
        if self.phase.is_terminal() || matches!(self.phase, SkillRunPhase::Cancelling { .. }) {
            return Err(SkillCoordinatorError::InvalidPhase(self.phase));
        }
        let identity = self.bound.identity();
        if request.root_execution_id != identity.root_execution_id() {
            return Err(SkillCoordinatorError::WrongCancellationRoot);
        }
        if request.invocation_id != identity.invocation_id() {
            return Err(SkillCoordinatorError::WrongCancellationInvocation);
        }
        if request.principal_id != identity.principal_id() {
            return Err(SkillCoordinatorError::WrongCancellationPrincipal);
        }
        if request.session_id != identity.session_id() {
            return Err(SkillCoordinatorError::WrongCancellationSession);
        }
        if self.bound.descriptor().cancellation_support() != CancellationSupport::Supported {
            return Err(SkillCoordinatorError::CancellationUnsupported);
        }
        if !self
            .lease
            .is_live_at(request.requested_at())
            .map_err(SkillCoordinatorError::Lease)?
        {
            return Err(SkillCoordinatorError::ParentLeaseExpired);
        }
        request
            .requested_at()
            .checked_duration_since(self.last_transition_at)
            .map_err(SkillCoordinatorError::InvalidTransitionTime)?;
        let active_child = self.active.map(|active| active.reservation.execution_id());
        if active_child.is_some() {
            self.transition(
                SkillRunPhase::Cancelling {
                    active_child,
                    cause: ParentStopCause::Requested(request.reason()),
                },
                request.requested_at(),
            )?;
        } else {
            self.finish(SkillRunPhase::Cancelled, request.requested_at())?;
        }
        Ok(active_child)
    }

    /// Observes lease/deadline boundaries and returns an active child to stop.
    ///
    /// # Errors
    ///
    /// Rejects an incoherent observation time or progress overflow.
    pub fn observe_time(
        &mut self,
        now: Timestamp,
    ) -> Result<Option<ExecutionId>, SkillCoordinatorError> {
        if self.phase.is_terminal() {
            return Ok(None);
        }
        if let SkillRunPhase::Cancelling { active_child, .. } = self.phase {
            return Ok(active_child);
        }
        now.checked_duration_since(self.last_transition_at)
            .map_err(SkillCoordinatorError::InvalidTransitionTime)?;
        let deadline = self.bound.identity().deadline();
        let lease_expired = now.as_nanos() >= self.lease.valid_until().as_nanos();
        let deadline_reached = now.as_nanos() >= deadline.as_nanos();
        if !lease_expired && !deadline_reached {
            return Ok(None);
        }
        let cause =
            if deadline_reached && deadline.as_nanos() <= self.lease.valid_until().as_nanos() {
                ParentStopCause::DeadlineReached
            } else {
                ParentStopCause::LeaseExpired
            };
        let active_child = self.active.map(|active| active.reservation.execution_id());
        if active_child.is_some() {
            self.transition(
                SkillRunPhase::Cancelling {
                    active_child,
                    cause,
                },
                now,
            )?;
        } else {
            let terminal = match cause {
                ParentStopCause::LeaseExpired => SkillRunPhase::LeaseExpired,
                ParentStopCause::DeadlineReached => SkillRunPhase::DeadlineReached,
                ParentStopCause::Requested(_) => unreachable!("time observation is not a request"),
            };
            self.finish(terminal, now)?;
        }
        Ok(active_child)
    }

    /// Renews the parent lease without changing progress state.
    ///
    /// # Errors
    ///
    /// Rejects terminal/cancelling phases, wrong ownership, late renewal,
    /// non-extending validity, or a validity beyond the parent deadline.
    pub fn renew_lease(
        &mut self,
        principal_id: PrincipalId,
        session_id: SessionId,
        received_at: Timestamp,
        valid_until: Timestamp,
    ) -> Result<(), SkillCoordinatorError> {
        if self.phase.is_terminal() || matches!(self.phase, SkillRunPhase::Cancelling { .. }) {
            return Err(SkillCoordinatorError::InvalidPhase(self.phase));
        }
        self.lease
            .renew(principal_id, session_id, received_at, valid_until)
            .map_err(SkillCoordinatorError::Lease)
    }

    /// Returns replay-equivalent progress without incrementing its version.
    #[must_use]
    pub fn progress(&self) -> SkillRunProgress {
        let current = match self.phase {
            SkillRunPhase::Executing { step, .. } => Some(step),
            SkillRunPhase::RecoveryPending { failed_step }
            | SkillRunPhase::Recovering { failed_step, .. } => Some(failed_step),
            _ => None,
        };
        SkillRunProgress::new(
            self.bound.identity().root_execution_id(),
            self.bound.identity().invocation_id(),
            self.version,
            self.last_transition_at,
            self.bound.primary_count(),
            PlanStepCount::new(self.completed_primary),
            current,
            self.failed_primary,
            self.phase,
        )
    }

    /// Returns the final bounded receipt only after a terminal transition.
    #[must_use]
    pub fn receipt(&self) -> Option<SkillRunReceipt> {
        let outcome = phase_outcome(self.phase)?;
        Some(SkillRunReceipt::new(
            self.bound.identity().root_execution_id(),
            self.bound.identity().invocation_id(),
            outcome,
            self.last_transition_at,
            PlanStepCount::new(self.completed_primary),
            self.ledger.clone(),
        ))
    }

    /// Produces exact Copy evidence for the latest active-child transition.
    #[must_use]
    pub fn active_child_event(&self) -> Option<ExecutionEventPayload> {
        let active = self.active?;
        Some(ExecutionEventPayload::SkillChildActivated {
            invocation_id: self.bound.identity().invocation_id(),
            step: active.reservation.step(),
            role: active.reservation.role(),
            child_execution_id: active.reservation.execution_id(),
            child_intent_id: active.reservation.intent_id(),
            activated_at: self.last_transition_at,
        })
    }

    /// Produces exact Copy settlement evidence before applying it.
    ///
    /// # Errors
    ///
    /// Rejects evidence for another active execution or intent.
    pub fn child_settlement_event(
        &self,
        settlement: ChildSettlement,
    ) -> Result<ExecutionEventPayload, SkillCoordinatorError> {
        let active = self.active.ok_or(SkillCoordinatorError::NoActiveChild)?;
        if active.reservation.execution_id() != settlement.execution_id() {
            return Err(SkillCoordinatorError::SettlementExecutionMismatch);
        }
        if active.reservation.intent_id() != settlement.intent_id() {
            return Err(SkillCoordinatorError::SettlementIntentMismatch);
        }
        Ok(ExecutionEventPayload::SkillChildSettled {
            invocation_id: self.bound.identity().invocation_id(),
            step: active.reservation.step(),
            role: active.reservation.role(),
            child_execution_id: settlement.execution_id(),
            child_intent_id: settlement.intent_id(),
            settlement: settlement.kind(),
            settled_at: settlement.settled_at(),
        })
    }

    /// Produces the exact latest versioned progress event.
    #[must_use]
    pub fn progress_event(&self) -> ExecutionEventPayload {
        ExecutionEventPayload::SkillProgressed {
            progress: self.progress(),
        }
    }

    /// Produces lease-expiry or deadline-arrival evidence after time admission closes.
    #[must_use]
    pub fn runtime_stop_event(&self) -> Option<ExecutionEventPayload> {
        let (cause, detected_at) = match self.phase {
            SkillRunPhase::Cancelling { cause, .. } => (cause, self.last_transition_at),
            SkillRunPhase::LeaseExpired => (ParentStopCause::LeaseExpired, self.last_transition_at),
            SkillRunPhase::DeadlineReached => {
                (ParentStopCause::DeadlineReached, self.last_transition_at)
            }
            _ => return None,
        };
        match cause {
            ParentStopCause::LeaseExpired => Some(ExecutionEventPayload::SkillRunLeaseExpired {
                invocation_id: self.bound.identity().invocation_id(),
                valid_until: self.lease.valid_until(),
                detected_at,
            }),
            ParentStopCause::DeadlineReached => {
                Some(ExecutionEventPayload::SkillRunDeadlineReached {
                    invocation_id: self.bound.identity().invocation_id(),
                    deadline: self.bound.identity().deadline(),
                    detected_at,
                })
            }
            ParentStopCause::Requested(_) => None,
        }
    }

    /// Produces the exact terminal parent summary when available.
    #[must_use]
    pub fn terminal_event(&self) -> Option<ExecutionEventPayload> {
        let receipt = self.receipt()?;
        Some(ExecutionEventPayload::SkillRunTerminal {
            invocation_id: receipt.invocation_id(),
            outcome: receipt.outcome(),
            completed_primary_steps: receipt.completed_primary_steps(),
            terminal_at: receipt.terminal_at(),
        })
    }

    fn require_lifetime(&mut self, now: Timestamp) -> Result<(), SkillCoordinatorError> {
        if self.observe_time(now)?.is_some() || self.phase.is_terminal() {
            return Err(match self.phase {
                SkillRunPhase::LeaseExpired
                | SkillRunPhase::Cancelling {
                    cause: ParentStopCause::LeaseExpired,
                    ..
                } => SkillCoordinatorError::ParentLeaseExpired,
                _ => SkillCoordinatorError::ParentDeadlineReached,
            });
        }
        Ok(())
    }

    fn propose_child(
        &self,
        child: BoundChild<I>,
        availability: CapabilityAvailability,
        at: Timestamp,
    ) -> Result<IntentProposal<I>, SkillCoordinatorError> {
        if availability.capability_id() != child.capability_id() {
            return Err(SkillCoordinatorError::CapabilityMismatch {
                expected: child.capability_id(),
                actual: availability.capability_id(),
            });
        }
        let identity = self.bound.identity();
        let context = SkillContext::new(
            identity.invocation_id(),
            child.reservation().execution_id(),
            child.reservation().intent_id(),
            identity.skill_id(),
            identity.revision(),
            identity.principal_id(),
            identity.session_id(),
            child.capability_id(),
            identity.invoked_at(),
            identity.deadline(),
            availability,
        )
        .map_err(SkillCoordinatorError::SkillContext)?;
        context
            .propose(self.bound.descriptor(), *child.intent(), at)
            .map_err(SkillCoordinatorError::IntentProposal)
    }

    fn mark_active(
        &mut self,
        reservation: ChildIdentityReservation,
        phase: SkillRunPhase,
        at: Timestamp,
    ) -> Result<(), SkillCoordinatorError> {
        self.set_ledger(reservation, ChildStatus::Active)?;
        self.active = Some(ActiveChild { reservation });
        self.transition(phase, at)
    }

    fn set_ledger(
        &mut self,
        reservation: ChildIdentityReservation,
        status: ChildStatus,
    ) -> Result<(), SkillCoordinatorError> {
        let entry = self
            .ledger
            .iter_mut()
            .find(|entry| entry.reservation() == reservation)
            .ok_or(SkillCoordinatorError::LedgerReservationMissing)?;
        *entry = ChildLedgerEntry::new(reservation, status);
        Ok(())
    }

    fn transition(
        &mut self,
        phase: SkillRunPhase,
        at: Timestamp,
    ) -> Result<(), SkillCoordinatorError> {
        at.checked_duration_since(self.last_transition_at)
            .map_err(SkillCoordinatorError::InvalidTransitionTime)?;
        self.version = self
            .version
            .checked_next()
            .map_err(SkillCoordinatorError::Progress)?;
        self.phase = phase;
        self.last_transition_at = at;
        if !matches!(
            phase,
            SkillRunPhase::Executing { .. }
                | SkillRunPhase::Recovering { .. }
                | SkillRunPhase::Cancelling {
                    active_child: Some(_),
                    ..
                }
        ) {
            self.active = None;
        }
        Ok(())
    }

    fn finish(&mut self, phase: SkillRunPhase, at: Timestamp) -> Result<(), SkillCoordinatorError> {
        debug_assert!(phase.is_terminal());
        self.transition(phase, at)
    }
}

fn phase_outcome(phase: SkillRunPhase) -> Option<SkillRunOutcome> {
    match phase {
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

/// Failure to advance a bounded parent coordinator.
#[derive(Debug)]
pub enum SkillCoordinatorError {
    /// Lease belongs to another parent run.
    LeaseIdentityMismatch,
    /// Parent lease is not live.
    ParentLeaseExpired,
    /// Parent deadline has been reached.
    ParentDeadlineReached,
    /// Lease validation or renewal failed.
    Lease(SkillRunLeaseError),
    /// Requested operation is illegal in the current phase.
    InvalidPhase(SkillRunPhase),
    /// Bound plan is missing the expected child.
    MissingBoundChild {
        /// Expected primary index.
        step: PlanStepIndex,
        /// Expected primary or recovery role.
        role: ChildRole,
    },
    /// Fresh availability names another capability.
    CapabilityMismatch {
        /// Capability sealed into the plan.
        expected: CapabilityId,
        /// Capability represented by fresh evidence.
        actual: CapabilityId,
    },
    /// Fresh skill context could not be formed.
    SkillContext(SkillContextError),
    /// Typed child proposal could not be admitted.
    IntentProposal(IntentProposalError),
    /// Coordinator has no active child to settle.
    NoActiveChild,
    /// Settlement belongs to another execution.
    SettlementExecutionMismatch,
    /// Settlement belongs to another intent.
    SettlementIntentMismatch,
    /// Transition time is incoherent.
    InvalidTransitionTime(TimeError),
    /// Ledger is missing a bound reservation.
    LedgerReservationMissing,
    /// Progress version overflowed.
    Progress(SkillProgressError),
    /// Cancellation root does not match.
    WrongCancellationRoot,
    /// Cancellation invocation does not match.
    WrongCancellationInvocation,
    /// Cancellation principal does not own the run.
    WrongCancellationPrincipal,
    /// Cancellation session does not own the run.
    WrongCancellationSession,
    /// Skill revision does not support client cancellation.
    CancellationUnsupported,
}

impl fmt::Display for SkillCoordinatorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "skill coordinator rejected transition: {self:?}")
    }
}
impl Error for SkillCoordinatorError {}
