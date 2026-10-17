use std::{error::Error, fmt};

use kinetra_core::{
    BoundMotionChildEvidence, BoundMotionPlanStepEvidence, CapabilityId, ChildIdentityReservation,
    ChildRole, ExecutionEventPayload, ExecutionId, IntentId, MotionIntent, PlanStepCount,
    PlanStepIndex, RecoveryDirective, SkillDescriptor, SkillPlan, SkillRunIdentity, Timestamp,
};

/// Immutable child selected from a sealed plan and trusted reservation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundChild<I> {
    capability_id: CapabilityId,
    intent: I,
    reservation: ChildIdentityReservation,
}

impl<I> BoundChild<I> {
    /// Returns the capability that must be freshly admitted.
    #[must_use]
    pub const fn capability_id(&self) -> CapabilityId {
        self.capability_id
    }
    /// Borrows the exact typed intent sealed during binding.
    #[must_use]
    pub const fn intent(&self) -> &I {
        &self.intent
    }
    /// Returns the trusted child identity reservation.
    #[must_use]
    pub const fn reservation(&self) -> ChildIdentityReservation {
        self.reservation
    }
}

/// Atomically validated immutable plan plus child identities.
#[derive(Debug)]
pub struct BoundSkillPlan<I> {
    descriptor: SkillDescriptor,
    identity: SkillRunIdentity,
    plan: SkillPlan<I>,
    reservations: Box<[ChildIdentityReservation]>,
}

impl<I> BoundSkillPlan<I> {
    /// Binds an exact reservation to every primary and declared recovery.
    ///
    /// # Errors
    ///
    /// Returns [`PlanBindingError`] without producing a partial binding when
    /// metadata, order, counts, roles, or identities are invalid.
    pub fn bind(
        identity: SkillRunIdentity,
        descriptor: SkillDescriptor,
        plan: SkillPlan<I>,
        reservations: &[ChildIdentityReservation],
    ) -> Result<Self, PlanBindingError> {
        if descriptor.skill_id() != identity.skill_id()
            || descriptor.revision() != identity.revision()
        {
            return Err(PlanBindingError::SkillMismatch);
        }
        if reservations.len() != plan.executable_child_count() {
            return Err(PlanBindingError::ReservationCountMismatch {
                expected: plan.executable_child_count(),
                actual: reservations.len(),
            });
        }
        for (position, reservation) in reservations.iter().copied().enumerate() {
            if reservation.execution_id() == identity.root_execution_id() {
                return Err(PlanBindingError::RootExecutionReused);
            }
            for previous in &reservations[..position] {
                if previous.execution_id() == reservation.execution_id() {
                    return Err(PlanBindingError::DuplicateExecution(
                        reservation.execution_id(),
                    ));
                }
                if previous.intent_id() == reservation.intent_id() {
                    return Err(PlanBindingError::DuplicateIntent(reservation.intent_id()));
                }
            }
        }
        let mut position = 0_usize;
        for (step_index, step) in plan.steps() {
            require_reservation(
                reservations.get(position),
                step_index,
                ChildRole::Primary,
                position,
            )?;
            position += 1;
            if matches!(step.recovery(), RecoveryDirective::Recover { .. }) {
                require_reservation(
                    reservations.get(position),
                    step_index,
                    ChildRole::Recovery,
                    position,
                )?;
                position += 1;
            }
        }
        Ok(Self {
            descriptor,
            identity,
            plan,
            reservations: reservations.into(),
        })
    }

    /// Returns immutable parent identity.
    #[must_use]
    pub const fn identity(&self) -> SkillRunIdentity {
        self.identity
    }
    /// Returns immutable discovery metadata.
    #[must_use]
    pub const fn descriptor(&self) -> &SkillDescriptor {
        &self.descriptor
    }
    /// Returns the bounded primary count.
    #[must_use]
    pub const fn primary_count(&self) -> PlanStepCount {
        self.plan.primary_count()
    }
    /// Borrows exact reservations in primary-then-recovery order.
    #[must_use]
    pub fn reservations(&self) -> &[ChildIdentityReservation] {
        &self.reservations
    }

    /// Produces exact Copy evidence for the bounded parent declaration.
    #[must_use]
    pub fn proposed_event(&self, proposed_at: Timestamp) -> ExecutionEventPayload {
        let identity = self.identity;
        ExecutionEventPayload::SkillPlanProposed {
            invocation_id: identity.invocation_id(),
            skill_id: identity.skill_id(),
            revision: identity.revision(),
            principal_id: identity.principal_id(),
            session_id: identity.session_id(),
            invoked_at: identity.invoked_at(),
            cancellation_support: self.descriptor.cancellation_support(),
            primary_count: self.plan.primary_count(),
            executable_child_count: self.plan.executable_child_count(),
            deadline: identity.deadline(),
            proposed_at,
        }
    }

    /// Produces the seal event emitted after all step mappings.
    #[must_use]
    pub fn sealed_event(&self, sealed_at: Timestamp) -> ExecutionEventPayload {
        ExecutionEventPayload::SkillPlanSealed {
            invocation_id: self.identity.invocation_id(),
            sealed_at,
        }
    }

    pub(in crate::semantic) fn child(
        &self,
        step_index: PlanStepIndex,
        role: ChildRole,
    ) -> Option<BoundChild<I>>
    where
        I: Copy,
    {
        let step = self.plan.step(step_index)?;
        let reservation = self
            .reservations
            .iter()
            .copied()
            .find(|candidate| candidate.step() == step_index && candidate.role() == role)?;
        match role {
            ChildRole::Primary => Some(BoundChild {
                capability_id: step.capability_id(),
                intent: *step.intent(),
                reservation,
            }),
            ChildRole::Recovery => match step.recovery() {
                RecoveryDirective::Abort => None,
                RecoveryDirective::Recover {
                    capability_id,
                    intent,
                } => Some(BoundChild {
                    capability_id: *capability_id,
                    intent: *intent,
                    reservation,
                }),
            },
        }
    }

    pub(super) fn has_recovery(&self, step: PlanStepIndex) -> bool {
        self.plan
            .step(step)
            .is_some_and(|step| matches!(step.recovery(), RecoveryDirective::Recover { .. }))
    }
}

impl BoundSkillPlan<MotionIntent> {
    /// Returns exact typed Copy evidence for one sealed motion step.
    #[must_use]
    pub fn motion_step_evidence(&self, step: PlanStepIndex) -> Option<BoundMotionPlanStepEvidence> {
        let primary = self.child(step, ChildRole::Primary)?;
        let recovery = self.child(step, ChildRole::Recovery);
        Some(BoundMotionPlanStepEvidence::new(
            self.identity.root_execution_id(),
            step,
            BoundMotionChildEvidence::new(
                primary.reservation,
                primary.capability_id,
                primary.intent,
            ),
            recovery.map(|child| {
                BoundMotionChildEvidence::new(child.reservation, child.capability_id, child.intent)
            }),
        ))
    }

    /// Produces the exact typed binding event for one motion step.
    #[must_use]
    pub fn motion_step_bound_event(
        &self,
        step: PlanStepIndex,
        bound_at: Timestamp,
    ) -> Option<ExecutionEventPayload> {
        self.motion_step_evidence(step)
            .map(|evidence| ExecutionEventPayload::SkillPlanStepBound { evidence, bound_at })
    }
}

fn require_reservation(
    reservation: Option<&ChildIdentityReservation>,
    expected_step: PlanStepIndex,
    expected_role: ChildRole,
    position: usize,
) -> Result<(), PlanBindingError> {
    let reservation = reservation.ok_or(PlanBindingError::MissingReservation { position })?;
    if reservation.step() != expected_step || reservation.role() != expected_role {
        return Err(PlanBindingError::ReservationOrderMismatch {
            position,
            expected_step,
            expected_role,
            actual_step: reservation.step(),
            actual_role: reservation.role(),
        });
    }
    Ok(())
}

/// Failure to atomically bind a plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanBindingError {
    /// Descriptor and root skill identity differ.
    SkillMismatch,
    /// Root execution identity was reused for a child.
    RootExecutionReused,
    /// Two children share one execution identity.
    DuplicateExecution(ExecutionId),
    /// Two children share one intent identity.
    DuplicateIntent(IntentId),
    /// Reservation count differs from primary-plus-recovery count.
    ReservationCountMismatch {
        /// Primary-plus-recovery count required by the plan.
        expected: usize,
        /// Reservation count supplied by trusted allocation.
        actual: usize,
    },
    /// An expected ordered reservation is absent.
    MissingReservation {
        /// Deterministic reservation position.
        position: usize,
    },
    /// Reservation step or role differs from deterministic plan order.
    ReservationOrderMismatch {
        /// Deterministic reservation position.
        position: usize,
        /// Expected primary index.
        expected_step: PlanStepIndex,
        /// Expected child role.
        expected_role: ChildRole,
        /// Supplied primary index.
        actual_step: PlanStepIndex,
        /// Supplied child role.
        actual_role: ChildRole,
    },
}

impl fmt::Display for PlanBindingError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid skill plan binding: {self:?}")
    }
}
impl Error for PlanBindingError {}
