use std::{error::Error, fmt};

/// Lifecycle state shared by managed runtime components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LifecycleState {
    /// Constructed but not yet started.
    Created,
    /// Starting or restoring required resources.
    Starting,
    /// Fully operational under its declared contract.
    Running,
    /// Operational with a declared limitation or fallback.
    Degraded,
    /// Unable to satisfy its operational contract.
    Failed,
    /// Performing bounded shutdown work.
    Stopping,
    /// Not running and no longer owns active resources.
    Stopped,
}

impl LifecycleState {
    /// Returns whether a transition from this state to `next` is valid.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Created, Self::Starting | Self::Stopped)
                | (
                    Self::Starting,
                    Self::Running | Self::Degraded | Self::Failed | Self::Stopping
                )
                | (
                    Self::Running,
                    Self::Degraded | Self::Failed | Self::Stopping
                )
                | (
                    Self::Degraded,
                    Self::Running | Self::Failed | Self::Stopping
                )
                | (
                    Self::Failed,
                    Self::Starting | Self::Stopping | Self::Stopped
                )
                | (Self::Stopping, Self::Stopped | Self::Failed)
                | (Self::Stopped, Self::Starting)
        )
    }

    /// Validates a transition and returns the destination state.
    ///
    /// # Errors
    ///
    /// Returns [`LifecycleTransitionError`] when `next` is not a declared
    /// transition from the current state.
    pub const fn transition_to(self, next: Self) -> Result<Self, LifecycleTransitionError> {
        if self.can_transition_to(next) {
            Ok(next)
        } else {
            Err(LifecycleTransitionError {
                from: self,
                to: next,
            })
        }
    }
}

/// An attempted lifecycle transition that is not part of the state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleTransitionError {
    from: LifecycleState,
    to: LifecycleState,
}

impl LifecycleTransitionError {
    /// Returns the state from which the transition was attempted.
    #[must_use]
    pub const fn from(self) -> LifecycleState {
        self.from
    }

    /// Returns the rejected destination state.
    #[must_use]
    pub const fn to(self) -> LifecycleState {
        self.to
    }
}

impl fmt::Display for LifecycleTransitionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid lifecycle transition from {:?} to {:?}",
            self.from, self.to
        )
    }
}

impl Error for LifecycleTransitionError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transition_to_valid_startup_path_returns_destination() {
        assert_eq!(
            LifecycleState::Created.transition_to(LifecycleState::Starting),
            Ok(LifecycleState::Starting)
        );
        assert_eq!(
            LifecycleState::Starting.transition_to(LifecycleState::Running),
            Ok(LifecycleState::Running)
        );
    }

    #[test]
    fn test_transition_to_supports_recovery_from_degraded() {
        assert_eq!(
            LifecycleState::Degraded.transition_to(LifecycleState::Running),
            Ok(LifecycleState::Running)
        );
    }

    #[test]
    fn test_transition_to_rejects_skipping_startup() {
        let error = LifecycleState::Created
            .transition_to(LifecycleState::Running)
            .expect_err("created components must pass through starting");

        assert_eq!(error.from(), LifecycleState::Created);
        assert_eq!(error.to(), LifecycleState::Running);
    }

    #[test]
    fn test_transition_to_rejects_same_state_as_transition() {
        assert_eq!(
            LifecycleState::Running.transition_to(LifecycleState::Running),
            Err(LifecycleTransitionError {
                from: LifecycleState::Running,
                to: LifecycleState::Running,
            })
        );
    }
}
