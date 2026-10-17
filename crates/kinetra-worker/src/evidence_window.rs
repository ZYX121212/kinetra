use std::{error::Error, fmt};

use kinetra_core::{EpisodeId, EventSequence};

pub(crate) const RECORDING_DEGRADED_MARKER_EVENTS: usize = 1;
pub(crate) const MAXIMUM_CONTROL_CYCLE_EVENT_BURST: usize = 6;
pub(crate) const MAXIMUM_CONTROLLED_STOP_TERMINAL_EVENT_BURST: usize = 12;

pub(crate) const fn worker_evidence_budget(
    total: usize,
) -> Result<EvidenceCapacityBudget, EvidenceWindowError> {
    EvidenceCapacityBudget::new(
        total,
        MAXIMUM_CONTROL_CYCLE_EVENT_BURST,
        MAXIMUM_CONTROLLED_STOP_TERMINAL_EVENT_BURST,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EvidenceCapacityBudget {
    total: usize,
    normal_watermark: usize,
}

impl EvidenceCapacityBudget {
    pub(crate) const fn new(
        total: usize,
        maximum_cycle_burst: usize,
        maximum_terminal_burst: usize,
    ) -> Result<Self, EvidenceWindowError> {
        if total == 0 || maximum_cycle_burst == 0 || maximum_terminal_burst == 0 {
            return Err(EvidenceWindowError::InvalidCapacityBudget);
        }
        let Some(burst_reserve) = maximum_cycle_burst.checked_add(maximum_terminal_burst) else {
            return Err(EvidenceWindowError::InvalidCapacityBudget);
        };
        let Some(reserved) = burst_reserve.checked_add(RECORDING_DEGRADED_MARKER_EVENTS) else {
            return Err(EvidenceWindowError::InvalidCapacityBudget);
        };
        let Some(normal_watermark) = total.checked_sub(reserved) else {
            return Err(EvidenceWindowError::InvalidCapacityBudget);
        };
        if normal_watermark == 0 {
            return Err(EvidenceWindowError::InvalidCapacityBudget);
        }
        Ok(Self {
            total,
            normal_watermark,
        })
    }

    pub(crate) const fn total(self) -> usize {
        self.total
    }

    pub(crate) const fn normal_watermark(self) -> usize {
        self.normal_watermark
    }

    pub(crate) const fn reserved_tail(self) -> usize {
        self.total - self.normal_watermark
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EvidencePressure {
    Normal,
    StopRequired,
}

#[derive(Debug)]
pub(crate) struct EvidenceWindow<const MAX_BATCHES: usize> {
    budget: EvidenceCapacityBudget,
    episode_id: Option<EpisodeId>,
    next_sequence: EventSequence,
    sent_events: usize,
    acknowledged_events: usize,
    last_sent: Option<EventSequence>,
    last_acknowledged: Option<EventSequence>,
    pending_batch_ends: [Option<EventSequence>; MAX_BATCHES],
    pending_head: usize,
    pending_len: usize,
}

impl<const MAX_BATCHES: usize> EvidenceWindow<MAX_BATCHES> {
    pub(crate) const fn new(budget: EvidenceCapacityBudget) -> Self {
        Self {
            budget,
            episode_id: None,
            next_sequence: EventSequence::FIRST,
            sent_events: 0,
            acknowledged_events: 0,
            last_sent: None,
            last_acknowledged: None,
            pending_batch_ends: [None; MAX_BATCHES],
            pending_head: 0,
            pending_len: 0,
        }
    }

    pub(crate) fn record_sent_batch(
        &mut self,
        episode_id: EpisodeId,
        first_sequence: EventSequence,
        event_count: usize,
    ) -> Result<EvidencePressure, EvidenceWindowError> {
        if event_count == 0 {
            return Err(EvidenceWindowError::EmptyBatch);
        }
        if MAX_BATCHES == 0 || self.pending_len == MAX_BATCHES {
            return Err(EvidenceWindowError::BatchLedgerFull);
        }
        if let Some(expected_episode) = self.episode_id {
            if episode_id != expected_episode {
                return Err(EvidenceWindowError::EpisodeMismatch {
                    expected: expected_episode,
                    actual: episode_id,
                });
            }
        }
        if first_sequence != self.next_sequence {
            return Err(EvidenceWindowError::SequenceGap {
                expected: self.next_sequence,
                actual: first_sequence,
            });
        }
        let outstanding = self
            .outstanding_events()
            .checked_add(event_count)
            .ok_or(EvidenceWindowError::WindowFull)?;
        if outstanding > self.budget.total() {
            return Err(EvidenceWindowError::WindowFull);
        }

        let mut final_sequence = first_sequence;
        for _ in 1..event_count {
            final_sequence = final_sequence
                .checked_next()
                .map_err(|_| EvidenceWindowError::SequenceOverflow)?;
        }
        let next_sequence = final_sequence
            .checked_next()
            .map_err(|_| EvidenceWindowError::SequenceOverflow)?;
        let batch_index = (self.pending_head + self.pending_len) % MAX_BATCHES;
        self.pending_batch_ends[batch_index] = Some(final_sequence);
        self.pending_len += 1;
        self.episode_id = Some(episode_id);
        self.next_sequence = next_sequence;
        self.last_sent = Some(final_sequence);
        self.sent_events = self
            .sent_events
            .checked_add(event_count)
            .ok_or(EvidenceWindowError::WindowFull)?;

        if outstanding > self.budget.normal_watermark() {
            Ok(EvidencePressure::StopRequired)
        } else {
            Ok(EvidencePressure::Normal)
        }
    }

    pub(crate) fn acknowledge(
        &mut self,
        episode_id: EpisodeId,
        contiguous_sequence: EventSequence,
    ) -> Result<(), EvidenceWindowError> {
        let expected_episode = self
            .episode_id
            .ok_or(EvidenceWindowError::AcknowledgementBeforeEvidence)?;
        if episode_id != expected_episode {
            return Err(EvidenceWindowError::EpisodeMismatch {
                expected: expected_episode,
                actual: episode_id,
            });
        }
        if let Some(previous) = self.last_acknowledged {
            if contiguous_sequence <= previous {
                return Err(EvidenceWindowError::AcknowledgementRegression {
                    previous,
                    actual: contiguous_sequence,
                });
            }
        }
        let last_sent = self
            .last_sent
            .ok_or(EvidenceWindowError::AcknowledgementBeforeEvidence)?;
        if contiguous_sequence > last_sent {
            return Err(EvidenceWindowError::AcknowledgementExceedsSent {
                last_sent,
                actual: contiguous_sequence,
            });
        }
        let expected = self.pending_batch_ends[self.pending_head]
            .ok_or(EvidenceWindowError::AcknowledgementBeforeEvidence)?;
        if contiguous_sequence != expected {
            return Err(EvidenceWindowError::AcknowledgementSkippedBatch {
                expected,
                actual: contiguous_sequence,
            });
        }

        let acknowledged = match self.last_acknowledged {
            Some(previous) => usize::try_from(
                contiguous_sequence
                    .get()
                    .checked_sub(previous.get())
                    .ok_or(EvidenceWindowError::AcknowledgementRegression {
                        previous,
                        actual: contiguous_sequence,
                    })?,
            )
            .map_err(|_| EvidenceWindowError::SequenceOverflow)?,
            None => usize::try_from(
                contiguous_sequence
                    .get()
                    .checked_add(1)
                    .ok_or(EvidenceWindowError::SequenceOverflow)?,
            )
            .map_err(|_| EvidenceWindowError::SequenceOverflow)?,
        };
        self.acknowledged_events = self
            .acknowledged_events
            .checked_add(acknowledged)
            .ok_or(EvidenceWindowError::SequenceOverflow)?;
        self.last_acknowledged = Some(contiguous_sequence);
        self.pending_batch_ends[self.pending_head] = None;
        self.pending_head = (self.pending_head + 1) % MAX_BATCHES;
        self.pending_len -= 1;
        Ok(())
    }

    pub(crate) const fn outstanding_events(&self) -> usize {
        self.sent_events - self.acknowledged_events
    }

    #[cfg(test)]
    pub(crate) const fn pressure(&self) -> EvidencePressure {
        if self.outstanding_events() > self.budget.normal_watermark() {
            EvidencePressure::StopRequired
        } else {
            EvidencePressure::Normal
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EvidenceWindowError {
    InvalidCapacityBudget,
    EmptyBatch,
    BatchLedgerFull,
    EpisodeMismatch {
        expected: EpisodeId,
        actual: EpisodeId,
    },
    SequenceGap {
        expected: EventSequence,
        actual: EventSequence,
    },
    SequenceOverflow,
    WindowFull,
    AcknowledgementBeforeEvidence,
    AcknowledgementRegression {
        previous: EventSequence,
        actual: EventSequence,
    },
    AcknowledgementExceedsSent {
        last_sent: EventSequence,
        actual: EventSequence,
    },
    AcknowledgementSkippedBatch {
        expected: EventSequence,
        actual: EventSequence,
    },
}

impl fmt::Display for EvidenceWindowError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid worker evidence window operation: {self:?}"
        )
    }
}

impl Error for EvidenceWindowError {}

#[cfg(test)]
mod tests {
    use super::*;

    const EPISODE: EpisodeId = EpisodeId::from_u128(1);

    fn budget() -> EvidenceCapacityBudget {
        worker_evidence_budget(64).expect("valid evidence budget")
    }

    #[test]
    fn capacity_formula_keeps_cycle_terminal_and_degraded_reserve() {
        let budget = budget();
        assert_eq!(budget.normal_watermark(), 45);
        assert_eq!(budget.reserved_tail(), 19);
        assert_eq!(budget.normal_watermark() + budget.reserved_tail(), 64);
    }

    #[test]
    fn crossing_watermark_requires_stop_but_preserves_the_reserved_tail() {
        let mut window = EvidenceWindow::<64>::new(budget());
        assert_eq!(
            window.record_sent_batch(EPISODE, EventSequence::FIRST, 45),
            Ok(EvidencePressure::Normal)
        );
        assert_eq!(
            window.record_sent_batch(EPISODE, EventSequence::new(45), 6),
            Ok(EvidencePressure::StopRequired)
        );
        assert_eq!(window.outstanding_events(), 51);
        assert_eq!(budget().total() - window.outstanding_events(), 13);
    }

    #[test]
    fn full_window_rejects_another_event_without_overwrite() {
        let mut window = EvidenceWindow::<64>::new(budget());
        assert_eq!(
            window.record_sent_batch(EPISODE, EventSequence::FIRST, 64),
            Ok(EvidencePressure::StopRequired)
        );
        assert_eq!(
            window.record_sent_batch(EPISODE, EventSequence::new(64), 1),
            Err(EvidenceWindowError::WindowFull)
        );
        assert_eq!(window.outstanding_events(), 64);
    }

    #[test]
    fn acknowledgement_must_match_episode_and_next_batch_boundary() {
        let mut window = EvidenceWindow::<64>::new(budget());
        window
            .record_sent_batch(EPISODE, EventSequence::FIRST, 3)
            .expect("first batch");
        window
            .record_sent_batch(EPISODE, EventSequence::new(3), 2)
            .expect("second batch");

        assert!(matches!(
            window.acknowledge(EpisodeId::from_u128(2), EventSequence::new(2)),
            Err(EvidenceWindowError::EpisodeMismatch { .. })
        ));
        assert_eq!(
            window.acknowledge(EPISODE, EventSequence::new(4)),
            Err(EvidenceWindowError::AcknowledgementSkippedBatch {
                expected: EventSequence::new(2),
                actual: EventSequence::new(4),
            })
        );
        window
            .acknowledge(EPISODE, EventSequence::new(2))
            .expect("first acknowledgement");
        assert_eq!(window.outstanding_events(), 2);
        window
            .acknowledge(EPISODE, EventSequence::new(4))
            .expect("second acknowledgement");
        assert_eq!(window.outstanding_events(), 0);
        assert_eq!(window.pressure(), EvidencePressure::Normal);
    }

    #[test]
    fn acknowledgement_rejects_regression_and_unsent_sequence() {
        let mut window = EvidenceWindow::<64>::new(budget());
        window
            .record_sent_batch(EPISODE, EventSequence::FIRST, 3)
            .expect("batch");
        assert!(matches!(
            window.acknowledge(EPISODE, EventSequence::new(8)),
            Err(EvidenceWindowError::AcknowledgementExceedsSent { .. })
        ));
        window
            .acknowledge(EPISODE, EventSequence::new(2))
            .expect("acknowledgement");
        assert!(matches!(
            window.acknowledge(EPISODE, EventSequence::new(2)),
            Err(EvidenceWindowError::AcknowledgementRegression { .. })
        ));
    }
}
