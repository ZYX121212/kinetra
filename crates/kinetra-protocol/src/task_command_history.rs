//! Finite source-history validation, never producer authentication or task resumption.
use crate::{
    MAX_TASK_COMMAND_INPUTS, MAX_TASK_COMMAND_RECORDS, TaskCommandEvent, TaskCommandRecord,
    TaskCommandScope,
};
use kinetra_core::Timestamp;
use std::{error::Error, fmt};

/// Independently expected extent of the observed command prefix.
/// Counts must come from the original producer/caller, not discovery of files.
/// They do not certify that unread ingress or later producer records do not exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskCommandExtent {
    records: u16,
    inputs: u16,
}
impl TaskCommandExtent {
    /// Validates a finite nonempty prefix, including its declared input extent.
    /// # Errors
    /// Rejects zero, overflow or more inputs than source records.
    pub fn new(records: u16, inputs: u16) -> Result<Self, TaskCommandHistoryError> {
        if records == 0
            || records > MAX_TASK_COMMAND_RECORDS
            || inputs == 0
            || inputs > MAX_TASK_COMMAND_INPUTS
            || inputs > records
        {
            return Err(TaskCommandHistoryError::Extent);
        }
        Ok(Self { records, inputs })
    }
    /// Returns the independently declared producer record count.
    #[must_use]
    pub const fn record_count(self) -> u16 {
        self.records
    }
    /// Returns the independently declared observed input count.
    #[must_use]
    pub const fn input_count(self) -> u16 {
        self.inputs
    }
}

/// Source-consistent prefix facts, not an outcome, ACK or completeness certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskCommandHistory {
    extent: TaskCommandExtent,
    rejected: u16,
    controls: u16,
    completed: u16,
    failed: u16,
    undisposed: u16,
    pending_writes: u16,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum WriteStage {
    None,
    Response,
    Prepared,
    Completed,
    Failed,
}
struct Input<'a> {
    received: Timestamp,
    complete: bool,
    rejected: bool,
    control: bool,
    response: Option<&'a str>,
    original: Option<u16>,
    stage: WriteStage,
}
impl TaskCommandHistory {
    /// Checks every original record in order against independent identity and counts.
    ///
    /// Uses a fixed 64-input table. Deferred inputs may precede the original response;
    /// the response lifecycle for each input remains ordered. A duplicate must retain
    /// the full response bytes of an earlier locally completed original output.
    /// Input bytes remain distinct observations: equivalent commands can have different
    /// whitespace. Semantic call identity requires the original application binding;
    /// this reader does not parse commands or grant execution permission.
    /// Open inputs/writes remain visible; a valid prefix need not be terminal.
    /// # Errors
    /// Rejects loss, reordering, scope/time changes, invalid stages or substituted duplicates.
    pub fn verify<'a>(
        records: impl IntoIterator<Item = &'a TaskCommandRecord>,
        scope: TaskCommandScope,
        extent: TaskCommandExtent,
    ) -> Result<Self, TaskCommandHistoryError> {
        let mut inputs: [Option<Input<'a>>; MAX_TASK_COMMAND_INPUTS as usize] =
            std::array::from_fn(|_| None);
        let mut sequence = 0;
        let mut observed = 0;
        let mut recorded = None;
        let mut received = None;
        for record in records {
            // At most extent+1 items are inspected, even for an infinite iterator.
            if sequence >= extent.records || record.sequence() != sequence {
                return Err(TaskCommandHistoryError::Sequence);
            }
            if record.scope() != scope || record.input_index() >= extent.inputs {
                return Err(TaskCommandHistoryError::Scope);
            }
            if recorded.is_some_and(|at| record.recorded_at().as_nanos() < at) {
                return Err(TaskCommandHistoryError::Time);
            }
            recorded = Some(record.recorded_at().as_nanos());
            let index = usize::from(record.input_index());
            match record.event() {
                TaskCommandEvent::Input { complete, .. } => {
                    if record.input_index() != observed || inputs[index].is_some() {
                        return Err(TaskCommandHistoryError::Input);
                    }
                    if received.is_some_and(|at| record.received_at().as_nanos() < at) {
                        return Err(TaskCommandHistoryError::Time);
                    }
                    received = Some(record.received_at().as_nanos());
                    inputs[index] = Some(Input {
                        received: record.received_at(),
                        complete: *complete,
                        rejected: false,
                        control: false,
                        response: None,
                        original: None,
                        stage: WriteStage::None,
                    });
                    observed += 1;
                }
                event => {
                    let input = inputs[index]
                        .as_ref()
                        .ok_or(TaskCommandHistoryError::Input)?;
                    if input.received != record.received_at() {
                        return Err(TaskCommandHistoryError::Time);
                    }
                    if let TaskCommandEvent::Response {
                        bytes,
                        original_input: Some(original),
                    } = event
                    {
                        let original = inputs
                            .get(usize::from(*original))
                            .and_then(Option::as_ref)
                            .ok_or(TaskCommandHistoryError::Duplicate)?;
                        if !input.complete
                            || !original.complete
                            || original.original.is_some()
                            || original.stage != WriteStage::Completed
                            || original.response != Some(bytes.as_str())
                        {
                            return Err(TaskCommandHistoryError::Duplicate);
                        }
                    }
                    let input = inputs[index]
                        .as_mut()
                        .ok_or(TaskCommandHistoryError::Input)?;
                    apply(input, event)?;
                }
            }
            sequence += 1;
        }
        if sequence != extent.records || observed != extent.inputs {
            return Err(TaskCommandHistoryError::Extent);
        }
        let mut result = Self {
            extent,
            rejected: 0,
            controls: 0,
            completed: 0,
            failed: 0,
            undisposed: 0,
            pending_writes: 0,
        };
        for input in inputs.into_iter().flatten() {
            result.rejected += u16::from(input.rejected);
            result.controls += u16::from(input.control);
            match input.stage {
                WriteStage::Completed => result.completed += 1,
                WriteStage::Failed => result.failed += 1,
                WriteStage::Response | WriteStage::Prepared => result.pending_writes += 1,
                WriteStage::None if !input.rejected && !input.control => result.undisposed += 1,
                WriteStage::None => {}
            }
        }
        Ok(result)
    }
    /// Returns the original independently expected prefix extent.
    #[must_use]
    pub const fn extent(self) -> TaskCommandExtent {
        self.extent
    }
    /// Counts inputs carrying a refusal, including refusals with an observable response.
    #[must_use]
    pub const fn rejected_inputs(self) -> u16 {
        self.rejected
    }
    /// Counts accepted control observations, without claiming physical settlement.
    #[must_use]
    pub const fn accepted_controls(self) -> u16 {
        self.controls
    }
    /// Counts local stdout write/flush completion, never remote delivery.
    #[must_use]
    pub const fn completed_local_writes(self) -> u16 {
        self.completed
    }
    /// Counts actual observed local write failures.
    #[must_use]
    pub const fn failed_local_writes(self) -> u16 {
        self.failed
    }
    /// Counts inputs without a refusal, accepted control or response in this prefix.
    #[must_use]
    pub const fn undisposed_inputs(self) -> u16 {
        self.undisposed
    }
    /// Counts responses without an observed local completion/failure in this prefix.
    #[must_use]
    pub const fn pending_local_writes(self) -> u16 {
        self.pending_writes
    }
}
fn apply<'a>(
    input: &mut Input<'a>,
    event: &'a TaskCommandEvent,
) -> Result<(), TaskCommandHistoryError> {
    match event {
        TaskCommandEvent::Rejected(_)
            if !input.rejected && !input.control && input.stage == WriteStage::None =>
        {
            input.rejected = true;
        }
        TaskCommandEvent::ControlAccepted(_)
            if !input.rejected && !input.control && input.stage == WriteStage::None =>
        {
            input.control = true;
        }
        TaskCommandEvent::Response {
            bytes,
            original_input,
        } if !input.control
            && input.stage == WriteStage::None
            && (input.complete || input.rejected) =>
        {
            input.response = Some(bytes);
            input.original = *original_input;
            input.stage = WriteStage::Response;
        }
        TaskCommandEvent::LocalWritePrepared if input.stage == WriteStage::Response => {
            input.stage = WriteStage::Prepared;
        }
        TaskCommandEvent::LocalWriteCompleted if input.stage == WriteStage::Prepared => {
            input.stage = WriteStage::Completed;
        }
        TaskCommandEvent::LocalWriteFailed if input.stage == WriteStage::Prepared => {
            input.stage = WriteStage::Failed;
        }
        _ => return Err(TaskCommandHistoryError::Stage),
    }
    Ok(())
}
/// Original prefix validation failure; never grants permission or constructs an outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskCommandHistoryError {
    /// Expected count or finite capacity differs from the original observed source.
    Extent,
    /// Missing, reordered, duplicated or extra producer sequence.
    Sequence,
    /// Task, session, clock or input extent differs.
    Scope,
    /// Producer/receive time regressed or an input's original timestamp changed.
    Time,
    /// Input omitted, repeated or introduced out of original ingress order.
    Input,
    /// Response lifecycle is reordered, repeated or incompatible with disposition.
    Stage,
    /// Duplicate differs from the earlier complete input and local output.
    Duplicate,
}
impl fmt::Display for TaskCommandHistoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task command history rejected: {self:?}")
    }
}
impl Error for TaskCommandHistoryError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TaskCommandReason;
    use kinetra_core::{ClockDomain, ClockId, ClockKind, SessionId, TaskId};
    fn scope() -> TaskCommandScope {
        TaskCommandScope::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            ClockId::new(3).expect("clock"),
        )
        .expect("scope")
    }
    fn time(n: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::new(ClockKind::Monotonic, scope().clock_id()),
            n,
        )
    }
    fn record(sequence: u16, input: u16, event: TaskCommandEvent) -> TaskCommandRecord {
        TaskCommandRecord::new(
            scope(),
            sequence,
            input,
            time(10 + u64::from(input)),
            time(20 + u64::from(sequence)),
            event,
        )
        .expect("source record")
    }
    fn fixture() -> Vec<TaskCommandRecord> {
        use TaskCommandEvent::{Input, LocalWriteCompleted, LocalWritePrepared, Response};
        vec![
            record(
                0,
                0,
                Input {
                    bytes: b"same\n".to_vec(),
                    complete: true,
                },
            ),
            record(
                1,
                1,
                Input {
                    bytes: b"same\n".to_vec(),
                    complete: true,
                },
            ),
            record(
                2,
                0,
                Response {
                    bytes: "original".into(),
                    original_input: None,
                },
            ),
            record(3, 0, LocalWritePrepared),
            record(4, 0, LocalWriteCompleted),
            record(
                5,
                1,
                Response {
                    bytes: "original".into(),
                    original_input: Some(0),
                },
            ),
            record(6, 1, LocalWritePrepared),
            record(7, 1, LocalWriteCompleted),
        ]
    }
    fn verify(
        records: &[TaskCommandRecord],
    ) -> Result<TaskCommandHistory, TaskCommandHistoryError> {
        TaskCommandHistory::verify(
            records,
            scope(),
            TaskCommandExtent::new(8, 2).expect("extent"),
        )
    }
    #[test]
    fn command_history_preserves_deferred_input_and_duplicate_output_without_remote_delivery() {
        let records = fixture();
        let summary = verify(&records).expect("consistent source");
        assert_eq!(summary.completed_local_writes(), 2);
        assert_eq!(summary.failed_local_writes(), 0);
        assert_eq!(summary.pending_local_writes(), 0);
        assert_eq!(summary.undisposed_inputs(), 0);
        assert_eq!(summary.extent().record_count(), 8);
        assert_eq!(summary.extent().input_count(), 2);
        let partial = TaskCommandHistory::verify(
            &records[..4],
            scope(),
            TaskCommandExtent::new(4, 2).expect("partial extent"),
        )
        .expect("honest prefix");
        assert_eq!(partial.pending_local_writes(), 1);
        assert_eq!(partial.undisposed_inputs(), 1);
    }
    #[test]
    fn command_history_rejects_source_loss_reordering_scope_and_changed_reception() {
        let mut records = fixture();
        records.remove(3);
        assert_eq!(verify(&records), Err(TaskCommandHistoryError::Sequence));
        let mut records = fixture();
        records.swap(3, 4);
        assert_eq!(verify(&records), Err(TaskCommandHistoryError::Sequence));
        let mut records = fixture();
        records[2] = TaskCommandRecord::new(
            scope(),
            2,
            0,
            time(12),
            time(22),
            records[2].event().clone(),
        )
        .expect("individual record remains valid");
        assert_eq!(verify(&records), Err(TaskCommandHistoryError::Time));
        let foreign = TaskCommandScope::new(
            TaskId::from_u128(9),
            scope().session_id(),
            scope().clock_id(),
        )
        .expect("other scope");
        assert_eq!(
            TaskCommandHistory::verify(
                &fixture(),
                foreign,
                TaskCommandExtent::new(8, 2).expect("extent")
            ),
            Err(TaskCommandHistoryError::Scope)
        );
        assert_eq!(
            verify(&fixture()[..7]),
            Err(TaskCommandHistoryError::Extent)
        );
        let records = fixture();
        assert_eq!(
            TaskCommandHistory::verify(
                records.iter().cycle(),
                scope(),
                TaskCommandExtent::new(8, 2).expect("extent")
            ),
            Err(TaskCommandHistoryError::Sequence)
        );
    }
    #[test]
    fn command_history_rejects_substituted_duplicate_and_impossible_output_stages() {
        for bytes in ["substituted", "original "] {
            let mut records = fixture();
            records[5] = record(
                5,
                1,
                TaskCommandEvent::Response {
                    bytes: bytes.into(),
                    original_input: Some(0),
                },
            );
            assert_eq!(verify(&records), Err(TaskCommandHistoryError::Duplicate));
        }
        let mut records = fixture();
        records[1] = record(
            1,
            1,
            TaskCommandEvent::Input {
                bytes: b"same\n".to_vec(),
                complete: false,
            },
        );
        assert_eq!(verify(&records), Err(TaskCommandHistoryError::Duplicate));
        let mut records = fixture();
        records[4] = record(4, 0, TaskCommandEvent::LocalWriteFailed);
        assert_eq!(verify(&records), Err(TaskCommandHistoryError::Duplicate));
        for event in [
            TaskCommandEvent::LocalWriteCompleted,
            TaskCommandEvent::LocalWriteFailed,
            TaskCommandEvent::Rejected(TaskCommandReason::Scope),
        ] {
            let mut records = fixture();
            records[3] = record(3, 0, event);
            assert_eq!(verify(&records), Err(TaskCommandHistoryError::Stage));
        }
    }
    #[test]
    fn command_history_retains_rejection_control_write_failure_and_fixed_extent() {
        use TaskCommandEvent::{
            ControlAccepted, Input, LocalWriteFailed, LocalWritePrepared, Rejected, Response,
        };
        let records = vec![
            record(
                0,
                0,
                Input {
                    bytes: b"half".to_vec(),
                    complete: false,
                },
            ),
            record(1, 0, Rejected(TaskCommandReason::IncompleteInput)),
            record(
                2,
                1,
                Input {
                    bytes: b"stop\n".to_vec(),
                    complete: true,
                },
            ),
            record(3, 1, ControlAccepted(TaskCommandReason::CallerStop)),
            record(
                4,
                2,
                Input {
                    bytes: b"state\n".to_vec(),
                    complete: true,
                },
            ),
            record(
                5,
                2,
                Response {
                    bytes: "original".into(),
                    original_input: None,
                },
            ),
            record(6, 2, LocalWritePrepared),
            record(7, 2, LocalWriteFailed),
        ];
        let summary = TaskCommandHistory::verify(
            &records,
            scope(),
            TaskCommandExtent::new(8, 3).expect("extent"),
        )
        .expect("failure prefix");
        assert_eq!(summary.rejected_inputs(), 1);
        assert_eq!(summary.accepted_controls(), 1);
        assert_eq!(summary.failed_local_writes(), 1);
        assert_eq!(summary.completed_local_writes(), 0);
        for (records, inputs) in [(0, 0), (385, 1), (8, 65), (1, 2)] {
            assert_eq!(
                TaskCommandExtent::new(records, inputs),
                Err(TaskCommandHistoryError::Extent)
            );
        }
    }
    #[test]
    fn command_history_requires_first_original_duplicate_source_and_retains_full_input_capacity() {
        let mut records = fixture();
        records.push(record(
            8,
            2,
            TaskCommandEvent::Input {
                bytes: b"same\n".to_vec(),
                complete: true,
            },
        ));
        records.push(record(
            9,
            2,
            TaskCommandEvent::Response {
                bytes: "original".into(),
                original_input: Some(1),
            },
        ));
        assert_eq!(
            TaskCommandHistory::verify(
                &records,
                scope(),
                TaskCommandExtent::new(10, 3).expect("extent")
            ),
            Err(TaskCommandHistoryError::Duplicate)
        );
        let mut records = fixture();
        records[1] = record(
            1,
            0,
            TaskCommandEvent::Input {
                bytes: b"same\n".to_vec(),
                complete: true,
            },
        );
        assert_eq!(verify(&records), Err(TaskCommandHistoryError::Input));
        let mut records = fixture();
        records[4] = TaskCommandRecord::new(
            scope(),
            4,
            0,
            time(10),
            time(22),
            TaskCommandEvent::LocalWriteCompleted,
        )
        .expect("valid single record with old time");
        assert_eq!(verify(&records), Err(TaskCommandHistoryError::Time));
        let records = (0..MAX_TASK_COMMAND_INPUTS)
            .map(|input| {
                record(
                    input,
                    input,
                    TaskCommandEvent::Input {
                        bytes: b"state\n".to_vec(),
                        complete: true,
                    },
                )
            })
            .collect::<Vec<_>>();
        let summary = TaskCommandHistory::verify(
            &records,
            scope(),
            TaskCommandExtent::new(64, 64).expect("full input extent"),
        )
        .expect("full bounded prefix");
        assert_eq!(summary.undisposed_inputs(), 64);
    }
}
