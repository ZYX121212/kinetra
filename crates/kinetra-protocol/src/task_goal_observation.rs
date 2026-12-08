//! Independent bounded goal measurement sources. Integrity is not sensor authentication.
use crate::{
    episode_archive::task_origin::{decode_home, encode_home},
    episode_wire as dto,
    evidence::{decode_timestamp, timestamp},
};
use kinetra_core::{
    EventId, ExecutionId, IntentId, PrincipalId, RuntimeGenerationId, RuntimeId, SessionId,
    StateSnapshot, StateSourceId, StateVersion, TaskGoalObservation, TaskId, TaskIdentity,
};
use prost::Message;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{Read, Write},
};
/// Maximum complete goal observation envelope, including original metadata.
pub const MAX_TASK_GOAL_OBSERVATION_BYTES: usize = 4096;
/// Original independent source for one new goal observation, never a motion receipt.
/// A replay caller must independently bind its runtime/generation, task, sensor
/// source and exact original bytes. A checksum does not authenticate the producer.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskGoalObservationArchive {
    runtime: RuntimeId,
    generation: RuntimeGenerationId,
    observation: TaskGoalObservation,
}
impl TaskGoalObservationArchive {
    /// Binds original composition identity without sampling or refreshing anything.
    #[must_use]
    pub const fn new(
        runtime: RuntimeId,
        generation: RuntimeGenerationId,
        observation: TaskGoalObservation,
    ) -> Self {
        Self {
            runtime,
            generation,
            observation,
        }
    }
    /// Original runtime identity, not authentication.
    #[must_use]
    pub const fn runtime_id(&self) -> RuntimeId {
        self.runtime
    }
    /// Original runtime generation, never renewed by reopening.
    #[must_use]
    pub const fn generation(&self) -> RuntimeGenerationId {
        self.generation
    }
    /// Exact original owner measurement, including its own source/version/validity.
    #[must_use]
    pub const fn observation(&self) -> &TaskGoalObservation {
        &self.observation
    }
    /// Encodes one closed bounded canonical checksum envelope outside control.
    /// # Errors
    /// Rejects serialization or fixed-capacity failure; never truncates source data.
    pub fn encode(&self) -> Result<Vec<u8>, TaskGoalObservationArchiveError> {
        let o = &self.observation;
        let task = o.task();
        let snapshot = o.snapshot();
        let fields = Fields {
            version: 1,
            runtime_id: self.runtime.as_u128().to_be_bytes(),
            generation: self.generation.as_u128().to_be_bytes(),
            id: o.id().as_u128().to_be_bytes(),
            task_id: task.id().as_u128().to_be_bytes(),
            session: task.session().as_u128().to_be_bytes(),
            principal: task.principal().as_u128().to_be_bytes(),
            declared: timestamp(task.declared_at()).encode_to_vec(),
            deadline: timestamp(task.deadline()).encode_to_vec(),
            execution: o.execution_id().as_u128().to_be_bytes(),
            intent: o.intent_id().as_u128().to_be_bytes(),
            measurement: encode_home(*snapshot.state()).encode_to_vec(),
            state_version: snapshot.version().get(),
            state_source: snapshot.source().as_u128().to_be_bytes(),
            valid_until: timestamp(snapshot.valid_until()).encode_to_vec(),
        };
        let body =
            serde_json::to_vec(&fields).map_err(|_| TaskGoalObservationArchiveError::Shape)?;
        let sha256 = Sha256::digest(&body).to_vec();
        let bytes = dto::SealedArchive { body, sha256 }.encode_to_vec();
        if bytes.len() > MAX_TASK_GOAL_OBSERVATION_BYTES {
            return Err(TaskGoalObservationArchiveError::Bounds);
        }
        Ok(bytes)
    }
    /// Decodes exact historical source metadata and floating-point bits without refresh.
    /// # Errors
    /// Rejects checksum/shape/noncanonical encoding, invalid scope/time and excess bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, TaskGoalObservationArchiveError> {
        use TaskGoalObservationArchiveError as E;
        if bytes.len() > MAX_TASK_GOAL_OBSERVATION_BYTES {
            return Err(E::Bounds);
        }
        let outer = dto::SealedArchive::decode(bytes).map_err(|_| E::Shape)?;
        if outer.encode_to_vec() != bytes || outer.sha256 != Sha256::digest(&outer.body).as_slice()
        {
            return Err(E::Integrity);
        }
        let f: Fields = serde_json::from_slice(&outer.body).map_err(|_| E::Shape)?;
        if f.version != 1 || serde_json::to_vec(&f).map_err(|_| E::Shape)? != outer.body {
            return Err(E::Shape);
        }
        let decode_time = |bytes: &[u8]| {
            let time = crate::wire::Timestamp::decode(bytes).map_err(|_| E::Shape)?;
            if time.encode_to_vec() != bytes {
                return Err(E::Shape);
            }
            decode_timestamp(time).map_err(|_| E::Shape)
        };
        let raw =
            dto::TaskHomeObservation::decode(f.measurement.as_slice()).map_err(|_| E::Shape)?;
        if raw.encode_to_vec() != f.measurement {
            return Err(E::Shape);
        }
        let measured = decode_home(raw).map_err(|_| E::Shape)?;
        let task = TaskIdentity::new(
            TaskId::from_u128(u128::from_be_bytes(f.task_id)),
            SessionId::from_u128(u128::from_be_bytes(f.session)),
            PrincipalId::from_u128(u128::from_be_bytes(f.principal)),
            decode_time(&f.declared)?,
            decode_time(&f.deadline)?,
        )
        .map_err(|_| E::Shape)?;
        let snapshot = StateSnapshot::new(
            measured,
            StateVersion::new(f.state_version),
            StateSourceId::from_u128(u128::from_be_bytes(f.state_source)),
            measured.observed_at(),
            decode_time(&f.valid_until)?,
        )
        .map_err(|_| E::Shape)?;
        let observation = TaskGoalObservation::new(
            EventId::from_u128(u128::from_be_bytes(f.id)),
            task,
            ExecutionId::from_u128(u128::from_be_bytes(f.execution)),
            IntentId::from_u128(u128::from_be_bytes(f.intent)),
            snapshot,
        )
        .map_err(|_| E::Shape)?;
        let value = Self::new(
            RuntimeId::new(u128::from_be_bytes(f.runtime_id)).ok_or(E::Shape)?,
            RuntimeGenerationId::new(u128::from_be_bytes(f.generation)).ok_or(E::Shape)?,
            observation,
        );
        if value.encode()?.as_slice() != bytes {
            return Err(E::Integrity);
        }
        Ok(value)
    }
    /// Reads at most the fixed envelope bound plus one byte; performs no live sensing.
    /// # Errors
    /// Rejects IO, excess bytes and the same validation failures as `decode`.
    pub fn read_from(input: &mut impl Read) -> Result<Self, TaskGoalObservationArchiveError> {
        let mut bytes = Vec::new();
        input
            .take(MAX_TASK_GOAL_OBSERVATION_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(TaskGoalObservationArchiveError::Io)?;
        Self::decode(&bytes)
    }
    /// Writes exact original bytes, without overwriting policy or observation time.
    /// # Errors
    /// Returns canonical encoding or IO failure; caller controls exclusive publication.
    pub fn write_to(&self, output: &mut impl Write) -> Result<(), TaskGoalObservationArchiveError> {
        output
            .write_all(&self.encode()?)
            .map_err(TaskGoalObservationArchiveError::Io)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    version: u8,
    runtime_id: [u8; 16],
    generation: [u8; 16],
    id: [u8; 16],
    task_id: [u8; 16],
    session: [u8; 16],
    principal: [u8; 16],
    declared: Vec<u8>,
    deadline: Vec<u8>,
    execution: [u8; 16],
    intent: [u8; 16],
    measurement: Vec<u8>,
    state_version: u64,
    state_source: [u8; 16],
    valid_until: Vec<u8>,
}
/// Named rejection of an independent goal source. No clock is sampled on failure.
#[derive(Debug)]
pub enum TaskGoalObservationArchiveError {
    /// Source exceeds the fixed envelope capacity.
    Bounds,
    /// Scope, source metadata or closed encoding is malformed.
    Shape,
    /// Checksum or exact canonical bytes differ.
    Integrity,
    /// Original input/output operation failed.
    Io(std::io::Error),
}
impl fmt::Display for TaskGoalObservationArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "goal observation archive rejected: {self:?}")
    }
}
impl Error for TaskGoalObservationArchiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
