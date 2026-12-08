//! Non-control external-document query reservations; no document bytes or IO jobs here.
use super::{LearningOwner, OwnerError, Phase, build};
use kinetra_core::{MotionDevice, TaskBudgetContract};
use kinetra_protocol::LearningResearchRead;
use kinetra_runtime::TaskWorkKind;
use serde_json::{Value, json};
use std::time::Duration;
impl LearningOwner {
    pub(super) fn reserve_research_read(
        &mut self,
        request: &LearningResearchRead,
    ) -> Result<Value, OwnerError> {
        if request.source_attempt() >= self.budget.used(TaskWorkKind::ModelCall)
            || matches!(self.phase, Phase::Stopped | Phase::Completed)
            || !build("idle research query device", self.device.observe())?
                .velocity()
                .is_stationary()
        {
            return Err(OwnerError::Scope);
        }
        let work = build(
            "original research document query",
            self.budget.reserve(TaskWorkKind::StateQuery, self.at),
        )?;
        let task = self.budget.declaration().identity();
        let wait = build(
            "original research read remainder",
            task.deadline().checked_duration_since(self.at),
        )?
        .min(Duration::from_millis(100));
        let until = build(
            "nonrenewable research read deadline",
            self.at.checked_add(wait),
        )?;
        let cause = task
            .session()
            .as_u128()
            .checked_add(u128::from(work.ordinal()))
            .ok_or(OwnerError::Scope)?;
        let value = json!({"research_read_profile":"learning-research-query-reservation-v1","selection":request,
            "task_id":format!("{:032x}",task.id().as_u128()),"session_id":format!("{:032x}",task.session().as_u128()),"principal_id":format!("{:032x}",task.principal().as_u128()),
            "clock_id":format!("{:032x}",self.at.domain().id().get()),"clock_kind":"simulation","cause":format!("{cause:032x}"),"query_ordinal":work.ordinal(),
            "requested_at_nanos":work.reserved_at().as_nanos(),"deadline_nanos":until.as_nanos(),"status":self.status(),
            "reserved":"research_document_query","historical_only":true,"document_read":false,"execution_authority":false,"source_authenticated":false,"reference_activated":false,"observation_refreshed":false});
        self.archive.research_read_wire(work.ordinal(), &value)?;
        self.research_reservation = Some(super::reference::Reservation {
            request: request.clone(),
            ordinal: work.ordinal(),
            deadline: until,
        });
        Ok(value)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn external_read_reserves_original_query_without_source_or_motion_and_preserves_stop() {
        let mut owner = LearningOwner::new().expect("owner");
        for _ in 0..2 {
            owner
                .budget
                .reserve(TaskWorkKind::ModelCall, owner.at)
                .expect("original model charge");
        }
        let request = LearningResearchRead::new(&"1".repeat(64), 1, 0, &"2".repeat(64), 0, 512)
            .expect("request");
        owner.read_body().expect("first charged query");
        let value = owner.reserve_research_read(&request).expect("reservation");
        assert_eq!(value["query_ordinal"], 2);
        assert_eq!(value["status"]["queries"], 2);
        assert_eq!(value["status"]["motions"], 0);
        assert_eq!(value["document_read"], false);
        assert_eq!(value["reference_activated"], false);
        assert_eq!(value["execution_authority"], false);
        assert_eq!(
            value["deadline_nanos"].as_u64().expect("deadline")
                - value["requested_at_nanos"].as_u64().expect("time"),
            100_000_000
        );
        assert_eq!(
            value["selection"],
            serde_json::to_value(&request).expect("selection")
        );
        owner.phase = Phase::Stopped;
        assert!(owner.reserve_research_read(&request).is_err());
        assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 2);
    }
    #[test]
    fn external_read_never_refunds_or_extends_the_original_query_budget() {
        let mut owner = LearningOwner::new().expect("owner");
        for _ in 0..2 {
            owner
                .budget
                .reserve(TaskWorkKind::ModelCall, owner.at)
                .expect("original model charge");
        }
        let request = LearningResearchRead::new(&"2".repeat(64), 1, 0, &"3".repeat(64), 0, 512)
            .expect("request");
        for ordinal in 1..=48 {
            let value = owner
                .reserve_research_read(&request)
                .expect("original allowance");
            assert_eq!(value["query_ordinal"], ordinal);
        }
        assert!(owner.reserve_research_read(&request).is_err());
        assert_eq!(owner.budget.used(TaskWorkKind::StateQuery), 48);
        assert_eq!(owner.status()["motions"], 0);
    }
}
