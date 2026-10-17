use std::{error::Error, fmt, num::NonZeroUsize};

use rtrb::{Consumer, Producer, RingBuffer};

/// Maximum queue capacity admitted by the first process-boundary adapter.
pub const MAX_LANE_CAPACITY: usize = 4096;

/// Validated non-zero, compile-time-capped SPSC capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneCapacity(NonZeroUsize);

impl LaneCapacity {
    /// Creates an SPSC capacity within the reviewed bound.
    ///
    /// # Errors
    ///
    /// Rejects zero and values above [`MAX_LANE_CAPACITY`].
    pub const fn new(value: usize) -> Result<Self, LaneCapacityError> {
        if value > MAX_LANE_CAPACITY {
            return Err(LaneCapacityError::TooLarge(value));
        }
        match NonZeroUsize::new(value) {
            Some(value) => Ok(Self(value)),
            None => Err(LaneCapacityError::Zero),
        }
    }

    /// Returns the exact number of preallocated queue slots.
    #[must_use]
    pub const fn get(self) -> usize {
        self.0.get()
    }
}

/// Invalid bounded SPSC capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneCapacityError {
    /// Zero cannot carry a bounded signal.
    Zero,
    /// Requested capacity exceeded the reviewed compile-time maximum.
    TooLarge(usize),
}

impl fmt::Display for LaneCapacityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid process lane capacity: {self:?}")
    }
}
impl Error for LaneCapacityError {}

/// Single-owner producer restricted to the reviewed rtrb API subset.
pub struct LaneProducer<T>(Producer<T>);

/// A wait-free lane could not accept one value.
#[derive(Debug, PartialEq, Eq)]
pub enum LanePushError<T> {
    /// Every preallocated slot was occupied.
    Full(T),
    /// The single consumer had already been dropped.
    Abandoned(T),
}

impl<T> LaneProducer<T> {
    /// Attempts one wait-free push and returns the value when delivery is impossible.
    ///
    /// # Errors
    ///
    /// Returns the original value when the consumer is already abandoned or
    /// every preallocated slot is occupied.
    pub fn push(&mut self, value: T) -> Result<(), LanePushError<T>> {
        if self.0.is_abandoned() {
            return Err(LanePushError::Abandoned(value));
        }
        self.0
            .push(value)
            .map_err(|rtrb::PushError::Full(value)| LanePushError::Full(value))
    }

    /// Returns currently available producer slots.
    #[must_use]
    pub fn slots(&self) -> usize {
        self.0.slots()
    }

    /// Returns whether the consumer owner has been dropped.
    #[must_use]
    pub fn is_abandoned(&self) -> bool {
        self.0.is_abandoned()
    }
}

/// Single-owner consumer restricted to the reviewed rtrb API subset.
pub struct LaneConsumer<T>(Consumer<T>);

impl<T> LaneConsumer<T> {
    /// Attempts one wait-free pop.
    pub fn pop(&mut self) -> Option<T> {
        self.0.pop().ok()
    }

    /// Returns currently readable consumer slots.
    #[must_use]
    pub fn slots(&self) -> usize {
        self.0.slots()
    }

    /// Returns whether the producer owner has been dropped.
    #[must_use]
    pub fn is_abandoned(&self) -> bool {
        self.0.is_abandoned()
    }
}

/// Preallocates one SPSC lane and returns its independently owned ends.
#[must_use]
pub fn bounded_lane<T>(capacity: LaneCapacity) -> (LaneProducer<T>, LaneConsumer<T>) {
    let (producer, consumer) = RingBuffer::new(capacity.get());
    (LaneProducer(producer), LaneConsumer(consumer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn exact_capacity_saturates_without_overwrite() {
        let (mut producer, mut consumer) = bounded_lane(LaneCapacity::new(2).expect("capacity"));
        assert_eq!(producer.push(1), Ok(()));
        assert_eq!(producer.push(2), Ok(()));
        assert_eq!(producer.push(3), Err(LanePushError::Full(3)));
        assert_eq!(consumer.pop(), Some(1));
        assert_eq!(consumer.pop(), Some(2));
        assert_eq!(consumer.pop(), None);
    }

    #[test]
    fn abandonment_is_observable_on_both_ends() {
        let (producer, consumer) = bounded_lane::<u8>(LaneCapacity::new(1).expect("capacity"));
        drop(producer);
        assert!(consumer.is_abandoned());
        let (mut producer, consumer) = bounded_lane::<u8>(LaneCapacity::new(1).expect("capacity"));
        drop(consumer);
        assert!(producer.is_abandoned());
        assert_eq!(producer.push(7), Err(LanePushError::Abandoned(7)));
    }

    #[test]
    fn cross_thread_wraparound_preserves_order() {
        const COUNT: u32 = 100_000;
        let (mut producer, mut consumer) = bounded_lane(LaneCapacity::new(8).expect("capacity"));
        let writer = thread::spawn(move || {
            for value in 0..COUNT {
                let mut pending = value;
                loop {
                    match producer.push(pending) {
                        Ok(()) => break,
                        Err(LanePushError::Full(value)) => {
                            pending = value;
                            thread::yield_now();
                        }
                        Err(LanePushError::Abandoned(_)) => {
                            panic!("consumer remains alive for the complete transfer")
                        }
                    }
                }
            }
        });
        for expected in 0..COUNT {
            loop {
                if let Some(actual) = consumer.pop() {
                    assert_eq!(actual, expected);
                    break;
                }
                thread::yield_now();
            }
        }
        writer.join().expect("producer thread");
    }
}
