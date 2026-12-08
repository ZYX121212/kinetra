//! Historical progress is derived from independently reconstructed transitions, never prose.
use super::{MemoryTaskError, MemoryTaskProjection};
use crate::{
    TaskJournalReplay, TaskReplayInput, TaskReplayRecord, TaskReplaySummary,
    TaskReplayWorldContext, TaskTransition, TaskWorkKind, WorldChildOutcome,
};
use kinetra_core::{
    MemoryContractError, MemorySourceKind, MemorySourceReference, TaskDeclaration, Timestamp,
    WorldEntityId,
};
use std::fmt::Write;

impl MemoryTaskProjection {
    /// Reconstructs a complete bounded historical prefix before projecting plans and progress.
    ///
    /// Run outside control. The trusted adapter must independently verify the complete source
    /// bundle digest/version, original origin/runtime/generation and all World/physical bytes.
    /// `physical` must be obtained from original causal replay, not model outcome assertions.
    /// This pure API neither authenticates bytes nor publishes storage. A running prefix is
    /// historical progress only; the original declaration reader does not accept this format.
    /// # Errors
    /// Refuses foreign/retimed sources, altered plans/receipts, absent/reused physical results,
    /// invalid goal claims or a projection exceeding the existing body ceiling; never truncates.
    pub fn from_world_history(
        source: MemorySourceReference,
        context: TaskReplayWorldContext<'_>,
        input: TaskReplayInput<'_>,
        physical: &[WorldChildOutcome],
    ) -> Result<Self, MemoryTaskError> {
        let declaration = context.expected;
        let last_at = input.records.last().map_or(
            declaration.identity().declared_at(),
            TaskReplayRecord::recorded_at,
        );
        if source.kind() != MemorySourceKind::Task
            || source.task() != declaration.identity()
            || source.recorded_at() != last_at
        {
            return Err(MemoryTaskError::Binding);
        }
        let summary = TaskJournalReplay::world_with_context(context, input, physical)
            .map_err(|e| MemoryTaskError::Replay(Box::new(e)))?;
        let mut body = header(declaration, last_at, &summary)?;
        let accepted = attempts(&mut body, input, physical)?;
        append(&mut body, format_args!(". Unresolved targets=["))?;
        for target in declaration
            .goal()
            .targets()
            .iter()
            .filter(|t| !accepted.contains(t))
        {
            append(&mut body, format_args!("{:032x},", target.as_u128()))?;
        }
        append(
            &mut body,
            format_args!(
                "]; final_return_confirmed={}. Historical only; no current state, authority, budget refund or task resumption.",
                summary.completion().is_some()
            ),
        )?;
        Ok(Self {
            source,
            body,
            tag: "task-progress-v1",
            anchor: None,
            progress: Some(Box::new(ProgressProof::new(context, input, physical)?)),
        })
    }
}
fn header(
    declaration: &TaskDeclaration,
    last_at: Timestamp,
    summary: &TaskReplaySummary,
) -> Result<String, MemoryTaskError> {
    let task = declaration.identity();
    let limits = declaration.limits();
    let mut body = format!(
        "Historical task {:032x}; session {:032x}; principal {:032x}; clock {:?}/{:032x}; declared_ns={}; deadline_ns={}; prefix_at_ns={}; phase={:?}; records={}; physical_outcomes={}. Original ceilings [motions,recoveries,models,queries,searches,candidates,trials]=[{},{},{},{},{},{},{}]; original usage=[{},{},{},{},{},{},{}]. Goals=[",
        task.id().as_u128(),
        task.session().as_u128(),
        task.principal().as_u128(),
        task.declared_at().domain().kind(),
        task.declared_at().domain().id().get(),
        task.declared_at().as_nanos(),
        task.deadline().as_nanos(),
        last_at.as_nanos(),
        summary.phase(),
        summary.records_replayed(),
        summary.physical_outcomes_replayed(),
        limits.motion_attempts(),
        limits.recoveries(),
        limits.model_calls(),
        limits.queries(),
        limits.searches(),
        limits.candidates(),
        limits.trials(),
        summary.used(TaskWorkKind::MotionAttempt),
        summary.used(TaskWorkKind::Recovery),
        summary.used(TaskWorkKind::ModelCall),
        summary.used(TaskWorkKind::StateQuery),
        summary.used(TaskWorkKind::ReferenceSearch),
        summary.used(TaskWorkKind::CandidateSubmission),
        summary.used(TaskWorkKind::SimulationTrial),
    );
    for target in declaration.goal().targets() {
        append(&mut body, format_args!("{:032x},", target.as_u128()))?;
    }
    append(
        &mut body,
        format_args!(
            "]; home={:032x}. Plans/attempts [invocation,skill_revision,execution,intent,entity,bound_ns,lease_issued_ns,lease_until_ns]:",
            declaration.goal().home().as_u128()
        ),
    )?;
    Ok(body)
}
fn attempts(
    body: &mut String,
    input: TaskReplayInput<'_>,
    physical: &[WorldChildOutcome],
) -> Result<Vec<WorldEntityId>, MemoryTaskError> {
    let mut accepted = Vec::with_capacity(physical.len());
    for record in input.records {
        match record.transition() {
            TaskTransition::PlanBound {
                identity,
                child,
                lease,
                ..
            } => {
                append(
                    body,
                    format_args!(
                        " [{:032x},{},{:032x},{:032x},{:032x},{},{},{}]",
                        identity.invocation_id().as_u128(),
                        identity.revision().get(),
                        child.reservation().execution_id().as_u128(),
                        child.reservation().intent_id().as_u128(),
                        child.intent().selection().record().entity_id().as_u128(),
                        record.recorded_at().as_nanos(),
                        lease.issued_at().as_nanos(),
                        lease.valid_until().as_nanos()
                    ),
                )?;
            }
            TaskTransition::ChildSettled {
                settlement, phase, ..
            } => {
                append(
                    body,
                    format_args!(
                        " outcome[{:032x},{:?},{:?},settled_ns={},recorded_ns={}]",
                        settlement.execution_id().as_u128(),
                        settlement.kind(),
                        phase,
                        settlement.settled_at().as_nanos(),
                        record.recorded_at().as_nanos()
                    ),
                )?;
            }
            TaskTransition::ActivationRefused { .. } => {
                append(body, format_args!(" activation_refused"))?;
            }
            TaskTransition::StopRequested { reason, .. } => {
                append(body, format_args!(" stop_requested={reason:?}"))?;
            }
            TaskTransition::GoalAccepted { execution, .. }
            | TaskTransition::GoalObserved { execution, .. } => {
                let outcome = physical
                    .iter()
                    .find(|p| p.settlement().execution_id() == *execution)
                    .ok_or(MemoryTaskError::Binding)?;
                let entity = outcome.intent().selection().record().entity_id();
                if !accepted.contains(&entity) {
                    accepted.push(entity);
                }
            }
            _ => {}
        }
    }
    Ok(accepted)
}

fn append(body: &mut String, args: std::fmt::Arguments<'_>) -> Result<(), MemoryTaskError> {
    body.write_fmt(args).map_err(|_| MemoryTaskError::Binding)?;
    if body.len() > kinetra_core::MAX_MEMORY_BODY_BYTES {
        return Err(MemoryTaskError::Contract(MemoryContractError::Capacity));
    }
    Ok(())
}

/// Bounded reconstruction witness, never serialized as authority or accepted from model input.
#[derive(Debug, Clone)]
pub(super) struct ProgressProof {
    declaration: TaskDeclaration,
    home: kinetra_core::StateSnapshot<kinetra_core::MotionObservation>,
    profile: crate::WorldMotionProfile,
    goal: crate::VisitGoalConfig,
    capabilities: Box<[kinetra_core::CapabilityDescriptor]>,
    records: Box<[TaskReplayRecord]>,
    physical: Box<[WorldChildOutcome]>,
    observations: Option<Box<[kinetra_core::TaskGoalObservation]>>,
}
impl ProgressProof {
    fn new(
        context: TaskReplayWorldContext<'_>,
        input: TaskReplayInput<'_>,
        physical: &[WorldChildOutcome],
    ) -> Result<Self, MemoryTaskError> {
        // Only descriptors actually used by at most 32 reconstructed plans are retained.
        // Never clone an independently supplied registry with an unconstrained capacity.
        let mut capabilities =
            Vec::with_capacity(usize::from(context.expected.limits().motion_attempts()));
        for record in input.records {
            if let TaskTransition::PlanBound { child, .. } = record.transition() {
                let capability = *context
                    .capabilities
                    .get(child.capability_id())
                    .ok_or(MemoryTaskError::Binding)?;
                if !capabilities.contains(&capability) {
                    capabilities.push(capability);
                }
            }
        }
        Ok(Self {
            declaration: context.expected.clone(),
            home: context.home.clone(),
            profile: *context.profile,
            goal: context.goal_config,
            capabilities: capabilities.into_boxed_slice(),
            records: input.records.into(),
            physical: physical.into(),
            observations: context.goal_observations.map(Into::into),
        })
    }
    fn extends(&self, previous: &Self) -> bool {
        self.declaration == previous.declaration
            && self.home == previous.home
            && self.profile == previous.profile
            && self.goal == previous.goal
            && match (&self.observations, &previous.observations) {
                (None, None) => true,
                (Some(new), Some(old)) => new.starts_with(old),
                _ => false,
            }
            && self.records.starts_with(&previous.records)
            && previous
                .physical
                .iter()
                .all(|old| self.physical.contains(old))
            && previous
                .capabilities
                .iter()
                .all(|old| self.capabilities.contains(old))
    }
}
impl MemoryTaskProjection {
    /// Anchors a strictly extended, independently replayed prefix to the first original prefix.
    /// Both prefixes must retain the same complete task/home/configuration and old physical facts.
    /// The returned projection inspects both original anchor and latest source references.
    /// Ordinary non-control work only; caller must cold-reopen and verify both complete sources.
    /// This does not publish, authenticate source assertions or restore a task/permission.
    /// # Errors
    /// Refuses declarations, changed/shortened prefixes, reused digests, foreign scope/schema,
    /// different original configuration or physical evidence, and missing new accepted work.
    pub fn extend_world_history(&self, previous: &Self) -> Result<Self, MemoryTaskError> {
        self.require_extension(previous)?;
        let mut extended = self.clone();
        extended.anchor = Some(Box::new(
            *previous.anchor.as_deref().unwrap_or(&previous.source),
        ));
        Ok(extended)
    }
    /// Creates the exact next progress revision at the immutable first-prefix creation time.
    /// `self` must already be anchored by `extend_world_history`; old ID/category/retention remain.
    /// The previous projection must verify the complete previous record, not model-provided prose.
    /// The trusted writer separately checks current generation and publishes atomically; query and
    /// Context must use that current snapshot so old revisions are withdrawn without rewriting them.
    /// # Errors
    /// Refuses stale revisions, forged old records, missing/mismatched first-prefix anchors,
    /// changed history and absent new source evidence. No budget is refunded or refreshed.
    pub fn corrected_progress_record(
        &self,
        previous: &Self,
        original: &kinetra_core::MemoryRecord,
        expected: kinetra_core::MemoryRevision,
    ) -> Result<kinetra_core::MemoryRecord, MemoryTaskError> {
        use kinetra_core::{MemorySource, MemorySourceStatus};
        if original.revision() != expected {
            return Err(MemoryTaskError::RevisionConflict);
        }
        self.require_extension(previous)?;
        let first = previous.anchor.as_deref().unwrap_or(&previous.source);
        if self.anchor.as_deref() != Some(first)
            || original.created_at() != self.creation_time()
            || previous.inspect(&previous.source, original) != MemorySourceStatus::Verified
        {
            return Err(MemoryTaskError::Binding);
        }
        self.record_revision(
            original.id(),
            expected.next().map_err(MemoryTaskError::Contract)?,
            original.retention(),
        )
        .map_err(MemoryTaskError::Contract)
    }
    fn require_extension(&self, previous: &Self) -> Result<(), MemoryTaskError> {
        let (Some(next), Some(old)) = (&self.progress, &previous.progress) else {
            return Err(MemoryTaskError::ProgressRequired);
        };
        if self.source.scope() != previous.source.scope()
            || self.source.task() != previous.source.task()
            || self.source.version() != previous.source.version()
            || self
                .source
                .recorded_at()
                .checked_duration_since(previous.source.recorded_at())
                .is_err()
        {
            return Err(MemoryTaskError::Binding);
        }
        if !next.extends(old) {
            return Err(MemoryTaskError::PrefixChanged);
        }
        if next.records.len() <= old.records.len()
            || self.source.digest() == previous.source.digest()
        {
            return Err(MemoryTaskError::NewEvidenceRequired);
        }
        Ok(())
    }
}
