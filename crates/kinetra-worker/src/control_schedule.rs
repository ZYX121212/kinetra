//! Host release pacing for the existing dedicated control thread.
//!
//! This timer does not authorize actions or feed the runtime supervisor. It only
//! skips obsolete releases instead of replaying a backlog of control iterations.

use std::{
    error::Error,
    fmt,
    time::{Duration, Instant},
};

pub(super) struct ControlSchedule {
    period: Duration,
    release: Instant,
}

impl ControlSchedule {
    pub(super) fn new(
        first_release: Instant,
        period: Duration,
    ) -> Result<Self, ControlScheduleError> {
        if period.is_zero() {
            return Err(ControlScheduleError::ZeroPeriod);
        }
        Ok(Self {
            period,
            release: first_release,
        })
    }

    /// Complete one actually executed iteration and choose the first grid release
    /// strictly after its observed completion. Missed periods are skipped in O(1),
    /// without changing any watchdog timestamp or pretending those cycles ran.
    pub(super) fn complete(
        &mut self,
        completed_at: Instant,
    ) -> Result<Instant, ControlScheduleError> {
        let elapsed = completed_at
            .checked_duration_since(self.release)
            .ok_or(ControlScheduleError::BeforeRelease)?;
        let offset = next_offset(elapsed, self.period)?;
        let next = self
            .release
            .checked_add(offset)
            .ok_or(ControlScheduleError::Overflow)?;
        self.release = next;
        Ok(next)
    }
}

fn next_offset(elapsed: Duration, period: Duration) -> Result<Duration, ControlScheduleError> {
    let periods = elapsed
        .as_nanos()
        .checked_div(period.as_nanos())
        .ok_or(ControlScheduleError::ZeroPeriod)?
        .checked_add(1)
        .ok_or(ControlScheduleError::Overflow)?;
    let nanos = period
        .as_nanos()
        .checked_mul(periods)
        .ok_or(ControlScheduleError::Overflow)?;
    let seconds =
        u64::try_from(nanos / 1_000_000_000).map_err(|_| ControlScheduleError::Overflow)?;
    let subsecond =
        u32::try_from(nanos % 1_000_000_000).map_err(|_| ControlScheduleError::Overflow)?;
    Ok(Duration::new(seconds, subsecond))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlScheduleError {
    ZeroPeriod,
    BeforeRelease,
    Overflow,
}

impl fmt::Display for ControlScheduleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroPeriod => formatter.write_str("control period must be nonzero"),
            Self::BeforeRelease => formatter.write_str("control completion precedes its release"),
            Self::Overflow => formatter.write_str("control release clock exhausted"),
        }
    }
}
impl Error for ControlScheduleError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_period_is_rejected() {
        assert!(matches!(
            ControlSchedule::new(Instant::now(), Duration::ZERO),
            Err(ControlScheduleError::ZeroPeriod)
        ));
    }

    #[test]
    fn ordinary_cycles_preserve_the_original_release_grid() {
        let start = Instant::now();
        let mut schedule = ControlSchedule::new(start, Duration::from_millis(10)).expect("period");
        assert_eq!(
            schedule.complete(start + Duration::from_millis(3)),
            Ok(start + Duration::from_millis(10))
        );
        assert_eq!(
            schedule.complete(start + Duration::from_millis(11)),
            Ok(start + Duration::from_millis(20))
        );
        assert_eq!(
            schedule.complete(start + Duration::from_millis(22)),
            Ok(start + Duration::from_millis(30))
        );
    }

    #[test]
    fn completion_at_a_release_does_not_authorize_an_immediate_catch_up() {
        let start = Instant::now();
        let mut schedule = ControlSchedule::new(start, Duration::from_millis(10)).expect("period");
        assert_eq!(
            schedule.complete(start + Duration::from_millis(10)),
            Ok(start + Duration::from_millis(20))
        );
        assert_eq!(
            schedule.complete(start + Duration::from_millis(10)),
            Err(ControlScheduleError::BeforeRelease)
        );
    }

    #[test]
    fn long_pause_skips_obsolete_releases_without_drifting_the_grid() {
        let start = Instant::now();
        let mut schedule = ControlSchedule::new(start, Duration::from_millis(10)).expect("period");
        assert_eq!(
            schedule.complete(start + Duration::from_micros(1_000_000_123)),
            Ok(start + Duration::from_millis(1_000_010))
        );
        assert_eq!(
            schedule.complete(start + Duration::from_millis(1_000_011)),
            Ok(start + Duration::from_millis(1_000_020))
        );
    }

    #[test]
    fn regressed_completion_does_not_change_the_next_release() {
        let start = Instant::now();
        let mut schedule = ControlSchedule::new(start, Duration::from_millis(1)).expect("period");
        assert_eq!(
            schedule.complete(start),
            Ok(start + Duration::from_millis(1))
        );
        assert_eq!(
            schedule.complete(start),
            Err(ControlScheduleError::BeforeRelease)
        );
        assert_eq!(
            schedule.complete(start + Duration::from_millis(1)),
            Ok(start + Duration::from_millis(2))
        );
    }

    #[test]
    fn duration_overflow_is_typed_instead_of_wrapping_or_looping() {
        assert_eq!(
            next_offset(Duration::MAX, Duration::from_nanos(1)),
            Err(ControlScheduleError::Overflow)
        );
        assert_eq!(
            next_offset(Duration::ZERO, Duration::MAX),
            Ok(Duration::MAX)
        );
        assert_eq!(
            next_offset(Duration::MAX, Duration::ZERO),
            Err(ControlScheduleError::ZeroPeriod)
        );
    }
}
