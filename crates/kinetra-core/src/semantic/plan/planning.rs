use std::{error::Error, fmt};

use crate::{
    CapabilityAvailability, CapabilityId, ExecutionId, InvocationId, PrincipalId, SessionId,
    SkillDescriptor, TimeError, Timestamp,
};

use super::construction::{SkillPlan, SkillPlanLimit};

/// Immutable bounded planning evidence visible to a planned skill.
#[derive(Debug, Clone, Copy)]
pub struct SkillPlanningContext<'a> {
    availability: &'a [CapabilityAvailability],
    deadline: Timestamp,
    invoked_at: Timestamp,
    invocation_id: InvocationId,
    limit: SkillPlanLimit,
    principal_id: PrincipalId,
    root_execution_id: ExecutionId,
    session_id: SessionId,
}

impl<'a> SkillPlanningContext<'a> {
    /// Validates parent timing and a canonical availability snapshot.
    ///
    /// # Errors
    ///
    /// Rejects an empty/reached deadline, unsorted or duplicate capability
    /// evidence, or availability evaluated against incoherent clocks.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        invocation_id: InvocationId,
        root_execution_id: ExecutionId,
        principal_id: PrincipalId,
        session_id: SessionId,
        invoked_at: Timestamp,
        deadline: Timestamp,
        now: Timestamp,
        limit: SkillPlanLimit,
        availability: &'a [CapabilityAvailability],
    ) -> Result<Self, SkillPlanningContextError> {
        let duration = deadline
            .checked_duration_since(invoked_at)
            .map_err(SkillPlanningContextError::InvalidDeadline)?;
        if duration.is_zero() {
            return Err(SkillPlanningContextError::EmptyDeadline);
        }
        now.checked_duration_since(invoked_at)
            .map_err(SkillPlanningContextError::InvalidPlanningTime)?;
        if now.as_nanos() >= deadline.as_nanos() {
            return Err(SkillPlanningContextError::DeadlineReached);
        }
        let mut previous = None;
        for evidence in availability {
            evidence
                .evaluated_at()
                .checked_duration_since(now)
                .map_err(SkillPlanningContextError::IncoherentAvailabilityTime)?;
            if evidence.evaluated_at() != now {
                return Err(SkillPlanningContextError::IncoherentAvailabilitySnapshot);
            }
            if let Some(previous_id) = previous {
                if previous_id == evidence.capability_id() {
                    return Err(SkillPlanningContextError::DuplicateCapability(previous_id));
                }
                if previous_id > evidence.capability_id() {
                    return Err(SkillPlanningContextError::UnsortedCapabilities);
                }
            }
            previous = Some(evidence.capability_id());
        }
        Ok(Self {
            availability,
            deadline,
            invoked_at,
            invocation_id,
            limit,
            principal_id,
            root_execution_id,
            session_id,
        })
    }

    /// Returns the invocation identity.
    #[must_use]
    pub const fn invocation_id(self) -> InvocationId {
        self.invocation_id
    }
    /// Returns the parent execution identity.
    #[must_use]
    pub const fn root_execution_id(self) -> ExecutionId {
        self.root_execution_id
    }
    /// Returns the owner principal.
    #[must_use]
    pub const fn principal_id(self) -> PrincipalId {
        self.principal_id
    }
    /// Returns the owner session.
    #[must_use]
    pub const fn session_id(self) -> SessionId {
        self.session_id
    }
    /// Returns when invocation became authoritative.
    #[must_use]
    pub const fn invoked_at(self) -> Timestamp {
        self.invoked_at
    }
    /// Returns the exclusive parent deadline.
    #[must_use]
    pub const fn deadline(self) -> Timestamp {
        self.deadline
    }
    /// Returns the executable-child bound.
    #[must_use]
    pub const fn limit(self) -> SkillPlanLimit {
        self.limit
    }
    /// Returns canonical advisory availability evidence.
    #[must_use]
    pub const fn availability(self) -> &'a [CapabilityAvailability] {
        self.availability
    }
}

/// Side-effect-free skill that produces an immutable bounded plan.
pub trait PlannedSkill {
    /// External typed invocation.
    type Invocation;
    /// Typed intent domain shared by every plan child.
    type Intent;
    /// Named planning failure.
    type Error;

    /// Returns immutable discovery metadata.
    fn descriptor(&self) -> &SkillDescriptor;

    /// Produces a bounded plan without receiving runtime or device handles.
    ///
    /// # Errors
    ///
    /// Returns the implementation's typed planning error.
    fn plan(
        &self,
        invocation: &Self::Invocation,
        context: SkillPlanningContext<'_>,
    ) -> Result<SkillPlan<Self::Intent>, Self::Error>;
}

/// Failure to construct coherent planning evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillPlanningContextError {
    /// Deadline cannot be compared with invocation time.
    InvalidDeadline(TimeError),
    /// Deadline equals invocation time.
    EmptyDeadline,
    /// Planning time precedes or uses another clock than invocation.
    InvalidPlanningTime(TimeError),
    /// Planning began at or after the exclusive deadline.
    DeadlineReached,
    /// Availability time cannot be compared with planning time.
    IncoherentAvailabilityTime(TimeError),
    /// Availability entries were not sampled at one authoritative instant.
    IncoherentAvailabilitySnapshot,
    /// One capability appears more than once.
    DuplicateCapability(CapabilityId),
    /// Capability evidence is not in stable identity order.
    UnsortedCapabilities,
}

impl fmt::Display for SkillPlanningContextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDeadline(error) => write!(formatter, "invalid parent deadline: {error}"),
            Self::EmptyDeadline => formatter.write_str("parent deadline is empty"),
            Self::InvalidPlanningTime(error) => write!(formatter, "invalid planning time: {error}"),
            Self::DeadlineReached => formatter.write_str("parent deadline reached before planning"),
            Self::IncoherentAvailabilityTime(error) => {
                write!(formatter, "incoherent availability time: {error}")
            }
            Self::IncoherentAvailabilitySnapshot => {
                formatter.write_str("availability was not sampled at one coherent time")
            }
            Self::DuplicateCapability(id) => {
                write!(formatter, "duplicate planning capability {id}")
            }
            Self::UnsortedCapabilities => {
                formatter.write_str("planning capabilities are not in deterministic order")
            }
        }
    }
}

impl Error for SkillPlanningContextError {}
