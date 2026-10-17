use std::{error::Error, fmt};

use crate::{ActionId, SafetyRuleId, StateSourceId, StateVersion, Timestamp};

/// Immutable evidence that a local emergency-stop input became latched.
///
/// This value deliberately exposes no software clear operation. Reset authority
/// belongs to the hardware or supervisory path that owns the physical latch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EmergencyStopLatch {
    latched_at: Timestamp,
    rule_id: SafetyRuleId,
}

impl EmergencyStopLatch {
    /// Creates evidence for a newly observed emergency-stop latch.
    #[must_use]
    pub const fn new(rule_id: SafetyRuleId, latched_at: Timestamp) -> Self {
        Self {
            latched_at,
            rule_id,
        }
    }

    /// Returns the safety rule representing the physical or supervisory latch.
    #[must_use]
    pub const fn rule_id(self) -> SafetyRuleId {
        self.rule_id
    }

    /// Returns when the latch became authoritative to the runtime.
    #[must_use]
    pub const fn latched_at(self) -> Timestamp {
        self.latched_at
    }
}

/// Stable category explaining why safety intervened in an execution path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SafetyReason {
    /// The caller lacks authority for the requested effect.
    Unauthorized,
    /// The required capability is not currently available.
    CapabilityUnavailable,
    /// Spatial values use an unsupported or inconsistent coordinate frame.
    FrameMismatch,
    /// The requested target is outside the allowed workspace.
    WorkspaceLimit,
    /// A velocity exceeds the applicable bound.
    VelocityLimit,
    /// A joint position or motion exceeds the applicable bound.
    JointLimit,
    /// A temperature exceeds the applicable operating bound.
    ThermalLimit,
    /// Available battery energy is below the required bound.
    BatteryLimit,
    /// Required state cannot be proven fresh.
    StaleState,
    /// State time cannot be compared safely with the evaluation time.
    InvalidStateTime,
    /// An intent, permit, policy, or command missed its deadline.
    DeadlineExceeded,
    /// A required heartbeat or lease expired.
    WatchdogExpired,
    /// An emergency-stop latch prevents or interrupts execution.
    EmergencyStop,
    /// A candidate action violates its domain contract.
    InvalidCommand,
    /// A required device does not satisfy its health contract.
    DeviceUnhealthy,
}

/// State and time evidence against which safety evaluated a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SafetyEvaluation {
    evaluated_at: Timestamp,
    state_source: StateSourceId,
    state_version: StateVersion,
}

impl SafetyEvaluation {
    /// Creates evidence for one safety evaluation.
    #[must_use]
    pub const fn new(
        evaluated_at: Timestamp,
        state_source: StateSourceId,
        state_version: StateVersion,
    ) -> Self {
        Self {
            evaluated_at,
            state_source,
            state_version,
        }
    }

    /// Returns when the evaluation occurred.
    #[must_use]
    pub const fn evaluated_at(self) -> Timestamp {
        self.evaluated_at
    }

    /// Returns the owner of the state used by the evaluation.
    #[must_use]
    pub const fn state_source(self) -> StateSourceId {
        self.state_source
    }

    /// Returns the version of the state used by the evaluation.
    #[must_use]
    pub const fn state_version(self) -> StateVersion {
        self.state_version
    }
}

/// Auditable evidence describing a safety intervention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SafetyFinding {
    evaluation: SafetyEvaluation,
    reason: SafetyReason,
    rule_id: SafetyRuleId,
}

impl SafetyFinding {
    /// Creates an intervention finding for a specific rule and evaluation.
    #[must_use]
    pub const fn new(
        rule_id: SafetyRuleId,
        reason: SafetyReason,
        evaluation: SafetyEvaluation,
    ) -> Self {
        Self {
            evaluation,
            reason,
            rule_id,
        }
    }

    /// Returns the rule that caused the intervention.
    #[must_use]
    pub const fn rule_id(self) -> SafetyRuleId {
        self.rule_id
    }

    /// Returns the stable intervention category.
    #[must_use]
    pub const fn reason(self) -> SafetyReason {
        self.reason
    }

    /// Returns the state and time evidence used by the rule.
    #[must_use]
    pub const fn evaluation(self) -> SafetyEvaluation {
        self.evaluation
    }
}

/// Intent-stage decision made before a policy can produce a candidate action.
///
/// This type intentionally has no `Interrupt` variant because an intent-stage
/// decision occurs before physical execution begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntentSafetyDecision<I> {
    /// The original intent is permitted without modification.
    Allow {
        /// Evidence used to approve the intent.
        evaluation: SafetyEvaluation,
        /// Approved original intent.
        intent: I,
    },
    /// A bounded replacement intent is permitted after a rule intervention.
    Clamp {
        /// Adjusted intent that may continue to policy evaluation.
        intent: I,
        /// Rule and evidence that produced the adjustment.
        finding: SafetyFinding,
    },
    /// No intent may continue to policy evaluation.
    Reject {
        /// Rule and evidence that rejected the proposal.
        finding: SafetyFinding,
    },
}

impl<I> IntentSafetyDecision<I> {
    /// Returns whether an intent value may proceed to policy evaluation.
    #[must_use]
    pub const fn is_permitted(&self) -> bool {
        matches!(self, Self::Allow { .. } | Self::Clamp { .. })
    }

    /// Borrows the permitted intent, including a clamped replacement.
    #[must_use]
    pub const fn permitted_intent(&self) -> Option<&I> {
        match self {
            Self::Allow { intent, .. } | Self::Clamp { intent, .. } => Some(intent),
            Self::Reject { .. } => None,
        }
    }

    /// Returns the evaluation evidence for every decision outcome.
    #[must_use]
    pub const fn evaluation(&self) -> SafetyEvaluation {
        match self {
            Self::Allow { evaluation, .. } => *evaluation,
            Self::Clamp { finding, .. } | Self::Reject { finding } => finding.evaluation(),
        }
    }

    /// Returns intervention evidence for clamped or rejected decisions.
    #[must_use]
    pub const fn finding(&self) -> Option<SafetyFinding> {
        match self {
            Self::Allow { .. } => None,
            Self::Clamp { finding, .. } | Self::Reject { finding } => Some(*finding),
        }
    }
}

/// Command-stage decision made immediately before device dispatch.
///
/// This is deliberately distinct from [`IntentSafetyDecision`]. An intent-stage
/// approval cannot be passed to a device as a command-stage approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandSafetyDecision<A> {
    /// The original candidate action is permitted without modification.
    Allow {
        /// Approved original candidate action.
        action: A,
        /// Evidence used to approve the action.
        evaluation: SafetyEvaluation,
    },
    /// A bounded replacement action is permitted after a rule intervention.
    Clamp {
        /// Adjusted action that may be dispatched.
        action: A,
        /// Rule and evidence that produced the adjustment.
        finding: SafetyFinding,
    },
    /// The candidate action must not be dispatched.
    Reject {
        /// Rule and evidence that rejected the action.
        finding: SafetyFinding,
    },
    /// An active execution must enter its declared bounded fallback.
    Interrupt {
        /// Rule and evidence that interrupted execution.
        finding: SafetyFinding,
    },
}

impl<A> CommandSafetyDecision<A> {
    /// Returns whether an action value may be dispatched to a device.
    #[must_use]
    pub const fn is_permitted(&self) -> bool {
        matches!(self, Self::Allow { .. } | Self::Clamp { .. })
    }

    /// Borrows the permitted action, including a clamped replacement.
    #[must_use]
    pub const fn permitted_action(&self) -> Option<&A> {
        match self {
            Self::Allow { action, .. } | Self::Clamp { action, .. } => Some(action),
            Self::Reject { .. } | Self::Interrupt { .. } => None,
        }
    }

    /// Returns the evaluation evidence for every decision outcome.
    #[must_use]
    pub const fn evaluation(&self) -> SafetyEvaluation {
        match self {
            Self::Allow { evaluation, .. } => *evaluation,
            Self::Clamp { finding, .. }
            | Self::Reject { finding }
            | Self::Interrupt { finding } => finding.evaluation(),
        }
    }

    /// Returns intervention evidence for non-allow decisions.
    #[must_use]
    pub const fn finding(&self) -> Option<SafetyFinding> {
        match self {
            Self::Allow { .. } => None,
            Self::Clamp { finding, .. }
            | Self::Reject { finding }
            | Self::Interrupt { finding } => Some(*finding),
        }
    }

    /// Converts a permitted decision into the only action type accepted by the
    /// motion-device HAL.
    ///
    /// # Errors
    ///
    /// Returns [`CommandBlocked::Rejected`] or [`CommandBlocked::Interrupted`]
    /// without exposing an action when dispatch is not permitted.
    pub fn into_approved(
        self,
        action_id: ActionId,
    ) -> Result<SafetyApprovedAction<A>, CommandBlocked> {
        match self {
            Self::Allow { action, evaluation } => Ok(SafetyApprovedAction {
                action,
                action_id,
                evaluation,
                finding: None,
            }),
            Self::Clamp { action, finding } => Ok(SafetyApprovedAction {
                action,
                action_id,
                evaluation: finding.evaluation(),
                finding: Some(finding),
            }),
            Self::Reject { finding } => Err(CommandBlocked::Rejected(finding)),
            Self::Interrupt { finding } => Err(CommandBlocked::Interrupted(finding)),
        }
    }
}

/// A candidate action proven to have passed command safety.
///
/// This value does not replace an [`crate::ExecutionPermit`] or lower-level
/// hardware safety. Its fields are private so normal construction flows through
/// [`CommandSafetyDecision::into_approved`]. It is deliberately not `Clone`;
/// permit binding consumes it.
#[derive(Debug, PartialEq, Eq)]
pub struct SafetyApprovedAction<A> {
    action: A,
    action_id: ActionId,
    evaluation: SafetyEvaluation,
    finding: Option<SafetyFinding>,
}

impl<A> SafetyApprovedAction<A> {
    /// Borrows the action that passed command safety.
    #[must_use]
    pub const fn action(&self) -> &A {
        &self.action
    }

    /// Consumes the approval and returns its action.
    #[must_use]
    pub fn into_action(self) -> A {
        self.action
    }

    /// Returns the candidate action identifier.
    #[must_use]
    pub const fn action_id(&self) -> ActionId {
        self.action_id
    }

    /// Returns the state and time evidence used by command safety.
    #[must_use]
    pub const fn evaluation(&self) -> SafetyEvaluation {
        self.evaluation
    }

    /// Returns the clamp finding when safety adjusted the action.
    #[must_use]
    pub const fn finding(&self) -> Option<SafetyFinding> {
        self.finding
    }
}

/// A non-dispatchable command-safety outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandBlocked {
    /// The candidate action was rejected before dispatch.
    Rejected(SafetyFinding),
    /// The active execution must enter its bounded fallback.
    Interrupted(SafetyFinding),
}

impl CommandBlocked {
    /// Returns the finding that blocked dispatch.
    #[must_use]
    pub const fn finding(self) -> SafetyFinding {
        match self {
            Self::Rejected(finding) | Self::Interrupted(finding) => finding,
        }
    }
}

impl fmt::Display for CommandBlocked {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let finding = self.finding();
        let outcome = match self {
            Self::Rejected(_) => "rejected",
            Self::Interrupted(_) => "interrupted",
        };
        write!(
            formatter,
            "command {outcome} by {}: {:?}",
            finding.rule_id(),
            finding.reason()
        )
    }
}

impl Error for CommandBlocked {}

#[cfg(test)]
mod tests;
