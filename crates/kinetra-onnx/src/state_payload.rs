use std::{error::Error, fmt};

use kinetra_core::{
    BulkDataKind, BulkDataShape, BulkDataTransportReference, ModelBackendFailure,
    ModelStatePayload, StateViewBinding, TimeError,
};

/// Maximum tensor byte length accepted by the ONNX adapter data-plane boundary.
pub const MAX_ONNX_TENSOR_BYTES: usize = 16 * 1024 * 1024;

/// Adapter-owned reader for immutable bulk tensor bytes.
///
/// Implementations may use shared memory, a local pool, or another reviewed
/// data-plane mechanism. The reader receives only an opaque generation-bound
/// reference and a caller-owned bounded destination; it never receives a
/// device or actuator handle. Payload construction proves freshness only at
/// the captured view time; the reader remains responsible for validating its
/// configured transport identity and validity at the actual read time.
pub trait OnnxTensorReader {
    /// Reads one complete tensor into `destination`.
    ///
    /// # Errors
    ///
    /// Returns a named model backend failure when the reference cannot be
    /// validated or its bytes cannot be exposed.
    fn read_into(
        &mut self,
        reference: BulkDataTransportReference,
        destination: &mut [u8],
    ) -> Result<usize, ModelBackendFailure>;
}

/// ONNX tensor element types supported by the bounded adapter envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OnnxTensorElementType {
    /// IEEE 754 single-precision floating-point values.
    Float32,
    /// IEEE 754 half-precision floating-point values.
    Float16,
    /// Unsigned eight-bit values.
    Uint8,
    /// Signed 64-bit integer values.
    Int64,
}

impl OnnxTensorElementType {
    /// Returns the encoded byte width of one tensor element.
    #[must_use]
    pub const fn byte_width(self) -> u64 {
        match self {
            Self::Float32 => 4,
            Self::Float16 => 2,
            Self::Uint8 => 1,
            Self::Int64 => 8,
        }
    }
}

/// A bounded ONNX input tensor bound to the exact state view that produced it.
///
/// The tensor bytes remain in the runtime's immutable bulk-data pool. This
/// value contains only the generation-bound reference and its reviewed shape
/// and element type, so it is safe to pass to a model worker without copying
/// bytes or exposing an actuator/device capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OnnxStateTensorPayload<const FIELDS: usize> {
    binding: StateViewBinding<FIELDS>,
    element_type: OnnxTensorElementType,
    reference: BulkDataTransportReference,
}

impl<const FIELDS: usize> OnnxStateTensorPayload<FIELDS> {
    /// Creates an ONNX tensor payload from a validated state binding and bulk reference.
    ///
    /// # Errors
    ///
    /// Returns [`OnnxStateTensorPayloadError`] when the reference is not a
    /// tensor, its shape or length does not exactly fit the element type, or
    /// the state binding has no fields, or the reference is unavailable or
    /// incomparable at the captured view time.
    pub fn new(
        binding: StateViewBinding<FIELDS>,
        reference: BulkDataTransportReference,
        element_type: OnnxTensorElementType,
    ) -> Result<Self, OnnxStateTensorPayloadError> {
        if FIELDS == 0 {
            return Err(OnnxStateTensorPayloadError::EmptyStateBinding);
        }
        let descriptor = reference.descriptor();
        if descriptor.kind() != BulkDataKind::Tensor {
            return Err(OnnxStateTensorPayloadError::WrongBulkKind {
                actual: descriptor.kind(),
            });
        }
        let element_count =
            element_count(descriptor.shape()).ok_or(OnnxStateTensorPayloadError::ShapeOverflow)?;
        let expected_bytes = element_count
            .checked_mul(element_type.byte_width())
            .ok_or(OnnxStateTensorPayloadError::ByteLengthOverflow)?;
        if descriptor.byte_length() != expected_bytes {
            return Err(OnnxStateTensorPayloadError::ByteLengthMismatch {
                expected: expected_bytes,
                actual: descriptor.byte_length(),
            });
        }
        descriptor
            .is_fresh_at(binding.at())
            .map_err(OnnxStateTensorPayloadError::InvalidReferenceTime)?
            .then_some(())
            .ok_or(OnnxStateTensorPayloadError::ReferenceExpired)?;
        Ok(Self {
            binding,
            element_type,
            reference,
        })
    }

    /// Returns the exact state binding used to produce this tensor.
    #[must_use]
    pub const fn state_binding(self) -> StateViewBinding<FIELDS> {
        self.binding
    }

    /// Returns the immutable bulk reference for the tensor bytes.
    #[must_use]
    pub const fn reference(self) -> BulkDataTransportReference {
        self.reference
    }

    /// Returns the tensor shape from the bulk descriptor.
    #[must_use]
    pub const fn shape(self) -> BulkDataShape {
        self.reference.descriptor().shape()
    }

    /// Returns the tensor element type.
    #[must_use]
    pub const fn element_type(self) -> OnnxTensorElementType {
        self.element_type
    }

    /// Reads the referenced tensor into a caller-owned bounded buffer.
    ///
    /// # Errors
    ///
    /// Returns [`OnnxStateTensorReadError`] when the destination is too small,
    /// the reader fails, or it reports a byte count different from the exact
    /// tensor descriptor length.
    pub fn read_into<R: OnnxTensorReader>(
        self,
        reader: &mut R,
        destination: &mut [u8],
    ) -> Result<(), OnnxStateTensorReadError> {
        let expected = usize::try_from(self.reference.descriptor().byte_length())
            .map_err(|_| OnnxStateTensorReadError::LengthOverflow)?;
        if expected > MAX_ONNX_TENSOR_BYTES {
            return Err(OnnxStateTensorReadError::LengthExceedsBound {
                expected,
                maximum: MAX_ONNX_TENSOR_BYTES,
            });
        }
        if destination.len() < expected {
            return Err(OnnxStateTensorReadError::DestinationTooSmall {
                expected,
                actual: destination.len(),
            });
        }
        let actual = reader
            .read_into(self.reference, &mut destination[..expected])
            .map_err(OnnxStateTensorReadError::Reader)?;
        if actual != expected {
            return Err(OnnxStateTensorReadError::ReportedLengthMismatch { expected, actual });
        }
        Ok(())
    }
}

impl<const FIELDS: usize> ModelStatePayload<FIELDS> for OnnxStateTensorPayload<FIELDS> {
    fn state_binding(&self) -> StateViewBinding<FIELDS> {
        self.binding
    }

    fn payload_valid_until(&self) -> Option<kinetra_core::Timestamp> {
        Some(self.reference.descriptor().valid_until())
    }
}

fn element_count(shape: BulkDataShape) -> Option<u64> {
    shape
        .dimensions()
        .into_iter()
        .take(usize::from(shape.rank()))
        .try_fold(1_u64, |count, dimension| {
            count.checked_mul(u64::from(dimension))
        })
}

/// Failure to construct a bounded ONNX state tensor payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnnxStateTensorPayloadError {
    /// The bulk descriptor cannot be compared with the captured view time.
    InvalidReferenceTime(TimeError),
    /// The bulk descriptor is expired at the captured view time.
    ReferenceExpired,
    /// The payload must be tied to at least one state field.
    EmptyStateBinding,
    /// The bulk reference is not a tensor payload.
    WrongBulkKind {
        /// Actual kind carried by the reference.
        actual: BulkDataKind,
    },
    /// Tensor dimensions overflow the bounded element-count calculation.
    ShapeOverflow,
    /// Tensor element count multiplied by element width overflowed.
    ByteLengthOverflow,
    /// Descriptor length does not match shape and element type.
    ByteLengthMismatch {
        /// Exact length required by the tensor schema.
        expected: u64,
        /// Length carried by the descriptor.
        actual: u64,
    },
}

impl fmt::Display for OnnxStateTensorPayloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidReferenceTime(error) => {
                write!(formatter, "invalid ONNX tensor reference time: {error}")
            }
            Self::ReferenceExpired => {
                formatter.write_str("ONNX tensor reference is expired at the state view time")
            }
            Self::EmptyStateBinding => formatter.write_str("ONNX tensor state binding is empty"),
            Self::WrongBulkKind { actual } => {
                write!(
                    formatter,
                    "ONNX tensor reference has wrong bulk kind: {actual:?}"
                )
            }
            Self::ShapeOverflow => formatter.write_str("ONNX tensor shape overflows element count"),
            Self::ByteLengthOverflow => {
                formatter.write_str("ONNX tensor byte length calculation overflowed")
            }
            Self::ByteLengthMismatch { expected, actual } => write!(
                formatter,
                "ONNX tensor byte length mismatch: expected {expected}, got {actual}"
            ),
        }
    }
}

impl Error for OnnxStateTensorPayloadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidReferenceTime(error) => Some(error),
            _ => None,
        }
    }
}

/// Failure to expose one ONNX tensor from the adapter's data plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnnxStateTensorReadError {
    /// The descriptor length could not fit the platform buffer index type.
    LengthOverflow,
    /// The tensor exceeds the compiled adapter data-plane bound.
    LengthExceedsBound {
        /// Descriptor length received from the publisher.
        expected: usize,
        /// Maximum accepted tensor length.
        maximum: usize,
    },
    /// The destination did not provide the complete descriptor length.
    DestinationTooSmall {
        /// Exact descriptor length required.
        expected: usize,
        /// Destination length supplied by the caller.
        actual: usize,
    },
    /// The adapter's reader rejected mapping or validation.
    Reader(ModelBackendFailure),
    /// The reader returned fewer or more bytes than promised.
    ReportedLengthMismatch {
        /// Exact descriptor length required.
        expected: usize,
        /// Bytes reported by the reader.
        actual: usize,
    },
}

impl fmt::Display for OnnxStateTensorReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LengthOverflow => formatter.write_str("ONNX tensor length overflows usize"),
            Self::LengthExceedsBound { expected, maximum } => write!(
                formatter,
                "ONNX tensor length {expected} exceeds bound {maximum}"
            ),
            Self::DestinationTooSmall { expected, actual } => write!(
                formatter,
                "ONNX tensor destination is too small: expected {expected}, got {actual}"
            ),
            Self::Reader(error) => write!(formatter, "ONNX tensor reader failed: {error}"),
            Self::ReportedLengthMismatch { expected, actual } => write!(
                formatter,
                "ONNX tensor reader length mismatch: expected {expected}, got {actual}"
            ),
        }
    }
}

impl Error for OnnxStateTensorReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Reader(error) => Some(error),
            Self::LengthOverflow
            | Self::LengthExceedsBound { .. }
            | Self::DestinationTooSmall { .. }
            | Self::ReportedLengthMismatch { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{
        BoundModelStateInput, BulkDataDescriptor, BulkDataDigest, BulkDataHandle,
        BulkDataNamespace, BulkDataPoolGeneration, BulkDataSchemaRevision, ClockDomain,
        ExecutionId, FrameId, InferenceId, ModelId, ModelRevision, ModelStateInput,
        RuntimeGenerationId, StateFieldId, StateFieldLineage, StateSourceId, StateVersion,
        StateViewLineage, Timestamp,
    };

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(31).expect("clock is non-zero"),
            nanos,
        )
    }

    fn binding() -> StateViewBinding<1> {
        StateViewBinding::new(StateViewLineage::new(
            time(10),
            [StateFieldLineage::new(
                StateFieldId::from_u128(1),
                StateSourceId::from_u128(2),
                StateVersion::new(1),
                time(0),
                time(40),
            )],
        ))
        .expect("state binding is valid")
    }

    fn reference(kind: BulkDataKind, byte_length: u64) -> BulkDataTransportReference {
        let descriptor = BulkDataDescriptor::new(
            BulkDataHandle::new(1, 1).expect("handle is valid"),
            kind,
            BulkDataSchemaRevision::new(1).expect("schema is non-zero"),
            byte_length,
            BulkDataShape::new(1, [2, 0, 0, 0]).expect("shape is valid"),
            StateSourceId::from_u128(2),
            time(10),
            time(30),
            StateVersion::new(1),
            BulkDataDigest::from_bytes([7; 32]),
            Some(FrameId::from_u128(3)),
        )
        .expect("descriptor is valid");
        BulkDataTransportReference::new(
            BulkDataNamespace::new(4).expect("namespace is non-zero"),
            RuntimeGenerationId::new(5).expect("runtime generation is non-zero"),
            BulkDataPoolGeneration::new(6).expect("pool generation is non-zero"),
            descriptor,
        )
    }

    #[test]
    fn payload_rejects_expired_future_and_foreign_clock_reference() {
        let original = reference(BulkDataKind::Tensor, 8);
        let template = original.descriptor();
        let foreign = kinetra_core::ClockDomain::monotonic(32).expect("non-zero clock");
        for (observed_at, valid_until) in [
            (time(0), time(10)),
            (time(11), time(30)),
            (
                kinetra_core::Timestamp::from_nanos(foreign, 0),
                kinetra_core::Timestamp::from_nanos(foreign, 30),
            ),
        ] {
            let descriptor = BulkDataDescriptor::new(
                template.handle(),
                template.kind(),
                template.schema_revision(),
                template.byte_length(),
                template.shape(),
                template.source(),
                observed_at,
                valid_until,
                template.state_version(),
                template.digest(),
                template.frame_id(),
            )
            .expect("internally coherent descriptor");
            let candidate = BulkDataTransportReference::new(
                original.namespace(),
                original.runtime_generation(),
                original.pool_generation(),
                descriptor,
            );
            let error =
                OnnxStateTensorPayload::new(binding(), candidate, OnnxTensorElementType::Float32)
                    .expect_err("bulk evidence is unavailable at the bound view time");
            if observed_at == time(0) {
                assert_eq!(error, OnnxStateTensorPayloadError::ReferenceExpired);
            } else {
                assert!(matches!(
                    error,
                    OnnxStateTensorPayloadError::InvalidReferenceTime(_)
                ));
                assert!(std::error::Error::source(&error).is_some());
            }
        }
    }

    #[test]
    fn payload_binds_tensor_shape_and_state_lineage() {
        let payload = OnnxStateTensorPayload::new(
            binding(),
            reference(BulkDataKind::Tensor, 8),
            OnnxTensorElementType::Float32,
        )
        .expect("tensor payload is coherent");
        assert_eq!(payload.state_binding(), binding());
        assert_eq!(payload.shape().dimensions(), [2, 0, 0, 0]);
        assert_eq!(payload.element_type(), OnnxTensorElementType::Float32);
        assert_eq!(OnnxTensorElementType::Float32.byte_width(), 4);
        assert_eq!(OnnxTensorElementType::Float16.byte_width(), 2);
        assert_eq!(OnnxTensorElementType::Uint8.byte_width(), 1);
        assert_eq!(OnnxTensorElementType::Int64.byte_width(), 8);
    }

    #[test]
    fn payload_rejects_wrong_kind_and_length() {
        assert!(matches!(
            OnnxStateTensorPayload::new(
                binding(),
                reference(BulkDataKind::Image, 8),
                OnnxTensorElementType::Float32,
            ),
            Err(OnnxStateTensorPayloadError::WrongBulkKind { .. })
        ));
        assert!(matches!(
            OnnxStateTensorPayload::new(
                binding(),
                reference(BulkDataKind::Tensor, 4),
                OnnxTensorElementType::Float32,
            ),
            Err(OnnxStateTensorPayloadError::ByteLengthMismatch { .. })
        ));
    }

    struct Reader {
        bytes: [u8; 8],
        reported: usize,
    }

    impl OnnxTensorReader for Reader {
        fn read_into(
            &mut self,
            _reference: BulkDataTransportReference,
            destination: &mut [u8],
        ) -> Result<usize, ModelBackendFailure> {
            destination.copy_from_slice(&self.bytes);
            Ok(self.reported)
        }
    }

    #[test]
    fn payload_reader_requires_exact_bounded_data_plane_length() {
        let payload = OnnxStateTensorPayload::new(
            binding(),
            reference(BulkDataKind::Tensor, 8),
            OnnxTensorElementType::Float32,
        )
        .expect("tensor payload is coherent");
        let mut reader = Reader {
            bytes: [3; 8],
            reported: 8,
        };
        let mut destination = [0_u8; 8];
        payload
            .read_into(&mut reader, &mut destination)
            .expect("reader returns the complete tensor");
        assert_eq!(destination, [3; 8]);

        let mut short = Reader {
            bytes: [3; 8],
            reported: 7,
        };
        assert!(matches!(
            payload.read_into(&mut short, &mut destination),
            Err(OnnxStateTensorReadError::ReportedLengthMismatch {
                expected: 8,
                actual: 7
            })
        ));
        assert!(matches!(
            payload.read_into(&mut reader, &mut [0_u8; 7]),
            Err(OnnxStateTensorReadError::DestinationTooSmall {
                expected: 8,
                actual: 7
            })
        ));
    }

    #[test]
    fn payload_binds_to_the_exact_model_state_input() {
        let input = ModelStateInput::new(
            ModelId::from_u128(8),
            ModelRevision::new(1).expect("model revision is non-zero"),
            InferenceId::from_u128(9),
            ExecutionId::from_u128(10),
            time(10),
            time(30),
            binding(),
        )
        .expect("model input is coherent");
        let payload = OnnxStateTensorPayload::new(
            binding(),
            reference(BulkDataKind::Tensor, 8),
            OnnxTensorElementType::Float32,
        )
        .expect("tensor payload is coherent");
        let bound = BoundModelStateInput::new(input, payload)
            .expect("payload lineage matches the model input");
        assert_eq!(bound.input(), input);
        assert_eq!(bound.payload().reference(), payload.reference());
    }
}
