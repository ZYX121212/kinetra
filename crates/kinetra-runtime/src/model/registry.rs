use std::{error::Error, fmt};

use kinetra_core::{ModelDescriptor, ModelId, ModelRevision};

/// Non-zero maximum number of registered model revisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelRegistryCapacity(usize);

impl ModelRegistryCapacity {
    /// Creates a non-zero fixed registry capacity.
    ///
    /// # Errors
    ///
    /// Returns [`ModelRegistryError::ZeroCapacity`] for zero.
    pub const fn new(value: usize) -> Result<Self, ModelRegistryError> {
        if value == 0 {
            Err(ModelRegistryError::ZeroCapacity)
        } else {
            Ok(Self(value))
        }
    }

    /// Returns the fixed entry limit.
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

/// Fixed-capacity registry of immutable model descriptors.
#[derive(Debug, Clone)]
pub struct ModelRegistry {
    capacity: ModelRegistryCapacity,
    entries: Vec<ModelDescriptor>,
}

impl ModelRegistry {
    /// Preallocates a model registry at its declared maximum size.
    #[must_use]
    pub fn new(capacity: ModelRegistryCapacity) -> Self {
        Self {
            capacity,
            entries: Vec::with_capacity(capacity.get()),
        }
    }

    /// Registers one unique model revision without replacing existing data.
    ///
    /// # Errors
    ///
    /// Returns a duplicate or capacity error without partial mutation.
    pub fn register(&mut self, descriptor: ModelDescriptor) -> Result<(), ModelRegistryError> {
        if self.entries.iter().any(|entry| {
            entry.model_id() == descriptor.model_id() && entry.revision() == descriptor.revision()
        }) {
            return Err(ModelRegistryError::Duplicate {
                model_id: descriptor.model_id(),
                revision: descriptor.revision(),
            });
        }
        if self.entries.len() == self.capacity.get() {
            return Err(ModelRegistryError::Full);
        }
        self.entries.push(descriptor);
        self.entries
            .sort_unstable_by_key(|entry| (entry.model_id(), entry.revision()));
        Ok(())
    }

    /// Finds one exact immutable model revision.
    #[must_use]
    pub fn get(&self, model_id: ModelId, revision: ModelRevision) -> Option<ModelDescriptor> {
        self.entries
            .iter()
            .copied()
            .find(|entry| entry.model_id() == model_id && entry.revision() == revision)
    }

    /// Returns the current number of registered revisions.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns whether no model revision is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Failure to create or mutate a bounded model registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRegistryError {
    /// Registry capacity must be non-zero.
    ZeroCapacity,
    /// The fixed registry capacity is exhausted.
    Full,
    /// The exact model revision is already registered.
    Duplicate {
        /// Duplicate model identity.
        model_id: ModelId,
        /// Duplicate immutable revision.
        revision: ModelRevision,
    },
}

impl fmt::Display for ModelRegistryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroCapacity => formatter.write_str("model registry capacity must be non-zero"),
            Self::Full => formatter.write_str("model registry capacity exhausted"),
            Self::Duplicate { model_id, revision } => write!(
                formatter,
                "model {model_id} revision {} is already registered",
                revision.get()
            ),
        }
    }
}

impl Error for ModelRegistryError {}
