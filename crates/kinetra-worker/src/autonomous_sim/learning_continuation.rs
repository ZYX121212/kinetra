//! Necessary remaining work for the original goal, never reservations or authority.
use super::{LearningOwner, Phase};
use kinetra_core::TaskBudgetContract;
use kinetra_runtime::TaskWorkKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Blocked {
    CandidateBudget,
    TrialBudget,
    MotionBudget,
    ModelBudget,
    Deadline,
    MissingCandidate,
}
impl Blocked {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::CandidateBudget => "candidate_budget",
            Self::TrialBudget => "trial_budget",
            Self::MotionBudget => "motion_budget",
            Self::ModelBudget => "model_budget",
            Self::Deadline => "original_deadline",
            Self::MissingCandidate => "missing_candidate",
        }
    }
}
/// Checks a necessary lower bound. Passing never guarantees a trial or completion.
/// No work is charged or refunded; every actual operation still reserves normally.
pub(super) fn blocked(owner: &LearningOwner, phase: Phase) -> Option<Blocked> {
    let budget = &owner.budget;
    let declaration = budget.declaration();
    let limits = declaration.limits();
    let (models, passes) = match phase {
        Phase::Candidate => {
            if budget.used(TaskWorkKind::CandidateSubmission) >= limits.candidates() {
                return Some(Blocked::CandidateBudget);
            }
            (3, 2)
        }
        Phase::Trial => (2, 2),
        Phase::Execute => (1, 1),
        _ => return None,
    };
    if phase != Phase::Execute && budget.used(TaskWorkKind::SimulationTrial) >= limits.trials() {
        return Some(Blocked::TrialBudget);
    }
    if limits
        .model_calls()
        .saturating_sub(budget.used(TaskWorkKind::ModelCall))
        < models
    {
        return Some(Blocked::ModelBudget);
    }
    let cues = if phase == Phase::Candidate {
        declaration.minimum_cues()
    } else {
        match owner.candidate.as_ref() {
            Some(candidate) => candidate.cues().len(),
            None => return Some(Blocked::MissingCandidate),
        }
    };
    let Ok(cues) = u16::try_from(cues) else {
        return Some(Blocked::MotionBudget);
    };
    let motions = cues.saturating_mul(passes);
    if limits
        .motion_attempts()
        .saturating_sub(budget.used(TaskWorkKind::MotionAttempt))
        < motions
    {
        return Some(Blocked::MotionBudget);
    }
    let Some(duration) = declaration.duration().checked_mul(u32::from(passes)) else {
        return Some(Blocked::Deadline);
    };
    let Ok(end) = owner.at.checked_add(duration) else {
        return Some(Blocked::Deadline);
    };
    if std::time::Instant::now() >= owner.host_deadline
        || declaration.identity().require_live_at(owner.at).is_err()
        || declaration.identity().require_live_at(end).is_err()
    {
        return Some(Blocked::Deadline);
    }
    None
}

/// Ends only idle stage boundaries; failed motion is already settled and archived.
pub(super) fn finish(owner: &mut LearningOwner, checked: bool, response: &mut serde_json::Value) {
    if let Some(reason) = checked.then(|| blocked(owner, owner.phase)).flatten() {
        owner.continuation_stop = Some(reason);
        owner.phase = Phase::Stopped;
        response["retry_allowed"] = serde_json::json!(false);
        response["must_submit_new_candidate"] = serde_json::json!(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(LearningOwner);
    impl Fixture {
        fn new() -> Self {
            Self(LearningOwner::new().expect("original owner"))
        }
        fn burn(&mut self, kind: TaskWorkKind, count: u16) {
            for _ in 0..count {
                self.0
                    .budget
                    .reserve(kind, self.0.at)
                    .expect("original credit");
            }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            std::fs::remove_dir_all(self.0.archive.directory()).expect("owned fixture");
        }
    }
    #[test]
    fn original_minimum_recovery_work_is_checked_without_reserving_or_refunding() {
        for (kind, used, reason) in [
            (
                TaskWorkKind::CandidateSubmission,
                3,
                Blocked::CandidateBudget,
            ),
            (TaskWorkKind::SimulationTrial, 2, Blocked::TrialBudget),
            (TaskWorkKind::MotionAttempt, 26, Blocked::MotionBudget),
            (TaskWorkKind::ModelCall, 21, Blocked::ModelBudget),
        ] {
            let mut f = Fixture::new();
            f.burn(kind, used);
            assert_eq!(blocked(&f.0, Phase::Candidate), None);
            assert_eq!(f.0.budget.used(kind), used);
            f.burn(kind, 1);
            assert_eq!(blocked(&f.0, Phase::Candidate), Some(reason));
            assert_eq!(f.0.budget.used(kind), used + 1);
        }
        println!(
            "learning_continuation_budget original_minimum=true candidate=true trial=true motion=true model=true no_reservation=true no_refund=true provider=none"
        );
    }
    #[test]
    fn recovery_requires_both_trial_and_formal_duration_before_the_original_deadline() {
        let mut f = Fixture::new();
        let start = f.0.budget.declaration().identity().declared_at();
        f.0.at = start
            .checked_add(std::time::Duration::from_secs(163))
            .expect("original time");
        assert_eq!(blocked(&f.0, Phase::Candidate), None);
        f.0.at = start
            .checked_add(std::time::Duration::from_secs(164))
            .expect("exclusive bound");
        assert_eq!(blocked(&f.0, Phase::Candidate), Some(Blocked::Deadline));
        f.0.at = start;
        f.0.host_deadline = std::time::Instant::now();
        assert_eq!(blocked(&f.0, Phase::Candidate), Some(Blocked::Deadline));
        assert_eq!(f.0.budget.used(TaskWorkKind::ModelCall), 0);
        println!(
            "learning_continuation_deadline original_exclusive=true trial_plus_formal=true host_deadline=true no_renewal=true provider=none"
        );
    }
    #[test]
    fn missing_candidate_never_makes_trial_or_formal_continuation_available() {
        let f = Fixture::new();
        assert_eq!(blocked(&f.0, Phase::Trial), Some(Blocked::MissingCandidate));
        assert_eq!(
            blocked(&f.0, Phase::Execute),
            Some(Blocked::MissingCandidate)
        );
    }
}
