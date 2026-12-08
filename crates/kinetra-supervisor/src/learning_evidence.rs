//! Non-control original-wire evidence dispatch; no store writer, device or permission.
use super::{
    Binding, BufReader, ChildStdin, ChildStdout, Duration, Feedback, Instant, LearningSimCommand,
    Result, Value, call_raw,
};
impl Binding {
    pub(in crate::learning_sim) async fn read_evidence(
        &mut self,
        input: &mut ChildStdin,
        output: &mut BufReader<ChildStdout>,
        deadline: Instant,
        attempt: u16,
        phase: &str,
        selection: &kinetra_protocol::LearningEvidenceRequest,
    ) -> Result<Feedback> {
        if !self.can_read_evidence() {
            return Err("evidence not offered in original Context order".into());
        }
        let until = Instant::now()
            .checked_add(Duration::from_millis(100))
            .ok_or("evidence deadline overflow")?
            .min(deadline);
        let raw = call_raw(
            input,
            output,
            LearningSimCommand::Evidence {
                request: selection.clone(),
            },
            deadline,
        )
        .await?;
        self.retain("evidence", attempt, &raw).await?;
        let text = kinetra_openai::learning_context_evidence_result_feedback(
            &raw,
            self.latest_context
                .as_deref()
                .ok_or("original prepared Context missing")?,
            &self.original,
            selection,
        )?;
        let wire: Value = serde_json::from_str(&raw)?;
        let query = wire["query_ordinal"]
            .as_u64()
            .ok_or("original evidence query charge")?;
        if query <= self.prior_query
            || wire["status"]["model_calls"] != attempt
            || wire["status"]["phase"] != phase
        {
            return Err("evidence original charge/order/phase differs".into());
        }
        if wire["health"] == "Prepared" && Instant::now() >= until {
            return Err("evidence original prepared roundtrip expired".into());
        }
        self.prior_query = query;
        Ok(Feedback {
            text,
            status: wire["status"].clone(),
        })
    }
}
