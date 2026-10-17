//! Bounded autonomous task components; no provider, network or device ownership.
mod context;
pub use context::{
    ContextAssembler, ContextAssemblyInput, ContextMemoryConflict, ContextMemoryInput,
    ContextMemoryReadView, MAX_CONTEXT_ASSEMBLY_DURATION, TaskContextAssemblyError,
};
mod budget;
mod memory;
pub use memory::{
    MemoryEpisodeBinding, MemoryEpisodeError, MemoryEpisodeProjection, MemoryExclusions,
    MemoryIndex, MemoryIndexError, MemoryKnowledgeError, MemoryKnowledgeProjection, MemoryResult,
    MemoryTaskError, MemoryTaskProjection, MemoryWorldEpisodeBinding,
};

pub use budget::{TaskBudgetError, TaskWorkBudget, TaskWorkKind, TaskWorkReservation};

mod coordinator;
pub use coordinator::{
    MAX_TASK_MEMORY_QUERIES, TaskContextReadReservation, TaskMemoryReadError,
    TaskMemoryReadReservation, TaskPlanCoordinator, TaskPlanError, TaskPlanPhase,
};

mod goal;
pub use goal::{VisitAndReturnEvaluator, VisitGoalConfig, VisitGoalError, VisitTaskCompletion};

mod world_bridge;
pub use world_bridge::TaskWorldActivationError;

mod journal;
pub use journal::{
    MAX_TASK_JOURNAL_RECORDS, TaskJournal, TaskJournalError, TaskJournalRecord, TaskTransition,
};

mod journal_replay;
pub use journal_replay::{
    TaskJournalReplay, TaskReplayError, TaskReplayInput, TaskReplayRecord, TaskReplaySummary,
};

mod journal_source;
pub use journal_source::{
    TaskReplayOperation, TaskReplayOperationInput, TaskReplayOperationRecord, TaskReplayPlan,
    TaskReplayWorldContext,
};
