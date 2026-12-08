//! Explicit non-control source selection; the owner rechecks its original query deadline.
use super::{Binding, Result, call_raw};
use kinetra_openai::{LearningResearchReadRefusal as Refusal, learning_research_document_refusal};
use kinetra_protocol::{LearningResearchRead, LearningSimCommand};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::{
    io::BufReader,
    process::{ChildStdin, ChildStdout},
};
enum Selection<'a> {
    Explicit(&'a LearningResearchRead),
    Reviewed(&'a kinetra_protocol::LearningReferenceReview),
}
impl Selection<'_> {
    fn request(&self) -> &LearningResearchRead {
        match self {
            Self::Explicit(r) => r,
            Self::Reviewed(r) => r.selection(),
        }
    }
}
impl Binding {
    pub(in super::super) async fn select_research_reference(
        &mut self,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
        attempt: u16,
        phase: &str,
        request: &LearningResearchRead,
    ) -> Result<Value> {
        self.submit_reference(
            input,
            output,
            deadline,
            attempt,
            phase,
            Selection::Explicit(request),
        )
        .await
    }
    pub(in super::super) async fn review_research_reference(
        &mut self,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
        attempt: u16,
        phase: &str,
        review: &kinetra_protocol::LearningReferenceReview,
    ) -> Result<Value> {
        self.submit_reference(
            input,
            output,
            deadline,
            attempt,
            phase,
            Selection::Reviewed(review),
        )
        .await
    }
    async fn submit_reference(
        &mut self,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
        attempt: u16,
        phase: &str,
        selection: Selection<'_>,
    ) -> Result<Value> {
        let request = selection.request();
        let model_review = match &selection {
            Selection::Reviewed(r) => Some((*r).clone()),
            Selection::Explicit(_) => None,
        };
        if self.review_required() != model_review.is_some() {
            return Err("reference review requires the explicit reviewed tool and profile".into());
        }
        if !self.selection_enabled() || !self.can_read_evidence() || phase != "Reference" {
            return Err("explicit selection mode/current Context/reference phase required".into());
        }
        let started = Instant::now();
        let raw = call_raw(
            input,
            output,
            LearningSimCommand::ResearchRead {
                request: request.clone(),
            },
            deadline,
        )
        .await?;
        learning_research_document_refusal(
            &raw,
            &self.original,
            request,
            Refusal::SourceUnavailable,
            Duration::ZERO,
        )?;
        let wire: Value = serde_json::from_str(&raw)?;
        if wire["status"]["model_calls"] != attempt || wire["status"]["phase"] != phase {
            return Err("selection original model/phase differs".into());
        }
        let ordinal = wire["query_ordinal"]
            .as_u64()
            .ok_or("selection query ordinal")?;
        if ordinal <= self.prior_query {
            return Err("replayed reference selection query".into());
        }
        self.prior_query = ordinal;
        self.retain("reference-query", attempt, &raw).await?;
        let document = self.reopen_selected(request).await?;
        if Instant::now() >= deadline {
            return Err("original session expired during reference selection".into());
        }
        let elapsed = started.elapsed();
        let document = if query_expired(&wire, elapsed)? {
            Err(Refusal::OriginalRoundtripExpired)
        } else {
            document
        };
        let document = match document {
            Ok(document) => document,
            Err(reason) => {
                let feedback = learning_research_document_refusal(
                    &raw,
                    &self.original,
                    request,
                    reason,
                    elapsed,
                )?;
                return Ok(
                    json!({"reference_selection_refused":true,"reference_retained":false,"execution_authority":false,"source_read_feedback":serde_json::from_str::<Value>(&feedback)?,"status":wire["status"]}),
                );
            }
        };
        if let Some(review) = &model_review
            && review.validate_for(&document).is_err()
        {
            return Ok(
                json!({"reference_review_rejected":true,"reason":"QuotedTextNotInSelectedSource","reference_retained":false,"execution_authority":false,"semantic_relevance_verified":false,"original_reservation_utf8":raw,"original_reservation_sha256":kinetra_protocol::learning_content_digest(&raw),"query_ordinal":ordinal,"status":wire["status"]}),
            );
        }
        let query_ordinal = u16::try_from(ordinal)?;
        let command = if let Some(review) = model_review {
            LearningSimCommand::ReviewedReference {
                document: document.clone(),
                review,
                query_ordinal,
            }
        } else {
            LearningSimCommand::SelectedReference {
                document: document.clone(),
                query_ordinal,
            }
        };
        let raw = call_raw(input, output, command, deadline).await?;
        self.retain("reference-retain", attempt, &raw).await?;
        let mut result: Value = serde_json::from_str(&raw)?;
        if result["reference_retained"] == true {
            if result["reference_id"] != document.digest() {
                return Err("selected reference identity differs".into());
            }
            result["selected_reference"] = serde_json::to_value(document)?;
            result["model_understanding_verified"] = json!(false);
        }
        Ok(result)
    }
    async fn reopen_selected(
        &self,
        request: &LearningResearchRead,
    ) -> Result<std::result::Result<kinetra_protocol::SelectedLearningReference, Refusal>> {
        let root = self.directory.clone();
        let selected = request.clone();
        let original = self.original.clone();
        let review = self.review_required();
        let document = tokio::task::spawn_blocking(move || {
            let (_, document) = (if review {
                super::research_document::read_review_archive
            } else {
                super::research_document::read_archive
            })(&root, &selected, &original)?;
            document
                .selected_learning_reference(&selected)
                .map_err(|_| Refusal::SourceChanged)
        })
        .await?;
        Ok(document)
    }
}

fn query_expired(wire: &Value, elapsed: Duration) -> Result<bool> {
    let remaining = wire["deadline_nanos"]
        .as_u64()
        .ok_or("selection deadline")?
        .checked_sub(
            wire["requested_at_nanos"]
                .as_u64()
                .ok_or("selection time")?,
        )
        .ok_or("invalid original selection interval")?;
    Ok(elapsed.as_nanos() >= u128::from(remaining))
}
