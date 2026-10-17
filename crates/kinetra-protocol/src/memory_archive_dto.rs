//! Closed JSON DTOs; independent Memory archive version, no live protocol changes.
use super::MemoryArchiveError as Error;
use kinetra_core::{
    ClockDomain, ClockId, ClockKind, EpisodeId, ExecutionId, MAX_MEMORY_RECORDS,
    MAX_MEMORY_SOURCES, MAX_MEMORY_TAGS, MemoryConditions, MemoryEvidence, MemoryId, MemoryKind,
    MemoryRecord, MemoryRetention, MemoryRevision, MemoryScope, MemorySnapshot, MemorySourceKind,
    MemorySourceReference, MemoryTombstone, PrincipalId, RobotId, SessionId, SkillRevision,
    StateVersion, TaskId, TaskIdentity, Timestamp,
};
use serde::{
    Deserialize, Serialize,
    de::{self, SeqAccess, Visitor},
};
use std::{fmt, marker::PhantomData};

#[derive(Debug, Serialize)]
#[serde(transparent)]
pub(crate) struct Bounded<T, const N: usize>(pub Vec<T>);
impl<'de, T: Deserialize<'de>, const N: usize> Deserialize<'de> for Bounded<T, N> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Items<T, const N: usize>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for Items<T, N> {
            type Value = Bounded<T, N>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "at most {N} entries")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut values = Vec::with_capacity(N);
                while let Some(value) = seq.next_element()? {
                    if values.len() == N {
                        return Err(de::Error::custom("memory sequence capacity"));
                    }
                    values.push(value);
                }
                Ok(Bounded(values))
            }
        }
        d.deserialize_seq(Items::<T, N>(PhantomData))
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BoundedPayload<const R: usize, const T: usize> {
    pub scope: Scope,
    pub generation: u64,
    pub records: Bounded<Record, R>,
    pub tombstones: Bounded<Tombstone, T>,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scope {
    principal: [u8; 16],
    robot: [u8; 16],
}
impl From<MemoryScope> for Scope {
    fn from(s: MemoryScope) -> Self {
        Self {
            principal: s.principal().as_u128().to_be_bytes(),
            robot: s.robot().get().to_be_bytes(),
        }
    }
}
impl Scope {
    pub(crate) fn domain(self) -> Result<MemoryScope, Error> {
        Ok(MemoryScope::new(
            PrincipalId::from_u128(u128::from_be_bytes(self.principal)),
            RobotId::new(u128::from_be_bytes(self.robot))?,
        )?)
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Time {
    kind: u8,
    epoch: [u8; 16],
    nanos: u64,
}
impl From<Timestamp> for Time {
    fn from(t: Timestamp) -> Self {
        Self {
            kind: match t.domain().kind() {
                ClockKind::Monotonic => 0,
                ClockKind::Realtime => 1,
                ClockKind::Simulation => 2,
                ClockKind::External => 3,
            },
            epoch: t.domain().id().get().to_be_bytes(),
            nanos: t.as_nanos(),
        }
    }
}
impl Time {
    pub(crate) fn domain(self) -> Result<Timestamp, Error> {
        let kind = match self.kind {
            0 => ClockKind::Monotonic,
            1 => ClockKind::Realtime,
            2 => ClockKind::Simulation,
            3 => ClockKind::External,
            _ => return Err(Error::Invalid),
        };
        let id = ClockId::new(u128::from_be_bytes(self.epoch)).ok_or(Error::Invalid)?;
        Ok(Timestamp::from_nanos(
            ClockDomain::new(kind, id),
            self.nanos,
        ))
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    id: [u8; 16],
    session: [u8; 16],
    principal: [u8; 16],
    declared: Time,
    deadline: Time,
}
impl From<TaskIdentity> for Task {
    fn from(t: TaskIdentity) -> Self {
        Self {
            id: t.id().as_u128().to_be_bytes(),
            session: t.session().as_u128().to_be_bytes(),
            principal: t.principal().as_u128().to_be_bytes(),
            declared: t.declared_at().into(),
            deadline: t.deadline().into(),
        }
    }
}
impl Task {
    fn domain(self) -> Result<TaskIdentity, Error> {
        TaskIdentity::new(
            TaskId::from_u128(u128::from_be_bytes(self.id)),
            SessionId::from_u128(u128::from_be_bytes(self.session)),
            PrincipalId::from_u128(u128::from_be_bytes(self.principal)),
            self.declared.domain()?,
            self.deadline.domain()?,
        )
        .map_err(|_| Error::Invalid)
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Kind {
    Task { task: Task },
    Knowledge,
    Experience,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum SourceKind {
    Task,
    Episode {
        episode: [u8; 16],
        execution: [u8; 16],
    },
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Source {
    scope: Scope,
    task: Task,
    kind: SourceKind,
    digest: [u8; 32],
    version: u64,
    recorded_at: Time,
}
impl From<MemorySourceReference> for Source {
    fn from(s: MemorySourceReference) -> Self {
        Self {
            scope: s.scope().into(),
            task: s.task().into(),
            kind: match s.kind() {
                MemorySourceKind::Task => SourceKind::Task,
                MemorySourceKind::Episode { episode, execution } => SourceKind::Episode {
                    episode: episode.as_u128().to_be_bytes(),
                    execution: execution.as_u128().to_be_bytes(),
                },
            },
            digest: s.digest(),
            version: s.version().get(),
            recorded_at: s.recorded_at().into(),
        }
    }
}
impl Source {
    pub(crate) fn domain(self) -> Result<MemorySourceReference, Error> {
        let kind = match self.kind {
            SourceKind::Task => MemorySourceKind::Task,
            SourceKind::Episode { episode, execution } => MemorySourceKind::Episode {
                episode: EpisodeId::from_u128(u128::from_be_bytes(episode)),
                execution: ExecutionId::from_u128(u128::from_be_bytes(execution)),
            },
        };
        Ok(MemorySourceReference::new(
            self.scope.domain()?,
            self.task.domain()?,
            kind,
            self.digest,
            StateVersion::new(self.version),
            self.recorded_at.domain()?,
        )?)
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Conditions {
    body: u64,
    skill: u64,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    id: [u8; 16],
    revision: u64,
    scope: Scope,
    kind: Kind,
    created_at: Time,
    retention_anchor: Time,
    expires: Time,
    evidence: u8,
    conditions: Option<Conditions>,
    body: String,
    tags: Bounded<String, MAX_MEMORY_TAGS>,
    sources: Bounded<Source, MAX_MEMORY_SOURCES>,
}
fn evidence(e: MemoryEvidence) -> u8 {
    match e {
        MemoryEvidence::UnverifiedSummary => 0,
        MemoryEvidence::RecordedFact => 1,
        MemoryEvidence::VerifiedSuccess => 2,
        MemoryEvidence::VerifiedFailure => 3,
        MemoryEvidence::Cancelled => 4,
        MemoryEvidence::UnknownRecording => 5,
    }
}
fn outcome(code: u8) -> Result<MemoryEvidence, Error> {
    Ok(match code {
        0 => MemoryEvidence::UnverifiedSummary,
        1 => MemoryEvidence::RecordedFact,
        2 => MemoryEvidence::VerifiedSuccess,
        3 => MemoryEvidence::VerifiedFailure,
        4 => MemoryEvidence::Cancelled,
        5 => MemoryEvidence::UnknownRecording,
        _ => return Err(Error::Invalid),
    })
}
impl From<&MemoryRecord> for Record {
    fn from(r: &MemoryRecord) -> Self {
        Self {
            id: r.id().get().to_be_bytes(),
            revision: r.revision().get(),
            scope: r.scope().into(),
            kind: match r.kind() {
                MemoryKind::Task(task) => Kind::Task { task: task.into() },
                MemoryKind::Knowledge => Kind::Knowledge,
                MemoryKind::Experience => Kind::Experience,
            },
            created_at: r.created_at().into(),
            retention_anchor: r.retention().anchor().into(),
            expires: r.retention().expires().into(),
            evidence: evidence(r.evidence()),
            conditions: r.conditions().map(|c| Conditions {
                body: c.body().get(),
                skill: c.skill().get(),
            }),
            body: r.body().into(),
            tags: Bounded(r.tags().iter().map(ToString::to_string).collect()),
            sources: Bounded(r.sources().iter().copied().map(Into::into).collect()),
        }
    }
}
impl Record {
    pub(crate) fn domain(self) -> Result<MemoryRecord, Error> {
        let kind = match self.kind {
            Kind::Task { task } => MemoryKind::Task(task.domain()?),
            Kind::Knowledge => MemoryKind::Knowledge,
            Kind::Experience => MemoryKind::Experience,
        };
        let conditions = self
            .conditions
            .map(|c| {
                MemoryConditions::new(
                    StateVersion::new(c.body),
                    SkillRevision::new(c.skill).map_err(|_| Error::Invalid)?,
                )
                .map_err(Error::from)
            })
            .transpose()?;
        let sources = self
            .sources
            .0
            .into_iter()
            .map(Source::domain)
            .collect::<Result<Vec<_>, _>>()?;
        let tags = self.tags.0.iter().map(String::as_str).collect::<Vec<_>>();
        Ok(MemoryRecord::new(
            MemoryId::new(u128::from_be_bytes(self.id))?,
            MemoryRevision::new(self.revision)?,
            self.scope.domain()?,
            kind,
            self.created_at.domain()?,
            MemoryRetention::new(self.retention_anchor.domain()?, self.expires.domain()?)?,
            outcome(self.evidence)?,
            conditions,
            &self.body,
            &tags,
            &sources,
        )?)
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tombstone {
    id: [u8; 16],
    revision: u64,
    removed_at: Time,
}
impl From<MemoryTombstone> for Tombstone {
    fn from(t: MemoryTombstone) -> Self {
        Self {
            id: t.id().get().to_be_bytes(),
            revision: t.revision().get(),
            removed_at: t.removed_at().into(),
        }
    }
}
impl Tombstone {
    fn domain(self) -> Result<MemoryTombstone, Error> {
        Ok(MemoryTombstone::new(
            MemoryId::new(u128::from_be_bytes(self.id))?,
            MemoryRevision::new(self.revision)?,
            self.removed_at.domain()?,
        )?)
    }
}
impl<const R: usize, const T: usize> From<&MemorySnapshot> for BoundedPayload<R, T> {
    fn from(s: &MemorySnapshot) -> Self {
        Self {
            scope: s.scope().into(),
            generation: s.generation().get(),
            records: Bounded(s.records().iter().map(Into::into).collect()),
            tombstones: Bounded(s.tombstones().iter().copied().map(Into::into).collect()),
        }
    }
}
impl<const R: usize, const T: usize> BoundedPayload<R, T> {
    pub fn domain(self) -> Result<MemorySnapshot, Error> {
        let records = self
            .records
            .0
            .into_iter()
            .map(Record::domain)
            .collect::<Result<Vec<_>, _>>()?;
        let tombstones = self
            .tombstones
            .0
            .into_iter()
            .map(Tombstone::domain)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(MemorySnapshot::new(
            self.scope.domain()?,
            MemoryRevision::new(self.generation)?,
            &records,
            &tombstones,
        )?)
    }
}

pub(super) type Payload = BoundedPayload<MAX_MEMORY_RECORDS, MAX_MEMORY_RECORDS>;
pub(super) type QueryPayload = BoundedPayload<{ kinetra_core::MAX_MEMORY_HITS }, 0>;
