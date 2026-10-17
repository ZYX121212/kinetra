use std::{error::Error, fmt};

use kinetra_core::{ClockId, RuntimeGenerationId, RuntimeId};

/// Supplies identity bytes before process/control ownership begins.
pub trait IdentitySource {
    /// Fills the complete destination or returns an entropy failure.
    ///
    /// # Errors
    ///
    /// Returns [`IdentityError::Entropy`] without a timestamp/PID fallback.
    fn fill(&mut self, destination: &mut [u8]) -> Result<(), IdentityError>;
}

/// Operating-system identity source used by production supervision.
#[derive(Debug, Default)]
pub struct OsIdentitySource;

impl IdentitySource for OsIdentitySource {
    fn fill(&mut self, destination: &mut [u8]) -> Result<(), IdentityError> {
        getrandom::fill(destination).map_err(|_| IdentityError::Entropy)
    }
}

/// Fresh identities sampled once before spawning a worker generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreshProcessIdentity {
    /// Stable configured runtime identity.
    pub runtime_id: RuntimeId,
    /// Equality-only identity unique to this spawn.
    pub generation_id: RuntimeGenerationId,
    /// Parent monotonic clock-instance identity.
    pub parent_clock_id: ClockId,
    /// One-use handshake challenge.
    pub challenge: [u8; 32],
}

impl FreshProcessIdentity {
    /// Samples a generation, parent clock, and challenge atomically from one source.
    ///
    /// # Errors
    ///
    /// Returns a typed failure if entropy is unavailable or any sampled identity
    /// is the reserved all-zero value.
    pub fn sample(
        runtime_id: RuntimeId,
        source: &mut impl IdentitySource,
    ) -> Result<Self, IdentityError> {
        let mut bytes = [0_u8; 64];
        source.fill(&mut bytes)?;
        let mut generation_bytes = [0_u8; 16];
        generation_bytes.copy_from_slice(&bytes[0..16]);
        let generation = u128::from_be_bytes(generation_bytes);
        let mut clock_bytes = [0_u8; 16];
        clock_bytes.copy_from_slice(&bytes[16..32]);
        let parent_clock = u128::from_be_bytes(clock_bytes);
        let generation_id =
            RuntimeGenerationId::new(generation).ok_or(IdentityError::ZeroGeneration)?;
        let parent_clock_id = ClockId::new(parent_clock).ok_or(IdentityError::ZeroClock)?;
        let mut challenge = [0_u8; 32];
        challenge.copy_from_slice(&bytes[32..64]);
        if challenge == [0; 32] {
            return Err(IdentityError::ZeroChallenge);
        }
        Ok(Self {
            runtime_id,
            generation_id,
            parent_clock_id,
            challenge,
        })
    }
}

/// Failure to obtain an admissible process identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityError {
    /// Operating-system entropy was unavailable.
    Entropy,
    /// Sampled generation identity was all zero.
    ZeroGeneration,
    /// Sampled clock identity was all zero.
    ZeroClock,
    /// Sampled challenge was all zero.
    ZeroChallenge,
}

impl fmt::Display for IdentityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "process identity creation failed: {self:?}")
    }
}

impl Error for IdentityError {}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed([u8; 64]);
    impl IdentitySource for Fixed {
        fn fill(&mut self, destination: &mut [u8]) -> Result<(), IdentityError> {
            destination.copy_from_slice(&self.0);
            Ok(())
        }
    }

    #[test]
    fn samples_distinct_nonzero_fields_without_pid_or_time_fallback() {
        let mut bytes = [9_u8; 64];
        bytes[0..16].copy_from_slice(&2_u128.to_be_bytes());
        bytes[16..32].copy_from_slice(&3_u128.to_be_bytes());
        let identity =
            FreshProcessIdentity::sample(RuntimeId::new(1).expect("runtime"), &mut Fixed(bytes))
                .expect("identity");
        assert_eq!(identity.generation_id.as_u128(), 2);
        assert_eq!(identity.parent_clock_id.get(), 3);
        assert_eq!(identity.challenge, [9; 32]);
    }

    #[test]
    fn all_zero_generation_fails_closed() {
        let error =
            FreshProcessIdentity::sample(RuntimeId::new(1).expect("runtime"), &mut Fixed([0; 64]))
                .expect_err("zero generation");
        assert_eq!(error, IdentityError::ZeroGeneration);
    }
}
