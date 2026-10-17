//! Retained failed-attempt data only; no device, permit, controller or actuation handle.
use super::OwnerError;
use kinetra_core::{DeviceId, ExecutionEvent, MotionObservation};
use kinetra_runtime::{
    CompiledDance, DanceTrialCueIdentity, EventLoss, MotionExecutionOrchestrator,
};
#[derive(Debug)]
pub(in crate::autonomous_sim) struct FailedEpisode {
    pub(in crate::autonomous_sim) identity: DanceTrialCueIdentity,
    pub(in crate::autonomous_sim) events: Box<[ExecutionEvent]>,
    pub(in crate::autonomous_sim) loss: Option<EventLoss>,
}
#[derive(Debug)]
pub(in crate::autonomous_sim) struct FailedDanceAttempt {
    pub(in crate::autonomous_sim) compiled: CompiledDance,
    pub(in crate::autonomous_sim) device: DeviceId,
    pub(in crate::autonomous_sim) observation: Option<MotionObservation>,
    pub(in crate::autonomous_sim) formal: bool,
    pub(in crate::autonomous_sim) episodes: Box<[FailedEpisode]>,
    cause: OwnerError,
}
impl FailedDanceAttempt {
    pub(in crate::autonomous_sim) fn capture(
        compiled: &CompiledDance,
        device: DeviceId,
        observation: Option<MotionObservation>,
        formal: bool,
        identities: &[DanceTrialCueIdentity],
        episodes: &[MotionExecutionOrchestrator],
        cause: OwnerError,
    ) -> Self {
        Self {
            compiled: compiled.clone(),
            device,
            observation,
            formal,
            cause,
            episodes: identities
                .iter()
                .zip(episodes)
                .filter(|(_, episode)| episode.event_count() > 0)
                .map(|(identity, episode)| FailedEpisode {
                    identity: *identity,
                    events: episode.events().copied().collect(),
                    loss: episode.event_loss(),
                })
                .collect(),
        }
    }
}
impl std::fmt::Display for FailedDanceAttempt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.cause, f)
    }
}
impl std::error::Error for FailedDanceAttempt {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}
pub(in crate::autonomous_sim) fn attempt(error: &OwnerError) -> Option<&FailedDanceAttempt> {
    match error {
        OwnerError::Setup { source, .. } => source.downcast_ref(),
        _ => None,
    }
}
