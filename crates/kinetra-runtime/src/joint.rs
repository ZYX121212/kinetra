//! Bounded joint policy and independent intent/command checks.

mod execution;
mod flight;
mod preparation;
mod recording;
pub use execution::{JointExecution, JointExecutionError};
pub use recording::{
    JointDegradedCapture, JointFaultSnapshot, JointFlightSnapshot, JointRecordedStartError,
    JointRecording, JointRecordingError,
};
mod routing;
mod skill;
pub use preparation::{
    JointPreparationConfig, JointPreparationError, JointPreparationEvidence, PreparedJointExecution,
};
mod verification;
mod watchdog;
pub use flight::{
    JointAdmissionAttempt, JointCommandFlight, JointFlightError, JointFlightPhase,
    JointFlightTimeout, JointSubmissionError,
};
pub use routing::{
    JointCompletionError, JointCompletionProgress, JointCompletionRouter, JointPendingCompletion,
};
pub use skill::{JointSkill, JointSkillRequest, JointSkillRequestError};
pub use verification::{
    JointVerification, JointVerificationConfigError, JointVerificationError, JointVerificationGoal,
    JointVerificationMismatch, JointVerifier,
};
pub use watchdog::{
    JointExecutionWatchdog, JointWatchdogCause, JointWatchdogConfigError, JointWatchdogError,
    JointWatchdogStatus,
};

use std::{error::Error, fmt, time::Duration};

use kinetra_core::{
    CommandSafetyDecision, DeviceId, IntentSafetyDecision, JointAction, JointIntent, JointLimits,
    JointState, JointVelocity, SafetyEvaluation, SafetyFinding, SafetyReason, SafetyRuleId,
    Timestamp,
};

/// Invalid joint command lookahead configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JointSafetyConfigError {
    /// A command must have a nonzero maximum holding interval.
    ZeroHoldingInterval,
}

impl fmt::Display for JointSafetyConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid joint safety configuration: {self:?}")
    }
}
impl Error for JointSafetyConfigError {}

/// Allocation-free joint safety and position-seeking velocity policy.
///
/// The lookahead assumes the commissioned speed ceiling bounds travel since
/// acquisition and that an independent owner stops/replaces a command within
/// `maximum_hold`. It does not model braking distance or prove hardware safety.
/// The future execution owner must enforce those assumptions at handoff and
/// through its watchdog; constructing this helper starts no execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JointSafetyRuntime {
    device_id: DeviceId,
    limits: JointLimits,
    maximum_hold: Duration,
    rule_id: SafetyRuleId,
}

impl JointSafetyRuntime {
    /// Binds a commissioned device envelope and maximum command holding time.
    ///
    /// # Errors
    /// Rejects a zero holding interval.
    pub fn new(
        device_id: DeviceId,
        limits: JointLimits,
        maximum_hold: Duration,
        rule_id: SafetyRuleId,
    ) -> Result<Self, JointSafetyConfigError> {
        if maximum_hold.is_zero() {
            return Err(JointSafetyConfigError::ZeroHoldingInterval);
        }
        Ok(Self {
            device_id,
            limits,
            maximum_hold,
            rule_id,
        })
    }

    /// Returns the holding interval that the execution watchdog must enforce.
    #[must_use]
    pub const fn maximum_hold(self) -> Duration {
        self.maximum_hold
    }

    /// Rejects invalid feedback or an out-of-envelope semantic target.
    #[must_use]
    pub fn evaluate_intent(
        self,
        state: JointState,
        at: Timestamp,
        intent: JointIntent,
    ) -> IntentSafetyDecision<JointIntent> {
        if let Err(finding) = self.require_state(state, at) {
            return IntentSafetyDecision::Reject { finding };
        }
        let JointIntent::MoveTo(target) = intent;
        if !self.contains(target.radians()) {
            return IntentSafetyDecision::Reject {
                finding: self.finding(state, at, SafetyReason::JointLimit),
            };
        }
        IntentSafetyDecision::Allow {
            intent,
            evaluation: Self::evaluation(state, at),
        }
    }

    /// Produces a finite candidate that approaches the target over one holding
    /// interval, bounded symmetrically in either direction. An exact target
    /// produces `Stop`, even when feedback still reports motion.
    ///
    /// This candidate is neither command approval nor arrival verification.
    /// It must pass `evaluate_command` and finite permit binding before use.
    ///
    /// # Errors
    /// Returns the intent/state finding or an invalid-command arithmetic finding.
    pub fn policy_action(
        self,
        state: JointState,
        at: Timestamp,
        intent: JointIntent,
    ) -> Result<JointAction, SafetyFinding> {
        if let Some(finding) = self.evaluate_intent(state, at, intent).finding() {
            return Err(finding);
        }
        let JointIntent::MoveTo(target) = intent;
        let error = target.radians() - state.observation().position().radians();
        if !error.is_finite() {
            return Err(self.finding(state, at, SafetyReason::InvalidCommand));
        }
        if error == 0.0 {
            return Ok(JointAction::Stop);
        }
        let speed = self.limits.maximum_speed().radians_per_second();
        let candidate = (error / self.maximum_hold.as_secs_f64()).clamp(-speed, speed);
        JointVelocity::new(candidate)
            .map(JointAction::Velocity)
            .map_err(|_| self.finding(state, at, SafetyReason::InvalidCommand))
    }

    /// Independently checks a policy candidate and conservative travel interval.
    ///
    /// Feedback age contributes a symmetric `maximum_speed * age` uncertainty.
    /// Both candidate travel and continued measured velocity are checked for the
    /// full holding interval. No policy trust or previous intent approval is used.
    /// Explicit `Stop` remains available with stale or unhealthy feedback from
    /// this device; it still requires authority/permit binding and measured proof.
    #[must_use]
    pub fn evaluate_command(
        self,
        state: JointState,
        at: Timestamp,
        action: JointAction,
    ) -> CommandSafetyDecision<JointAction> {
        if state.observation().device_id() != self.device_id {
            return CommandSafetyDecision::Reject {
                finding: self.finding(state, at, SafetyReason::DeviceUnhealthy),
            };
        }
        if at
            .checked_duration_since(state.observation().observed_at())
            .is_err()
        {
            return CommandSafetyDecision::Reject {
                finding: self.finding(state, at, SafetyReason::InvalidStateTime),
            };
        }
        let JointAction::Velocity(velocity) = action else {
            return CommandSafetyDecision::Allow {
                action,
                evaluation: Self::evaluation(state, at),
            };
        };
        if let Err(finding) = self.require_state(state, at) {
            return CommandSafetyDecision::Interrupt { finding };
        }
        if velocity.radians_per_second().abs() > self.limits.maximum_speed().radians_per_second() {
            return CommandSafetyDecision::Reject {
                finding: self.finding(state, at, SafetyReason::VelocityLimit),
            };
        }
        let Ok(age) = at.checked_duration_since(state.observation().observed_at()) else {
            return CommandSafetyDecision::Interrupt {
                finding: self.finding(state, at, SafetyReason::InvalidStateTime),
            };
        };
        let uncertainty = self.limits.maximum_speed().radians_per_second() * age.as_secs_f64();
        let position = state.observation().position().radians();
        for speed in [
            JointVelocity::ZERO,
            velocity,
            state.observation().velocity(),
        ] {
            let projected = position + speed.radians_per_second() * self.maximum_hold.as_secs_f64();
            if !self.contains(projected - uncertainty) || !self.contains(projected + uncertainty) {
                return CommandSafetyDecision::Interrupt {
                    finding: self.finding(state, at, SafetyReason::JointLimit),
                };
            }
        }
        CommandSafetyDecision::Allow {
            action,
            evaluation: Self::evaluation(state, at),
        }
    }

    fn require_state(self, state: JointState, at: Timestamp) -> Result<(), SafetyFinding> {
        let observation = state.observation();
        let reason = if observation.device_id() != self.device_id {
            Some(SafetyReason::DeviceUnhealthy)
        } else if at
            .checked_duration_since(observation.observed_at())
            .is_err()
        {
            Some(SafetyReason::InvalidStateTime)
        } else if !state.is_fresh_at(at) {
            Some(SafetyReason::StaleState)
        } else if !self.contains(observation.position().radians()) {
            Some(SafetyReason::JointLimit)
        } else if observation.velocity().radians_per_second().abs()
            > self.limits.maximum_speed().radians_per_second()
        {
            Some(SafetyReason::VelocityLimit)
        } else if observation.current().amperes().abs() > self.limits.maximum_current().amperes() {
            // Electrical health only: current is not torque/contact force.
            Some(SafetyReason::DeviceUnhealthy)
        } else {
            None
        };
        reason.map_or(Ok(()), |reason| Err(self.finding(state, at, reason)))
    }

    fn contains(self, position: f64) -> bool {
        position.is_finite()
            && position >= self.limits.minimum().radians()
            && position <= self.limits.maximum().radians()
    }

    fn evaluation(state: JointState, at: Timestamp) -> SafetyEvaluation {
        SafetyEvaluation::new(at, state.source(), state.version())
    }

    fn finding(self, state: JointState, at: Timestamp, reason: SafetyReason) -> SafetyFinding {
        SafetyFinding::new(self.rule_id, reason, Self::evaluation(state, at))
    }
}

#[cfg(test)]
mod tests;
