use std::{error::Error, fmt};

use crate::{CapabilityId, SkillDescriptor};

/// Non-zero upper bound for all executable children in one skill plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SkillPlanLimit(usize);

impl SkillPlanLimit {
    /// Creates a non-zero plan limit.
    ///
    /// # Errors
    ///
    /// Returns [`SkillPlanError::ZeroLimit`] when `value` is zero.
    pub const fn new(value: usize) -> Result<Self, SkillPlanError> {
        if value == 0 {
            Err(SkillPlanError::ZeroLimit)
        } else {
            Ok(Self(value))
        }
    }

    /// Returns the maximum primary-plus-recovery child count.
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

/// Stable zero-based position of a primary plan step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlanStepIndex(usize);

impl PlanStepIndex {
    /// Creates an index from its stable numeric representation.
    #[must_use]
    pub const fn new(value: usize) -> Self {
        Self(value)
    }

    /// Returns the zero-based numeric representation.
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

/// Bounded number of primary steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlanStepCount(usize);

impl PlanStepCount {
    /// Creates a count from a value already bounded by a plan limit.
    #[must_use]
    pub const fn new(value: usize) -> Self {
        Self(value)
    }

    /// Returns the numeric count.
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

/// Declared handling after one primary child fails safely.
#[derive(Debug, Clone, PartialEq)]
pub enum RecoveryDirective<I> {
    /// Terminate the parent without another physical effect.
    Abort,
    /// Run one separately admitted recovery intent.
    Recover {
        /// Capability required by the recovery intent.
        capability_id: CapabilityId,
        /// Typed forward recovery intent.
        intent: I,
    },
}

/// One ordered primary intent and its optional recovery declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanStep<I> {
    capability_id: CapabilityId,
    intent: I,
    recovery: RecoveryDirective<I>,
}

impl<I> PlanStep<I> {
    /// Creates one typed primary step.
    #[must_use]
    pub const fn new(
        capability_id: CapabilityId,
        intent: I,
        recovery: RecoveryDirective<I>,
    ) -> Self {
        Self {
            capability_id,
            intent,
            recovery,
        }
    }

    /// Returns the primary capability identity.
    #[must_use]
    pub const fn capability_id(&self) -> CapabilityId {
        self.capability_id
    }

    /// Borrows the typed primary intent.
    #[must_use]
    pub const fn intent(&self) -> &I {
        &self.intent
    }

    /// Borrows the declared failure handling.
    #[must_use]
    pub const fn recovery(&self) -> &RecoveryDirective<I> {
        &self.recovery
    }
}

/// Preallocated builder for one ordered multi-intent plan.
#[derive(Debug)]
pub struct SkillPlanBuilder<'a, I> {
    descriptor: &'a SkillDescriptor,
    executable_children: usize,
    len: usize,
    limit: SkillPlanLimit,
    slots: Box<[Option<PlanStep<I>>]>,
}

impl<'a, I> SkillPlanBuilder<'a, I> {
    /// Allocates all primary slots before plan construction begins.
    #[must_use]
    pub fn new(limit: SkillPlanLimit, descriptor: &'a SkillDescriptor) -> Self {
        Self {
            descriptor,
            executable_children: 0,
            len: 0,
            limit,
            slots: (0..limit.get()).map(|_| None).collect(),
        }
    }

    /// Appends one primary in deterministic execution order.
    ///
    /// # Errors
    ///
    /// Rejects undeclared capabilities or primary-plus-recovery overflow
    /// without changing the builder.
    pub fn push(&mut self, step: PlanStep<I>) -> Result<PlanStepIndex, SkillPlanError> {
        if !self.descriptor.requires(step.capability_id()) {
            return Err(SkillPlanError::UndeclaredCapability(step.capability_id()));
        }
        let child_count = match step.recovery() {
            RecoveryDirective::Abort => 1,
            RecoveryDirective::Recover { capability_id, .. } => {
                if !self.descriptor.requires(*capability_id) {
                    return Err(SkillPlanError::UndeclaredCapability(*capability_id));
                }
                2
            }
        };
        let next_children = self.executable_children.checked_add(child_count).ok_or(
            SkillPlanError::CapacityExceeded {
                required: usize::MAX,
                limit: self.limit.get(),
            },
        )?;
        if next_children > self.limit.get() || self.len == self.slots.len() {
            return Err(SkillPlanError::CapacityExceeded {
                required: next_children,
                limit: self.limit.get(),
            });
        }
        let index = PlanStepIndex::new(self.len);
        self.slots[self.len] = Some(step);
        self.len += 1;
        self.executable_children = next_children;
        Ok(index)
    }

    /// Seals the immutable ordered plan.
    ///
    /// # Errors
    ///
    /// Returns [`SkillPlanError::TooFewPrimarySteps`] for fewer than two
    /// primaries.
    pub fn finish(mut self) -> Result<SkillPlan<I>, SkillPlanError> {
        if self.len < 2 {
            return Err(SkillPlanError::TooFewPrimarySteps { actual: self.len });
        }
        for slot in &mut self.slots[self.len..] {
            *slot = None;
        }
        Ok(SkillPlan {
            executable_children: self.executable_children,
            len: self.len,
            limit: self.limit,
            slots: self.slots,
        })
    }
}

/// Immutable bounded ordered plan produced by a planned skill.
#[derive(Debug)]
pub struct SkillPlan<I> {
    executable_children: usize,
    len: usize,
    limit: SkillPlanLimit,
    slots: Box<[Option<PlanStep<I>>]>,
}

impl<I> SkillPlan<I> {
    /// Seals one primary without recovery for a fresh autonomous decision.
    ///
    /// This explicit entry does not relax the multi-intent builder's minimum.
    /// It binds no authority, lease or physical execution permission.
    ///
    /// # Errors
    /// Rejects a capability absent from the original skill descriptor.
    pub fn single(
        descriptor: &SkillDescriptor,
        capability_id: CapabilityId,
        intent: I,
    ) -> Result<Self, SkillPlanError> {
        if !descriptor.requires(capability_id) {
            return Err(SkillPlanError::UndeclaredCapability(capability_id));
        }
        Ok(Self {
            executable_children: 1,
            len: 1,
            limit: SkillPlanLimit::new(1)?,
            slots: vec![Some(PlanStep::new(
                capability_id,
                intent,
                RecoveryDirective::Abort,
            ))]
            .into_boxed_slice(),
        })
    }

    /// Returns a primary step by stable index.
    #[must_use]
    pub fn step(&self, index: PlanStepIndex) -> Option<&PlanStep<I>> {
        self.slots.get(index.get()).and_then(Option::as_ref)
    }

    /// Iterates primary steps in exact activation order.
    pub fn steps(&self) -> impl Iterator<Item = (PlanStepIndex, &PlanStep<I>)> {
        self.slots[..self.len]
            .iter()
            .enumerate()
            .filter_map(|(index, step)| step.as_ref().map(|step| (PlanStepIndex::new(index), step)))
    }

    /// Returns the number of primary steps.
    #[must_use]
    pub const fn primary_count(&self) -> PlanStepCount {
        PlanStepCount::new(self.len)
    }

    /// Returns the number of all executable primary and recovery children.
    #[must_use]
    pub const fn executable_child_count(&self) -> usize {
        self.executable_children
    }

    /// Returns the fixed construction limit.
    #[must_use]
    pub const fn limit(&self) -> SkillPlanLimit {
        self.limit
    }
}

/// Failure to build a bounded ordered plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillPlanError {
    /// A zero limit cannot admit any executable child.
    ZeroLimit,
    /// Multi-intent plans contain at least two primaries.
    TooFewPrimarySteps {
        /// Actual primary count.
        actual: usize,
    },
    /// Primary-plus-recovery children exceed the fixed bound.
    CapacityExceeded {
        /// Required executable child count.
        required: usize,
        /// Configured executable child limit.
        limit: usize,
    },
    /// A primary or recovery uses an undeclared dependency.
    UndeclaredCapability(CapabilityId),
}

impl fmt::Display for SkillPlanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroLimit => formatter.write_str("skill plan limit must be non-zero"),
            Self::TooFewPrimarySteps { actual } => write!(
                formatter,
                "multi-intent plan requires at least two primaries, got {actual}"
            ),
            Self::CapacityExceeded { required, limit } => write!(
                formatter,
                "plan requires {required} executable children but limit is {limit}"
            ),
            Self::UndeclaredCapability(id) => {
                write!(formatter, "plan uses undeclared capability {id}")
            }
        }
    }
}

impl Error for SkillPlanError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CancellationSupport, SkillId, SkillRequirementLimit, SkillRevision};

    fn descriptor() -> SkillDescriptor {
        SkillDescriptor::new(
            SkillId::from_u128(1),
            SkillRevision::new(1).expect("non-zero"),
            &[CapabilityId::from_u128(10), CapabilityId::from_u128(11)],
            SkillRequirementLimit::new(2).expect("non-zero"),
            CancellationSupport::Supported,
        )
        .expect("valid descriptor")
    }

    #[test]
    fn single_plan_is_explicit_bounded_and_checks_original_capabilities() {
        let descriptor = descriptor();
        let plan =
            SkillPlan::single(&descriptor, CapabilityId::from_u128(10), 7_u8).expect("single");
        assert_eq!(plan.primary_count().get(), 1);
        assert_eq!(plan.executable_child_count(), 1);
        assert_eq!(plan.limit().get(), 1);
        assert_eq!(
            *plan.step(PlanStepIndex::new(0)).expect("primary").intent(),
            7
        );
        assert!(plan.step(PlanStepIndex::new(1)).is_none());
        assert!(matches!(
            SkillPlan::single(&descriptor, CapabilityId::from_u128(12), 7_u8),
            Err(SkillPlanError::UndeclaredCapability(_))
        ));
        let mut builder = SkillPlanBuilder::new(SkillPlanLimit::new(1).expect("one"), &descriptor);
        builder
            .push(PlanStep::new(
                CapabilityId::from_u128(10),
                7_u8,
                RecoveryDirective::Abort,
            ))
            .expect("fits");
        assert!(matches!(
            builder.finish(),
            Err(SkillPlanError::TooFewPrimarySteps { actual: 1 })
        ));
    }
    #[test]
    fn plan_is_bounded_by_primary_and_recovery_children() {
        let descriptor = descriptor();
        let mut builder =
            SkillPlanBuilder::new(SkillPlanLimit::new(3).expect("non-zero"), &descriptor);
        builder
            .push(PlanStep::new(
                CapabilityId::from_u128(10),
                1_u8,
                RecoveryDirective::Recover {
                    capability_id: CapabilityId::from_u128(11),
                    intent: 2,
                },
            ))
            .expect("two children fit");
        builder
            .push(PlanStep::new(
                CapabilityId::from_u128(10),
                3,
                RecoveryDirective::Abort,
            ))
            .expect("third child fits");
        let plan = builder.finish().expect("two primaries");
        assert_eq!(plan.primary_count().get(), 2);
        assert_eq!(plan.executable_child_count(), 3);
    }

    #[test]
    fn overflow_does_not_partially_append() {
        let descriptor = descriptor();
        let mut builder =
            SkillPlanBuilder::new(SkillPlanLimit::new(2).expect("non-zero"), &descriptor);
        builder
            .push(PlanStep::new(
                CapabilityId::from_u128(10),
                1_u8,
                RecoveryDirective::Abort,
            ))
            .expect("first fits");
        let error = builder
            .push(PlanStep::new(
                CapabilityId::from_u128(10),
                2,
                RecoveryDirective::Recover {
                    capability_id: CapabilityId::from_u128(11),
                    intent: 3,
                },
            ))
            .expect_err("two more exceed limit");
        assert_eq!(
            error,
            SkillPlanError::CapacityExceeded {
                required: 3,
                limit: 2
            }
        );
        assert_eq!(builder.len, 1);
    }

    #[test]
    fn one_primary_is_not_a_multi_intent_plan() {
        let descriptor = descriptor();
        let mut builder =
            SkillPlanBuilder::new(SkillPlanLimit::new(2).expect("non-zero"), &descriptor);
        builder
            .push(PlanStep::new(
                CapabilityId::from_u128(10),
                1_u8,
                RecoveryDirective::Abort,
            ))
            .expect("fits");
        assert_eq!(
            builder.finish().expect_err("one primary rejected"),
            SkillPlanError::TooFewPrimarySteps { actual: 1 }
        );
    }
}
