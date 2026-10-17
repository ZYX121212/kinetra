//! Bounded original query references and body-free exclusion slots.
use super::super::super::memory_archive::dto::{Record, Source};
use super::{Bounded, Error, Scope, Time};
use kinetra_core::{
    ContextMemory, ContextMemoryCharge, ContextMemoryData, ContextMemoryEntry,
    ContextMemoryExclusion, ContextMemoryHealth, ContextMemoryUnavailable, ContextMemoryUse,
    ContextReceiptOutcome, ContextReceiptReference, ContextRecordReference, CorrelationId,
    MAX_MEMORY_HITS, MemoryConditions, MemoryExclusions, MemoryId, MemoryQuery, MemoryRevision,
    MemoryScope, SkillRevision, StateVersion, TaskIdentity, Timestamp, WorldEntityId,
};
use serde::{Deserialize, Serialize};
fn invalid<T>(_: T) -> Error {
    Error::Invalid
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    source: Source,
    outcome: u8,
    settled: Time,
    adopted: Time,
}
impl From<ContextReceiptReference> for Receipt {
    fn from(r: ContextReceiptReference) -> Self {
        Self {
            source: r.source().into(),
            outcome: match r.outcome() {
                ContextReceiptOutcome::Success => 0,
                ContextReceiptOutcome::Failure => 1,
                ContextReceiptOutcome::Cancelled => 2,
                ContextReceiptOutcome::Unknown => 3,
            },
            settled: r.settled_at().into(),
            adopted: r.adopted_at().into(),
        }
    }
}
impl Receipt {
    pub(super) fn domain(self) -> Result<ContextReceiptReference, Error> {
        Ok(ContextReceiptReference::new(
            self.source.domain()?,
            match self.outcome {
                0 => ContextReceiptOutcome::Success,
                1 => ContextReceiptOutcome::Failure,
                2 => ContextReceiptOutcome::Cancelled,
                3 => ContextReceiptOutcome::Unknown,
                _ => return Err(Error::Invalid),
            },
            self.settled.domain()?,
            self.adopted.domain()?,
        )?)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Query {
    terms: String,
    conditions: Option<[u64; 2]>,
    retention: Option<Time>,
    charge: [u16; 2],
    cause: [u8; 16],
    version: u32,
    digest: [u8; 32],
    at: Time,
}
impl Query {
    fn from_memory(m: &ContextMemory) -> Result<Self, Error> {
        let q = m.query().ok_or(Error::Invalid)?;
        let c = m.charge().ok_or(Error::Invalid)?;
        let r = m.reference().ok_or(Error::Invalid)?;
        Ok(Self {
            terms: q.text().into(),
            conditions: q.conditions().map(|c| [c.body().get(), c.skill().get()]),
            retention: q.retention_now().map(Into::into),
            charge: [c.memory(), c.total()],
            cause: r.cause().as_u128().to_be_bytes(),
            version: r.version(),
            digest: r.digest(),
            at: m.queried_at().ok_or(Error::Invalid)?.into(),
        })
    }
    fn domain(
        self,
        scope: MemoryScope,
        task: TaskIdentity,
    ) -> Result<
        (
            MemoryQuery,
            ContextMemoryCharge,
            ContextRecordReference,
            Timestamp,
        ),
        Error,
    > {
        let query = MemoryQuery::new(
            scope,
            task,
            &self.terms,
            conditions(self.conditions)?,
            self.retention.map(Time::domain).transpose()?,
        )?;
        Ok((
            query,
            ContextMemoryCharge::new(self.charge[0], self.charge[1])?,
            ContextRecordReference::new(
                CorrelationId::new(u128::from_be_bytes(self.cause)).ok_or(Error::Invalid)?,
                self.version,
                self.digest,
            )?,
            self.at.domain()?,
        ))
    }
}
pub(super) fn conditions(c: Option<[u64; 2]>) -> Result<Option<MemoryConditions>, Error> {
    c.map(|[body, skill]| {
        Ok::<_, Error>(MemoryConditions::new(
            StateVersion::new(body),
            SkillRevision::new(skill).map_err(invalid)?,
        )?)
    })
    .transpose()
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum Entry {
    Historical {
        record: Box<Record>,
        contradicted: Option<[u8; 16]>,
    },
    Excluded {
        id: [u8; 16],
        revision: u64,
        reason: u8,
    },
}
impl From<&ContextMemoryEntry> for Entry {
    fn from(e: &ContextMemoryEntry) -> Self {
        match e {
            ContextMemoryEntry::Historical { record, usage } => Self::Historical {
                record: Box::new(record.as_ref().into()),
                contradicted: match usage {
                    ContextMemoryUse::Historical => None,
                    ContextMemoryUse::Contradicted(id) => Some(id.as_u128().to_be_bytes()),
                },
            },
            ContextMemoryEntry::Excluded {
                id,
                revision,
                reason,
            } => Self::Excluded {
                id: id.get().to_be_bytes(),
                revision: revision.get(),
                reason: match reason {
                    ContextMemoryExclusion::WithdrawnOrChanged => 0,
                    ContextMemoryExclusion::ConditionsChanged => 1,
                    ContextMemoryExclusion::Expired => 2,
                    ContextMemoryExclusion::ClockUncertain => 3,
                    ContextMemoryExclusion::SourceMissing => 4,
                    ContextMemoryExclusion::SourceCorrupt => 5,
                    ContextMemoryExclusion::SourceUnchecked => 6,
                },
            },
        }
    }
}
impl Entry {
    fn domain(self) -> Result<ContextMemoryEntry, Error> {
        Ok(match self {
            Self::Historical {
                record,
                contradicted,
            } => ContextMemoryEntry::Historical {
                record: Box::new(record.domain()?),
                usage: contradicted.map_or(ContextMemoryUse::Historical, |id| {
                    ContextMemoryUse::Contradicted(WorldEntityId::from_u128(u128::from_be_bytes(
                        id,
                    )))
                }),
            },
            Self::Excluded {
                id,
                revision,
                reason,
            } => ContextMemoryEntry::Excluded {
                id: MemoryId::new(u128::from_be_bytes(id))?,
                revision: MemoryRevision::new(revision)?,
                reason: match reason {
                    0 => ContextMemoryExclusion::WithdrawnOrChanged,
                    1 => ContextMemoryExclusion::ConditionsChanged,
                    2 => ContextMemoryExclusion::Expired,
                    3 => ContextMemoryExclusion::ClockUncertain,
                    4 => ContextMemoryExclusion::SourceMissing,
                    5 => ContextMemoryExclusion::SourceCorrupt,
                    6 => ContextMemoryExclusion::SourceUnchecked,
                    _ => return Err(Error::Invalid),
                },
            },
        })
    }
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub(super) enum History {
    NotRequested,
    Unavailable {
        reason: u8,
    },
    UnavailableQuery {
        reason: u8,
        query: Query,
    },
    Read {
        query: Query,
        loaded: u64,
        checked: u64,
        entries: Bounded<Entry, MAX_MEMORY_HITS>,
        omitted: usize,
        exclusions: [usize; 8],
        health: u8,
    },
}
fn reason_code(r: ContextMemoryUnavailable) -> u8 {
    match r {
        ContextMemoryUnavailable::Storage => 0,
        ContextMemoryUnavailable::Source => 1,
        ContextMemoryUnavailable::Capacity => 2,
    }
}
fn reason_domain(r: u8) -> Result<ContextMemoryUnavailable, Error> {
    match r {
        0 => Ok(ContextMemoryUnavailable::Storage),
        1 => Ok(ContextMemoryUnavailable::Source),
        2 => Ok(ContextMemoryUnavailable::Capacity),
        _ => Err(Error::Invalid),
    }
}
impl History {
    pub(super) fn from_memory(m: &ContextMemory) -> Result<Self, Error> {
        Ok(match m.health() {
            ContextMemoryHealth::NotRequested => Self::NotRequested,
            ContextMemoryHealth::Unavailable(r) if m.query().is_none() => Self::Unavailable {
                reason: reason_code(r),
            },
            ContextMemoryHealth::Unavailable(r) => Self::UnavailableQuery {
                reason: reason_code(r),
                query: Query::from_memory(m)?,
            },
            ContextMemoryHealth::Available | ContextMemoryHealth::Degraded => {
                let e = m.exclusions();
                Self::Read {
                    query: Query::from_memory(m)?,
                    loaded: m.loaded_generation().ok_or(Error::Invalid)?.get(),
                    checked: m.checked_generation().ok_or(Error::Invalid)?.get(),
                    entries: Bounded(m.entries().iter().map(Into::into).collect()),
                    omitted: m.omitted_count(),
                    exclusions: [
                        e.task_scope,
                        e.conditions,
                        e.expired,
                        e.clock_uncertain,
                        e.source_missing,
                        e.source_corrupt,
                        e.source_unchecked,
                        e.keywords,
                    ],
                    health: u8::from(m.health() != ContextMemoryHealth::Available),
                }
            }
        })
    }
    pub(super) fn domain(self, scope: Scope, task: TaskIdentity) -> Result<ContextMemory, Error> {
        let scope = scope.domain()?;
        Ok(match self {
            Self::NotRequested => ContextMemory::not_requested(),
            Self::Unavailable { reason } => ContextMemory::unavailable(reason_domain(reason)?),
            Self::UnavailableQuery { reason, query } => {
                let (q, c, r, at) = query.domain(scope, task)?;
                ContextMemory::unavailable_from_query(reason_domain(reason)?, &q, r, at, c)
            }
            Self::Read {
                query,
                loaded,
                checked,
                entries,
                omitted,
                exclusions:
                    [
                        task_scope,
                        conditions,
                        expired,
                        clock_uncertain,
                        source_missing,
                        source_corrupt,
                        source_unchecked,
                        keywords,
                    ],
                health,
            } => {
                let (q, charge, reference, queried_at) = query.domain(scope, task)?;
                let entries = entries
                    .0
                    .into_iter()
                    .map(Entry::domain)
                    .collect::<Result<Vec<_>, _>>()?;
                let m = ContextMemory::new(ContextMemoryData {
                    charge,
                    query: &q,
                    reference,
                    queried_at,
                    loaded_generation: MemoryRevision::new(loaded)?,
                    checked_generation: MemoryRevision::new(checked)?,
                    entries: &entries,
                    omitted,
                    exclusions: MemoryExclusions {
                        task_scope,
                        conditions,
                        expired,
                        clock_uncertain,
                        source_missing,
                        source_corrupt,
                        source_unchecked,
                        keywords,
                    },
                })?;
                if !matches!(
                    (health, m.health()),
                    (0, ContextMemoryHealth::Available) | (1, ContextMemoryHealth::Degraded)
                ) {
                    return Err(Error::Invalid);
                }
                m
            }
        })
    }
}
