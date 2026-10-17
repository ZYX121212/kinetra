//! Explicit historical failed-motion facts; ordinary projection semantics stay unchanged.
use super::{MemoryEpisodeBinding, MemoryEpisodeError, MemoryEpisodeProjection, ProjectionProfile};
use crate::{ChildSettlementKind, MotionChildSettlementAdapter};
use kinetra_core::{
    ExecutionEvent, ExecutionEventPayload, ExecutionId, ExecutionTermination, MemoryEvidence,
    MotionIntent, MotionObservation, PlanarPose, SkillId, VerificationConclusion,
    VerificationEvidence,
};
impl MemoryEpisodeProjection {
    /// Projects a recorded failure/interruption only with independently recomputed stop evidence.
    /// Scope, complete causality and semantic identities use the ordinary source checks.
    /// Run on an ordinary non-control worker; never synchronously in control.
    /// The explicit profile adds original target and stopped-observation facts, not
    /// learning-reference assertions, current applicability, authority or whole-task completion.
    /// # Errors
    /// Rejects success/cancellation, missing/foreign stop evidence, moving feedback,
    /// forged fallback verification, unsupported streams and all ordinary binding failures.
    pub fn from_stopped_motion_events(
        binding: MemoryEpisodeBinding,
        events: &[ExecutionEvent],
    ) -> Result<Self, MemoryEpisodeError> {
        let mut projection = Self::from_events(binding, events)?;
        let kinetra_core::MemorySourceKind::Episode { execution, .. } = binding.source.kind()
        else {
            return Err(MemoryEpisodeError::Binding);
        };
        let settlement = MotionChildSettlementAdapter::from_events(execution, events, None)
            .map_err(|error| MemoryEpisodeError::StopReplay(Box::new(error)))?;
        if settlement.kind() != ChildSettlementKind::VerifiedFallback {
            return Err(MemoryEpisodeError::Outcome);
        }
        let mut target = None;
        let mut skill = None;
        let mut stop = None;
        let mut acknowledgement = None;
        let mut observation = None;
        let mut verified_stop = None;
        let mut termination = None;
        for event in events {
            match event.payload() {
                ExecutionEventPayload::SkillInvoked { skill_id, .. } => skill = Some(skill_id),
                ExecutionEventPayload::IntentProposed { proposal } => {
                    if let MotionIntent::MoveTo { target: pose } = proposal.intent() {
                        target = Some(*pose);
                    }
                }
                ExecutionEventPayload::FallbackStarted { action_id, .. } => {
                    stop = Some(action_id);
                    acknowledgement = None;
                    observation = None;
                    verified_stop = None;
                }
                ExecutionEventPayload::Acknowledged {
                    acknowledgement: ack,
                } => {
                    acknowledgement = Some(ack);
                    observation = None;
                }
                ExecutionEventPayload::Observed {
                    observation: observed,
                } => observation = Some(observed),
                ExecutionEventPayload::FallbackVerified {
                    action_id,
                    conclusion,
                    verified_at,
                } => {
                    let ack = acknowledgement.ok_or(MemoryEpisodeError::Outcome)?;
                    let observed = observation.ok_or(MemoryEpisodeError::Outcome)?;
                    if stop != Some(action_id)
                        || ack.action_id() != action_id
                        || ack.device_id() != binding.device
                        || observed.device_id() != binding.device
                        || !observed.velocity().is_stationary()
                        || conclusion != VerificationConclusion::Verified
                    {
                        return Err(MemoryEpisodeError::Outcome);
                    }
                    // Recompute stationary verification from the recorded stop ACK/observation.
                    // Using the measured pose as stop target makes no arrival/goal claim.
                    let outcome = binding
                        .verifier
                        .verify(observed.pose(), ack, observed, verified_at)
                        .map_err(|_| MemoryEpisodeError::Outcome)?;
                    if outcome.conclusion() != VerificationConclusion::Verified {
                        return Err(MemoryEpisodeError::Outcome);
                    }
                    verified_stop = Some(observed);
                }
                ExecutionEventPayload::Terminal { receipt } => {
                    termination = Some(receipt.termination());
                }
                _ => {}
            }
        }
        let termination = termination.ok_or(MemoryEpisodeError::Incomplete)?;
        if !matches!(
            termination,
            ExecutionTermination::Failed { .. } | ExecutionTermination::Interrupted { .. }
        ) {
            return Err(MemoryEpisodeError::Outcome);
        }
        let skill = skill.ok_or(MemoryEpisodeError::Binding)?;
        let observed = verified_stop.ok_or(MemoryEpisodeError::Outcome)?;
        let target = target.ok_or(MemoryEpisodeError::SpecializedSource)?;
        if observed.pose().frame() != target.frame() {
            return Err(MemoryEpisodeError::Outcome);
        }
        projection.evidence = MemoryEvidence::VerifiedFailure;
        projection.profile = ProjectionProfile::StoppedMotion;
        projection.body = description(&binding, execution, skill, target, observed, termination);
        Ok(projection)
    }
}

fn description(
    binding: &MemoryEpisodeBinding,
    execution: ExecutionId,
    skill: SkillId,
    target: PlanarPose,
    observed: MotionObservation,
    termination: ExecutionTermination,
) -> String {
    format!(
        "Historical stopped motion execution {:032x}: verified terminated failure {termination:?}; original target frame {:032x} x={:.17e} y={:.17e} heading={:.17e}; actual stationary device {:032x} observation at {} ns x={:.17e} y={:.17e} heading={:.17e}; commissioned body {} original skill {:032x} revision {}. This is not current state or task completion; no learned skill or execution authority is asserted.",
        execution.as_u128(),
        target.frame().as_u128(),
        target.x_meters(),
        target.y_meters(),
        target.heading_radians(),
        observed.device_id().as_u128(),
        observed.observed_at().as_nanos(),
        observed.pose().x_meters(),
        observed.pose().y_meters(),
        observed.pose().heading_radians(),
        binding.conditions.body().get(),
        skill.as_u128(),
        binding.conditions.skill().get()
    )
}
