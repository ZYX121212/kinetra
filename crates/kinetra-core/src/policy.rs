use crate::{
    ActionId, MAX_BOUND_STATE_FIELDS, PolicyId, StateSourceId, StateVersion, StateViewBinding,
    StateViewLineage, Timestamp,
};

/// A candidate action and the policy/state evidence that produced it.
///
/// A policy output carries no device authority. Its action must still pass the
/// command-safety stage and be bound to a valid execution permit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyOutput<A> {
    action: A,
    action_id: ActionId,
    policy_id: PolicyId,
    produced_at: Timestamp,
    state_source: StateSourceId,
    state_version: StateVersion,
    state_lineage: Option<StateViewLineage<1>>,
    state_context_binding: Option<StateViewBinding<MAX_BOUND_STATE_FIELDS>>,
}

impl<A> PolicyOutput<A> {
    /// Creates a candidate action with causal policy and state metadata.
    #[must_use]
    pub const fn new(
        action_id: ActionId,
        policy_id: PolicyId,
        produced_at: Timestamp,
        state_source: StateSourceId,
        state_version: StateVersion,
        action: A,
    ) -> Self {
        Self {
            action,
            action_id,
            policy_id,
            produced_at,
            state_source,
            state_version,
            state_lineage: None,
            state_context_binding: None,
        }
    }

    /// Attaches exact state-view lineage to this policy candidate.
    #[must_use]
    pub const fn with_state_lineage(mut self, lineage: StateViewLineage<1>) -> Self {
        self.state_lineage = Some(lineage);
        self
    }

    /// Borrows the candidate action.
    #[must_use]
    pub const fn action(&self) -> &A {
        &self.action
    }

    /// Consumes the output and returns the candidate action.
    #[must_use]
    pub fn into_action(self) -> A {
        self.action
    }

    /// Returns the candidate action identifier.
    #[must_use]
    pub const fn action_id(&self) -> ActionId {
        self.action_id
    }

    /// Returns the policy that produced the candidate.
    #[must_use]
    pub const fn policy_id(&self) -> PolicyId {
        self.policy_id
    }

    /// Returns when the candidate was produced.
    #[must_use]
    pub const fn produced_at(&self) -> Timestamp {
        self.produced_at
    }

    /// Returns the owner of the state used by the policy.
    #[must_use]
    pub const fn state_source(&self) -> StateSourceId {
        self.state_source
    }

    /// Returns the version of the state used by the policy.
    #[must_use]
    pub const fn state_version(&self) -> StateVersion {
        self.state_version
    }

    /// Returns exact state-view lineage when the policy consumed a bound view.
    #[must_use]
    pub const fn state_lineage(&self) -> Option<StateViewLineage<1>> {
        self.state_lineage
    }

    /// Attaches a bounded heterogeneous state context to this policy output.
    #[must_use]
    pub const fn with_state_context(
        mut self,
        binding: StateViewBinding<MAX_BOUND_STATE_FIELDS>,
    ) -> Self {
        self.state_context_binding = Some(binding);
        self
    }

    /// Returns the bounded heterogeneous state context used by the policy.
    #[must_use]
    pub const fn state_context(&self) -> Option<StateViewBinding<MAX_BOUND_STATE_FIELDS>> {
        self.state_context_binding
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClockDomain, StateFieldLineage};

    #[test]
    fn test_policy_output_preserves_candidate_and_causal_metadata() {
        let action_id = ActionId::from_u128(1);
        let policy_id = PolicyId::from_u128(2);
        let produced_at = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            3,
        );
        let state_source = StateSourceId::from_u128(4);
        let state_version = StateVersion::new(5);
        let output = PolicyOutput::new(
            action_id,
            policy_id,
            produced_at,
            state_source,
            state_version,
            6_u8,
        );

        assert_eq!(output.action(), &6);
        assert_eq!(output.action_id(), action_id);
        assert_eq!(output.policy_id(), policy_id);
        assert_eq!(output.produced_at(), produced_at);
        assert_eq!(output.state_source(), state_source);
        assert_eq!(output.state_version(), state_version);
        assert_eq!(output.into_action(), 6);
    }

    #[test]
    fn policy_output_can_carry_a_bounded_heterogeneous_binding() {
        let time = Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            3,
        );
        let fields = std::array::from_fn(|index| {
            StateFieldLineage::new(
                crate::StateFieldId::from_u128(index as u128 + 1),
                StateSourceId::from_u128(4),
                StateVersion::new(index as u64 + 1),
                time,
                Timestamp::from_nanos(time.domain(), 10),
            )
        });
        let binding = StateViewBinding::new(StateViewLineage::new(time, fields))
            .expect("all context fields are fresh");
        let output = PolicyOutput::new(
            ActionId::from_u128(1),
            PolicyId::from_u128(2),
            time,
            StateSourceId::from_u128(4),
            StateVersion::new(1),
            6_u8,
        )
        .with_state_context(binding);
        assert_eq!(output.state_context(), Some(binding));
    }
}
