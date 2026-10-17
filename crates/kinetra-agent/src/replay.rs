//! Bounded generation-scoped replay protection for Agent session opening.
//!
//! This table is deliberately not a cryptographic authenticator. A transport
//! or identity provider must authenticate the principal and nonce first; this
//! component only ensures that an accepted nonce cannot be admitted twice in
//! one runtime generation.

use std::{error::Error, fmt};

use kinetra_core::RuntimeGenerationId;
use kinetra_protocol::{MAX_AGENT_NONCE_BYTES, MIN_AGENT_NONCE_BYTES};

/// Failure to observe a client nonce in the bounded replay table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NonceReplayError {
    /// The table must have at least one retained nonce slot.
    ZeroCapacity,
    /// The nonce is outside the public Agent protocol bounds.
    InvalidLength(usize),
    /// The nonce was already observed in this runtime generation.
    Replay,
    /// Every configured slot already contains an observed nonce.
    CapacityExhausted,
}

impl fmt::Display for NonceReplayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroCapacity => {
                formatter.write_str("Agent nonce table capacity must be non-zero")
            }
            Self::InvalidLength(length) => write!(
                formatter,
                "Agent nonce length {length} is outside {MIN_AGENT_NONCE_BYTES}..={MAX_AGENT_NONCE_BYTES}"
            ),
            Self::Replay => formatter.write_str("Agent nonce was already observed"),
            Self::CapacityExhausted => formatter.write_str("Agent nonce table is full"),
        }
    }
}

impl Error for NonceReplayError {}

/// Fixed-capacity nonce table scoped to one process generation.
#[derive(Debug)]
pub struct AgentNonceReplayTable {
    generation_id: RuntimeGenerationId,
    len: usize,
    slots: Box<[Option<Box<[u8]>>]>,
}

impl AgentNonceReplayTable {
    /// Creates an empty replay table for one non-zero process generation.
    ///
    /// # Errors
    ///
    /// Returns [`NonceReplayError::ZeroCapacity`] when `capacity` is zero.
    pub fn new(
        generation_id: RuntimeGenerationId,
        capacity: usize,
    ) -> Result<Self, NonceReplayError> {
        if capacity == 0 {
            return Err(NonceReplayError::ZeroCapacity);
        }
        Ok(Self {
            generation_id,
            len: 0,
            slots: (0..capacity).map(|_| None).collect(),
        })
    }

    /// Returns the generation that owns this table.
    #[must_use]
    pub const fn generation_id(&self) -> RuntimeGenerationId {
        self.generation_id
    }

    /// Records one authenticated nonce exactly once.
    ///
    /// # Errors
    ///
    /// Returns a typed bounds, replay, or capacity error. A rejected nonce
    /// never changes the table.
    pub fn observe(&mut self, nonce: &[u8]) -> Result<(), NonceReplayError> {
        if !(MIN_AGENT_NONCE_BYTES..=MAX_AGENT_NONCE_BYTES).contains(&nonce.len()) {
            return Err(NonceReplayError::InvalidLength(nonce.len()));
        }
        if self
            .slots
            .iter()
            .flatten()
            .any(|observed| observed.as_ref() == nonce)
        {
            return Err(NonceReplayError::Replay);
        }
        let slot = self
            .slots
            .iter_mut()
            .find(|entry| entry.is_none())
            .ok_or(NonceReplayError::CapacityExhausted)?;
        *slot = Some(nonce.to_vec().into_boxed_slice());
        self.len += 1;
        Ok(())
    }

    /// Returns the number of nonces retained by this generation.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns whether no nonce has been observed yet.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the fixed nonce capacity.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use kinetra_core::RuntimeGenerationId;

    use super::*;

    fn generation() -> RuntimeGenerationId {
        RuntimeGenerationId::new(1).expect("generation")
    }

    #[test]
    fn nonce_table_is_generation_scoped_and_bounded() {
        let mut table = AgentNonceReplayTable::new(generation(), 1).expect("table");
        assert_eq!(table.generation_id(), generation());
        table.observe(&[7; MIN_AGENT_NONCE_BYTES]).expect("nonce");
        assert_eq!(table.len(), 1);
        assert_eq!(table.capacity(), 1);
        assert_eq!(
            table.observe(&[7; MIN_AGENT_NONCE_BYTES]),
            Err(NonceReplayError::Replay)
        );
        assert_eq!(
            table.observe(&[8; MIN_AGENT_NONCE_BYTES]),
            Err(NonceReplayError::CapacityExhausted)
        );
    }

    #[test]
    fn nonce_table_rejects_invalid_length_without_mutation() {
        let mut table = AgentNonceReplayTable::new(generation(), 1).expect("table");
        assert_eq!(
            table.observe(&[7; MIN_AGENT_NONCE_BYTES - 1]),
            Err(NonceReplayError::InvalidLength(MIN_AGENT_NONCE_BYTES - 1))
        );
        assert_eq!(table.len(), 0);
        assert_eq!(
            table.observe(&[7; MAX_AGENT_NONCE_BYTES + 1]),
            Err(NonceReplayError::InvalidLength(MAX_AGENT_NONCE_BYTES + 1))
        );
        assert_eq!(table.len(), 0);
    }

    #[test]
    fn nonce_table_rejects_zero_capacity() {
        assert!(matches!(
            AgentNonceReplayTable::new(generation(), 0),
            Err(NonceReplayError::ZeroCapacity)
        ));
    }
}
