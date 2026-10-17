use std::{error::Error, fmt};

/// Supervisor-observed lifecycle of exactly one worker generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenerationLifecycle {
    /// Configuration has been validated but no child exists.
    Configured,
    /// Child spawn is in progress.
    Spawning,
    /// The private channel exists but handshake is incomplete.
    Handshaking,
    /// Exact handshake completed and bounded work may be admitted.
    Ready,
    /// No new work is admitted while active work settles.
    Draining,
    /// A fault was observed and no safe continuity is assumed.
    Failed,
    /// The monitor is terminating and reaping the child.
    Terminating,
    /// OS termination was observed and reaped.
    Exited,
}

impl GenerationLifecycle {
    /// Applies one legal monotonic lifecycle transition.
    ///
    /// # Errors
    ///
    /// Returns [`LifecycleError`] for skipped, reversed, or post-exit changes.
    pub fn transition(&mut self, next: Self) -> Result<(), LifecycleError> {
        let legal = matches!(
            (*self, next),
            (Self::Configured, Self::Spawning)
                | (Self::Spawning, Self::Handshaking)
                | (Self::Handshaking, Self::Ready)
                | (Self::Ready, Self::Draining)
                | (Self::Draining | Self::Terminating, Self::Exited)
                | (
                    Self::Spawning | Self::Handshaking | Self::Ready | Self::Draining,
                    Self::Failed
                )
                | (Self::Failed, Self::Terminating)
        );
        if !legal {
            return Err(LifecycleError {
                from: *self,
                to: next,
            });
        }
        *self = next;
        Ok(())
    }
}

/// Illegal worker lifecycle transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifecycleError {
    /// Current state.
    pub from: GenerationLifecycle,
    /// Rejected next state.
    pub to: GenerationLifecycle,
}

impl fmt::Display for LifecycleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "illegal worker lifecycle transition {:?} -> {:?}",
            self.from, self.to
        )
    }
}

impl Error for LifecycleError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_generation_drains_and_exits_monotonically() {
        let mut state = GenerationLifecycle::Configured;
        for next in [
            GenerationLifecycle::Spawning,
            GenerationLifecycle::Handshaking,
            GenerationLifecycle::Ready,
            GenerationLifecycle::Draining,
            GenerationLifecycle::Exited,
        ] {
            state.transition(next).expect("legal transition");
        }
    }

    #[test]
    fn skipped_ready_transition_is_rejected() {
        let mut state = GenerationLifecycle::Configured;
        assert_eq!(
            state.transition(GenerationLifecycle::Ready),
            Err(LifecycleError {
                from: GenerationLifecycle::Configured,
                to: GenerationLifecycle::Ready,
            })
        );
    }
}
