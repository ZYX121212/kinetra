//! Exact active-plan data references; no execution permit or restoration path.
use super::ContextContractError;
use crate::{
    CapabilityId, ExecutionId, IntentId, SkillRunIdentity, TaskDeclaration, WorldEntitySelection,
};
/// Reference to the original admitted active child, separately from current observations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContextActivePlan {
    identity: SkillRunIdentity,
    child: ExecutionId,
    intent: IntentId,
    capability: CapabilityId,
    world_target: Option<WorldEntitySelection>,
}
impl ContextActivePlan {
    /// Validates unchanged original scope/window and nonzero causal IDs.
    /// The supplied data assert the original binding, not authority or source authentication.
    /// # Errors
    /// Rejects foreign principals/sessions, extended/empty/backward windows or reserved provenance.
    pub fn new(
        original: &TaskDeclaration,
        identity: SkillRunIdentity,
        child: ExecutionId,
        intent: IntentId,
        capability: CapabilityId,
        world_target: Option<WorldEntitySelection>,
    ) -> Result<Self, ContextContractError> {
        let task = original.identity();
        if identity.principal_id() != task.principal()
            || identity.session_id() != task.session()
            || identity.invocation_id().as_u128() == 0
            || identity.root_execution_id().as_u128() == 0
            || identity.skill_id().as_u128() == 0
            || child.as_u128() == 0
            || intent.as_u128() == 0
            || capability.as_u128() == 0
            || identity.root_execution_id() == child
            || identity
                .invoked_at()
                .checked_duration_since(task.declared_at())
                .is_err()
            || task
                .deadline()
                .checked_duration_since(identity.deadline())
                .is_err()
            || !identity
                .deadline()
                .checked_duration_since(identity.invoked_at())
                .is_ok_and(|duration| !duration.is_zero())
            || world_target.is_some_and(|selection| {
                let record = selection.record();
                record.entity_id().as_u128() == 0
                    || record.source().as_u128() == 0
                    || record.geometry().frame().as_u128() == 0
                    || record.version().get() == 0
            })
        {
            return Err(ContextContractError::Binding);
        }
        Ok(Self {
            identity,
            child,
            intent,
            capability,
            world_target,
        })
    }
    /// Original plan window assessment, independent from the owner phase or physical stopping.
    #[must_use]
    pub fn temporal_at(self, at: crate::Timestamp) -> super::ContextTemporalStatus {
        super::ContextTemporalStatus::assess(
            self.identity.invoked_at(),
            self.identity.deadline(),
            at,
        )
    }
    /// Original skill/parent invocation/scope/window; no authority grant.
    #[must_use]
    pub const fn identity(self) -> SkillRunIdentity {
        self.identity
    }
    /// Original active child execution identity.
    #[must_use]
    pub const fn child(self) -> ExecutionId {
        self.child
    }
    /// Original active child intent identity.
    #[must_use]
    pub const fn intent(self) -> IntentId {
        self.intent
    }
    /// Original semantic capability identity, not device address.
    #[must_use]
    pub const fn capability(self) -> CapabilityId {
        self.capability
    }
    /// Original World target binding, never retimestamped as current state.
    #[must_use]
    pub const fn world_target(self) -> Option<WorldEntitySelection> {
        self.world_target
    }
}
