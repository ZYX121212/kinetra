//! Exact reference variants and admission of an original charged source selection.
use super::{LearningOwner, OwnerError, Phase};
use kinetra_protocol::{FetchedLearningReference, LearningResearchRead, SelectedLearningReference};
use serde_json::{Value, json};

pub(super) enum Reference {
    Fetched(FetchedLearningReference),
    Selected(SelectedLearningReference),
}
impl Reference {
    pub(super) fn digest(&self) -> &str {
        match self {
            Self::Fetched(r) => &r.digest,
            Self::Selected(r) => r.digest(),
        }
    }
    pub(super) fn source_url(&self) -> &str {
        match self {
            Self::Fetched(r) => &r.source_url,
            Self::Selected(r) => r.source().source_url(),
        }
    }
    pub(super) fn content_bytes(&self) -> usize {
        match self {
            Self::Fetched(r) => r.content.len(),
            Self::Selected(r) => r.content().len(),
        }
    }
}
pub(super) struct Reservation {
    pub(super) request: LearningResearchRead,
    pub(super) ordinal: u16,
    pub(super) deadline: kinetra_core::Timestamp,
}
impl LearningOwner {
    pub(super) fn retain_selected_reference(
        &mut self,
        document: SelectedLearningReference,
        query_ordinal: u16,
    ) -> Result<Value, OwnerError> {
        self.retain_reference_choice(document, query_ordinal, None)
    }
    pub(super) fn retain_reviewed_reference(
        &mut self,
        document: SelectedLearningReference,
        review: kinetra_protocol::LearningReferenceReview,
        query_ordinal: u16,
    ) -> Result<Value, OwnerError> {
        super::build(
            "literal review quote and source binding",
            review.validate_for(&document),
        )?;
        self.retain_reference_choice(document, query_ordinal, Some(review))
    }
    fn retain_reference_choice(
        &mut self,
        document: SelectedLearningReference,
        query_ordinal: u16,
        review: Option<kinetra_protocol::LearningReferenceReview>,
    ) -> Result<Value, OwnerError> {
        let reservation = self
            .research_reservation
            .as_ref()
            .ok_or(OwnerError::Scope)?;
        if self.phase != Phase::Reference
            || reservation.request != *document.selection()
            || reservation.ordinal != query_ordinal
            || self.at.domain() != reservation.deadline.domain()
            || self.at.as_nanos() >= reservation.deadline.as_nanos()
        {
            return Err(OwnerError::Scope);
        }
        let complete_source = review.is_some() && document.covers_complete_source();
        let reference_type = if review.is_some() {
            "reviewed-research-excerpt-v1"
        } else {
            "selected-research-excerpt-v1"
        };
        let mut value = json!({"reference_type":reference_type,"document":document,
            "query_ordinal":query_ordinal,"original_query_deadline_nanos":reservation.deadline.as_nanos(),
            "reference_retained_at_nanos":self.at.as_nanos(),"execution_authority":false,"source_authenticated":false,
            "complete_source_in_worker":complete_source});
        if let Some(review) = &review {
            value["model_review"] = serde_json::to_value(review).map_err(|_| OwnerError::Scope)?;
            value["semantic_relevance_verified"] = json!(false);
        }
        self.archive.selected_reference(&value, self.at)?;
        let digest = document.digest().to_owned();
        let retained_at = self.at.as_nanos();
        let original_deadline = reservation.deadline.as_nanos();
        self.reference = Some(Reference::Selected(document));
        self.reference_at = Some(self.at);
        self.research_reservation = None;
        self.phase = Phase::Candidate;
        let mut result = json!({"reference_retained":true,"reference_type":reference_type,"reference_id":digest,"complete_source_in_worker":complete_source,"execution_authority":false,"query_ordinal":query_ordinal,"original_query_deadline_nanos":original_deadline,"reference_retained_at_nanos":retained_at});
        if let Some(review) = review {
            result["model_review"] = serde_json::to_value(review).map_err(|_| OwnerError::Scope)?;
            result["semantic_relevance_verified"] = json!(false);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_protocol::LearningResearchSource;
    use kinetra_runtime::TaskWorkKind;
    fn document() -> SelectedLearningReference {
        let source = LearningResearchSource::new(
            "dance",
            "https://api.github.com/repos/owner/repo/readme",
            42,
            8192,
            &"1".repeat(64),
        )
        .expect("source");
        let identity = serde_json::json!({"version":1,"query":"dance","source_url":source.source_url(),"fetched_at_unix_millis":42,"document_bytes":8192,"content_sha256":"1".repeat(64)});
        let handle = kinetra_protocol::learning_content_digest(&identity.to_string());
        let request =
            LearningResearchRead::new(&handle, 1, 0, &"2".repeat(64), 512, 512).expect("selection");
        SelectedLearningReference::new(request, source, "controlled untrusted turn and pause")
            .expect("reference")
    }
    fn owner() -> LearningOwner {
        let mut owner = LearningOwner::new().expect("owner");
        for _ in 0..2 {
            owner
                .budget
                .reserve(TaskWorkKind::ModelCall, owner.at)
                .expect("original model charge");
        }
        owner
    }
    #[test]
    fn selection_requires_original_exact_paid_query_and_never_executes() {
        let mut owner = owner();
        let document = document();
        assert!(
            owner
                .retain_selected_reference(document.clone(), 1)
                .is_err()
        );
        let query = owner
            .reserve_research_read(document.selection())
            .expect("paid query");
        assert!(
            owner
                .retain_selected_reference(document.clone(), 2)
                .is_err()
        );
        let retained = owner
            .retain_selected_reference(document.clone(), 1)
            .expect("original reservation");
        assert_eq!(retained["reference_id"], document.digest());
        assert_eq!(retained["execution_authority"], false);
        assert_eq!(owner.status()["phase"], "Candidate");
        assert_eq!(owner.status()["motions"], 0);
        assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 1);
        assert!(owner.retain_selected_reference(document, 1).is_err());
        let archived: Value = serde_json::from_slice(
            &std::fs::read(std::path::Path::new(&owner.archive.directory()).join("reference.json"))
                .expect("original reference"),
        )
        .expect("original JSON");
        assert_eq!(archived["query_ordinal"], query["query_ordinal"]);
        assert_eq!(archived["complete_source_in_worker"], false);
    }
    #[test]
    fn expired_or_substituted_selection_does_not_advance_phase_or_refund_query() {
        let mut owner = owner();
        let document = document();
        let query = owner
            .reserve_research_read(document.selection())
            .expect("paid query");
        let mut altered = serde_json::to_value(&document).expect("wire");
        altered["selection"]["pin_sha256"] = json!("3".repeat(64));
        let other_request: LearningResearchRead =
            serde_json::from_value(altered["selection"].clone()).expect("different pin");
        let altered = SelectedLearningReference::new(
            other_request,
            document.source().clone(),
            document.content(),
        )
        .expect("different record");
        assert!(owner.retain_selected_reference(altered, 1).is_err());
        owner.at = kinetra_core::Timestamp::from_nanos(
            owner.at.domain(),
            query["deadline_nanos"]
                .as_u64()
                .expect("original exclusive deadline"),
        );
        assert!(owner.retain_selected_reference(document, 1).is_err());
        assert_eq!(owner.status()["phase"], "Reference");
        assert_eq!(owner.status()["motions"], 0);
        assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 1);
    }
    #[test]
    fn owner_independently_checks_review_quote_and_preserves_original_charges() {
        let mut owner = owner();
        let document = document();
        owner
            .reserve_research_read(document.selection())
            .expect("first original query");
        let invalid = kinetra_protocol::LearningReferenceReview::new(
            document.selection().clone(),
            "invented text",
            "idea",
            "adaptation",
        )
        .expect("shape only");
        assert!(
            owner
                .retain_reviewed_reference(document.clone(), invalid, 1)
                .is_err()
        );
        assert_eq!(owner.status()["phase"], "Reference");
        assert_eq!(owner.status()["motions"], 0);
        assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 1);
        owner
            .budget
            .reserve(TaskWorkKind::ModelCall, owner.at)
            .expect("new original model attempt");
        owner
            .reserve_research_read(document.selection())
            .expect("second original query");
        let valid = kinetra_protocol::LearningReferenceReview::new(
            document.selection().clone(),
            "turn and pause",
            "turns and pauses",
            "bounded planar motion",
        )
        .expect("literal claim");
        let reply = owner
            .retain_reviewed_reference(document, valid, 2)
            .expect("review checked by owner");
        assert_eq!(reply["reference_type"], "reviewed-research-excerpt-v1");
        assert_eq!(reply["semantic_relevance_verified"], false);
        assert_eq!(reply["status"], serde_json::Value::Null);
        assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 2);
        assert_eq!(owner.status()["motions"], 0);
    }
}
