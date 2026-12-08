//! Non-control settlement evidence and explicit goal-rejection response projection.
use super::super::evidence::EvidenceCapture;
use super::{AutonomousSim, OwnerError, progress, setup};

/// Reporting failure cannot discard the original rejected goal and its physical outcome.
pub(super) fn finish_settlement_reporting(
    settled: Result<kinetra_runtime::WorldChildOutcome, OwnerError>,
    reporting: Result<(), OwnerError>,
) -> Result<(), OwnerError> {
    match settled {
        Err(mut error) => {
            if let OwnerError::Goal {
                reporting: original,
                ..
            } = &mut error
            {
                *original = reporting.err().map(Box::new);
            }
            Err(error)
        }
        Ok(_) => reporting,
    }
}

/// Physical settlement and task-goal verification remain independent facts.
pub(super) fn settled_reply(
    owner: &mut AutonomousSim,
    evidence: &mut Option<EvidenceCapture>,
    settled: &Result<kinetra_runtime::WorldChildOutcome, OwnerError>,
    changed_scene: bool,
    now: &impl Fn() -> kinetra_core::Timestamp,
) -> Result<String, OwnerError> {
    let outcome = match settled {
        Ok(outcome) => outcome,
        Err(OwnerError::Goal { outcome, .. } | OwnerError::GoalObservation { outcome, .. }) => {
            outcome.as_ref()
        }
        Err(_) => return Err(OwnerError::Scope),
    };
    if let Some(capture) = evidence.as_mut() {
        capture.step(owner, outcome)?;
    }
    let feedback = progress(owner, now())?;
    let entity = outcome.intent().selection().record().entity_id().as_u128();
    let invocation = owner.step_id(owner.retained_steps - 1, 4);
    if let Err(OwnerError::GoalObservation {
        source,
        evaluated_at,
        ..
    }) = settled
    {
        return with_original_progress(
            &serde_json::json!({
                "entity_id":format!("{entity:032x}"), "invocation_id":format!("{invocation:032x}"),
                "verified":false, "goal_verified":false,"task_completed":false,
                "physical_child_verified":outcome.settlement().kind()==kinetra_runtime::ChildSettlementKind::VerifiedSuccess,
                "goal_observation_acquisition_failed":source.to_string(),
                "goal_evaluated_at_nanos":evaluated_at.as_nanos(), "original_receipt_unchanged":true,
            }),
            &feedback,
        );
    }
    if let Err(OwnerError::Goal {
        source,
        evaluated_at,
        ..
    }) = settled
    {
        let observed = outcome
            .observation()
            .map(kinetra_core::MotionObservation::observed_at);
        let age = observed.and_then(|at| evaluated_at.checked_duration_since(at).ok());
        return with_original_progress(
            &serde_json::json!({
                "entity_id":format!("{entity:032x}"),"invocation_id":format!("{invocation:032x}"),
                "verified":false,"physical_child_verified":outcome.settlement().kind()==kinetra_runtime::ChildSettlementKind::VerifiedSuccess,
                "goal_verified":false,"task_completed":false,"goal_rejected":source.to_string(),
                "goal_evaluated_at_nanos":evaluated_at.as_nanos(),"goal_clock_kind":format!("{:?}",evaluated_at.domain().kind()),"goal_clock_id":format!("{:032x}",evaluated_at.domain().id().get()),
                "original_feedback_observed_at_nanos":observed.map(kinetra_core::Timestamp::as_nanos),
                "original_feedback_clock_kind":observed.map(|at|format!("{:?}",at.domain().kind())),
                "original_feedback_clock_id":observed.map(|at|format!("{:032x}",at.domain().id().get())),
                "original_feedback_age_nanos":age.map(|age|age.as_nanos()),"observation_refreshed":false,
                "independent_goal_observation":owner.goal_observations[owner.retained_steps-1].as_ref().map(|s| serde_json::json!({
                    "id":format!("{:032x}",s.id().as_u128()),"observed_at_nanos":s.snapshot().observed_at().as_nanos(),
                    "valid_until_nanos":s.snapshot().valid_until().as_nanos(),"version":s.snapshot().version().get(),
                    "source":format!("{:032x}",s.snapshot().source().as_u128()),
                })),
                "simulation_scene_change":changed_scene
            }),
            &feedback,
        );
    }
    let verified =
        outcome.settlement().kind() == kinetra_runtime::ChildSettlementKind::VerifiedSuccess;
    Ok(format!(
        "{{\"entity_id\":\"{entity:032x}\",\"invocation_id\":\"{invocation:032x}\",\"verified\":{verified},\"simulation_scene_change\":{changed_scene},\"feedback\":{feedback}}}"
    ))
}

/// Only called with the original trusted `progress` JSON, never arbitrary model text.
fn with_original_progress(
    metadata: &serde_json::Value,
    feedback: &str,
) -> Result<String, OwnerError> {
    let object = metadata.as_object().ok_or(OwnerError::Scope)?;
    if object.contains_key("feedback") {
        return Err(OwnerError::Scope);
    }
    let encoded = setup::build(
        "bounded original goal rejection",
        serde_json::to_string(metadata),
    )?;
    let prefix = encoded.strip_suffix('}').ok_or(OwnerError::Scope)?;
    // `progress` already serialized its finite typed observations. Re-parsing them
    // would change some original decimal values through the legacy float reader.
    Ok(format!("{prefix},\"feedback\":{feedback}}}"))
}

#[cfg(test)]
#[path = "brain_goal_feedback_tests.rs"]
mod tests;
