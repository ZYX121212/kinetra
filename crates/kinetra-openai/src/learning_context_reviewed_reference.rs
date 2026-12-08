//! Closed historical reviewed-excerpt decoding, with no access or semantic authority.
use super::{LearningContextFeedbackError as E, decode, keys, number};
use kinetra_protocol::{LearningReferenceReview, SelectedLearningReference};
pub(crate) fn recorded_reviewed_reference(raw: &str) -> Result<SelectedLearningReference, E> {
    if raw.len() > crate::MAX_CONTEXT_BYTES {
        return Err(E::Capacity);
    }
    let value = decode(raw.as_bytes())?;
    keys(
        &value,
        &[
            "complete_source_in_worker",
            "document",
            "execution_authority",
            "model_review",
            "original_query_deadline_nanos",
            "query_ordinal",
            "reference_retained_at_nanos",
            "reference_type",
            "semantic_relevance_verified",
            "source_authenticated",
        ],
    )?;
    if value["reference_type"] != "reviewed-research-excerpt-v1"
        || [
            "execution_authority",
            "semantic_relevance_verified",
            "source_authenticated",
        ]
        .iter()
        .any(|k| value[k] != false)
        || number(&value["query_ordinal"])? == 0
        || number(&value["reference_retained_at_nanos"])?
            >= number(&value["original_query_deadline_nanos"])?
    {
        return Err(E::Binding);
    }
    let selected: SelectedLearningReference =
        serde_json::from_value(value["document"].clone()).map_err(|_| E::Shape)?;
    let review: LearningReferenceReview =
        serde_json::from_value(value["model_review"].clone()).map_err(|_| E::Shape)?;
    review.validate_for(&selected).map_err(|_| E::Binding)?;
    if value["complete_source_in_worker"] != selected.covers_complete_source() {
        return Err(E::Binding);
    }
    Ok(selected)
}
