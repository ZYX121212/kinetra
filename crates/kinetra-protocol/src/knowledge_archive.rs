//! Complete bounded assertion revision sources; integrity is not author authentication.
use super::memory_archive::dto::{Bounded, Scope, Time};
use crate::{decode_agent_task_declaration, encode_agent_task_declaration};
use kinetra_core::{
    KnowledgeAttribution, KnowledgeStatement, KnowledgeTopic, MAX_KNOWLEDGE_REVISIONS,
    MemoryConditions, MemoryContractError, MemoryId, MemoryRetention, MemoryRevision,
    SkillRevision, StateVersion, TaskDeclaration,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
};
/// Independent offline source identifier, not a live Agent schema.
pub const KNOWLEDGE_ARCHIVE_MAGIC: &[u8; 8] = b"KNOWSRC1";
/// Initial complete knowledge-source format.
pub const KNOWLEDGE_ARCHIVE_VERSION: u32 = 1;
/// Complete source ceiling; includes every prior assertion and original task declaration.
pub const MAX_KNOWLEDGE_ARCHIVE_BYTES: usize = 64 * 1024;
const HEADER: usize = 48;
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    task: TaskDeclaration,
    statement: KnowledgeStatement,
}
/// Immutable assertion history with no omitted revisions, live state or actuator authority.
/// Each prefix has its own complete-file digest; an external initial source can anchor updates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeSourceArchive {
    id: MemoryId,
    retention: MemoryRetention,
    entries: Box<[Entry]>,
    revision: MemoryRevision,
}
impl KnowledgeSourceArchive {
    /// Starts one bounded knowledge identity at its original statement and finite retention.
    /// The caller owns producer trust and must obtain statements outside model write tools.
    /// # Errors
    /// Rejects a statement/declaration mismatch or an excessive complete encoding.
    pub fn new(
        id: MemoryId,
        retention: MemoryRetention,
        task: TaskDeclaration,
        statement: KnowledgeStatement,
    ) -> Result<Self, KnowledgeArchiveError> {
        if task.identity() != statement.task() {
            return Err(KnowledgeArchiveError::Binding);
        }
        let archive = Self {
            id,
            retention,
            entries: vec![Entry { task, statement }].into_boxed_slice(),
            revision: MemoryRevision::FIRST,
        };
        archive.encode()?;
        Ok(archive)
    }
    /// Appends exactly one original assertion without changing any prior byte-domain facts.
    /// New tasks/clocks are allowed in the same user/robot scope; no old task is renewed.
    /// # Errors
    /// Rejects scope/topic changes, declaration mismatch and exhausted bounded history/bytes.
    pub fn append(
        &self,
        task: TaskDeclaration,
        statement: KnowledgeStatement,
    ) -> Result<Self, KnowledgeArchiveError> {
        if self.entries.len() == MAX_KNOWLEDGE_REVISIONS {
            return Err(KnowledgeArchiveError::Bounds);
        }
        let first = &self.entries[0].statement;
        if statement.scope() != first.scope()
            || statement.topic() != first.topic()
            || task.identity() != statement.task()
            || self
                .entries
                .iter()
                .any(|entry| entry.statement == statement)
        {
            return Err(KnowledgeArchiveError::Binding);
        }
        let mut entries = self.entries.to_vec();
        entries.push(Entry { task, statement });
        let archive = Self {
            id: self.id,
            retention: self.retention,
            entries: entries.into_boxed_slice(),
            revision: self
                .revision
                .next()
                .map_err(KnowledgeArchiveError::Contract)?,
        };
        archive.encode()?;
        Ok(archive)
    }
    /// Returns immutable Memory identity, not a storage path.
    #[must_use]
    pub const fn id(&self) -> MemoryId {
        self.id
    }
    /// Returns the unchanged original retention window.
    #[must_use]
    pub const fn retention(&self) -> MemoryRetention {
        self.retention
    }
    /// Returns the complete assertion count as a bounded correction revision.
    #[must_use]
    pub const fn revision(&self) -> MemoryRevision {
        self.revision
    }
    /// Iterates every original task declaration and assertion in causal revision order.
    #[must_use]
    pub fn statements(
        &self,
    ) -> impl ExactSizeIterator<Item = (&TaskDeclaration, &KnowledgeStatement)> {
        self.entries.iter().map(|e| (&e.task, &e.statement))
    }
    /// Selects a complete original prefix; no task or retention metadata is changed.
    /// # Errors
    /// Rejects a revision beyond the original complete history.
    pub fn prefix(&self, revision: MemoryRevision) -> Result<Self, KnowledgeArchiveError> {
        let count = usize::try_from(revision.get()).map_err(|_| KnowledgeArchiveError::Bounds)?;
        if count > self.entries.len() {
            return Err(KnowledgeArchiveError::Bounds);
        }
        Ok(Self {
            id: self.id,
            retention: self.retention,
            entries: self.entries[..count].into(),
            revision,
        })
    }
    /// Encodes all original claims into a checksum-bound canonical source.
    /// # Errors
    /// Rejects JSON/byte capacity or underlying encoding errors.
    pub fn encode(&self) -> Result<Vec<u8>, KnowledgeArchiveError> {
        let dto = Payload::from_archive(self);
        let body = serde_json::to_vec(&dto).map_err(KnowledgeArchiveError::Json)?;
        if body.len() > MAX_KNOWLEDGE_ARCHIVE_BYTES - HEADER {
            return Err(KnowledgeArchiveError::Bounds);
        }
        let mut bytes = Vec::with_capacity(HEADER + body.len());
        bytes.extend_from_slice(KNOWLEDGE_ARCHIVE_MAGIC);
        bytes.extend_from_slice(&KNOWLEDGE_ARCHIVE_VERSION.to_le_bytes());
        bytes.extend_from_slice(
            &u32::try_from(body.len())
                .map_err(|_| KnowledgeArchiveError::Bounds)?
                .to_le_bytes(),
        );
        bytes.extend_from_slice(&[0; 32]);
        bytes.extend_from_slice(&body);
        let mut sha = Sha256::new();
        sha.update(&bytes[..16]);
        sha.update(&body);
        bytes[16..48].copy_from_slice(&sha.finalize());
        Ok(bytes)
    }
    /// Reopens one complete canonical source and its independent whole-file fingerprint.
    /// # Errors
    /// Rejects unknown versions, bounds, corruption, noncanonical data and invalid assertions.
    pub fn decode_with_digest(bytes: &[u8]) -> Result<(Self, [u8; 32]), KnowledgeArchiveError> {
        if bytes.len() < HEADER
            || bytes.len() > MAX_KNOWLEDGE_ARCHIVE_BYTES
            || bytes.get(..8) != Some(KNOWLEDGE_ARCHIVE_MAGIC.as_slice())
        {
            return Err(KnowledgeArchiveError::Bounds);
        }
        let number = |part: &[u8]| u32::from_le_bytes([part[0], part[1], part[2], part[3]]);
        if number(&bytes[8..12]) != KNOWLEDGE_ARCHIVE_VERSION {
            return Err(KnowledgeArchiveError::Version);
        }
        if usize::try_from(number(&bytes[12..16])).map_err(|_| KnowledgeArchiveError::Bounds)?
            != bytes.len() - HEADER
        {
            return Err(KnowledgeArchiveError::Bounds);
        }
        let mut sha = Sha256::new();
        sha.update(&bytes[..16]);
        sha.update(&bytes[HEADER..]);
        if sha.finalize().as_slice() != &bytes[16..48] {
            return Err(KnowledgeArchiveError::Integrity);
        }
        let dto: Payload =
            serde_json::from_slice(&bytes[HEADER..]).map_err(KnowledgeArchiveError::Json)?;
        let archive = dto.domain()?;
        if archive.encode()?.as_slice() != bytes {
            return Err(KnowledgeArchiveError::Canonical);
        }
        Ok((archive, Sha256::digest(bytes).into()))
    }
    /// Reads at most the original ceiling plus one byte; no unbounded reader growth.
    /// # Errors
    /// Returns IO or complete canonical validation errors.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, KnowledgeArchiveError> {
        let mut bytes = Vec::new();
        reader
            .take((MAX_KNOWLEDGE_ARCHIVE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(KnowledgeArchiveError::Io)?;
        Ok(Self::decode_with_digest(&bytes)?.0)
    }
    /// Writes and flushes complete source bytes outside control; no durability claim.
    /// # Errors
    /// Returns encoding, write or flush errors.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), KnowledgeArchiveError> {
        writer
            .write_all(&self.encode()?)
            .map_err(KnowledgeArchiveError::Io)?;
        writer.flush().map_err(KnowledgeArchiveError::Io)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    id: [u8; 16],
    anchor: Time,
    expires: Time,
    entries: Bounded<Statement, MAX_KNOWLEDGE_REVISIONS>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Statement {
    task: Bounded<u8, 8192>,
    scope: Scope,
    at: Time,
    topic: Topic,
    attribution: Attribution,
    conditions: Option<(u64, u64)>,
    text: String,
}
#[derive(Serialize, Deserialize)]
enum Topic {
    Preference,
    Scene,
}
#[derive(Serialize, Deserialize)]
enum Attribution {
    OperatorStatement,
    ModelSummary,
}
impl Payload {
    fn from_archive(a: &KnowledgeSourceArchive) -> Self {
        Self {
            id: a.id.get().to_be_bytes(),
            anchor: a.retention.anchor().into(),
            expires: a.retention.expires().into(),
            entries: Bounded(
                a.entries
                    .iter()
                    .map(|e| Statement {
                        task: Bounded(encode_agent_task_declaration(&e.task)),
                        scope: e.statement.scope().into(),
                        at: e.statement.recorded_at().into(),
                        topic: match e.statement.topic() {
                            KnowledgeTopic::Preference => Topic::Preference,
                            KnowledgeTopic::Scene => Topic::Scene,
                        },
                        attribution: match e.statement.attribution() {
                            KnowledgeAttribution::OperatorStatement => {
                                Attribution::OperatorStatement
                            }
                            KnowledgeAttribution::ModelSummary => Attribution::ModelSummary,
                        },
                        conditions: e
                            .statement
                            .conditions()
                            .map(|c| (c.body().get(), c.skill().get())),
                        text: e.statement.text().into(),
                    })
                    .collect(),
            ),
        }
    }
    fn domain(self) -> Result<KnowledgeSourceArchive, KnowledgeArchiveError> {
        let id =
            MemoryId::new(u128::from_be_bytes(self.id)).map_err(KnowledgeArchiveError::Contract)?;
        let retention = MemoryRetention::new(
            self.anchor
                .domain()
                .map_err(KnowledgeArchiveError::Metadata)?,
            self.expires
                .domain()
                .map_err(KnowledgeArchiveError::Metadata)?,
        )
        .map_err(KnowledgeArchiveError::Contract)?;
        let mut archive: Option<KnowledgeSourceArchive> = None;
        for e in self.entries.0 {
            let task =
                decode_agent_task_declaration(&e.task.0).map_err(KnowledgeArchiveError::Task)?;
            if encode_agent_task_declaration(&task) != e.task.0 {
                return Err(KnowledgeArchiveError::Canonical);
            }
            let conditions = e
                .conditions
                .map(|(body, skill)| {
                    MemoryConditions::new(
                        StateVersion::new(body),
                        SkillRevision::new(skill).map_err(|_| KnowledgeArchiveError::Binding)?,
                    )
                    .map_err(KnowledgeArchiveError::Contract)
                })
                .transpose()?;
            let statement = KnowledgeStatement::new(
                e.scope.domain().map_err(KnowledgeArchiveError::Metadata)?,
                task.identity(),
                e.at.domain().map_err(KnowledgeArchiveError::Metadata)?,
                match e.topic {
                    Topic::Preference => KnowledgeTopic::Preference,
                    Topic::Scene => KnowledgeTopic::Scene,
                },
                match e.attribution {
                    Attribution::OperatorStatement => KnowledgeAttribution::OperatorStatement,
                    Attribution::ModelSummary => KnowledgeAttribution::ModelSummary,
                },
                conditions,
                &e.text,
            )
            .map_err(KnowledgeArchiveError::Contract)?;
            archive = Some(match archive {
                None => KnowledgeSourceArchive::new(id, retention, task, statement)?,
                Some(a) => a.append(task, statement)?,
            });
        }
        archive.ok_or(KnowledgeArchiveError::Bounds)
    }
}
/// Typed complete source rejection; never a scene observation or authorization.
#[derive(Debug)]
pub enum KnowledgeArchiveError {
    /// Finite source/header/member extent exceeded or missing.
    Bounds,
    /// Independent source version unsupported.
    Version,
    /// Original checksum differs.
    Integrity,
    /// Reencoding changes original canonical bytes.
    Canonical,
    /// Immutable scope/topic or declaration binding changed.
    Binding,
    /// Original bounded data contract rejected.
    Contract(MemoryContractError),
    /// Original timestamp/scope DTO rejected.
    Metadata(crate::MemoryArchiveError),
    /// Original complete task declaration rejected.
    Task(crate::AgentTaskError),
    /// Closed source JSON rejected.
    Json(serde_json::Error),
    /// Source read/write/flush failed.
    Io(io::Error),
}
impl fmt::Display for KnowledgeArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "knowledge source rejected: {self:?}")
    }
}
impl Error for KnowledgeArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Contract(e) => Some(e),
            Self::Metadata(e) => Some(e),
            Self::Task(e) => Some(e),
            Self::Json(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
