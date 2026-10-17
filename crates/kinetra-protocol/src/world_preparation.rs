//! Finite offline World call preparation, never an execution receipt.
use crate::evidence::{
    decode_authority, decode_timestamp, decode_world_proposal, encode_authority,
    encode_world_proposal, id, parse_id, timestamp, validate_world_proposal,
};
use crate::{EvidenceError, episode_wire as dto};
use kinetra_core::{
    AuthorityEvaluation, ClockKind, CorrelationId, IntentProposal, RuntimeGenerationId, RuntimeId,
    Timestamp, WorldMotionIntent,
};
use prost::Message;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fmt,
    io::{self, Read, Write},
    time::Duration,
};

/// Maximum complete preparation file, including checksum; read outside control.
pub const MAX_WORLD_SESSION_PREPARATION_BYTES: usize = 16 * 1024;
/// Independent offline preparation version, unrelated to physical archive success.
pub const WORLD_SESSION_PREPARATION_VERSION: u32 = 1;
/// Original pre-admission metadata, which must be bound to independent call policy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldSessionPreparationSpec {
    /// Parent-configured runtime identity.
    pub runtime: RuntimeId,
    /// Fresh parent-configured worker generation.
    pub generation: RuntimeGenerationId,
    /// Original call correlation.
    pub correlation: CorrelationId,
    /// Owner-resolved typed entity proposal before authority admission.
    pub proposal: IntentProposal<WorldMotionIntent>,
    /// Original finite grant before any source-validity intersection at admission.
    pub authority: AuthorityEvaluation,
    /// Original initial heartbeat, not the admission or file completion time.
    pub heartbeat_at: Timestamp,
    /// Original exclusive initial lease deadline, never moved by persistence.
    pub lease_until: Timestamp,
    /// Bounded receipt-relative renewal window from trusted owner configuration.
    pub heartbeat_window: Duration,
}
/// Structurally coherent, checksum-sealed preparation metadata.
/// This grants no authority, source authentication, physical success or ACK.
/// Publish before admission, then bind to external launch/call/source policy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldSessionPreparation {
    spec: WorldSessionPreparationSpec,
}
impl WorldSessionPreparation {
    /// Validates original scope and initial finite lease on one Monotonic clock.
    /// # Errors
    /// Rejects zero grant/device scope, inconsistent caller/capability, invalid
    /// proposal, changed clocks, backward preparation or unbounded renewal policy.
    pub fn new(spec: WorldSessionPreparationSpec) -> Result<Self, WorldSessionPreparationError> {
        use WorldSessionPreparationError as E;
        validate_world_proposal(&spec.proposal).map_err(E::Evidence)?;
        let p = spec.proposal;
        let a = spec.authority;
        let at = spec.heartbeat_at;
        if a.authority_id().as_u128() == 0
            || a.device_id().as_u128() == 0
            || a.principal_id() != p.principal_id()
            || a.capability_id() != p.capability_id()
            || !(Duration::from_millis(100)..=Duration::from_secs(5))
                .contains(&spec.heartbeat_window)
            || at.domain().kind() != ClockKind::Monotonic
            || [
                p.invoked_at(),
                p.proposed_at(),
                p.deadline(),
                a.evaluated_at(),
                a.valid_until(),
                spec.lease_until,
            ]
            .into_iter()
            .any(|t| t.domain() != at.domain())
            || a.evaluated_at() != at
            || at.checked_duration_since(p.proposed_at()).is_err()
            || !p
                .deadline()
                .checked_duration_since(at)
                .is_ok_and(|remaining| !remaining.is_zero())
            || at.checked_add(spec.heartbeat_window).ok() != Some(spec.lease_until)
            || a.valid_until()
                .checked_duration_since(spec.lease_until)
                .is_err()
        {
            return Err(E::Scope);
        }
        Ok(Self { spec })
    }
    /// Returns the original immutable metadata, not a trusted-policy assertion.
    #[must_use]
    pub const fn spec(&self) -> WorldSessionPreparationSpec {
        self.spec
    }
    /// Encodes one canonical finite sealed file. No event stream is fabricated.
    /// # Errors
    /// Rejects conversion or excessive size before writing anything.
    pub fn encode(&self) -> Result<Vec<u8>, WorldSessionPreparationError> {
        let s = self.spec;
        let body = dto::WorldSessionPreparation {
            version: WORLD_SESSION_PREPARATION_VERSION,
            runtime_id: id(s.runtime.as_u128()),
            runtime_generation: id(s.generation.as_u128()),
            correlation_id: id(s.correlation.as_u128()),
            proposal: Some(
                encode_world_proposal(&s.proposal)
                    .map_err(WorldSessionPreparationError::Evidence)?,
            ),
            authority: Some(encode_authority(s.authority)),
            heartbeat_at: Some(timestamp(s.heartbeat_at)),
            lease_until: Some(timestamp(s.lease_until)),
            heartbeat_window_nanos: u64::try_from(s.heartbeat_window.as_nanos())
                .map_err(|_| WorldSessionPreparationError::Scope)?,
        }
        .encode_to_vec();
        let sealed = dto::SealedArchive {
            sha256: Sha256::digest(&body).to_vec(),
            body,
        }
        .encode_to_vec();
        if sealed.len() > MAX_WORLD_SESSION_PREPARATION_BYTES {
            return Err(WorldSessionPreparationError::Bounds);
        }
        Ok(sealed)
    }
    /// Reads one bounded file without allocating from an unchecked declared length.
    /// # Errors
    /// Rejects I/O, excess bytes, noncanonical encoding, corruption or invalid scope.
    pub fn read_from(reader: &mut impl Read) -> Result<Self, WorldSessionPreparationError> {
        let mut bytes = Vec::with_capacity(MAX_WORLD_SESSION_PREPARATION_BYTES + 1);
        reader
            .take((MAX_WORLD_SESSION_PREPARATION_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(WorldSessionPreparationError::Io)?;
        Self::decode(&bytes)
    }
    /// Writes a finite file outside control; caller owns no-overwrite/durability.
    /// # Errors
    /// Rejects encoding or I/O; a partial write is not durable preparation.
    pub fn write_to(&self, writer: &mut impl Write) -> Result<(), WorldSessionPreparationError> {
        writer
            .write_all(&self.encode()?)
            .map_err(WorldSessionPreparationError::Io)
    }
    /// Checks checksum and exact canonical outer/body representation before
    /// validating typed metadata. Checksum detects corruption, not authenticity.
    /// # Errors
    /// Rejects excess, unknown/duplicate fields, wrong version, missing scope,
    /// checksum mismatch and original timestamp/grant/lease inconsistencies.
    pub fn decode(bytes: &[u8]) -> Result<Self, WorldSessionPreparationError> {
        use WorldSessionPreparationError as E;
        if bytes.is_empty() || bytes.len() > MAX_WORLD_SESSION_PREPARATION_BYTES {
            return Err(E::Bounds);
        }
        let sealed = dto::SealedArchive::decode(bytes).map_err(|_| E::Encoding)?;
        if sealed.encode_to_vec() != bytes {
            return Err(E::Encoding);
        }
        if sealed.sha256 != Sha256::digest(&sealed.body).as_slice() {
            return Err(E::Checksum);
        }
        let body = dto::WorldSessionPreparation::decode(sealed.body.as_slice())
            .map_err(|_| E::Encoding)?;
        if body.encode_to_vec() != sealed.body {
            return Err(E::Encoding);
        }
        if body.version != WORLD_SESSION_PREPARATION_VERSION {
            return Err(E::Version);
        }
        let runtime =
            RuntimeId::new(parse_id(&body.runtime_id).map_err(E::Evidence)?).ok_or(E::Scope)?;
        let generation =
            RuntimeGenerationId::new(parse_id(&body.runtime_generation).map_err(E::Evidence)?)
                .ok_or(E::Scope)?;
        let correlation = CorrelationId::new(parse_id(&body.correlation_id).map_err(E::Evidence)?)
            .ok_or(E::Scope)?;
        Self::new(WorldSessionPreparationSpec {
            runtime,
            generation,
            correlation,
            proposal: decode_world_proposal(body.proposal.ok_or(E::Scope)?).map_err(E::Evidence)?,
            authority: decode_authority(body.authority.ok_or(E::Scope)?).map_err(E::Evidence)?,
            heartbeat_at: decode_timestamp(body.heartbeat_at.ok_or(E::Scope)?)
                .map_err(E::Evidence)?,
            lease_until: decode_timestamp(body.lease_until.ok_or(E::Scope)?)
                .map_err(E::Evidence)?,
            heartbeat_window: Duration::from_nanos(body.heartbeat_window_nanos),
        })
    }
}
/// Named preparation failure; never a physical outcome or live authorization.
#[derive(Debug)]
pub enum WorldSessionPreparationError {
    /// Complete bytes exceed the finite bound or are empty.
    Bounds,
    /// Missing/foreign/backward/unbounded original scope.
    Scope,
    /// Unsupported independent artifact version.
    Version,
    /// Malformed, duplicate, unknown or noncanonical Protobuf representation.
    Encoding,
    /// Sealed body does not match its checksum.
    Checksum,
    /// A nested domain contract is invalid.
    Evidence(EvidenceError),
    /// Ordinary preparation file access failed.
    Io(io::Error),
}
impl fmt::Display for WorldSessionPreparationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "World preparation rejected: {self:?}")
    }
}
impl Error for WorldSessionPreparationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Evidence(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
