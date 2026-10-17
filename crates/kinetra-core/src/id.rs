use std::fmt;
use std::num::NonZeroU128;

macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident, $kind:literal) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(u128);

        impl $name {
            /// Creates an identifier from its stable numeric representation.
            #[must_use]
            pub const fn from_u128(value: u128) -> Self {
                Self(value)
            }

            /// Returns the stable numeric representation.
            #[must_use]
            pub const fn as_u128(self) -> u128 {
                self.0
            }
        }

        impl From<u128> for $name {
            fn from(value: u128) -> Self {
                Self::from_u128(value)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}:{:032x}", $kind, self.0)
            }
        }
    };
}

define_id!(
    /// Identifies one bounded autonomous task across all child plans.
    TaskId,
    "task"
);
define_id!(
    /// Identifies a physical or simulated device.
    DeviceId,
    "device"
);
define_id!(
    /// Identifies a managed inference model.
    ModelId,
    "model"
);
define_id!(
    /// Identifies one causally isolated inference request.
    InferenceId,
    "inference"
);
define_id!(
    /// Identifies a configured model backend implementation.
    ModelBackendId,
    "model-backend"
);
define_id!(
    /// Identifies a configured CPU or accelerator execution target.
    ModelExecutionTargetId,
    "model-target"
);
define_id!(
    /// Identifies a policy implementation or version.
    PolicyId,
    "policy"
);
define_id!(
    /// Identifies a registered skill.
    SkillId,
    "skill"
);
define_id!(
    /// Identifies a recorded episode.
    EpisodeId,
    "episode"
);
define_id!(
    /// Identifies an intent proposal.
    IntentId,
    "intent"
);
define_id!(
    /// Identifies one invocation of a registered skill.
    InvocationId,
    "invocation"
);
define_id!(
    /// Identifies a principal that can request physical execution.
    PrincipalId,
    "principal"
);
define_id!(
    /// Identifies the local or remote session that owns an execution lease.
    SessionId,
    "session"
);
define_id!(
    /// Identifies an authority decision that grants bounded execution rights.
    AuthorityId,
    "authority"
);
define_id!(
    /// Identifies a capability exposed through the semantic runtime.
    CapabilityId,
    "capability"
);
define_id!(
    /// Identifies a candidate or dispatched action.
    ActionId,
    "action"
);
define_id!(
    /// Identifies one end-to-end execution attempt.
    ExecutionId,
    "execution"
);
define_id!(
    /// Identifies an observable event in an execution or episode.
    EventId,
    "event"
);
define_id!(
    /// Identifies the producer that owns a state value.
    StateSourceId,
    "state-source"
);
define_id!(
    /// Identifies one logical state field and its single owning producer.
    StateFieldId,
    "state-field"
);
define_id!(
    /// Identifies one bounded semantic entity in the world model.
    WorldEntityId,
    "world-entity"
);
define_id!(
    /// Identifies one finite runtime resource admitted by the resource arbiter.
    ResourceId,
    "resource"
);
define_id!(
    /// Identifies the process or subsystem that owns a finite resource.
    ResourceOwnerId,
    "resource-owner"
);
define_id!(
    /// Identifies a coordinate frame used by spatial values.
    FrameId,
    "frame"
);
define_id!(
    /// Identifies a safety rule that contributed to a decision.
    SafetyRuleId,
    "safety-rule"
);

macro_rules! define_nonzero_id {
    ($(#[$meta:meta])* $name:ident, $kind:literal) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub struct $name(NonZeroU128);

        impl $name {
            /// Creates an identifier, rejecting the reserved zero value.
            #[must_use]
            pub const fn new(value: u128) -> Option<Self> {
                match NonZeroU128::new(value) {
                    Some(value) => Some(Self(value)),
                    None => None,
                }
            }

            /// Returns the stable numeric representation.
            #[must_use]
            pub const fn as_u128(self) -> u128 {
                self.0.get()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}:{:032x}", $kind, self.0.get())
            }
        }
    };
}

define_nonzero_id!(
    /// Identifies one configured Kinetra runtime role across process launches.
    RuntimeId,
    "runtime"
);
define_nonzero_id!(
    /// Identifies one opaque, equality-only runtime process generation.
    RuntimeGenerationId,
    "runtime-generation"
);
define_nonzero_id!(
    /// Correlates one protocol request and its bounded responses.
    CorrelationId,
    "correlation"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_device_id_round_trips_numeric_value() {
        let id = DeviceId::from_u128(42);

        assert_eq!(id.as_u128(), 42);
    }

    #[test]
    fn test_identifiers_of_same_kind_compare_by_value() {
        let first = IntentId::from_u128(1);
        let second = IntentId::from_u128(2);

        assert!(first < second);
    }

    #[test]
    fn test_identifier_display_includes_domain_and_fixed_width_value() {
        let id = ExecutionId::from_u128(0x2a);

        assert_eq!(id.to_string(), "execution:0000000000000000000000000000002a");
    }

    #[test]
    fn test_process_identities_reject_zero() {
        assert_eq!(RuntimeId::new(0), None);
        assert_eq!(RuntimeGenerationId::new(0), None);
        assert_eq!(CorrelationId::new(0), None);
    }
}
