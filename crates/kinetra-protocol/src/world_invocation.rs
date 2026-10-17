//! Entity-only private World invocation metadata. No selection or authority is
//! conveyed: the actuator owner must resolve its current accepted local catalog.
use std::{error::Error, fmt};

use kinetra_core::WorldEntityId;
use prost::Message;

use crate::wire;

/// Minimum finite duration for a private World invocation (100 milliseconds).
pub const MIN_WORLD_DURATION_NANOS: u64 = 100_000_000;
/// Maximum finite duration (five seconds), never a renewal of source validity.
pub const MAX_WORLD_DURATION_NANOS: u64 = 5_000_000_000;
/// Fixed encoded body bound; enough for one 128-bit ID and the bounded duration.
pub const MAX_WORLD_INVOCATION_BYTES: usize = 32;

/// An entity selector and finite task budget, not coordinates or a device handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldMoveToInvocationRequest {
    entity: WorldEntityId,
    max_duration_nanos: u64,
}
impl WorldMoveToInvocationRequest {
    /// Creates an entity-only request. It does not assert the entity exists.
    /// # Errors
    /// Rejects the missing zero identity and a duration outside the fixed bounds.
    pub const fn new(
        entity: WorldEntityId,
        max_duration_nanos: u64,
    ) -> Result<Self, WorldInvocationError> {
        if entity.as_u128() == 0 {
            return Err(WorldInvocationError::InvalidEntity);
        }
        if max_duration_nanos < MIN_WORLD_DURATION_NANOS
            || max_duration_nanos > MAX_WORLD_DURATION_NANOS
        {
            return Err(WorldInvocationError::InvalidDuration);
        }
        Ok(Self {
            entity,
            max_duration_nanos,
        })
    }
    /// Returns the identity to resolve in the trusted owner's catalog.
    #[must_use]
    pub const fn entity(self) -> WorldEntityId {
        self.entity
    }
    /// Returns a budget, not an absolute deadline or source validity extension.
    #[must_use]
    pub const fn max_duration_nanos(self) -> u64 {
        self.max_duration_nanos
    }
}

/// Rejection before any World selection, permit or physical execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldInvocationError {
    /// Entity identity is missing, wrong length or zero.
    InvalidEntity,
    /// Task duration is outside the fixed finite bounds.
    InvalidDuration,
    /// Body is malformed, noncanonical, duplicate or includes unknown fields.
    Encoding,
    /// Encoded input exceeds the independent fixed request bound.
    Bounds,
}
impl fmt::Display for WorldInvocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "private World invocation rejected: {self:?}")
    }
}
impl Error for WorldInvocationError {}

/// Encodes validated metadata outside a control loop; this allocates an ID Vec.
#[must_use]
pub fn encode_world_invocation(
    request: WorldMoveToInvocationRequest,
) -> wire::WorldMoveToSkillInvocation {
    wire::WorldMoveToSkillInvocation {
        entity_id: request.entity().as_u128().to_be_bytes().to_vec(),
        max_duration_nanos: request.max_duration_nanos(),
    }
}

/// Validates already decoded DTO values, without resolving a catalog selection.
/// Network/process ingress should use [`decode_world_invocation_body`] to also
/// reject unknown fields and duplicate/noncanonical encodings before DTO loss.
/// # Errors
/// Rejects absent/wrong-length/zero entity identity and out-of-range duration.
pub fn decode_world_invocation(
    value: &wire::WorldMoveToSkillInvocation,
) -> Result<WorldMoveToInvocationRequest, WorldInvocationError> {
    let identity: [u8; 16] = value
        .entity_id
        .as_slice()
        .try_into()
        .map_err(|_| WorldInvocationError::InvalidEntity)?;
    WorldMoveToInvocationRequest::new(
        WorldEntityId::from_u128(u128::from_be_bytes(identity)),
        value.max_duration_nanos,
    )
}

/// Strict bounded raw-body ingress outside control. Unknown coordinate/calibration
/// fields and duplicate fields cannot be silently discarded by DTO decoding.
/// Requires the caller to check frame kind/session/version/sequence separately.
/// # Errors
/// Rejects size, malformed/noncanonical Protobuf, entity identity and duration.
pub fn decode_world_invocation_body(
    bytes: &[u8],
) -> Result<WorldMoveToInvocationRequest, WorldInvocationError> {
    if bytes.len() > MAX_WORLD_INVOCATION_BYTES {
        return Err(WorldInvocationError::Bounds);
    }
    let value = wire::WorldMoveToSkillInvocation::decode(bytes)
        .map_err(|_| WorldInvocationError::Encoding)?;
    if value.encode_to_vec() != bytes {
        return Err(WorldInvocationError::Encoding);
    }
    decode_world_invocation(&value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(duration: u64) -> WorldMoveToInvocationRequest {
        WorldMoveToInvocationRequest::new(WorldEntityId::from_u128(42), duration)
            .expect("nonzero entity and finite budget")
    }
    #[test]
    fn world_invocation_roundtrip_preserves_entity_and_exclusive_budget_boundaries() {
        for duration in [MIN_WORLD_DURATION_NANOS, MAX_WORLD_DURATION_NANOS] {
            let request = request(duration);
            let dto = encode_world_invocation(request);
            let bytes = dto.encode_to_vec();
            assert!(bytes.len() <= MAX_WORLD_INVOCATION_BYTES);
            assert_eq!(decode_world_invocation(&dto), Ok(request));
            assert_eq!(decode_world_invocation_body(&bytes), Ok(request));
        }
    }
    #[test]
    fn world_invocation_rejects_missing_zero_wrong_length_and_invalid_duration() {
        for identity in [vec![], vec![0; 16], vec![1; 15], vec![1; 17]] {
            assert_eq!(
                decode_world_invocation(&wire::WorldMoveToSkillInvocation {
                    entity_id: identity,
                    max_duration_nanos: MIN_WORLD_DURATION_NANOS,
                }),
                Err(WorldInvocationError::InvalidEntity)
            );
        }
        for duration in [
            0,
            MIN_WORLD_DURATION_NANOS - 1,
            MAX_WORLD_DURATION_NANOS + 1,
            u64::MAX,
        ] {
            assert_eq!(
                WorldMoveToInvocationRequest::new(WorldEntityId::from_u128(42), duration),
                Err(WorldInvocationError::InvalidDuration)
            );
        }
    }
    #[test]
    fn world_invocation_raw_ingress_rejects_coordinates_duplicates_and_noncanonical_fields() {
        let original = encode_world_invocation(request(MIN_WORLD_DURATION_NANOS)).encode_to_vec();
        for extension in [
            vec![0x18, 1],
            vec![0x10, 1],
            vec![0x0a, 0],
            vec![0x21, 0, 0, 0, 0, 0, 0, 0, 0],
        ] {
            let mut bytes = original.clone();
            bytes.extend(extension);
            assert!(decode_world_invocation_body(&bytes).is_err());
        }
        for truncated in 0..original.len() {
            assert!(
                decode_world_invocation_body(&original[..truncated]).is_err(),
                "truncated body {truncated}"
            );
        }
        let mut reordered = original[18..].to_vec();
        reordered.extend_from_slice(&original[..18]);
        assert_eq!(
            decode_world_invocation_body(&reordered),
            Err(WorldInvocationError::Encoding)
        );
        let mut noncanonical = original.clone();
        noncanonical[1] = 0x90;
        noncanonical.insert(2, 0);
        assert_eq!(
            decode_world_invocation_body(&noncanonical),
            Err(WorldInvocationError::Encoding)
        );
        assert_eq!(
            decode_world_invocation_body(&[0; MAX_WORLD_INVOCATION_BYTES + 1]),
            Err(WorldInvocationError::Bounds)
        );
        let coordinate = wire::MoveToSkillInvocation {
            x_meters: 0.25,
            y_meters: 0.0,
            yaw_radians: 0.0,
            max_duration_nanos: MIN_WORLD_DURATION_NANOS,
            frame_id: vec![1; 16],
        }
        .encode_to_vec();
        assert!(decode_world_invocation_body(&coordinate).is_err());
    }
}
