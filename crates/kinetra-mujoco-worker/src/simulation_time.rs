use std::{error::Error, fmt};

use kinetra_core::{ClockDomain, ClockId, ClockKind, TimeError, Timestamp};

pub(crate) const STEP_NANOS: u64 = 1_000_000;

pub(crate) fn timestamp(clock_id: ClockId, nanos: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::new(ClockKind::Simulation, clock_id), nanos)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SimulationClock {
    current: Timestamp,
    completed_steps: u64,
}

impl SimulationClock {
    pub(crate) fn new(clock_id: ClockId) -> Self {
        Self {
            current: timestamp(clock_id, 0),
            completed_steps: 0,
        }
    }

    pub(crate) const fn current(self) -> Timestamp {
        self.current
    }

    pub(crate) const fn completed_steps(self) -> u64 {
        self.completed_steps
    }

    pub(crate) fn steps_to(self, target: Timestamp) -> Result<usize, SimulationClockError> {
        let elapsed = target
            .checked_duration_since(self.current)
            .map_err(SimulationClockError::Time)?;
        let nanos = u64::try_from(elapsed.as_nanos())
            .map_err(|_| SimulationClockError::StepCountOutOfRange)?;
        if nanos % STEP_NANOS != 0 {
            return Err(SimulationClockError::OffStepBoundary);
        }
        usize::try_from(nanos / STEP_NANOS).map_err(|_| SimulationClockError::StepCountOutOfRange)
    }

    pub(crate) fn advance_to(
        &mut self,
        target: Timestamp,
        steps: usize,
    ) -> Result<(), SimulationClockError> {
        if self.steps_to(target)? != steps {
            return Err(SimulationClockError::StepCountMismatch);
        }
        let step_count =
            u64::try_from(steps).map_err(|_| SimulationClockError::StepCountOutOfRange)?;
        self.completed_steps = self
            .completed_steps
            .checked_add(step_count)
            .ok_or(SimulationClockError::StepCountOutOfRange)?;
        self.current = target;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SimulationClockError {
    OffStepBoundary,
    StepCountMismatch,
    StepCountOutOfRange,
    Time(TimeError),
}

impl fmt::Display for SimulationClockError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OffStepBoundary => formatter.write_str("target is not on a MuJoCo step boundary"),
            Self::StepCountMismatch => {
                formatter.write_str("completed MuJoCo steps do not match target time")
            }
            Self::StepCountOutOfRange => formatter.write_str("MuJoCo step count is out of range"),
            Self::Time(error) => write!(formatter, "invalid simulation time: {error}"),
        }
    }
}

impl Error for SimulationClockError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Time(error) => Some(error),
            Self::OffStepBoundary | Self::StepCountMismatch | Self::StepCountOutOfRange => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> ClockId {
        ClockId::new(1).expect("test clock identity is non-zero")
    }

    #[test]
    fn counts_exact_fixed_steps_and_commits_transactionally() {
        let mut time = SimulationClock::new(clock());
        let target = timestamp(clock(), 250_000_000);

        assert_eq!(time.steps_to(target), Ok(250));
        time.advance_to(target, 250)
            .expect("matching step count commits");
        assert_eq!(time.current(), target);
        assert_eq!(time.completed_steps(), 250);
    }

    #[test]
    fn rejects_off_grid_and_regressed_time_without_mutation() {
        let mut time = SimulationClock::new(clock());
        assert_eq!(
            time.steps_to(timestamp(clock(), 1)),
            Err(SimulationClockError::OffStepBoundary)
        );
        assert_eq!(
            time.advance_to(timestamp(clock(), 2_000_000), 1),
            Err(SimulationClockError::StepCountMismatch)
        );
        assert_eq!(time.current(), timestamp(clock(), 0));
        assert_eq!(time.completed_steps(), 0);
    }
}
