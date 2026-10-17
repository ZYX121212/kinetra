//! Cross-check physical policy selections against one complete deployment history.

use std::{error::Error, fmt};

use kinetra_core::{
    EpisodeId, ExecutionEvent, ExecutionEventPayload, ExecutionId, InferenceId,
    ModelDeploymentHistory, ModelDeploymentUseError,
};

use super::{CausalReplay, ReplayError, ReplaySummary};
use crate::EventLoss;

/// Physical replay plus the number of learned selections joined to deployment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeploymentReplaySummary {
    execution: ReplaySummary,
    selections_validated: usize,
}

impl DeploymentReplaySummary {
    /// Returns ordinary physical replay, including its actual terminal phase.
    #[must_use]
    pub const fn execution(self) -> ReplaySummary {
        self.execution
    }

    /// Returns how many learned-policy selections were cross-validated.
    ///
    /// Zero explicitly means no learned selection was attributed; a rule-only
    /// or fallback execution does not become proof that a model was deployed.
    #[must_use]
    pub const fn selections_validated(self) -> usize {
        self.selections_validated
    }
}

impl CausalReplay {
    /// Replays an execution and attributes its learned selections to deployment.
    ///
    /// Supply the sealed journal's episode identity and history, with the source
    /// manager's cumulative count (not its retained ring length). The recording
    /// must cover lifecycle operations through the last selection. Caller-owned
    /// provenance must establish the same source runtime generation; event clock
    /// agreement is checked but is not authentication. This is offline analysis,
    /// with no model loading, device writes, or control-loop installation.
    ///
    /// Only selected motion-model outputs are attributed. Ordinary causal replay
    /// still validates rejected results, fallbacks, and heterogeneous evidence.
    /// One supplied history must cover every learned selection of this execution;
    /// a different model fails rather than being silently ignored.
    ///
    /// # Errors
    ///
    /// Rejects physical replay errors, episode mismatch, missing deployment
    /// receipts, or selected model use outside a quiescent active interval.
    pub fn replay_with_deployment_history<const CAPACITY: usize>(
        execution_id: ExecutionId,
        events: &[ExecutionEvent],
        loss: Option<EventLoss>,
        episode_id: EpisodeId,
        history: &ModelDeploymentHistory<CAPACITY>,
        emitted_receipts: u64,
    ) -> Result<DeploymentReplaySummary, DeploymentReplayError> {
        let execution =
            Self::replay(execution_id, events, loss).map_err(DeploymentReplayError::Physical)?;
        if events.iter().any(|event| event.episode_id() != episode_id) {
            return Err(DeploymentReplayError::Episode);
        }
        if history.receipts().is_empty() || history.receipts().len() as u64 != emitted_receipts {
            return Err(DeploymentReplayError::IncompleteHistory);
        }
        let mut completed = None;
        let mut selections_validated = 0;
        for event in events
            .iter()
            .filter(|event| event.execution_id() == execution_id)
        {
            match event.payload() {
                ExecutionEventPayload::ModelInferenceRequested { .. } => completed = None,
                ExecutionEventPayload::ModelInferenceCompleted { receipt } => {
                    completed = Some(receipt);
                }
                ExecutionEventPayload::ModelPolicySelected { selection } => {
                    // Ordinary replay already checks the exact request/result/
                    // selection join; retain an explicit error instead of panic.
                    let receipt = completed.ok_or(DeploymentReplayError::MissingReceipt)?;
                    let input = receipt.input();
                    history
                        .validate_active_interval(
                            input.model_id(),
                            input.model_revision(),
                            input.requested_at(),
                            selection.selected_at(),
                        )
                        .map_err(|reason| DeploymentReplayError::ModelUse {
                            inference: input.inference_id(),
                            reason,
                        })?;
                    selections_validated += 1;
                }
                _ => {}
            }
        }
        Ok(DeploymentReplaySummary {
            execution,
            selections_validated,
        })
    }
}

/// A physical execution could not be cross-validated against deployment evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeploymentReplayError {
    /// Ordinary physical causal replay rejected the event stream.
    Physical(ReplayError),
    /// Physical events and deployment recording name different episodes.
    Episode,
    /// Deployment history is empty or differs from the cumulative source count.
    IncompleteHistory,
    /// Selection did not have a preceding completed receipt.
    MissingReceipt,
    /// A selected inference contradicted recorded deployment.
    ModelUse {
        /// Exact inference whose deployment attribution failed.
        inference: InferenceId,
        /// Deployment interval validation failure.
        reason: ModelDeploymentUseError,
    },
}

impl fmt::Display for DeploymentReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "deployment-linked replay failed: {self:?}")
    }
}
impl Error for DeploymentReplayError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Physical(error) => Some(error),
            Self::ModelUse { reason, .. } => Some(reason),
            _ => None,
        }
    }
}
