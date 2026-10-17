//! One-shot semantic activation and pure World bridge; no dispatch or device access.
use super::{TaskPlanCoordinator, TaskPlanError};
use crate::{
    CapabilityRegistry, ChildSettlement, WorldMotionProfile, WorldMotionSkillBridge,
    WorldMotionSkillBridgeError, WorldMotionSkillRequest,
};
use kinetra_core::{CapabilityAvailability, Timestamp, WorldMotionIntent};
use std::{error::Error, fmt};

impl TaskPlanCoordinator<WorldMotionIntent> {
    /// Activates once and bridges the exact original child before any submission.
    ///
    /// A pure bridge refusal truthfully settles this unsubmitted child, retaining
    /// its identities and motion charge. A later plan consumes recovery as well.
    /// No device handle, caller-selected settlement or refreshed selection is used.
    /// This does not authenticate a caller, admit a device action or record a journal.
    /// # Errors
    /// Preserves original activation/bridge errors. A failed settlement is retained
    /// separately; callers must stop rather than submit or retry the same child.
    pub fn activate_world_request(
        &mut self,
        availability: CapabilityAvailability,
        capabilities: &CapabilityRegistry,
        profile: WorldMotionProfile,
        at: Timestamp,
    ) -> Result<WorldMotionSkillRequest, TaskWorldActivationError> {
        let proposal = self
            .activate(availability, at)
            .map_err(|error| TaskWorldActivationError::Task(Box::new(error)))?;
        // Report original selection freshness at the actual invocation boundary
        // before a deadline-extension error can mask an already expired read.
        let bridged = profile
            .validate_intent(*proposal.intent(), at)
            .map_err(|error| {
                WorldMotionSkillBridgeError::Skill(crate::WorldMotionSkillError::Precondition(
                    error,
                ))
            })
            .and_then(|()| WorldMotionSkillBridge::bridge(proposal, capabilities, profile, at));
        match bridged {
            Ok(request) => Ok(request),
            Err(error) => {
                let settlement = self
                    .settle(ChildSettlement::bridge_refused(&proposal, at), at)
                    .err()
                    .map(Box::new);
                Err(TaskWorldActivationError::Bridge {
                    error: Box::new(error),
                    settlement,
                })
            }
        }
    }
}
/// Original one-shot semantic activation failure, never a physical success claim.
#[derive(Debug)]
pub enum TaskWorldActivationError {
    /// Original phase, clock, lease or capability failure.
    Task(Box<TaskPlanError>),
    /// Original pure bridge refusal and any secondary settlement failure.
    Bridge {
        /// Original World selection/scope error.
        error: Box<WorldMotionSkillBridgeError>,
        /// Unexpected settlement failure; never discard the original bridge cause.
        settlement: Option<Box<TaskPlanError>>,
    },
}
impl fmt::Display for TaskWorldActivationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "World task activation failed: {self:?}")
    }
}
impl Error for TaskWorldActivationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Task(error) => Some(error.as_ref()),
            Self::Bridge { error, .. } => Some(error.as_ref()),
        }
    }
}
