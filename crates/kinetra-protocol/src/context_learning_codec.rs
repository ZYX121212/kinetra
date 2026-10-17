//! Closed exact-version DTOs. No navigation goal is fabricated for a learning task.
use super::super::super::memory_archive::dto::{Bounded, Time};
use super::super::ContextArchiveError as Error;
use crate::{evidence, wire};
use kinetra_core::{
    ContextId, ContextRecordReference, ContextTaskUsage, ContextTemporalStatus, CorrelationId,
    DanceTaskDeclaration, DeviceId, FrameId, LearningContextInput, LearningContextMemory,
    LearningContextPacket, LearningContextPhase, LearningContextSource, LearningContextSourceKind,
    MAX_LEARNING_CONTEXT_SOURCES, PrincipalId, SessionId, SkillRevision, StateSnapshot,
    StateSourceId, StateVersion, TaskBudgetContract, TaskId, TaskIdentity, TaskLimits,
};
use prost::Message;
use serde::{Deserialize, Serialize};
use std::time::Duration;
fn invalid<T>(_: T) -> Error {
    Error::Invalid
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    id: [u8; 16],
    session: [u8; 16],
    principal: [u8; 16],
    declared: Time,
    deadline: Time,
}
impl From<TaskIdentity> for Identity {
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
impl Identity {
    fn domain(self) -> Result<TaskIdentity, Error> {
        TaskIdentity::new(
            TaskId::from_u128(u128::from_be_bytes(self.id)),
            SessionId::from_u128(u128::from_be_bytes(self.session)),
            PrincipalId::from_u128(u128::from_be_bytes(self.principal)),
            self.declared.domain()?,
            self.deadline.domain()?,
        )
        .map_err(invalid)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Original {
    identity: Identity,
    limits: [u16; 7],
    duration_nanos: u64,
    minimum_cues: usize,
}
impl Original {
    fn from_domain(d: &DanceTaskDeclaration) -> Result<Self, Error> {
        let l = d.limits();
        Ok(Self {
            identity: d.identity().into(),
            limits: [
                l.motion_attempts(),
                l.recoveries(),
                l.model_calls(),
                l.queries(),
                l.searches(),
                l.candidates(),
                l.trials(),
            ],
            duration_nanos: u64::try_from(d.duration().as_nanos()).map_err(invalid)?,
            minimum_cues: d.minimum_cues(),
        })
    }
    fn domain(self) -> Result<DanceTaskDeclaration, Error> {
        let [
            motions,
            recoveries,
            model_calls,
            queries,
            searches,
            candidates,
            trials,
        ] = self.limits;
        DanceTaskDeclaration::new(
            self.identity.domain()?,
            TaskLimits::new(motions, recoveries, model_calls, queries)
                .and_then(|l| l.with_learning(searches, candidates, trials))
                .map_err(invalid)?,
            Duration::from_nanos(self.duration_nanos),
            self.minimum_cues,
        )
        .map_err(invalid)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    kind: u8,
    task: Identity,
    cause: [u8; 16],
    schema: u32,
    digest: [u8; 32],
    recorded: Time,
    bytes: u64,
    revision: Option<u64>,
}
fn source_kind(kind: LearningContextSourceKind) -> u8 {
    use LearningContextSourceKind as K;
    match kind {
        K::TaskOrigin => 0,
        K::Reference => 1,
        K::Candidate => 2,
        K::TrialPassed => 3,
        K::TrialFailed => 4,
        K::FormalPassed => 5,
        K::FormalFailed => 6,
        K::MemoryReply => 7,
        K::TrialCancelled => 8,
        K::FormalCancelled => 9,
        K::TrialUnknown => 10,
        K::FormalUnknown => 11,
    }
}
impl From<LearningContextSource> for Source {
    fn from(s: LearningContextSource) -> Self {
        Self {
            kind: source_kind(s.kind()),
            task: s.task().into(),
            cause: s.record().cause().as_u128().to_be_bytes(),
            schema: s.record().version(),
            digest: s.record().digest(),
            recorded: s.recorded_at().into(),
            bytes: s.bytes(),
            revision: s.revision().map(SkillRevision::get),
        }
    }
}
impl Source {
    fn domain(self) -> Result<LearningContextSource, Error> {
        use LearningContextSourceKind as K;
        let kind = match self.kind {
            0 => K::TaskOrigin,
            1 => K::Reference,
            2 => K::Candidate,
            3 => K::TrialPassed,
            4 => K::TrialFailed,
            5 => K::FormalPassed,
            6 => K::FormalFailed,
            7 => K::MemoryReply,
            8 => K::TrialCancelled,
            9 => K::FormalCancelled,
            10 => K::TrialUnknown,
            11 => K::FormalUnknown,
            _ => return Err(Error::Invalid),
        };
        LearningContextSource::new(
            kind,
            self.task.domain()?,
            ContextRecordReference::new(
                CorrelationId::new(u128::from_be_bytes(self.cause)).ok_or(Error::Invalid)?,
                self.schema,
                self.digest,
            )?,
            self.recorded.domain()?,
            self.bytes,
            self.revision
                .map(SkillRevision::new)
                .transpose()
                .map_err(invalid)?,
        )
        .map_err(invalid)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    value: Bounded<u8, 512>,
    version: u64,
    source: [u8; 16],
    observed: Time,
    until: Time,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet {
    id: [u8; 16],
    original: Original,
    phase: u8,
    usage: [u16; 8],
    device: [u8; 16],
    map: [u8; 16],
    body: [u8; 16],
    observation: Observation,
    assembled: Time,
    temporal: u8,
    current: Option<u64>,
    memory: u8,
    sources: Bounded<Source, MAX_LEARNING_CONTEXT_SOURCES>,
}
fn phase(p: LearningContextPhase) -> u8 {
    use LearningContextPhase as P;
    match p {
        P::Reference => 0,
        P::Candidate => 1,
        P::Trial => 2,
        P::Execute => 3,
        P::Stopped => 4,
        P::Completed => 5,
    }
}
fn temporal(t: ContextTemporalStatus) -> u8 {
    match t {
        ContextTemporalStatus::Current => 0,
        ContextTemporalStatus::Expired => 1,
        ContextTemporalStatus::UnknownClock => 2,
        ContextTemporalStatus::Future => 3,
    }
}
impl Packet {
    fn from_domain(p: &LearningContextPacket) -> Result<Self, Error> {
        let s = p.observation();
        let u = p.usage();
        let o = s.state();
        Ok(Self {
            id: p.id().get().to_be_bytes(),
            original: Original::from_domain(p.original())?,
            phase: phase(p.phase()),
            usage: [
                u.motions,
                u.recoveries,
                u.model_calls,
                u.queries,
                u.memory_queries,
                u.searches,
                u.candidates,
                u.trials,
            ],
            device: o.device_id().as_u128().to_be_bytes(),
            map: o.pose().frame().as_u128().to_be_bytes(),
            body: o.velocity().frame().as_u128().to_be_bytes(),
            observation: Observation {
                value: Bounded(evidence::encode_observation(*o).encode_to_vec()),
                version: s.version().get(),
                source: s.source().as_u128().to_be_bytes(),
                observed: s.observed_at().into(),
                until: s.valid_until().into(),
            },
            assembled: p.assembled_at().into(),
            temporal: temporal(p.temporal()),
            current: p.current_candidate().map(SkillRevision::get),
            memory: match p.memory() {
                LearningContextMemory::NotConfigured => 0,
                LearningContextMemory::NotQueried => 1,
                LearningContextMemory::PreparedHistory => 2,
            },
            sources: Bounded(p.sources().iter().copied().map(Source::from).collect()),
        })
    }
    fn domain(self) -> Result<LearningContextPacket, Error> {
        use LearningContextPhase as P;
        let phase = match self.phase {
            0 => P::Reference,
            1 => P::Candidate,
            2 => P::Trial,
            3 => P::Execute,
            4 => P::Stopped,
            5 => P::Completed,
            _ => return Err(Error::Invalid),
        };
        let memory = match self.memory {
            0 => LearningContextMemory::NotConfigured,
            1 => LearningContextMemory::NotQueried,
            2 => LearningContextMemory::PreparedHistory,
            _ => return Err(Error::Invalid),
        };
        let [
            motions,
            recoveries,
            model_calls,
            queries,
            memory_queries,
            searches,
            candidates,
            trials,
        ] = self.usage;
        let sources = self
            .sources
            .0
            .into_iter()
            .map(Source::domain)
            .collect::<Result<Vec<_>, _>>()?;
        let observation = evidence::decode_observation(
            wire::MotionObservation::decode(self.observation.value.0.as_slice())
                .map_err(invalid)?,
        )
        .map_err(invalid)?;
        let packet = LearningContextPacket::new(LearningContextInput {
            id: ContextId::new(u128::from_be_bytes(self.id))?,
            original: self.original.domain()?,
            phase,
            usage: ContextTaskUsage {
                motions,
                recoveries,
                model_calls,
                queries,
                memory_queries,
                searches,
                candidates,
                trials,
            },
            device: DeviceId::from_u128(u128::from_be_bytes(self.device)),
            map_frame: FrameId::from_u128(u128::from_be_bytes(self.map)),
            body_frame: FrameId::from_u128(u128::from_be_bytes(self.body)),
            observation: StateSnapshot::new(
                observation,
                StateVersion::new(self.observation.version),
                StateSourceId::from_u128(u128::from_be_bytes(self.observation.source)),
                self.observation.observed.domain()?,
                self.observation.until.domain()?,
            )
            .map_err(invalid)?,
            assembled_at: self.assembled.domain()?,
            current_candidate: self
                .current
                .map(SkillRevision::new)
                .transpose()
                .map_err(invalid)?,
            memory,
            sources: &sources,
        })
        .map_err(invalid)?;
        if temporal(packet.temporal()) != self.temporal {
            return Err(Error::Noncanonical);
        }
        Ok(packet)
    }
}
fn canonical(value: &impl Serialize) -> Result<Vec<u8>, Error> {
    let mut value = serde_json::to_value(value)?;
    value.sort_all_objects();
    Ok(serde_json::to_vec(&value)?)
}
pub(super) fn encode(packet: &LearningContextPacket) -> Result<Vec<u8>, Error> {
    canonical(&Packet::from_domain(packet)?)
}
pub(super) fn decode(bytes: &[u8]) -> Result<LearningContextPacket, Error> {
    let dto: Packet = serde_json::from_slice(bytes)?;
    if canonical(&dto)? != bytes {
        return Err(Error::Noncanonical);
    }
    let packet = dto.domain()?;
    if encode(&packet)? != bytes {
        return Err(Error::Noncanonical);
    }
    Ok(packet)
}
