//! Protobuf conversion for the bounded heterogeneous model-state boundary.
//!
//! This module serializes metadata and causal evidence only. Typed model
//! payloads remain adapter-owned and must use a separately reviewed schema or
//! an opaque bulk-data reference.

use std::{error::Error, fmt};

use kinetra_core::{
    ClockDomain, ClockId, ClockKind, ExecutionId, InferenceId, ModelBackendFailureCode, ModelId,
    ModelRevision, ModelStateTransportInput, ModelStateTransportInputError,
    ModelStateTransportLineage, ModelStateTransportLineageError, ModelStateTransportOutcome,
    ModelStateTransportReceipt, ModelStateTransportReceiptError, StateFieldId, StateFieldLineage,
    StateSourceId, StateVersion, Timestamp,
};

use crate::wire;

/// Converts one bounded model-state request to its reviewed Protobuf DTO.
#[must_use]
pub fn encode_model_state_transport_input(
    input: ModelStateTransportInput,
) -> wire::ModelStateTransportInput {
    let lineage = input.state();
    let fields = lineage
        .fields()
        .into_iter()
        .take(usize::from(lineage.field_count()))
        .flatten()
        .map(|field| wire::ModelStateFieldLineage {
            field_id: id(field.field_id().as_u128()),
            source_id: id(field.source().as_u128()),
            version: field.version().get(),
            observed_at: Some(timestamp(field.observed_at())),
            valid_until: Some(timestamp(field.valid_until())),
        })
        .collect();
    wire::ModelStateTransportInput {
        model_id: id(input.model_id().as_u128()),
        model_revision: input.model_revision().get(),
        inference_id: id(input.inference_id().as_u128()),
        execution_id: id(input.execution_id().as_u128()),
        requested_at: Some(timestamp(input.requested_at())),
        deadline: Some(timestamp(input.deadline())),
        state: Some(wire::ModelStateTransportLineage {
            at: Some(timestamp(lineage.at())),
            fields,
        }),
    }
}

/// Decodes and validates one bounded model-state request DTO.
///
/// # Errors
///
/// Returns [`ModelStateWireError`] when required fields, identifiers,
/// timestamps, lineage, or request timing fail validation.
pub fn decode_model_state_transport_input(
    value: wire::ModelStateTransportInput,
) -> Result<ModelStateTransportInput, ModelStateWireError> {
    let state = required(value.state, "state")?;
    let at_value = required(state.at, "state.at")?;
    let at = decode_timestamp(&at_value)?;
    if state.fields.len() > kinetra_core::MAX_MODEL_STATE_TRANSPORT_FIELDS {
        return Err(ModelStateWireError::Lineage(
            ModelStateTransportLineageError::TooManyFields {
                field_count: u8::try_from(state.fields.len()).unwrap_or(u8::MAX),
            },
        ));
    }
    let mut fields = [None; kinetra_core::MAX_MODEL_STATE_TRANSPORT_FIELDS];
    for (index, field) in state.fields.into_iter().enumerate() {
        fields[index] = Some(decode_field(field)?);
    }
    let field_count = u8::try_from(fields.iter().filter(|field| field.is_some()).count())
        .map_err(|_| ModelStateWireError::Invalid("lineage field count"))?;
    let lineage = ModelStateTransportLineage::new(at, field_count, fields)
        .map_err(ModelStateWireError::Lineage)?;
    let requested_at = required(value.requested_at, "requested_at")?;
    let deadline = required(value.deadline, "deadline")?;
    ModelStateTransportInput::new(
        ModelId::from_u128(parse_id(&value.model_id)?),
        ModelRevision::new(value.model_revision)
            .map_err(|_| ModelStateWireError::Invalid("model revision"))?,
        InferenceId::from_u128(parse_id(&value.inference_id)?),
        ExecutionId::from_u128(parse_id(&value.execution_id)?),
        decode_timestamp(&requested_at)?,
        decode_timestamp(&deadline)?,
        lineage,
    )
    .map_err(ModelStateWireError::Input)
}

/// Wraps one request in the concrete request body used by a frame.
#[must_use]
pub fn encode_model_state_inference_request(
    input: ModelStateTransportInput,
) -> wire::ModelStateInferenceRequest {
    wire::ModelStateInferenceRequest {
        input: Some(encode_model_state_transport_input(input)),
    }
}

/// Decodes a concrete model-state request body.
///
/// # Errors
///
/// Returns [`ModelStateWireError`] when the body is missing its request or
/// contains invalid model-state metadata.
pub fn decode_model_state_inference_request(
    value: wire::ModelStateInferenceRequest,
) -> Result<ModelStateTransportInput, ModelStateWireError> {
    decode_model_state_transport_input(required(value.input, "input")?)
}

/// Converts one model result receipt to its concrete result body.
#[must_use]
pub fn encode_model_state_inference_result(
    receipt: ModelStateTransportReceipt,
) -> wire::ModelStateInferenceResult {
    let outcome = match receipt.outcome() {
        ModelStateTransportOutcome::Completed { completed_at } => {
            wire::model_state_inference_result::Outcome::CompletedAt(timestamp(completed_at))
        }
        ModelStateTransportOutcome::BackendFailed { code, occurred_at } => {
            wire::model_state_inference_result::Outcome::BackendFailed(wire::ModelBackendFailure {
                code: encode_backend_failure_code(code),
                occurred_at: Some(timestamp(occurred_at)),
            })
        }
        ModelStateTransportOutcome::DeadlineMissed { occurred_at } => {
            wire::model_state_inference_result::Outcome::DeadlineMissedAt(timestamp(occurred_at))
        }
        ModelStateTransportOutcome::Unavailable { occurred_at } => {
            wire::model_state_inference_result::Outcome::UnavailableAt(timestamp(occurred_at))
        }
    };
    wire::ModelStateInferenceResult {
        input: Some(encode_model_state_transport_input(receipt.input())),
        outcome: Some(outcome),
    }
}

/// Decodes and validates one model result body, including its causal request.
///
/// # Errors
///
/// Returns [`ModelStateWireError`] when request metadata, outcome data, or
/// causal timing fails validation.
pub fn decode_model_state_inference_result(
    value: wire::ModelStateInferenceResult,
) -> Result<ModelStateTransportReceipt, ModelStateWireError> {
    let input = decode_model_state_transport_input(required(value.input, "input")?)?;
    let outcome = match required(value.outcome, "outcome")? {
        wire::model_state_inference_result::Outcome::CompletedAt(completed_at) => {
            ModelStateTransportOutcome::Completed {
                completed_at: decode_timestamp(&completed_at)?,
            }
        }
        wire::model_state_inference_result::Outcome::BackendFailed(failure) => {
            ModelStateTransportOutcome::BackendFailed {
                code: decode_backend_failure_code(failure.code)?,
                occurred_at: {
                    let occurred_at = required(failure.occurred_at, "occurred_at")?;
                    decode_timestamp(&occurred_at)?
                },
            }
        }
        wire::model_state_inference_result::Outcome::DeadlineMissedAt(at) => {
            ModelStateTransportOutcome::DeadlineMissed {
                occurred_at: decode_timestamp(&at)?,
            }
        }
        wire::model_state_inference_result::Outcome::UnavailableAt(at) => {
            ModelStateTransportOutcome::Unavailable {
                occurred_at: decode_timestamp(&at)?,
            }
        }
    };
    ModelStateTransportReceipt::terminal(input, outcome).map_err(ModelStateWireError::Receipt)
}

/// Conversion failure at the Protobuf model-state boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStateWireError {
    /// A required Protobuf field was absent.
    Missing(&'static str),
    /// An identifier, timestamp, enum, or scalar was malformed.
    Invalid(&'static str),
    /// Lineage metadata failed core validation.
    Lineage(ModelStateTransportLineageError),
    /// Request metadata failed core validation.
    Input(ModelStateTransportInputError),
    /// Result evidence failed core validation.
    Receipt(ModelStateTransportReceiptError),
}

impl fmt::Display for ModelStateWireError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(field) => write!(formatter, "missing model-state wire field: {field}"),
            Self::Invalid(field) => write!(formatter, "invalid model-state wire field: {field}"),
            Self::Lineage(error) => write!(formatter, "invalid model-state wire lineage: {error}"),
            Self::Input(error) => write!(formatter, "invalid model-state wire input: {error}"),
            Self::Receipt(error) => write!(formatter, "invalid model-state wire result: {error}"),
        }
    }
}

impl Error for ModelStateWireError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Lineage(error) => Some(error),
            Self::Input(error) => Some(error),
            Self::Receipt(error) => Some(error),
            Self::Missing(_) | Self::Invalid(_) => None,
        }
    }
}

fn id(value: u128) -> Vec<u8> {
    value.to_be_bytes().to_vec()
}

fn parse_id(bytes: &[u8]) -> Result<u128, ModelStateWireError> {
    let value = u128::from_be_bytes(
        bytes
            .try_into()
            .map_err(|_| ModelStateWireError::Invalid("identifier width"))?,
    );
    if value == 0 {
        Err(ModelStateWireError::Invalid("zero identifier"))
    } else {
        Ok(value)
    }
}

fn required<T>(value: Option<T>, field: &'static str) -> Result<T, ModelStateWireError> {
    value.ok_or(ModelStateWireError::Missing(field))
}

fn timestamp(value: Timestamp) -> wire::Timestamp {
    wire::Timestamp {
        kind: match value.domain().kind() {
            ClockKind::Monotonic => wire::ClockKind::Monotonic,
            ClockKind::Realtime => wire::ClockKind::Realtime,
            ClockKind::Simulation => wire::ClockKind::Simulation,
            ClockKind::External => wire::ClockKind::External,
        } as i32,
        clock_id: id(value.domain().id().get()),
        nanos: value.as_nanos(),
    }
}

fn decode_timestamp(value: &wire::Timestamp) -> Result<Timestamp, ModelStateWireError> {
    let kind = match wire::ClockKind::try_from(value.kind)
        .map_err(|_| ModelStateWireError::Invalid("clock kind"))?
    {
        wire::ClockKind::Monotonic => ClockKind::Monotonic,
        wire::ClockKind::Realtime => ClockKind::Realtime,
        wire::ClockKind::Simulation => ClockKind::Simulation,
        wire::ClockKind::External => ClockKind::External,
        wire::ClockKind::Unspecified => return Err(ModelStateWireError::Invalid("clock kind")),
    };
    let clock_id =
        ClockId::new(parse_id(&value.clock_id)?).ok_or(ModelStateWireError::Invalid("clock id"))?;
    Ok(Timestamp::from_nanos(
        ClockDomain::new(kind, clock_id),
        value.nanos,
    ))
}

fn decode_field(
    value: wire::ModelStateFieldLineage,
) -> Result<StateFieldLineage, ModelStateWireError> {
    Ok(StateFieldLineage::new(
        StateFieldId::from_u128(parse_id(&value.field_id)?),
        StateSourceId::from_u128(parse_id(&value.source_id)?),
        StateVersion::new(value.version),
        {
            let observed_at = required(value.observed_at, "observed_at")?;
            decode_timestamp(&observed_at)?
        },
        {
            let valid_until = required(value.valid_until, "valid_until")?;
            decode_timestamp(&valid_until)?
        },
    ))
}

pub(crate) fn encode_backend_failure_code(value: ModelBackendFailureCode) -> i32 {
    match value {
        ModelBackendFailureCode::ArtifactLoad => wire::ModelBackendFailureCode::ArtifactLoad as i32,
        ModelBackendFailureCode::ArtifactDigestMismatch => {
            wire::ModelBackendFailureCode::ArtifactDigestMismatch as i32
        }
        ModelBackendFailureCode::SchemaMismatch => {
            wire::ModelBackendFailureCode::SchemaMismatch as i32
        }
        ModelBackendFailureCode::KnownAnswerMismatch => {
            wire::ModelBackendFailureCode::KnownAnswerMismatch as i32
        }
        ModelBackendFailureCode::ExecutionTargetUnavailable => {
            wire::ModelBackendFailureCode::ExecutionTargetUnavailable as i32
        }
        ModelBackendFailureCode::Inference => wire::ModelBackendFailureCode::Inference as i32,
        ModelBackendFailureCode::InvalidOutput => {
            wire::ModelBackendFailureCode::InvalidOutput as i32
        }
        ModelBackendFailureCode::Cancellation => wire::ModelBackendFailureCode::Cancellation as i32,
    }
}

pub(crate) fn decode_backend_failure_code(
    value: i32,
) -> Result<ModelBackendFailureCode, ModelStateWireError> {
    match wire::ModelBackendFailureCode::try_from(value)
        .map_err(|_| ModelStateWireError::Invalid("backend failure code"))?
    {
        wire::ModelBackendFailureCode::ArtifactLoad => Ok(ModelBackendFailureCode::ArtifactLoad),
        wire::ModelBackendFailureCode::ArtifactDigestMismatch => {
            Ok(ModelBackendFailureCode::ArtifactDigestMismatch)
        }
        wire::ModelBackendFailureCode::SchemaMismatch => {
            Ok(ModelBackendFailureCode::SchemaMismatch)
        }
        wire::ModelBackendFailureCode::KnownAnswerMismatch => {
            Ok(ModelBackendFailureCode::KnownAnswerMismatch)
        }
        wire::ModelBackendFailureCode::ExecutionTargetUnavailable => {
            Ok(ModelBackendFailureCode::ExecutionTargetUnavailable)
        }
        wire::ModelBackendFailureCode::Inference => Ok(ModelBackendFailureCode::Inference),
        wire::ModelBackendFailureCode::InvalidOutput => Ok(ModelBackendFailureCode::InvalidOutput),
        wire::ModelBackendFailureCode::Cancellation => Ok(ModelBackendFailureCode::Cancellation),
        wire::ModelBackendFailureCode::Unspecified => {
            Err(ModelStateWireError::Invalid("backend failure code"))
        }
    }
}

#[cfg(test)]
mod tests {
    use kinetra_core::{
        ClockDomain, ExecutionId, InferenceId, ModelId, ModelRevision, ModelStateInput,
        StateFieldId, StateFieldLineage, StateSourceId, StateVersion, StateViewBinding,
        StateViewLineage,
    };
    use prost::Message;

    use super::*;

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(41).expect("test clock is non-zero"),
            nanos,
        )
    }

    fn input() -> ModelStateTransportInput {
        let binding = StateViewBinding::new(StateViewLineage::new(
            time(20),
            [StateFieldLineage::new(
                StateFieldId::from_u128(1),
                StateSourceId::from_u128(2),
                StateVersion::new(3),
                time(10),
                time(80),
            )],
        ))
        .expect("test binding is fresh");
        let input = ModelStateInput::new(
            ModelId::from_u128(4),
            ModelRevision::new(5).expect("test revision is non-zero"),
            InferenceId::from_u128(6),
            ExecutionId::from_u128(7),
            time(20),
            time(80),
            binding,
        )
        .expect("test model input is coherent");
        ModelStateTransportInput::from_input(input).expect("test input fits wire envelope")
    }

    #[test]
    fn request_round_trip_preserves_exact_lineage_and_identity() {
        let input = input();
        let wire = encode_model_state_inference_request(input);
        let bytes = wire.encode_to_vec();
        let decoded_wire = wire::ModelStateInferenceRequest::decode(bytes.as_slice())
            .expect("encoded request decodes");
        assert_eq!(
            decode_model_state_inference_request(decoded_wire).expect("request validates"),
            input
        );
    }

    #[test]
    fn result_round_trip_preserves_completed_and_failure_outcomes() {
        let input = input();
        let completed = ModelStateTransportReceipt::completed(input, time(30))
            .expect("completion is before deadline");
        let completed_wire = encode_model_state_inference_result(completed);
        let completed_decoded = decode_model_state_inference_result(
            wire::ModelStateInferenceResult::decode(completed_wire.encode_to_vec().as_slice())
                .expect("completed result decodes"),
        )
        .expect("completed result validates");
        assert_eq!(completed_decoded, completed);

        let failed = ModelStateTransportReceipt::terminal(
            input,
            ModelStateTransportOutcome::BackendFailed {
                code: ModelBackendFailureCode::InvalidOutput,
                occurred_at: time(31),
            },
        )
        .expect("failure time is causal");
        let failed_wire = encode_model_state_inference_result(failed);
        let failed_decoded = decode_model_state_inference_result(
            wire::ModelStateInferenceResult::decode(failed_wire.encode_to_vec().as_slice())
                .expect("failure result decodes"),
        )
        .expect("failure result validates");
        assert_eq!(failed_decoded, failed);
    }

    #[test]
    fn malformed_lineage_and_missing_outcome_fail_closed() {
        let mut request = encode_model_state_inference_request(input());
        let state = request
            .input
            .as_mut()
            .expect("request has input")
            .state
            .as_mut()
            .expect("input has state");
        let first = state.fields[0].clone();
        state.fields.push(first);
        assert!(matches!(
            decode_model_state_inference_request(request),
            Err(ModelStateWireError::Lineage(
                ModelStateTransportLineageError::DuplicateField(_)
            ))
        ));

        assert!(matches!(
            decode_model_state_inference_result(wire::ModelStateInferenceResult {
                input: Some(encode_model_state_transport_input(input())),
                outcome: None,
            }),
            Err(ModelStateWireError::Missing("outcome"))
        ));
    }
}
