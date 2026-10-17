use std::{error::Error, fmt};

use kinetra_core::{
    EpisodeId, EventCreationError, EventId, EventSequence, ExecutionEvent, ExecutionEventPayload,
    ExecutionId, Timestamp,
};

/// Validated fixed number of execution events retained in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventBufferCapacity(usize);

impl EventBufferCapacity {
    /// Creates a non-zero event-buffer capacity.
    ///
    /// # Errors
    ///
    /// Returns [`RecorderError::ZeroCapacity`] when `value` is zero.
    pub const fn new(value: usize) -> Result<Self, RecorderError> {
        if value == 0 {
            Err(RecorderError::ZeroCapacity)
        } else {
            Ok(Self(value))
        }
    }

    /// Returns the number of preallocated event slots.
    #[must_use]
    pub const fn get(self) -> usize {
        self.0
    }
}

/// Evidence that a bounded recorder overwrote older history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventLoss {
    count_saturated: bool,
    dropped_events: u64,
    first_retained_sequence: EventSequence,
}

impl EventLoss {
    /// Returns the number of overwritten events, capped at `u64::MAX`.
    #[must_use]
    pub const fn dropped_events(self) -> u64 {
        self.dropped_events
    }

    /// Returns whether the loss counter itself saturated.
    #[must_use]
    pub const fn count_saturated(self) -> bool {
        self.count_saturated
    }

    /// Returns the oldest sequence still present in the buffer.
    #[must_use]
    pub const fn first_retained_sequence(self) -> EventSequence {
        self.first_retained_sequence
    }
}

/// Result of one constant-capacity record operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecordOutcome {
    overwritten_sequence: Option<EventSequence>,
    sequence: EventSequence,
}

impl RecordOutcome {
    /// Returns the assigned monotonic episode sequence.
    #[must_use]
    pub const fn sequence(self) -> EventSequence {
        self.sequence
    }

    /// Returns the overwritten sequence when the buffer was already full.
    #[must_use]
    pub const fn overwritten_sequence(self) -> Option<EventSequence> {
        self.overwritten_sequence
    }
}

/// Fixed-capacity, overwrite-oldest recorder for a single episode.
///
/// All storage is allocated by [`Self::new`]. [`Self::record`] performs bounded
/// work, never waits, and does not grow the buffer. When full, it overwrites the
/// oldest event and exposes explicit [`EventLoss`] evidence; replay must not
/// treat a lossy stream as complete history.
#[derive(Debug)]
pub struct BoundedEventRecorder {
    count_saturated: bool,
    dropped_events: u64,
    episode_id: EpisodeId,
    length: usize,
    next_sequence: EventSequence,
    sequence_exhausted: bool,
    slots: Box<[Option<ExecutionEvent>]>,
    write_index: usize,
}

impl BoundedEventRecorder {
    /// Preallocates a recorder for one episode.
    #[must_use]
    pub fn new(episode_id: EpisodeId, capacity: EventBufferCapacity) -> Self {
        let slots = (0..capacity.get())
            .map(|_| None)
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            count_saturated: false,
            dropped_events: 0,
            episode_id,
            length: 0,
            next_sequence: EventSequence::FIRST,
            sequence_exhausted: false,
            slots,
            write_index: 0,
        }
    }

    /// Records one typed event using preallocated storage.
    ///
    /// # Errors
    ///
    /// Returns [`RecorderError::SequenceExhausted`] after the maximum sequence,
    /// or [`RecorderError::InvalidEvent`] when time or embedded execution
    /// evidence is incoherent. A failed call neither consumes a sequence nor
    /// changes retained history.
    pub fn record(
        &mut self,
        event_id: EventId,
        execution_id: ExecutionId,
        recorded_at: Timestamp,
        payload: ExecutionEventPayload,
    ) -> Result<RecordOutcome, RecorderError> {
        if self.sequence_exhausted {
            return Err(RecorderError::SequenceExhausted);
        }

        let sequence = self.next_sequence;
        let event = ExecutionEvent::new(
            event_id,
            self.episode_id,
            execution_id,
            sequence,
            recorded_at,
            payload,
        )
        .map_err(RecorderError::InvalidEvent)?;
        Ok(self.append(&event))
    }

    /// Appends a preconstructed batch without overwriting retained history.
    ///
    /// Validation finishes before any mutation. Work is linear in batch length,
    /// bounded by available slots; this method allocates no storage and never
    /// waits. Event construction validates individual evidence, while causal
    /// replay remains responsible for cross-event identities and semantics.
    /// An empty batch is always a no-op, including after sequence exhaustion.
    ///
    /// # Errors
    ///
    /// Rejects previously lossy history, insufficient free capacity, another
    /// episode, noncontiguous sequences, or sequence exhaustion. Every rejection
    /// preserves events, sequence assignment, and loss counters exactly.
    pub fn record_batch(&mut self, events: &[ExecutionEvent]) -> Result<(), RecorderError> {
        self.record_atomic(events.iter(), events.len())
    }

    /// Atomically appends a bounded batch and its final commit event without copying.
    ///
    /// This avoids allocating a second concatenated event array. Like
    /// [`Self::record_batch`], it never overwrites history or waits.
    ///
    /// # Errors
    /// Rejects capacity, loss, episode, sequence or exhaustion errors before mutation,
    /// including any error in the final event. An empty batch still appends its final event.
    pub fn record_batch_with_final(
        &mut self,
        events: &[ExecutionEvent],
        final_event: &ExecutionEvent,
    ) -> Result<(), RecorderError> {
        let count = events
            .len()
            .checked_add(1)
            .ok_or(RecorderError::InsufficientCapacity)?;
        self.record_atomic(events.iter().chain(std::iter::once(final_event)), count)
    }

    fn record_atomic<'a>(
        &mut self,
        events: impl Iterator<Item = &'a ExecutionEvent> + Clone,
        count: usize,
    ) -> Result<(), RecorderError> {
        if count == 0 {
            return Ok(());
        }
        if self.dropped_events != 0 || self.count_saturated {
            return Err(RecorderError::ExistingLoss);
        }
        if count > self.capacity() - self.length {
            return Err(RecorderError::InsufficientCapacity);
        }
        let mut next = self.next_sequence();
        for event in events.clone() {
            let expected = next.ok_or(RecorderError::SequenceExhausted)?;
            if event.episode_id() != self.episode_id {
                return Err(RecorderError::EpisodeMismatch);
            }
            if event.sequence() != expected {
                return Err(RecorderError::SequenceMismatch);
            }
            next = expected.checked_next().ok();
        }
        for event in events {
            self.append(event);
        }
        Ok(())
    }

    /// Returns the next assignable sequence, or `None` after exhaustion.
    #[must_use]
    pub const fn next_sequence(&self) -> Option<EventSequence> {
        if self.sequence_exhausted {
            None
        } else {
            Some(self.next_sequence)
        }
    }

    fn append(&mut self, event: &ExecutionEvent) -> RecordOutcome {
        let sequence = event.sequence();
        let overwritten_sequence = self.slots[self.write_index]
            .as_ref()
            .map(|retained| retained.sequence());
        self.slots[self.write_index] = Some(*event);
        self.write_index = (self.write_index + 1) % self.slots.len();
        if self.length < self.slots.len() {
            self.length += 1;
        } else {
            self.increment_loss();
        }

        match sequence.checked_next() {
            Ok(next) => self.next_sequence = next,
            Err(_) => self.sequence_exhausted = true,
        }

        RecordOutcome {
            overwritten_sequence,
            sequence,
        }
    }

    /// Returns the episode whose events are retained.
    #[must_use]
    pub const fn episode_id(&self) -> EpisodeId {
        self.episode_id
    }

    /// Returns fixed storage capacity.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// Returns the number of currently retained events.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.length
    }

    /// Returns whether no event is currently retained.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Returns whether no further event can be assigned a sequence.
    #[must_use]
    pub const fn is_sequence_exhausted(&self) -> bool {
        self.sequence_exhausted
    }

    /// Returns data-loss evidence after one or more overwrites.
    #[must_use]
    pub fn loss(&self) -> Option<EventLoss> {
        if self.dropped_events == 0 && !self.count_saturated {
            return None;
        }
        let first_retained_sequence = self
            .events()
            .next()
            .map_or(self.next_sequence, |event| event.sequence());
        Some(EventLoss {
            count_saturated: self.count_saturated,
            dropped_events: self.dropped_events,
            first_retained_sequence,
        })
    }

    /// Iterates retained events in chronological sequence order without copying.
    #[must_use]
    pub fn events(&self) -> RecordedEvents<'_> {
        let start = if self.length == self.slots.len() {
            self.write_index
        } else {
            0
        };
        RecordedEvents {
            offset: 0,
            recorder: self,
            start,
        }
    }

    fn increment_loss(&mut self) {
        match self.dropped_events.checked_add(1) {
            Some(next) => self.dropped_events = next,
            None => self.count_saturated = true,
        }
    }
}

/// Borrowing chronological iterator over retained recorder events.
#[derive(Debug, Clone)]
pub struct RecordedEvents<'a> {
    offset: usize,
    recorder: &'a BoundedEventRecorder,
    start: usize,
}

impl<'a> Iterator for RecordedEvents<'a> {
    type Item = &'a ExecutionEvent;

    fn next(&mut self) -> Option<Self::Item> {
        if self.offset >= self.recorder.length {
            return None;
        }
        let index = (self.start + self.offset) % self.recorder.slots.len();
        self.offset += 1;
        self.recorder.slots[index].as_ref()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.recorder.length - self.offset;
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for RecordedEvents<'_> {}

/// Failure to configure or append to a bounded event recorder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecorderError {
    /// A recorder must retain at least one event.
    ZeroCapacity,
    /// An atomic batch cannot append to already lossy history.
    ExistingLoss,
    /// An atomic batch exceeds the remaining unused event slots.
    InsufficientCapacity,
    /// A batch event belongs to another episode.
    EpisodeMismatch,
    /// A batch event does not have the next expected sequence.
    SequenceMismatch,
    /// Event time or embedded identity evidence is incoherent.
    InvalidEvent(EventCreationError),
    /// The episode sequence reached `u64::MAX` and cannot advance.
    SequenceExhausted,
}

impl fmt::Display for RecorderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExistingLoss => formatter.write_str("event history already contains loss"),
            Self::InsufficientCapacity => formatter.write_str("insufficient unused event slots"),
            Self::EpisodeMismatch => formatter.write_str("event belongs to another episode"),
            Self::SequenceMismatch => formatter.write_str("event batch sequence is not contiguous"),
            Self::ZeroCapacity => formatter.write_str("event recorder capacity must be non-zero"),
            Self::InvalidEvent(error) => write!(formatter, "invalid event: {error}"),
            Self::SequenceExhausted => formatter.write_str("event sequence is exhausted"),
        }
    }
}

impl Error for RecorderError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidEvent(error) => Some(error),
            Self::ZeroCapacity
            | Self::SequenceExhausted
            | Self::ExistingLoss
            | Self::InsufficientCapacity
            | Self::EpisodeMismatch
            | Self::SequenceMismatch => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::{CapabilityId, ClockDomain, DeviceId, IntentId, PrincipalId};

    const EPISODE: EpisodeId = EpisodeId::from_u128(1);
    const EXECUTION: ExecutionId = ExecutionId::from_u128(2);

    fn time(nanos: u64) -> Timestamp {
        Timestamp::from_nanos(
            ClockDomain::monotonic(1).expect("clock identity is non-zero"),
            nanos,
        )
    }

    fn requested(at: u64) -> ExecutionEventPayload {
        ExecutionEventPayload::Requested {
            intent_id: IntentId::from_u128(3),
            principal_id: PrincipalId::from_u128(4),
            capability_id: CapabilityId::from_u128(5),
            device_id: DeviceId::from_u128(6),
            requested_at: time(at),
        }
    }

    fn recorder(capacity: usize) -> BoundedEventRecorder {
        let capacity = EventBufferCapacity::new(capacity).expect("test capacity is non-zero");
        BoundedEventRecorder::new(EPISODE, capacity)
    }

    #[test]
    fn test_capacity_rejects_zero() {
        assert_eq!(
            EventBufferCapacity::new(0),
            Err(RecorderError::ZeroCapacity)
        );
    }

    #[test]
    fn test_record_assigns_sequence_and_preserves_chronological_order() {
        let mut recorder = recorder(3);
        for value in 0..3_u64 {
            recorder
                .record(
                    EventId::from_u128(u128::from(value)),
                    EXECUTION,
                    time(value),
                    requested(value),
                )
                .expect("test event is coherent");
        }

        let sequences = recorder
            .events()
            .map(|event| event.sequence().get())
            .collect::<Vec<_>>();
        assert_eq!(sequences, vec![0, 1, 2]);
        assert_eq!(recorder.loss(), None);
    }

    #[test]
    fn test_full_buffer_overwrites_oldest_and_exposes_loss() {
        let mut recorder = recorder(2);
        for value in 0..3_u64 {
            recorder
                .record(
                    EventId::from_u128(u128::from(value)),
                    EXECUTION,
                    time(value),
                    requested(value),
                )
                .expect("test event is coherent");
        }

        let sequences = recorder
            .events()
            .map(|event| event.sequence().get())
            .collect::<Vec<_>>();
        assert_eq!(sequences, vec![1, 2]);
        assert_eq!(
            recorder.loss(),
            Some(EventLoss {
                count_saturated: false,
                dropped_events: 1,
                first_retained_sequence: EventSequence::new(1),
            })
        );
    }

    #[test]
    fn test_record_does_not_reallocate_fixed_storage() {
        let mut recorder = recorder(2);
        let initial_storage = recorder.slots.as_ptr();
        for value in 0..20_u64 {
            recorder
                .record(
                    EventId::from_u128(u128::from(value)),
                    EXECUTION,
                    time(value),
                    requested(value),
                )
                .expect("test event is coherent");
        }

        assert_eq!(recorder.slots.as_ptr(), initial_storage);
        assert_eq!(recorder.capacity(), 2);
        assert_eq!(recorder.len(), 2);
    }

    #[test]
    fn test_invalid_event_does_not_consume_sequence() {
        let mut recorder = recorder(2);
        assert!(matches!(
            recorder.record(EventId::from_u128(1), EXECUTION, time(9), requested(10)),
            Err(RecorderError::InvalidEvent(_))
        ));
        let outcome = recorder
            .record(EventId::from_u128(2), EXECUTION, time(10), requested(10))
            .expect("valid event records after rejection");

        assert_eq!(outcome.sequence(), EventSequence::FIRST);
        assert_eq!(recorder.len(), 1);
    }

    #[test]
    fn test_sequence_exhaustion_is_explicit() {
        let mut recorder = recorder(1);
        recorder.next_sequence = EventSequence::new(u64::MAX);
        recorder
            .record(EventId::from_u128(1), EXECUTION, time(1), requested(1))
            .expect("maximum sequence itself remains representable");

        assert_eq!(
            recorder.record(EventId::from_u128(2), EXECUTION, time(2), requested(2)),
            Err(RecorderError::SequenceExhausted)
        );
    }

    fn batch_event(sequence: u64, episode: EpisodeId) -> ExecutionEvent {
        ExecutionEvent::new(
            EventId::from_u128(u128::from(sequence)),
            episode,
            EXECUTION,
            EventSequence::new(sequence),
            time(1),
            requested(1),
        )
        .expect("coherent batch fixture")
    }

    #[test]
    fn batch_appends_after_single_record_without_reallocation() {
        let mut recorder = recorder(3);
        let storage = recorder.slots.as_ptr();
        recorder
            .record(EventId::from_u128(0), EXECUTION, time(1), requested(1))
            .expect("initial event");
        recorder
            .record_batch(&[batch_event(1, EPISODE), batch_event(2, EPISODE)])
            .expect("exact remaining capacity");
        assert_eq!(recorder.slots.as_ptr(), storage);
        assert_eq!(
            recorder
                .events()
                .map(|e| e.sequence().get())
                .collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
        assert_eq!(recorder.next_sequence(), Some(EventSequence::new(3)));
        assert_eq!(recorder.loss(), None);
    }

    #[test]
    fn batch_rejects_late_errors_without_partial_history_or_sequence_consumption() {
        for (second, error) in [
            (batch_event(2, EPISODE), RecorderError::SequenceMismatch),
            (
                batch_event(1, EpisodeId::from_u128(99)),
                RecorderError::EpisodeMismatch,
            ),
        ] {
            let mut recorder = recorder(2);
            assert_eq!(
                recorder.record_batch(&[batch_event(0, EPISODE), second]),
                Err(error)
            );
            assert!(recorder.is_empty());
            assert_eq!(recorder.next_sequence(), Some(EventSequence::FIRST));
            assert_eq!(recorder.loss(), None);
            recorder
                .record_batch(&[batch_event(0, EPISODE), batch_event(1, EPISODE)])
                .expect("rejection leaves all slots and sequences reusable");
        }
    }

    #[test]
    fn batch_capacity_rejection_preserves_existing_history() {
        let mut recorder = recorder(2);
        recorder
            .record_batch(&[batch_event(0, EPISODE)])
            .expect("initial batch");
        let before = recorder.events().copied().collect::<Vec<_>>();
        assert_eq!(
            recorder.record_batch(&[batch_event(1, EPISODE), batch_event(2, EPISODE)]),
            Err(RecorderError::InsufficientCapacity)
        );
        assert_eq!(recorder.events().copied().collect::<Vec<_>>(), before);
        assert_eq!(recorder.next_sequence(), Some(EventSequence::new(1)));
        assert_eq!(recorder.loss(), None);
    }

    #[test]
    fn batch_sequence_boundary_is_atomic_and_final_sequence_is_usable() {
        let mut recorder = recorder(3);
        recorder.next_sequence = EventSequence::new(u64::MAX);
        assert_eq!(
            recorder.record_batch(&[batch_event(u64::MAX, EPISODE), batch_event(0, EPISODE)]),
            Err(RecorderError::SequenceExhausted)
        );
        assert!(recorder.is_empty());
        assert_eq!(recorder.next_sequence(), Some(EventSequence::new(u64::MAX)));
        recorder
            .record_batch(&[batch_event(u64::MAX, EPISODE)])
            .expect("last sequence is valid");
        assert_eq!(recorder.next_sequence(), None);
        assert_eq!(
            recorder.record_batch(&[batch_event(0, EPISODE)]),
            Err(RecorderError::SequenceExhausted)
        );
        assert_eq!(recorder.record_batch(&[]), Ok(()));
        assert_eq!(recorder.len(), 1);
    }

    #[test]
    fn batch_does_not_hide_previous_overwrite_loss() {
        let mut recorder = recorder(1);
        for id in 0..2 {
            recorder
                .record(EventId::from_u128(id), EXECUTION, time(1), requested(1))
                .expect("single append may overwrite");
        }
        let before = recorder.events().copied().collect::<Vec<_>>();
        let loss = recorder.loss();
        assert_eq!(
            recorder.record_batch(&[batch_event(2, EPISODE)]),
            Err(RecorderError::ExistingLoss)
        );
        assert_eq!(recorder.record_batch(&[]), Ok(()));
        assert_eq!(recorder.events().copied().collect::<Vec<_>>(), before);
        assert_eq!(recorder.loss(), loss);
        assert_eq!(recorder.next_sequence(), Some(EventSequence::new(2)));
    }
    #[test]
    fn atomic_final_event_failure_preserves_prefix_and_sequence_then_allows_retry() {
        let mut recorder =
            BoundedEventRecorder::new(EPISODE, EventBufferCapacity::new(3).expect("capacity"));
        assert_eq!(
            recorder.record_batch_with_final(&[batch_event(0, EPISODE)], &batch_event(2, EPISODE)),
            Err(RecorderError::SequenceMismatch)
        );
        assert!(recorder.is_empty());
        assert_eq!(recorder.next_sequence(), Some(EventSequence::FIRST));
        recorder
            .record_batch_with_final(&[batch_event(0, EPISODE)], &batch_event(1, EPISODE))
            .expect("retry complete batch");
        recorder
            .record_batch_with_final(&[], &batch_event(2, EPISODE))
            .expect("final event only");
        assert_eq!(recorder.len(), 3);
        assert_eq!(recorder.loss(), None);
        assert_eq!(
            recorder.record_batch_with_final(&[], &batch_event(3, EPISODE)),
            Err(RecorderError::InsufficientCapacity)
        );
        assert_eq!(recorder.len(), 3);
        assert_eq!(recorder.loss(), None);
    }
}
