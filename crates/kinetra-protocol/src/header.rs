use std::{error::Error, fmt, num::NonZeroU64};

use kinetra_core::{CorrelationId, RuntimeGenerationId, RuntimeId};

/// Byte length of every Kinetra V1 frame header.
pub const HEADER_LEN: usize = 80;
/// Maximum encoded Protobuf body length.
pub const MAX_BODY_LEN: usize = 64 * 1024;
/// Exact protocol major supported by this release.
pub const PROTOCOL_MAJOR: u16 = 1;
/// Exact protocol minor supported by this release.
///
/// Minor `43` adds bounded original-task Context read messages.
/// Minor `42` adds bounded, independently versioned public Memory read messages.
/// Minor `41` adds typed skill-transformation failure recording.
/// Minor `40` adds a distinct entity-only private World invocation.
/// Minor `29` adds complete World proposals and derived precondition evidence.
/// Minor `28` adds offline preserved joint event-handoff failure reports.
/// Minor `27` retains accepted arrival Stop decision time independently of entry.
/// Minor `26` records normal-arrival Stop refusal with its original decision time.
/// Minor `25` retains exact reserved Stop admission refusal without physical success.
/// Minor `24` requires actual ACK reception to qualify joint observation timeout.
/// Minor `23` preserves adopted Stop timeout phase after a late pre-fault reply.
/// Minor `22` qualifies normal-arrival Stop timeout as its own first fault.
/// Minor `21` qualifies primary joint timeout Stop recovery and exact cause timing.
/// Minor `20` adds exact joint timeout identity and separate supervision time.
/// Minor `19` requires explicit joint reception and comparison times for outcomes.
/// Minor `18` validates owner-failure recovery against its original completion.
/// Minor `17` adds typed joint owner-failure supervision evidence.
/// Minor `16` records joint session-expiry recovery without extending Stop bounds.
/// Minor `15` records joint cancellation and exact independent Stop recovery.
/// Minor `9` distinguishes normal-arrival Stop submission from reservation.
/// Minor `8` adds explicit independent joint Stop reservation evidence.
/// Minor `7` retains typed joint commands and their exclusive dispatch deadline.
/// Minor `6` adds typed joint Skill proposals with explicit targets.
/// Minor `5` adds joint state observations with source/version/validity.
/// Minor `4` records session-lease expiry before admission, preserving the
/// fault events from minor `3` and `u64` resource quantities from minor `2`.
/// The header is exact-match:
/// a peer unable to retain failure evidence must not accept an execution.
pub const PROTOCOL_MINOR: u16 = 43;

const MAGIC: [u8; 4] = *b"KTR4";
const HEADER_VERSION: u16 = 1;

/// Identifies the one concrete body schema carried by a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum MessageKind {
    /// Parent handshake request.
    Hello = 1,
    /// Worker handshake acceptance.
    HelloAccepted = 2,
    /// Worker handshake rejection.
    HelloRejected = 3,
    /// Parent capability discovery request.
    DiscoveryRequest = 4,
    /// Worker capability discovery response.
    DiscoverySnapshot = 5,
    /// Parent typed planar move invocation.
    MoveToSkillInvocation = 6,
    /// Parent typed gripper Skill invocation.
    GripperSkillInvocation = 32,
    /// Parent entity-only World Skill invocation; never a coordinate move.
    WorldMoveToSkillInvocation = 33,
    /// Worker invocation acceptance.
    InvocationAccepted = 7,
    /// Worker invocation rejection.
    InvocationRejected = 8,
    /// Parent active-session lease heartbeat.
    SessionHeartbeat = 9,
    /// Parent cancellation request.
    CancellationRequest = 10,
    /// Worker bounded execution evidence batch.
    ExecutionEventBatch = 11,
    /// Parent cumulative evidence retention acknowledgement.
    EvidenceAck = 12,
    /// Worker health heartbeat.
    WorkerHeartbeat = 13,
    /// Parent graceful shutdown request.
    GracefulShutdown = 14,
    /// Worker transition into draining.
    WorkerDraining = 15,
    /// Cross-process heterogeneous model-state request metadata.
    ModelStateInferenceRequest = 16,
    /// Cross-process heterogeneous model-state result evidence.
    ModelStateInferenceResult = 17,
    /// Public Agent session-opening request.
    AgentSessionOpen = 18,
    /// Public Agent session acceptance.
    AgentSessionAccepted = 19,
    /// Public Agent capability request.
    AgentCapabilityRequest = 20,
    /// Public Agent capability snapshot.
    AgentCapabilitySnapshot = 21,
    /// Public Agent session heartbeat.
    AgentSessionHeartbeat = 22,
    /// Public Agent typed skill invocation.
    AgentInvokeSkill = 23,
    /// Public Agent invocation acceptance.
    AgentInvocationAccepted = 24,
    /// Public Agent invocation progress.
    AgentInvocationProgress = 25,
    /// Public Agent invocation terminal receipt.
    AgentInvocationReceipt = 26,
    /// Public Agent session rejection.
    AgentSessionRejected = 27,
    /// Public Agent invocation admission rejection.
    AgentInvocationRejected = 28,
    /// Public Agent bounded semantic state request.
    AgentStateRequest = 29,
    /// Public Agent bounded semantic state response.
    AgentStateResponse = 30,
    /// Public Agent deterministic state-read rejection.
    AgentStateRejected = 31,
    /// Public readonly Memory query; scope/profile supplied by the trusted entry.
    AgentMemoryQuery = 34,
    /// Bounded historical result or explicit loading unavailability.
    AgentMemoryResponse = 35,
    /// Original-cause query refusal, preserving any burned charge.
    AgentMemoryRejected = 36,
    /// Public original-task Context query; trusted entry supplies sources and profile.
    AgentContextQuery = 37,
    /// Complete bounded historical context assertion with original query charge.
    AgentContextResponse = 38,
    /// Original-cause Context refusal, preserving any burned query charge.
    AgentContextRejected = 39,
}

impl TryFrom<u16> for MessageKind {
    type Error = HeaderError;

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::Hello),
            2 => Ok(Self::HelloAccepted),
            3 => Ok(Self::HelloRejected),
            4 => Ok(Self::DiscoveryRequest),
            5 => Ok(Self::DiscoverySnapshot),
            6 => Ok(Self::MoveToSkillInvocation),
            32 => Ok(Self::GripperSkillInvocation),
            33 => Ok(Self::WorldMoveToSkillInvocation),
            7 => Ok(Self::InvocationAccepted),
            8 => Ok(Self::InvocationRejected),
            9 => Ok(Self::SessionHeartbeat),
            10 => Ok(Self::CancellationRequest),
            11 => Ok(Self::ExecutionEventBatch),
            12 => Ok(Self::EvidenceAck),
            13 => Ok(Self::WorkerHeartbeat),
            14 => Ok(Self::GracefulShutdown),
            15 => Ok(Self::WorkerDraining),
            16 => Ok(Self::ModelStateInferenceRequest),
            17 => Ok(Self::ModelStateInferenceResult),
            18 => Ok(Self::AgentSessionOpen),
            19 => Ok(Self::AgentSessionAccepted),
            20 => Ok(Self::AgentCapabilityRequest),
            21 => Ok(Self::AgentCapabilitySnapshot),
            22 => Ok(Self::AgentSessionHeartbeat),
            23 => Ok(Self::AgentInvokeSkill),
            24 => Ok(Self::AgentInvocationAccepted),
            28 => Ok(Self::AgentInvocationRejected),
            25 => Ok(Self::AgentInvocationProgress),
            26 => Ok(Self::AgentInvocationReceipt),
            27 => Ok(Self::AgentSessionRejected),
            29 => Ok(Self::AgentStateRequest),
            30 => Ok(Self::AgentStateResponse),
            31 => Ok(Self::AgentStateRejected),
            34 => Ok(Self::AgentMemoryQuery),
            35 => Ok(Self::AgentMemoryResponse),
            36 => Ok(Self::AgentMemoryRejected),
            37 => Ok(Self::AgentContextQuery),
            38 => Ok(Self::AgentContextResponse),
            39 => Ok(Self::AgentContextRejected),
            other => Err(HeaderError::UnknownMessageKind(other)),
        }
    }
}

/// A non-zero, strictly advancing frame sequence number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProtocolSequence(NonZeroU64);

impl ProtocolSequence {
    /// First valid sequence in either protocol direction.
    pub const FIRST: Self = Self(NonZeroU64::MIN);

    /// Creates a non-zero protocol sequence.
    #[must_use]
    pub const fn new(value: u64) -> Option<Self> {
        match NonZeroU64::new(value) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }

    /// Returns the numeric sequence value.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0.get()
    }

    /// Advances the sequence without wrapping.
    ///
    /// # Errors
    ///
    /// Returns [`HeaderError::SequenceExhausted`] at `u64::MAX`.
    pub fn checked_next(self) -> Result<Self, HeaderError> {
        let next = self
            .get()
            .checked_add(1)
            .ok_or(HeaderError::SequenceExhausted)?;
        Self::new(next).ok_or(HeaderError::SequenceExhausted)
    }
}

/// Expected immutable identities and next sequence for a frame reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameContext {
    runtime_id: RuntimeId,
    generation_id: RuntimeGenerationId,
    expected_sequence: ProtocolSequence,
}

impl FrameContext {
    /// Creates a frame-validation context.
    #[must_use]
    pub const fn new(
        runtime_id: RuntimeId,
        generation_id: RuntimeGenerationId,
        expected_sequence: ProtocolSequence,
    ) -> Self {
        Self {
            runtime_id,
            generation_id,
            expected_sequence,
        }
    }

    /// Returns the expected sequence.
    #[must_use]
    pub const fn expected_sequence(self) -> ProtocolSequence {
        self.expected_sequence
    }

    pub(crate) const fn runtime_id(self) -> RuntimeId {
        self.runtime_id
    }

    pub(crate) const fn generation_id(self) -> RuntimeGenerationId {
        self.generation_id
    }
}

/// Validated fixed metadata preceding one concrete Protobuf body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    kind: MessageKind,
    runtime_id: RuntimeId,
    generation_id: RuntimeGenerationId,
    correlation_id: CorrelationId,
    sequence: ProtocolSequence,
    body_len: u32,
}

impl Header {
    /// Creates a bounded V1 header.
    ///
    /// # Errors
    ///
    /// Returns [`HeaderError::BodyTooLarge`] when `body_len` exceeds 64 KiB.
    pub fn new(
        kind: MessageKind,
        runtime_id: RuntimeId,
        generation_id: RuntimeGenerationId,
        correlation_id: CorrelationId,
        sequence: ProtocolSequence,
        body_len: usize,
    ) -> Result<Self, HeaderError> {
        if body_len > MAX_BODY_LEN {
            return Err(HeaderError::BodyTooLarge(body_len));
        }
        Ok(Self {
            kind,
            runtime_id,
            generation_id,
            correlation_id,
            sequence,
            body_len: u32::try_from(body_len).map_err(|_| HeaderError::BodyTooLarge(body_len))?,
        })
    }

    /// Encodes the fixed big-endian header.
    #[must_use]
    pub fn encode(self) -> [u8; HEADER_LEN] {
        let mut bytes = [0_u8; HEADER_LEN];
        bytes[0..4].copy_from_slice(&MAGIC);
        put_u16(&mut bytes, 4, HEADER_VERSION);
        put_u16(&mut bytes, 6, 80_u16);
        put_u16(&mut bytes, 8, PROTOCOL_MAJOR);
        put_u16(&mut bytes, 10, PROTOCOL_MINOR);
        put_u16(&mut bytes, 12, self.kind as u16);
        put_u128(&mut bytes, 16, self.runtime_id.as_u128());
        put_u128(&mut bytes, 32, self.generation_id.as_u128());
        put_u128(&mut bytes, 48, self.correlation_id.as_u128());
        put_u64(&mut bytes, 64, self.sequence.get());
        put_u32(&mut bytes, 72, self.body_len);
        bytes
    }

    /// Decodes and validates the complete fixed header before body allocation.
    ///
    /// # Errors
    ///
    /// Returns a typed error for the first invalid fixed-header field.
    pub fn decode(bytes: &[u8; HEADER_LEN], context: FrameContext) -> Result<Self, HeaderError> {
        if bytes[0..4] != MAGIC {
            return Err(HeaderError::Magic);
        }
        let header_version = get_u16(bytes, 4);
        if header_version != HEADER_VERSION {
            return Err(HeaderError::HeaderVersion(header_version));
        }
        let header_len = get_u16(bytes, 6);
        if usize::from(header_len) != HEADER_LEN {
            return Err(HeaderError::HeaderLength(header_len));
        }
        let major = get_u16(bytes, 8);
        let minor = get_u16(bytes, 10);
        if major != PROTOCOL_MAJOR || minor != PROTOCOL_MINOR {
            return Err(HeaderError::ProtocolVersion { major, minor });
        }
        let kind = MessageKind::try_from(get_u16(bytes, 12))?;
        let flags = get_u16(bytes, 14);
        if flags != 0 {
            return Err(HeaderError::Flags(flags));
        }
        let runtime_id = RuntimeId::new(get_u128(bytes, 16)).ok_or(HeaderError::ZeroRuntimeId)?;
        if runtime_id != context.runtime_id {
            return Err(HeaderError::RuntimeMismatch);
        }
        let generation_id =
            RuntimeGenerationId::new(get_u128(bytes, 32)).ok_or(HeaderError::ZeroGenerationId)?;
        if generation_id != context.generation_id {
            return Err(HeaderError::GenerationMismatch);
        }
        let correlation_id =
            CorrelationId::new(get_u128(bytes, 48)).ok_or(HeaderError::ZeroCorrelationId)?;
        let sequence =
            ProtocolSequence::new(get_u64(bytes, 64)).ok_or(HeaderError::ZeroSequence)?;
        if sequence != context.expected_sequence {
            return Err(HeaderError::Sequence {
                expected: context.expected_sequence.get(),
                actual: sequence.get(),
            });
        }
        let body_len = get_u32(bytes, 72);
        if body_len as usize > MAX_BODY_LEN {
            return Err(HeaderError::BodyTooLarge(body_len as usize));
        }
        let reserved = get_u32(bytes, 76);
        if reserved != 0 {
            return Err(HeaderError::Reserved(reserved));
        }
        Ok(Self {
            kind,
            runtime_id,
            generation_id,
            correlation_id,
            sequence,
            body_len,
        })
    }

    /// Returns the runtime identity.
    #[must_use]
    pub const fn runtime_id(self) -> RuntimeId {
        self.runtime_id
    }

    /// Returns the generation identity.
    #[must_use]
    pub const fn generation_id(self) -> RuntimeGenerationId {
        self.generation_id
    }

    /// Returns the concrete body kind.
    #[must_use]
    pub const fn kind(self) -> MessageKind {
        self.kind
    }

    /// Returns the frame correlation identity.
    #[must_use]
    pub const fn correlation_id(self) -> CorrelationId {
        self.correlation_id
    }

    /// Returns the protocol sequence.
    #[must_use]
    pub const fn sequence(self) -> ProtocolSequence {
        self.sequence
    }

    /// Returns the validated body length.
    #[must_use]
    pub const fn body_len(self) -> usize {
        self.body_len as usize
    }
}

/// Failure while constructing or validating a fixed frame header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderError {
    /// Magic bytes are not `KTR4`.
    Magic,
    /// Header version is unsupported.
    HeaderVersion(u16),
    /// Header byte length is not exactly 80.
    HeaderLength(u16),
    /// Protocol version is not exactly the supported private protocol version.
    ProtocolVersion {
        /// Received protocol major.
        major: u16,
        /// Received protocol minor.
        minor: u16,
    },
    /// Message kind has no concrete V1 schema.
    UnknownMessageKind(u16),
    /// Reserved flags were non-zero.
    Flags(u16),
    /// Runtime identity was zero.
    ZeroRuntimeId,
    /// Runtime identity did not match the configured worker.
    RuntimeMismatch,
    /// Generation identity was zero.
    ZeroGenerationId,
    /// Generation identity did not match this spawn.
    GenerationMismatch,
    /// Correlation identity was zero.
    ZeroCorrelationId,
    /// Protocol sequence was zero.
    ZeroSequence,
    /// Protocol sequence was not the next exact value.
    Sequence {
        /// Exact next sequence required by the reader.
        expected: u64,
        /// Sequence declared by the received header.
        actual: u64,
    },
    /// Protocol sequence cannot advance without wrapping.
    SequenceExhausted,
    /// Body exceeded the fixed 64 KiB limit.
    BodyTooLarge(usize),
    /// Reserved header bytes were non-zero.
    Reserved(u32),
}

impl fmt::Display for HeaderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid Kinetra frame header: {self:?}")
    }
}

impl Error for HeaderError {}

fn put_u16(bytes: &mut [u8; HEADER_LEN], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
}

fn put_u32(bytes: &mut [u8; HEADER_LEN], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
}

fn put_u64(bytes: &mut [u8; HEADER_LEN], offset: usize, value: u64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_be_bytes());
}

fn put_u128(bytes: &mut [u8; HEADER_LEN], offset: usize, value: u128) {
    bytes[offset..offset + 16].copy_from_slice(&value.to_be_bytes());
}

fn get_u16(bytes: &[u8; HEADER_LEN], offset: usize) -> u16 {
    u16::from_be_bytes([bytes[offset], bytes[offset + 1]])
}

fn get_u32(bytes: &[u8; HEADER_LEN], offset: usize) -> u32 {
    u32::from_be_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("fixed header range"),
    )
}

fn get_u64(bytes: &[u8; HEADER_LEN], offset: usize) -> u64 {
    u64::from_be_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("fixed header range"),
    )
}

fn get_u128(bytes: &[u8; HEADER_LEN], offset: usize) -> u128 {
    u128::from_be_bytes(
        bytes[offset..offset + 16]
            .try_into()
            .expect("fixed header range"),
    )
}
