//! Trusted binding, lifetime, settlement, and ordered-plan coordination.

mod binding;
mod coordinator;
mod lifetime;
mod settlement;

pub use binding::{BoundChild, BoundSkillPlan, PlanBindingError};
pub use coordinator::{SkillCoordinatorError, SkillPlanCoordinator};
pub use lifetime::{SkillPlanCancellationRequest, SkillRunLease, SkillRunLeaseError};
pub use settlement::{
    ChildSettlement, ChildSettlementError, ChildSettlementKind, MotionChildSettlementAdapter,
    WorldChildOutcome, WorldChildSettlementAdapter,
};

#[cfg(test)]
mod tests;
