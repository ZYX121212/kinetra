//! Bounded caller-delivery rejection and a separately charged recovery opportunity.
use super::{Binding, Feedback, Progress, Result, Value};
use kinetra_openai::{
    learning_context_delivery_refusal_feedback, learning_context_result_feedback,
};
use std::time::Duration;
impl Binding {
    pub(super) fn finish_read(
        &mut self,
        raw: &str,
        attempt: u16,
        phase: &str,
        observed_roundtrip: impl FnOnce() -> Result<Duration>,
    ) -> Result<Feedback> {
        if !matches!(self.progress, Progress::Due | Progress::Retry) {
            return Err("learning Context not due in original tool order".into());
        }
        let mut text = learning_context_result_feedback(raw, &self.original)?;
        let wire: Value = serde_json::from_str(raw)?;
        let query = wire["query_ordinal"]
            .as_u64()
            .ok_or("original Context charge")?;
        if query <= self.prior_query
            || wire["status"]["model_calls"] != u64::from(attempt)
            || wire["status"]["phase"] != phase
        {
            return Err(
                "learning Context original order, model reservation or phase differs".into(),
            );
        }
        let elapsed = observed_roundtrip()?;
        self.progress = if wire["health"] == "Prepared" {
            if elapsed >= Duration::from_millis(100) {
                if !self.evidence {
                    return Err("learning Context original prepared roundtrip expired".into());
                }
                text = learning_context_delivery_refusal_feedback(raw, &self.original, elapsed)?;
                self.latest_context = None;
                if matches!(self.progress, Progress::Retry) {
                    Progress::Unavailable
                } else {
                    Progress::Retry
                }
            } else {
                if self.evidence {
                    self.latest_context = Some(raw.into());
                }
                Progress::Ready
            }
        } else if wire["health"] == "SourceUnavailable" || matches!(self.progress, Progress::Retry)
        {
            Progress::Unavailable
        } else {
            Progress::Retry
        };
        self.prior_query = query;
        Ok(Feedback {
            text,
            status: wire["status"].clone(),
        })
    }
}
#[cfg(test)]
#[path = "learning_context_delivery_tests.rs"]
mod tests;
