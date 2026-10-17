//! Closed failed motion episodes are persisted without promoting the dance task to success.
use super::{LearningArchive, OwnerError, build, dance_trial};
use kinetra_core::{
    DanceTaskDeclaration, LearningContextSourceKind as K, RuntimeGenerationId, RuntimeId,
    TaskBudgetContract,
};
use kinetra_protocol::EpisodeArchive;
use kinetra_runtime::{CausalReplay, ReplayPhase, TaskWorkBudget, TaskWorkKind};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    os::unix::fs::OpenOptionsExt,
};
impl LearningArchive {
    pub(in crate::autonomous_sim::learning_session) fn failure(
        &mut self,
        attempt: &dance_trial::FailedDanceAttempt,
        budget: &TaskWorkBudget<DanceTaskDeclaration>,
        cancelled: bool,
    ) -> Result<Value, OwnerError> {
        let task = attempt.compiled.candidate().scope().task();
        if task != self.task || task != budget.declaration().identity() {
            return Err(OwnerError::Scope);
        }
        let revision = attempt.compiled.candidate().scope().revision().get();
        let stage = if attempt.formal { "formal" } else { "trial" };
        let mut episodes = Vec::with_capacity(attempt.episodes.len());
        let mut pins = Vec::with_capacity(10);
        for (index, episode) in attempt.episodes.iter().enumerate() {
            if episode.loss.is_some() {
                return Err(OwnerError::Scope);
            }
            let archive = build(
                "complete failed physical archive",
                EpisodeArchive::<4096, 1>::new(
                    RuntimeId::new(task.id().as_u128()).ok_or(OwnerError::Scope)?,
                    RuntimeGenerationId::new(task.session().as_u128()).ok_or(OwnerError::Scope)?,
                    episode.events.to_vec(),
                    episode.events.len() as u64,
                    None,
                ),
            )?;
            if archive.execution_id() != episode.identity.execution()
                || archive.episode_id() != episode.identity.episode()
            {
                return Err(OwnerError::Scope);
            }
            let original_replay = build(
                "original failed source phase",
                CausalReplay::replay(episode.identity.execution(), archive.events().iter(), None),
            )?;
            let name = format!("{stage}-{revision}-failed-cue-{index}.pb");
            pins.push(super::sources::Pin::episode(
                &name,
                &archive,
                original_replay.phase(),
            )?);
            let path = self.directory.join(&name);
            let mut file = build(
                "exclusive failed episode",
                OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path),
            )?;
            build("failed episode write", archive.write_to(&mut file))?;
            build("failed episode sync", file.sync_all())?;
            drop(file);
            let reopened = build(
                "failed episode cold reopen",
                EpisodeArchive::<4096, 1>::read_from(&mut build(
                    "failed episode open",
                    File::open(&path),
                )?),
            )?;
            let replay = build(
                "original failed episode replay",
                CausalReplay::replay(episode.identity.execution(), reopened.events().iter(), None),
            )?;
            if !matches!(
                replay.phase(),
                ReplayPhase::Completed | ReplayPhase::Terminal
            ) || reopened.events() != episode.events.as_ref()
            {
                return Err(OwnerError::Scope);
            }
            episodes.push(json!({"file":name,"execution_id":format!("{:032x}",episode.identity.execution().as_u128()),
                "episode_id":format!("{:032x}",episode.identity.episode().as_u128()),"event_count":episode.events.len(),"phase":format!("{:?}",replay.phase())}));
        }
        let observation = attempt.observation.ok_or(OwnerError::Scope)?;
        if observation.device_id() != attempt.device
            || !observation.velocity().is_stationary()
            || observation
                .observed_at()
                .checked_duration_since(attempt.compiled.compiled_at())
                .is_err()
        {
            return Err(OwnerError::Scope);
        }
        let result = failure_summary(attempt, budget, &episodes, &self.directory())?;
        let name = format!("{stage}-{revision}-failure.json");
        pins.push(Self::data_pin(&name, &result)?);
        self.write(&name, &result)?;
        let kind = match (attempt.formal, cancelled) {
            (true, true) => K::FormalCancelled,
            (false, true) => K::TrialCancelled,
            (true, false) => K::FormalFailed,
            (false, false) => K::TrialFailed,
        };
        self.composite(kind, revision, observation.observed_at(), &result, pins)?;
        build(
            "failed evidence directory sync",
            File::open(&self.directory).and_then(|file| file.sync_all()),
        )?;
        Ok(result)
    }
}

fn failure_summary(
    attempt: &dance_trial::FailedDanceAttempt,
    budget: &TaskWorkBudget<DanceTaskDeclaration>,
    episodes: &[Value],
    directory: &str,
) -> Result<Value, OwnerError> {
    let observation = attempt.observation.ok_or(OwnerError::Scope)?;
    let task = attempt.compiled.candidate().scope().task();
    let revision = attempt.compiled.candidate().scope().revision().get();
    let limits = budget.declaration().limits();
    let origin = attempt.compiled.origin();
    let result = json!({"failure_evidence_version":1,
            "body_version":attempt.compiled.candidate().scope().body_version().get(),
            "candidate_file":format!("candidate-{revision}.json"),
            "original_task_deadline_nanos":task.deadline().as_nanos(),
            "budget_limits":[limits.motion_attempts(),limits.recoveries(),limits.model_calls(),limits.queries(),limits.searches(),limits.candidates(),limits.trials()],
            "budget_used":[budget.used(TaskWorkKind::MotionAttempt),budget.used(TaskWorkKind::Recovery),budget.used(TaskWorkKind::ModelCall),budget.used(TaskWorkKind::StateQuery),budget.used(TaskWorkKind::ReferenceSearch),budget.used(TaskWorkKind::CandidateSubmission),budget.used(TaskWorkKind::SimulationTrial)],
            "compiled_origin":{"observed_at_nanos":origin.observed_at().as_nanos(),"valid_until_nanos":origin.valid_until().as_nanos(),"state_version":origin.version().get(),"source_id":format!("{:032x}",origin.source().as_u128()),
                "device_id":format!("{:032x}",origin.state().device_id().as_u128()),"frame_id":format!("{:032x}",origin.state().pose().frame().as_u128()),"x_meters":origin.state().pose().x_meters(),"y_meters":origin.state().pose().y_meters(),"heading_radians":origin.state().pose().heading_radians()},"trial_passed":false,"formal_verified":false,"task_completed":false,
            "failed_attempt_recorded":true,"formal_execution":attempt.formal,"candidate_revision":revision,
            "task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),
            "device_id":format!("{:032x}",attempt.device.as_u128()),"formal_device_id":format!("{:032x}",attempt.compiled.candidate().scope().device().as_u128()),
            "reference_id":attempt.compiled.candidate().reference().content_digest(),
            "compiled_at_nanos":attempt.compiled.compiled_at().as_nanos(),"observed_at_nanos":observation.observed_at().as_nanos(),
            "clock_kind":format!("{:?}",observation.observed_at().domain().kind()),"clock_id":format!("{:032x}",observation.observed_at().domain().id().get()),
            "frame_id":format!("{:032x}",observation.pose().frame().as_u128()),
            "x_meters":observation.pose().x_meters(),"y_meters":observation.pose().y_meters(),"heading_radians":observation.pose().heading_radians(),
            "stationary":true,"episodes":episodes,"durable_failed_episodes_replayed":episodes.len(),
            "partial_hold_samples_recorded":false,"reason":attempt.to_string().chars().take(256).collect::<String>(),
            "evidence_directory":directory,"video_learning":false});
    Ok(result)
}
