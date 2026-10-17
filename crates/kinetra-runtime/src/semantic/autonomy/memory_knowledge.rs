//! Exact attributed knowledge projection; complete source verification belongs to adapters.
use kinetra_core::{
    KnowledgeAttribution, KnowledgeStatement, KnowledgeTopic, MAX_KNOWLEDGE_REVISIONS,
    MemoryContractError, MemoryEvidence, MemoryId, MemoryKind, MemoryRecord, MemoryRetention,
    MemoryRevision, MemorySource, MemorySourceKind, MemorySourceReference, MemorySourceStatus,
};
use std::{error::Error, fmt};
/// Complete bounded historical revisions, not a scene snapshot or user authentication.
#[derive(Debug, Clone)]
pub struct MemoryKnowledgeProjection {
    id: MemoryId,
    retention: MemoryRetention,
    statements: Box<[KnowledgeStatement]>,
    sources: Box<[MemorySourceReference]>,
    body: String,
}
impl MemoryKnowledgeProjection {
    /// Validates complete revision bindings supplied by a trusted original-byte adapter.
    /// Each source pins the complete prefix through its own statement, including the first.
    /// This function does not inspect files, certify a human or establish physical truth.
    /// # Errors
    /// Rejects capacity, changed scope/topic, repeated source digests or mismatched source facts.
    pub fn from_history(
        id: MemoryId,
        retention: MemoryRetention,
        statements: &[KnowledgeStatement],
        sources: &[MemorySourceReference],
    ) -> Result<Self, MemoryKnowledgeError> {
        let Some(first) = statements.first() else {
            return Err(MemoryKnowledgeError::Binding);
        };
        if statements.len() > MAX_KNOWLEDGE_REVISIONS || statements.len() != sources.len() {
            return Err(MemoryKnowledgeError::Binding);
        }
        for (index, (statement, source)) in statements.iter().zip(sources).enumerate() {
            if statement.scope() != first.scope()
                || statements[..index].contains(statement)
                || statement.topic() != first.topic()
                || source.scope() != statement.scope()
                || source.task() != statement.task()
                || source.recorded_at() != statement.recorded_at()
                || source.kind() != MemorySourceKind::Task
                || sources[..index]
                    .iter()
                    .any(|old| old.digest() == source.digest())
            {
                return Err(MemoryKnowledgeError::Binding);
            }
        }
        let current = statements.last().ok_or(MemoryKnowledgeError::Binding)?;
        let body = format!(
            "Historical {:?}; attributed {:?}. This records an assertion, not an independently observed scene, physical outcome, current task instruction or execution authority. Original text:\n{}",
            current.topic(),
            current.attribution(),
            current.text()
        );
        Ok(Self {
            id,
            retention,
            statements: statements.into(),
            sources: sources.into(),
            body,
        })
    }
    /// Creates the exact historical record represented by the verified complete source.
    /// # Errors
    /// Returns the original bounded record contract rejection.
    pub fn record(&self) -> Result<MemoryRecord, MemoryKnowledgeError> {
        let first = &self.statements[0];
        let current = self
            .statements
            .last()
            .ok_or(MemoryKnowledgeError::Binding)?;
        let references = self.references();
        MemoryRecord::new(
            self.id,
            MemoryRevision::new(
                u64::try_from(self.statements.len()).map_err(|_| MemoryKnowledgeError::Binding)?,
            )
            .map_err(MemoryKnowledgeError::Contract)?,
            first.scope(),
            MemoryKind::Knowledge,
            first.recorded_at(),
            self.retention,
            match current.attribution() {
                KnowledgeAttribution::OperatorStatement => MemoryEvidence::RecordedFact,
                KnowledgeAttribution::ModelSummary => MemoryEvidence::UnverifiedSummary,
            },
            current.conditions(),
            &self.body,
            &self.tags(),
            &references,
        )
        .map_err(MemoryKnowledgeError::Contract)
    }
    /// Advances one exact source prefix; old identity, creation and retention remain unchanged.
    /// The caller must still apply `MemoryIndex`'s expected-revision publication gate.
    /// # Errors
    /// Rejects missing/rewritten history, rollback, retention changes or a substituted old record.
    pub fn correct(
        &self,
        previous: &Self,
        original: &MemoryRecord,
    ) -> Result<MemoryRecord, MemoryKnowledgeError> {
        if previous.record()? != *original
            || self.id != previous.id
            || self.retention != previous.retention
            || self.statements.len() != previous.statements.len() + 1
            || self.statements[..previous.statements.len()] != *previous.statements
            || self.sources[..previous.sources.len()] != *previous.sources
        {
            return Err(MemoryKnowledgeError::PrefixChanged);
        }
        self.record()
    }
    /// Checks the immutable first/current association before independently captured sources join.
    /// # Errors
    /// Rejects an anchor that is not the exact original first statement and prefix reference.
    pub fn with_anchor(&self, first: &Self) -> Result<Self, MemoryKnowledgeError> {
        if first.statements.len() != 1
            || self.id != first.id
            || self.retention != first.retention
            || self.statements[0] != first.statements[0]
            || self.sources[0] != first.sources[0]
        {
            return Err(MemoryKnowledgeError::PrefixChanged);
        }
        Ok(self.clone())
    }
    fn tags(&self) -> [&'static str; 3] {
        let current = &self.statements[self.statements.len() - 1];
        [
            "knowledge-v1",
            match current.topic() {
                KnowledgeTopic::Preference => "knowledge-preference",
                KnowledgeTopic::Scene => "knowledge-scene",
            },
            match current.attribution() {
                KnowledgeAttribution::OperatorStatement => "knowledge-operator-statement",
                KnowledgeAttribution::ModelSummary => "knowledge-model-summary",
            },
        ]
    }
    fn references(&self) -> Vec<MemorySourceReference> {
        match self.sources.as_ref() {
            [first] => vec![*first],
            sources => vec![sources[0], sources[sources.len() - 1]],
        }
    }
}
impl MemorySource for MemoryKnowledgeProjection {
    fn inspect(&self, source: &MemorySourceReference, record: &MemoryRecord) -> MemorySourceStatus {
        if source.kind() != MemorySourceKind::Task {
            return MemorySourceStatus::Unchecked;
        }
        let Some(current) = self.statements.last() else {
            return MemorySourceStatus::Corrupt;
        };
        let evidence = match current.attribution() {
            KnowledgeAttribution::OperatorStatement => MemoryEvidence::RecordedFact,
            KnowledgeAttribution::ModelSummary => MemoryEvidence::UnverifiedSummary,
        };
        if !self.references().contains(source)
            || record.id() != self.id
            || record.revision().get() != u64::try_from(self.statements.len()).unwrap_or(0)
            || record.scope() != current.scope()
            || record.kind() != MemoryKind::Knowledge
            || record.created_at() != self.statements[0].recorded_at()
            || record.retention() != self.retention
            || record.evidence() != evidence
            || record.conditions() != current.conditions()
            || record.body() != self.body
            || record.tags().iter().map(AsRef::as_ref).ne(self.tags())
            || record.sources() != self.references()
        {
            return MemorySourceStatus::Corrupt;
        }
        MemorySourceStatus::Verified
    }
}
/// Typed historical assertion/projection failure; never a physical outcome.
#[derive(Debug)]
pub enum MemoryKnowledgeError {
    /// Independent statement/source facts or bounded history differ.
    Binding,
    /// A complete prior prefix or immutable first-source metadata changed.
    PrefixChanged,
    /// Bounded Memory data rejected.
    Contract(MemoryContractError),
}
impl fmt::Display for MemoryKnowledgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "knowledge memory rejected: {self:?}")
    }
}
impl Error for MemoryKnowledgeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(e) => Some(e),
            _ => None,
        }
    }
}
