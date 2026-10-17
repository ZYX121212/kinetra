//! Historical attributed assertions, never current scene facts or execution authority.
use super::{MemoryConditions, MemoryContractError, MemoryScope};
use crate::{TaskIdentity, Timestamp};
/// Maximum UTF-8 bytes of one assertion, leaving room for its explicit evidence label.
pub const MAX_KNOWLEDGE_TEXT_BYTES: usize = 1_536;
/// Maximum complete revisions in one bounded knowledge source.
pub const MAX_KNOWLEDGE_REVISIONS: usize = 8;
/// Meaning of an assertion; neither category establishes current observations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeTopic {
    /// A recorded operator preference, not a new task instruction.
    Preference,
    /// An attributed historical scene claim requiring new observations before action.
    Scene,
}
/// Recorded attribution, not proof of identity or physical truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeAttribution {
    /// A statement supplied through an explicitly trusted operator entry point.
    OperatorStatement,
    /// Model-derived text that must remain an unverified summary.
    ModelSummary,
}
/// Immutable bounded statement bound to its original task/user/robot and clock.
/// Recording an operator statement verifies only that assertion's provenance,
/// not the physical truth of its content or a right to execute it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeStatement {
    scope: MemoryScope,
    task: TaskIdentity,
    at: Timestamp,
    topic: KnowledgeTopic,
    attribution: KnowledgeAttribution,
    conditions: Option<MemoryConditions>,
    text: Box<str>,
}
impl KnowledgeStatement {
    /// Retains a bounded assertion at an original live recording instant.
    /// Later retrieval never renews that task or turns the assertion into state.
    /// # Errors
    /// Rejects foreign users/clocks, out-of-task timestamps and excessive/control text.
    pub fn new(
        scope: MemoryScope,
        task: TaskIdentity,
        at: Timestamp,
        topic: KnowledgeTopic,
        attribution: KnowledgeAttribution,
        conditions: Option<MemoryConditions>,
        text: &str,
    ) -> Result<Self, MemoryContractError> {
        if scope.principal() != task.principal() || task.require_live_at(at).is_err() {
            return Err(MemoryContractError::ScopeMismatch);
        }
        if text.is_empty()
            || text.len() > MAX_KNOWLEDGE_TEXT_BYTES
            || text.chars().any(|c| c.is_control() && c != '\n')
        {
            return Err(MemoryContractError::Capacity);
        }
        Ok(Self {
            scope,
            task,
            at,
            topic,
            attribution,
            conditions,
            text: text.into(),
        })
    }
    /// Returns the unchanged user/robot scope; not authentication.
    #[must_use]
    pub const fn scope(&self) -> MemoryScope {
        self.scope
    }
    /// Returns the original recording task, never a live permit.
    #[must_use]
    pub const fn task(&self) -> TaskIdentity {
        self.task
    }
    /// Returns the original timestamp, never retrieval time.
    #[must_use]
    pub const fn recorded_at(&self) -> Timestamp {
        self.at
    }
    /// Returns the immutable assertion category.
    #[must_use]
    pub const fn topic(&self) -> KnowledgeTopic {
        self.topic
    }
    /// Returns the attributed origin, not a physical truth classification.
    #[must_use]
    pub const fn attribution(&self) -> KnowledgeAttribution {
        self.attribution
    }
    /// Returns explicit historical body/skill applicability.
    #[must_use]
    pub const fn conditions(&self) -> Option<MemoryConditions> {
        self.conditions
    }
    /// Borrows original assertion text, which is always data.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}
