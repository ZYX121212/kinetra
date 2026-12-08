//! Startup allocation and ordinary semantic plan admission; never an actuator tick.
use super::{
    AutonomousSim, EVENT_CAPACITY, OwnerError, SOURCE_CAPACITY, STATE_TTL, STEP_WINDOW, STOP_MARGIN,
};
use kinetra_core::{
    AuthorityDecision, AuthorityEvaluation, AuthorityId, CancellationSupport, CapabilityDescriptor,
    CapabilityEvidence, CapabilityId, ChildIdentityReservation, ChildRole, ConfigurationRevision,
    Device, DeviceId, EpisodeId, EventId, ExecutionId, FrameId, Health, HealthStatus, IntentId,
    InvocationId, LifecycleState, MotionDevice, OperatingMode, OrphanBehavior, PermitUseLimit,
    PermitValidity, PlanStepIndex, PlanarPose, PolicyId, SafetyRuleId, SkillDescriptor, SkillId,
    SkillPlan, SkillRequirementLimit, SkillRevision, SkillRunIdentity, StateSnapshot,
    StateSourceId, StateVersion, TaskDeclaration, Timestamp, WorldEntityConfidence,
    WorldEntitySelection, WorldMotionIntent,
};
use kinetra_runtime::{
    AngularControllerConfig, BoundSkillPlan, BoundedEventRecorder, CapabilityRegistry,
    EventBufferCapacity, LinearControllerConfig, MotionAdmissionConfig, MotionSafetyRuntime,
    MotionVerificationConfig, MotionVerifier, MoveToPolicy, RegistryCapacity, SessionLease,
    SkillRunLease, TaskPlanCoordinator, TaskPlanError, VelocityLimitRule, VisitAndReturnEvaluator,
    VisitGoalConfig, WorkspaceLimitRule, WorldEntityCatalog, WorldMotionExecutionOrchestrator,
    WorldMotionProfile, WorldMotionProjection,
};
use kinetra_sim::SimMobileBase;
use std::{error::Error, time::Duration};

pub(super) fn build<T, E: Error + Send + Sync + 'static>(
    stage: &'static str,
    result: Result<T, E>,
) -> Result<T, OwnerError> {
    result.map_err(|source| OwnerError::Setup {
        stage,
        source: Box::new(source),
    })
}
pub(super) fn task_error(source: TaskPlanError) -> OwnerError {
    OwnerError::Setup {
        stage: "original task",
        source: Box::new(source),
    }
}
pub(super) fn verifier() -> Result<MotionVerifier, OwnerError> {
    Ok(MotionVerifier::new(build(
        "outcome limits",
        MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01),
    )?))
}
impl AutonomousSim {
    pub(super) fn new(declaration: TaskDeclaration) -> Result<Self, OwnerError> {
        let base = namespace(&declaration)?;
        let (capabilities, profile, goal_config) = replay_context(&declaration)?;
        let at = declaration.identity().declared_at();
        let map = FrameId::from_u128(base + 11);
        let body = FrameId::from_u128(base + 12);
        let device_id = DeviceId::from_u128(base + 10);
        let initial = build("initial pose", PlanarPose::new(map, 0.0, 0.0, 0.0))?;
        let device = build(
            "persistent device",
            SimMobileBase::new(device_id, map, body, initial, at),
        )?;
        let feedback = device.observe().map_err(OwnerError::Device)?;
        let anchor = build(
            "measured home",
            StateSnapshot::with_ttl(
                feedback,
                StateVersion::new(1),
                StateSourceId::from_u128(base + 13),
                feedback.observed_at(),
                STATE_TTL,
            ),
        )?;
        let goal = build(
            "original measured goal",
            VisitAndReturnEvaluator::new(declaration.clone(), anchor, goal_config),
        )?;
        let count = usize::from(declaration.limits().motion_attempts());
        let steps = (0..count)
            .map(|slot| step(base, slot, map, body, profile))
            .collect::<Result<Vec<_>, _>>()?
            .into_boxed_slice();
        let cap = capabilities
            .get(CapabilityId::from_u128(base + 15))
            .ok_or(OwnerError::Scope)?;
        let descriptor = build(
            "World skill",
            SkillDescriptor::new(
                SkillId::from_u128(base + 16),
                build("skill revision", SkillRevision::new(1))?,
                &[cap.capability_id()],
                build("skill requirements", SkillRequirementLimit::new(1))?,
                CancellationSupport::Supported,
            ),
        )?;
        let truth = [
            build("landmark one", PlanarPose::new(map, 0.3, 0.0, 0.0))?,
            build("landmark two", PlanarPose::new(map, 0.0, 0.3, 0.0))?,
            feedback.pose(),
        ];
        Ok(Self {
            base,
            task: TaskPlanCoordinator::new(declaration),
            goal,
            device,
            state_version: 1,
            world_version: 0,
            truth,
            catalog: build("truth catalog", WorldEntityCatalog::new())?,
            source: BoundedEventRecorder::new(
                EpisodeId::from_u128(base + 1),
                build("source capacity", EventBufferCapacity::new(SOURCE_CAPACITY))?,
            ),
            steps,
            active: None,
            retained_steps: 0,
            profile,
            capabilities,
            descriptor,
            goal_evidence: kinetra_protocol::TaskGoalEvidencePolicy::OriginalOutcome,
            goal_observations: vec![None; count].into_boxed_slice(),
        })
    }
    pub(super) fn start_step(
        &mut self,
        selection: WorldEntitySelection,
        at: Timestamp,
    ) -> Result<(), OwnerError> {
        if self.active.is_some() || !self.entities().contains(&selection.record().entity_id()) {
            return Err(OwnerError::Scope);
        }
        self.goal
            .require_next_selection(selection)
            .map_err(OwnerError::GoalAdmission)?;
        let slot = self.retained_steps;
        if slot == self.steps.len() {
            return Err(OwnerError::Scope);
        }
        let original = self.task.declaration().identity();
        // The task's final boundary is never renewed. A physical stop retains a
        // separate original permit interval after each movement deadline.
        let remaining = build(
            "original task window",
            original.deadline().checked_duration_since(at),
        )?;
        if remaining <= STOP_MARGIN {
            return Err(OwnerError::Scope);
        }
        let window = STEP_WINDOW.min(
            remaining
                .checked_sub(STOP_MARGIN)
                .ok_or(OwnerError::Scope)?,
        );
        let deadline = build("child deadline", at.checked_add(window))?;
        let until = build("stop reserve", deadline.checked_add(STOP_MARGIN))?;
        self.bind_child(slot, selection, at, until)?;
        // Bound attempts burn a slot even when the original pure bridge refuses.
        self.retained_steps += 1;
        let cap = *self
            .capabilities
            .get(CapabilityId::from_u128(self.id(15)))
            .ok_or(OwnerError::Scope)?;
        let evidence = build(
            "fresh capability evidence",
            CapabilityEvidence::new(
                Health::new(HealthStatus::Healthy, at),
                LifecycleState::Running,
                OperatingMode::Autonomous,
                Some(ConfigurationRevision::new(1)),
                until,
            ),
        )?;
        let availability = build("capability admission", cap.evaluate(evidence, at))?;
        let request = build(
            "one-shot World activation",
            self.task
                .activate_world_request(availability, &self.capabilities, self.profile, at),
        )?;
        let snapshot = self.snapshot(at)?;
        let authority = AuthorityDecision::Allow {
            evaluation: build(
                "local authority",
                AuthorityEvaluation::new(
                    AuthorityId::from_u128(self.step_id(slot, 6)),
                    original.principal(),
                    cap.capability_id(),
                    self.device.id(),
                    at,
                    until,
                ),
            )?,
        };
        let permit = build(
            "finite original permit",
            PermitValidity::new(
                at,
                until,
                build("permit uses", PermitUseLimit::new(super::MAX_CYCLES + 2))?,
            ),
        )?;
        let admission = MotionAdmissionConfig::new(
            at,
            permit,
            OrphanBehavior::ControlledStop,
            build(
                "finite session lease",
                SessionLease::new(original.session(), at, until),
            )?,
        );
        // Retain active ownership before any fallible physical admission. It can
        // never be overwritten by a new step after an ambiguous error.
        self.active = Some(super::ActiveStep {
            slot,
            entity: selection.record().entity_id(),
            execution: request.proposal().execution_id(),
            deadline,
            cycles: 0,
        });
        let current =
            WorldMotionProjection::from_catalog(&self.catalog, selection.record().entity_id());
        self.steps[slot]
            .begin(request, authority, &snapshot, admission, current)
            .map_err(OwnerError::Runtime)?;
        Ok(())
    }
    fn bind_child(
        &mut self,
        slot: usize,
        selection: WorldEntitySelection,
        at: Timestamp,
        until: Timestamp,
    ) -> Result<(), OwnerError> {
        let original = self.task.declaration().identity();
        let identity = SkillRunIdentity::new(
            InvocationId::from_u128(self.step_id(slot, 4)),
            ExecutionId::from_u128(self.step_id(slot, 1)),
            self.descriptor.skill_id(),
            self.descriptor.revision(),
            original.principal(),
            original.session(),
            at,
            until,
        );
        let intent = build("typed World intent", WorldMotionIntent::new(selection))?;
        let bound = build(
            "sealed child",
            BoundSkillPlan::bind(
                identity,
                self.descriptor.clone(),
                build(
                    "single plan",
                    SkillPlan::single(
                        &self.descriptor,
                        CapabilityId::from_u128(self.id(15)),
                        intent,
                    ),
                )?,
                &[ChildIdentityReservation::new(
                    PlanStepIndex::new(0),
                    ChildRole::Primary,
                    ExecutionId::from_u128(self.step_id(slot, 2)),
                    IntentId::from_u128(self.step_id(slot, 3)),
                )],
            ),
        )?;
        let lease = build(
            "original child lease",
            SkillRunLease::new(identity, at, until),
        )?;
        self.task.bind_plan(bound, lease, at).map_err(task_error)?;
        Ok(())
    }
}
fn step(
    base: u128,
    slot: usize,
    map: FrameId,
    body: FrameId,
    profile: WorldMotionProfile,
) -> Result<WorldMotionExecutionOrchestrator, OwnerError> {
    let id = base + (slot as u128 + 1) * 10_000;
    Ok(WorldMotionExecutionOrchestrator::new(
        EpisodeId::from_u128(id + 5),
        build(
            "physical event capacity",
            EventBufferCapacity::new(EVENT_CAPACITY),
        )?,
        EventId::from_u128(id + 1000),
        MoveToPolicy::new(
            PolicyId::from_u128(base + 17),
            body,
            build(
                "linear policy",
                LinearControllerConfig::new(0.25, 1.0, 0.01),
            )?,
            build(
                "angular policy",
                AngularControllerConfig::new(0.25, 1.0, 0.01),
            )?,
        ),
        MotionSafetyRuntime::new(
            SafetyRuleId::from_u128(base + 18),
            build(
                "workspace rule",
                WorkspaceLimitRule::new(
                    SafetyRuleId::from_u128(base + 19),
                    map,
                    -5.0,
                    5.0,
                    -5.0,
                    5.0,
                ),
            )?,
            build(
                "velocity rule",
                VelocityLimitRule::new(SafetyRuleId::from_u128(base + 20), body, 0.25, 0.25, 0.25),
            )?,
        ),
        verifier()?,
        profile,
    ))
}

fn validate_declaration(declaration: &TaskDeclaration) -> Result<(), OwnerError> {
    if declaration.goal().targets().len() != 2
        || declaration.limits().motion_attempts() > 6
        || declaration.limits().queries() > 48
        || declaration.limits().recoveries() > 2
        || declaration.limits().model_calls() > 24
    {
        return Err(OwnerError::Scope);
    }
    Ok(())
}

// Pure reviewed simulation configuration shared by startup and historical replay.
// It constructs no device, orchestrator, authority, permit, clock or actuator handle.
pub(super) fn replay_context(
    declaration: &TaskDeclaration,
) -> Result<(CapabilityRegistry, WorldMotionProfile, VisitGoalConfig), OwnerError> {
    let base = namespace(declaration)?;
    let profile = WorldMotionProfile::new(
        FrameId::from_u128(base + 11),
        build("confidence", WorldEntityConfidence::new(0.9))?,
    );
    let goal = build(
        "goal feedback age",
        VisitGoalConfig::new(
            build(
                "independent goal limits",
                MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01),
            )?,
            Duration::from_millis(100),
        ),
    )?;
    let mut capabilities =
        CapabilityRegistry::new(build("capability capacity", RegistryCapacity::new(1))?);
    build(
        "capability registration",
        capabilities.register(CapabilityDescriptor::new(
            CapabilityId::from_u128(base + 15),
            DeviceId::from_u128(base + 10),
            LifecycleState::Running,
            OperatingMode::Autonomous,
            true,
        )),
    )?;
    Ok((capabilities, profile, goal))
}
fn namespace(declaration: &TaskDeclaration) -> Result<u128, OwnerError> {
    validate_declaration(declaration)?;
    declaration
        .identity()
        .id()
        .as_u128()
        .checked_mul(1_000_000)
        .filter(|base| base.checked_add(1_000_000).is_some())
        .ok_or(OwnerError::Scope)
}
