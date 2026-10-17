use kinetra_core::{
    CapabilityId, MotionIntent, PlanStep, PlanarPose, PlannedSkill, RecoveryDirective,
    SkillDescriptor, SkillPlan, SkillPlanBuilder, SkillPlanError, SkillPlanLimit,
    SkillPlanningContext,
};

/// Bounded ordered target list for the initial multi-intent motion skill.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveSequenceInvocation {
    targets: Box<[PlanarPose]>,
}

impl MoveSequenceInvocation {
    /// Copies a bounded target list into immutable invocation storage.
    ///
    /// # Errors
    ///
    /// Rejects fewer than two targets or a count above `limit`.
    pub fn new(targets: &[PlanarPose], limit: SkillPlanLimit) -> Result<Self, SkillPlanError> {
        if targets.len() < 2 {
            return Err(SkillPlanError::TooFewPrimarySteps {
                actual: targets.len(),
            });
        }
        if targets.len() > limit.get() {
            return Err(SkillPlanError::CapacityExceeded {
                required: targets.len(),
                limit: limit.get(),
            });
        }
        Ok(Self {
            targets: targets.into(),
        })
    }

    /// Borrows targets in declared execution order.
    #[must_use]
    pub fn targets(&self) -> &[PlanarPose] {
        &self.targets
    }
}

/// Side-effect-free planned skill that emits ordered `MoveTo` intents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveSequenceSkill {
    capability_id: CapabilityId,
    descriptor: SkillDescriptor,
}

impl MoveSequenceSkill {
    /// Creates a sequence skill only for a declared capability dependency.
    ///
    /// # Errors
    ///
    /// Returns [`SkillPlanError::UndeclaredCapability`] when the descriptor
    /// does not declare `capability_id`.
    pub fn new(
        descriptor: SkillDescriptor,
        capability_id: CapabilityId,
    ) -> Result<Self, SkillPlanError> {
        if !descriptor.requires(capability_id) {
            return Err(SkillPlanError::UndeclaredCapability(capability_id));
        }
        Ok(Self {
            capability_id,
            descriptor,
        })
    }
}

impl PlannedSkill for MoveSequenceSkill {
    type Invocation = MoveSequenceInvocation;
    type Intent = MotionIntent;
    type Error = SkillPlanError;

    fn descriptor(&self) -> &SkillDescriptor {
        &self.descriptor
    }

    fn plan(
        &self,
        invocation: &Self::Invocation,
        context: SkillPlanningContext<'_>,
    ) -> Result<SkillPlan<Self::Intent>, Self::Error> {
        let mut builder = SkillPlanBuilder::new(context.limit(), &self.descriptor);
        for target in invocation.targets().iter().copied() {
            builder.push(PlanStep::new(
                self.capability_id,
                MotionIntent::MoveTo { target },
                RecoveryDirective::Abort,
            ))?;
        }
        builder.finish()
    }
}

#[cfg(test)]
mod tests {
    use kinetra_core::{
        CancellationSupport, ClockDomain, ExecutionId, FrameId, InvocationId, PrincipalId,
        SessionId, SkillId, SkillRequirementLimit, SkillRevision, Timestamp,
    };

    use super::*;

    const CAPABILITY: CapabilityId = CapabilityId::from_u128(1);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    fn descriptor() -> SkillDescriptor {
        SkillDescriptor::new(
            SkillId::from_u128(2),
            SkillRevision::new(1).expect("non-zero revision"),
            &[CAPABILITY],
            SkillRequirementLimit::new(1).expect("non-zero limit"),
            CancellationSupport::Supported,
        )
        .expect("valid descriptor")
    }

    fn pose(x: f64) -> PlanarPose {
        PlanarPose::new(FrameId::from_u128(3), x, 0.0, 0.0).expect("finite pose")
    }

    #[test]
    fn planned_motion_sequence_preserves_exact_target_order() {
        let limit = SkillPlanLimit::new(2).expect("non-zero limit");
        let invocation =
            MoveSequenceInvocation::new(&[pose(1.0), pose(2.0)], limit).expect("two targets fit");
        let context = SkillPlanningContext::new(
            InvocationId::from_u128(4),
            ExecutionId::from_u128(5),
            PrincipalId::from_u128(6),
            SessionId::from_u128(7),
            time(1),
            time(10),
            time(2),
            limit,
            &[],
        )
        .expect("empty advisory view is coherent");
        let plan = MoveSequenceSkill::new(descriptor(), CAPABILITY)
            .expect("declared capability")
            .plan(&invocation, context)
            .expect("bounded plan");
        let targets: Vec<_> = plan
            .steps()
            .map(|(_, step)| match step.intent() {
                MotionIntent::MoveTo { target } => *target,
                MotionIntent::Stop => panic!("sequence emits move intents"),
            })
            .collect();
        assert_eq!(targets, [pose(1.0), pose(2.0)]);
    }
}
