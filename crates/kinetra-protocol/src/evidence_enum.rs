use kinetra_core::{
    AuthorityReason, CancellationReason, ExecutionFailureReason, ExecutionStage, FallbackTrigger,
    HealthStatus, LifecycleState, OperatingMode, OrphanBehavior, SafetyReason,
    VerificationConclusion,
};

use crate::{evidence::EvidenceError, wire};

pub(super) fn encode_authority_reason(value: AuthorityReason) -> wire::AuthorityReason {
    match value {
        AuthorityReason::PrincipalUnavailable => wire::AuthorityReason::PrincipalUnavailable,
        AuthorityReason::CapabilityNotAllowed => wire::AuthorityReason::CapabilityNotAllowed,
        AuthorityReason::OperatingMode => wire::AuthorityReason::OperatingMode,
        AuthorityReason::SessionInvalid => wire::AuthorityReason::SessionInvalid,
        AuthorityReason::DeviceScopeUnavailable => wire::AuthorityReason::DeviceScopeUnavailable,
    }
}
pub(super) fn decode_authority_reason(value: i32) -> Result<AuthorityReason, EvidenceError> {
    match wire::AuthorityReason::try_from(value)
        .map_err(|_| EvidenceError::Invalid("authority reason"))?
    {
        wire::AuthorityReason::PrincipalUnavailable => Ok(AuthorityReason::PrincipalUnavailable),
        wire::AuthorityReason::CapabilityNotAllowed => Ok(AuthorityReason::CapabilityNotAllowed),
        wire::AuthorityReason::OperatingMode => Ok(AuthorityReason::OperatingMode),
        wire::AuthorityReason::SessionInvalid => Ok(AuthorityReason::SessionInvalid),
        wire::AuthorityReason::DeviceScopeUnavailable => {
            Ok(AuthorityReason::DeviceScopeUnavailable)
        }
        wire::AuthorityReason::Unspecified => Err(EvidenceError::Invalid("authority reason")),
    }
}

pub(super) fn encode_health(value: HealthStatus) -> wire::HealthStatus {
    match value {
        HealthStatus::Unknown => wire::HealthStatus::Unknown,
        HealthStatus::Healthy => wire::HealthStatus::Healthy,
        HealthStatus::Degraded => wire::HealthStatus::Degraded,
        HealthStatus::Unhealthy => wire::HealthStatus::Unhealthy,
    }
}

pub(super) fn decode_health(value: i32) -> Result<HealthStatus, EvidenceError> {
    match wire::HealthStatus::try_from(value)
        .map_err(|_| EvidenceError::Invalid("health status"))?
    {
        wire::HealthStatus::Unknown => Ok(HealthStatus::Unknown),
        wire::HealthStatus::Healthy => Ok(HealthStatus::Healthy),
        wire::HealthStatus::Degraded => Ok(HealthStatus::Degraded),
        wire::HealthStatus::Unhealthy => Ok(HealthStatus::Unhealthy),
        wire::HealthStatus::Unspecified => Err(EvidenceError::Invalid("health status")),
    }
}

pub(super) fn encode_lifecycle(value: LifecycleState) -> wire::LifecycleState {
    match value {
        LifecycleState::Created => wire::LifecycleState::Created,
        LifecycleState::Starting => wire::LifecycleState::Starting,
        LifecycleState::Running => wire::LifecycleState::Running,
        LifecycleState::Degraded => wire::LifecycleState::Degraded,
        LifecycleState::Failed => wire::LifecycleState::Failed,
        LifecycleState::Stopping => wire::LifecycleState::Stopping,
        LifecycleState::Stopped => wire::LifecycleState::Stopped,
    }
}

pub(super) fn decode_lifecycle(value: i32) -> Result<LifecycleState, EvidenceError> {
    match wire::LifecycleState::try_from(value).map_err(|_| EvidenceError::Invalid("lifecycle"))? {
        wire::LifecycleState::Created => Ok(LifecycleState::Created),
        wire::LifecycleState::Starting => Ok(LifecycleState::Starting),
        wire::LifecycleState::Running => Ok(LifecycleState::Running),
        wire::LifecycleState::Degraded => Ok(LifecycleState::Degraded),
        wire::LifecycleState::Failed => Ok(LifecycleState::Failed),
        wire::LifecycleState::Stopping => Ok(LifecycleState::Stopping),
        wire::LifecycleState::Stopped => Ok(LifecycleState::Stopped),
        wire::LifecycleState::Unspecified => Err(EvidenceError::Invalid("lifecycle")),
    }
}

pub(super) fn encode_mode(value: OperatingMode) -> wire::OperatingMode {
    match value {
        OperatingMode::Manual => wire::OperatingMode::Manual,
        OperatingMode::Assisted => wire::OperatingMode::Assisted,
        OperatingMode::Autonomous => wire::OperatingMode::Autonomous,
        OperatingMode::Maintenance => wire::OperatingMode::Maintenance,
        OperatingMode::EmergencyStopped => wire::OperatingMode::EmergencyStopped,
    }
}

pub(super) fn decode_mode(value: i32) -> Result<OperatingMode, EvidenceError> {
    match wire::OperatingMode::try_from(value)
        .map_err(|_| EvidenceError::Invalid("operating mode"))?
    {
        wire::OperatingMode::Manual => Ok(OperatingMode::Manual),
        wire::OperatingMode::Assisted => Ok(OperatingMode::Assisted),
        wire::OperatingMode::Autonomous => Ok(OperatingMode::Autonomous),
        wire::OperatingMode::Maintenance => Ok(OperatingMode::Maintenance),
        wire::OperatingMode::EmergencyStopped => Ok(OperatingMode::EmergencyStopped),
        wire::OperatingMode::Unspecified => Err(EvidenceError::Invalid("operating mode")),
    }
}

pub(super) fn encode_safety_reason(value: SafetyReason) -> wire::SafetyReason {
    match value {
        SafetyReason::Unauthorized => wire::SafetyReason::Unauthorized,
        SafetyReason::CapabilityUnavailable => wire::SafetyReason::CapabilityUnavailable,
        SafetyReason::FrameMismatch => wire::SafetyReason::FrameMismatch,
        SafetyReason::WorkspaceLimit => wire::SafetyReason::WorkspaceLimit,
        SafetyReason::VelocityLimit => wire::SafetyReason::VelocityLimit,
        SafetyReason::JointLimit => wire::SafetyReason::JointLimit,
        SafetyReason::ThermalLimit => wire::SafetyReason::ThermalLimit,
        SafetyReason::BatteryLimit => wire::SafetyReason::BatteryLimit,
        SafetyReason::StaleState => wire::SafetyReason::StaleState,
        SafetyReason::InvalidStateTime => wire::SafetyReason::InvalidStateTime,
        SafetyReason::DeadlineExceeded => wire::SafetyReason::DeadlineExceeded,
        SafetyReason::WatchdogExpired => wire::SafetyReason::WatchdogExpired,
        SafetyReason::EmergencyStop => wire::SafetyReason::EmergencyStop,
        SafetyReason::InvalidCommand => wire::SafetyReason::InvalidCommand,
        SafetyReason::DeviceUnhealthy => wire::SafetyReason::DeviceUnhealthy,
    }
}

pub(super) fn decode_safety_reason(value: i32) -> Result<SafetyReason, EvidenceError> {
    use wire::SafetyReason as Wire;
    match Wire::try_from(value).map_err(|_| EvidenceError::Invalid("safety reason"))? {
        Wire::Unauthorized => Ok(SafetyReason::Unauthorized),
        Wire::CapabilityUnavailable => Ok(SafetyReason::CapabilityUnavailable),
        Wire::FrameMismatch => Ok(SafetyReason::FrameMismatch),
        Wire::WorkspaceLimit => Ok(SafetyReason::WorkspaceLimit),
        Wire::VelocityLimit => Ok(SafetyReason::VelocityLimit),
        Wire::JointLimit => Ok(SafetyReason::JointLimit),
        Wire::ThermalLimit => Ok(SafetyReason::ThermalLimit),
        Wire::BatteryLimit => Ok(SafetyReason::BatteryLimit),
        Wire::StaleState => Ok(SafetyReason::StaleState),
        Wire::InvalidStateTime => Ok(SafetyReason::InvalidStateTime),
        Wire::DeadlineExceeded => Ok(SafetyReason::DeadlineExceeded),
        Wire::WatchdogExpired => Ok(SafetyReason::WatchdogExpired),
        Wire::EmergencyStop => Ok(SafetyReason::EmergencyStop),
        Wire::InvalidCommand => Ok(SafetyReason::InvalidCommand),
        Wire::DeviceUnhealthy => Ok(SafetyReason::DeviceUnhealthy),
        Wire::Unspecified => Err(EvidenceError::Invalid("safety reason")),
    }
}

pub(super) fn encode_orphan(value: OrphanBehavior) -> wire::OrphanBehavior {
    match value {
        OrphanBehavior::ControlledStop => wire::OrphanBehavior::ControlledStop,
        OrphanBehavior::HoldPosition => wire::OrphanBehavior::HoldPosition,
        OrphanBehavior::SafeStand => wire::OrphanBehavior::SafeStand,
        OrphanBehavior::TorqueOff => wire::OrphanBehavior::TorqueOff,
        OrphanBehavior::OperatorTakeover => wire::OrphanBehavior::OperatorTakeover,
    }
}

pub(super) fn decode_orphan(value: i32) -> Result<OrphanBehavior, EvidenceError> {
    match wire::OrphanBehavior::try_from(value)
        .map_err(|_| EvidenceError::Invalid("orphan behavior"))?
    {
        wire::OrphanBehavior::ControlledStop => Ok(OrphanBehavior::ControlledStop),
        wire::OrphanBehavior::HoldPosition => Ok(OrphanBehavior::HoldPosition),
        wire::OrphanBehavior::SafeStand => Ok(OrphanBehavior::SafeStand),
        wire::OrphanBehavior::TorqueOff => Ok(OrphanBehavior::TorqueOff),
        wire::OrphanBehavior::OperatorTakeover => Ok(OrphanBehavior::OperatorTakeover),
        wire::OrphanBehavior::Unspecified => Err(EvidenceError::Invalid("orphan behavior")),
    }
}

pub(super) fn encode_conclusion(value: VerificationConclusion) -> wire::VerificationConclusion {
    match value {
        VerificationConclusion::Verified => wire::VerificationConclusion::Verified,
        VerificationConclusion::OutcomeMismatch => wire::VerificationConclusion::OutcomeMismatch,
    }
}

pub(super) fn decode_conclusion(value: i32) -> Result<VerificationConclusion, EvidenceError> {
    match wire::VerificationConclusion::try_from(value)
        .map_err(|_| EvidenceError::Invalid("verification conclusion"))?
    {
        wire::VerificationConclusion::Verified => Ok(VerificationConclusion::Verified),
        wire::VerificationConclusion::OutcomeMismatch => {
            Ok(VerificationConclusion::OutcomeMismatch)
        }
        wire::VerificationConclusion::Unspecified => {
            Err(EvidenceError::Invalid("verification conclusion"))
        }
    }
}

pub(super) fn encode_cancellation_reason(value: CancellationReason) -> wire::CancellationReason {
    match value {
        CancellationReason::CallerRequested => wire::CancellationReason::CallerRequested,
        CancellationReason::SessionEnded => wire::CancellationReason::SessionEnded,
        CancellationReason::Superseded => wire::CancellationReason::Superseded,
        CancellationReason::Shutdown => wire::CancellationReason::Shutdown,
    }
}

pub(super) fn decode_cancellation_reason(value: i32) -> Result<CancellationReason, EvidenceError> {
    match wire::CancellationReason::try_from(value)
        .map_err(|_| EvidenceError::Invalid("cancellation reason"))?
    {
        wire::CancellationReason::CallerRequested => Ok(CancellationReason::CallerRequested),
        wire::CancellationReason::SessionEnded => Ok(CancellationReason::SessionEnded),
        wire::CancellationReason::Superseded => Ok(CancellationReason::Superseded),
        wire::CancellationReason::Shutdown => Ok(CancellationReason::Shutdown),
        wire::CancellationReason::Unspecified => Err(EvidenceError::Invalid("cancellation reason")),
    }
}

pub(super) fn encode_fallback_trigger(value: FallbackTrigger) -> wire::FallbackTrigger {
    match value {
        FallbackTrigger::WorldPrecondition => wire::FallbackTrigger::WorldPrecondition,
        FallbackTrigger::PolicyFailure => wire::FallbackTrigger::PolicyFailure,
        FallbackTrigger::CommandSafety => wire::FallbackTrigger::CommandSafety,
        FallbackTrigger::WatchdogExpired => wire::FallbackTrigger::WatchdogExpired,
        FallbackTrigger::PermitReserve => wire::FallbackTrigger::PermitReserve,
        FallbackTrigger::DeadlineExceeded => wire::FallbackTrigger::DeadlineExceeded,
        FallbackTrigger::EmergencyStop => wire::FallbackTrigger::EmergencyStop,
        FallbackTrigger::Cancellation => wire::FallbackTrigger::Cancellation,
        FallbackTrigger::RecordingDegraded => wire::FallbackTrigger::RecordingDegraded,
        FallbackTrigger::ResourceLeaseExpired => wire::FallbackTrigger::ResourceLeaseExpired,
    }
}

pub(super) fn decode_fallback_trigger(value: i32) -> Result<FallbackTrigger, EvidenceError> {
    match wire::FallbackTrigger::try_from(value)
        .map_err(|_| EvidenceError::Invalid("fallback trigger"))?
    {
        wire::FallbackTrigger::WorldPrecondition => Ok(FallbackTrigger::WorldPrecondition),
        wire::FallbackTrigger::PolicyFailure => Ok(FallbackTrigger::PolicyFailure),
        wire::FallbackTrigger::CommandSafety => Ok(FallbackTrigger::CommandSafety),
        wire::FallbackTrigger::WatchdogExpired => Ok(FallbackTrigger::WatchdogExpired),
        wire::FallbackTrigger::PermitReserve => Ok(FallbackTrigger::PermitReserve),
        wire::FallbackTrigger::DeadlineExceeded => Ok(FallbackTrigger::DeadlineExceeded),
        wire::FallbackTrigger::EmergencyStop => Ok(FallbackTrigger::EmergencyStop),
        wire::FallbackTrigger::Cancellation => Ok(FallbackTrigger::Cancellation),
        wire::FallbackTrigger::RecordingDegraded => Ok(FallbackTrigger::RecordingDegraded),
        wire::FallbackTrigger::ResourceLeaseExpired => Ok(FallbackTrigger::ResourceLeaseExpired),
        wire::FallbackTrigger::Unspecified => Err(EvidenceError::Invalid("fallback trigger")),
    }
}

pub(super) fn encode_stage(value: ExecutionStage) -> wire::ExecutionStage {
    match value {
        ExecutionStage::Skill => wire::ExecutionStage::Skill,
        ExecutionStage::Capability => wire::ExecutionStage::Capability,
        ExecutionStage::Requested => wire::ExecutionStage::Requested,
        ExecutionStage::Authority => wire::ExecutionStage::Authority,
        ExecutionStage::IntentSafety => wire::ExecutionStage::IntentSafety,
        ExecutionStage::Permit => wire::ExecutionStage::Permit,
        ExecutionStage::Policy => wire::ExecutionStage::Policy,
        ExecutionStage::Supervisor => wire::ExecutionStage::Supervisor,
        ExecutionStage::CommandSafety => wire::ExecutionStage::CommandSafety,
        ExecutionStage::Dispatch => wire::ExecutionStage::Dispatch,
        ExecutionStage::Acknowledgement => wire::ExecutionStage::Acknowledgement,
        ExecutionStage::Observation => wire::ExecutionStage::Observation,
        ExecutionStage::Verification => wire::ExecutionStage::Verification,
        ExecutionStage::Recording => wire::ExecutionStage::Recording,
    }
}

pub(super) fn decode_stage(value: i32) -> Result<ExecutionStage, EvidenceError> {
    match wire::ExecutionStage::try_from(value)
        .map_err(|_| EvidenceError::Invalid("execution stage"))?
    {
        wire::ExecutionStage::Skill => Ok(ExecutionStage::Skill),
        wire::ExecutionStage::Capability => Ok(ExecutionStage::Capability),
        wire::ExecutionStage::Requested => Ok(ExecutionStage::Requested),
        wire::ExecutionStage::Authority => Ok(ExecutionStage::Authority),
        wire::ExecutionStage::IntentSafety => Ok(ExecutionStage::IntentSafety),
        wire::ExecutionStage::Permit => Ok(ExecutionStage::Permit),
        wire::ExecutionStage::Policy => Ok(ExecutionStage::Policy),
        wire::ExecutionStage::Supervisor => Ok(ExecutionStage::Supervisor),
        wire::ExecutionStage::CommandSafety => Ok(ExecutionStage::CommandSafety),
        wire::ExecutionStage::Dispatch => Ok(ExecutionStage::Dispatch),
        wire::ExecutionStage::Acknowledgement => Ok(ExecutionStage::Acknowledgement),
        wire::ExecutionStage::Observation => Ok(ExecutionStage::Observation),
        wire::ExecutionStage::Verification => Ok(ExecutionStage::Verification),
        wire::ExecutionStage::Recording => Ok(ExecutionStage::Recording),
        wire::ExecutionStage::Unspecified => Err(EvidenceError::Invalid("execution stage")),
    }
}

pub(super) fn encode_failure_reason(value: ExecutionFailureReason) -> wire::ExecutionFailureReason {
    match value {
        ExecutionFailureReason::WorldPreconditionFailed => {
            wire::ExecutionFailureReason::WorldPreconditionFailed
        }
        ExecutionFailureReason::SkillFailed => wire::ExecutionFailureReason::SkillFailed,
        ExecutionFailureReason::CapabilityUnavailable => {
            wire::ExecutionFailureReason::CapabilityUnavailable
        }
        ExecutionFailureReason::DeadlineExceeded => wire::ExecutionFailureReason::DeadlineExceeded,
        ExecutionFailureReason::StateUnavailable => wire::ExecutionFailureReason::StateUnavailable,
        ExecutionFailureReason::AuthorityDenied => wire::ExecutionFailureReason::AuthorityDenied,
        ExecutionFailureReason::IntentRejected => wire::ExecutionFailureReason::IntentRejected,
        ExecutionFailureReason::PolicyFailed => wire::ExecutionFailureReason::PolicyFailed,
        ExecutionFailureReason::CommandRejected => wire::ExecutionFailureReason::CommandRejected,
        ExecutionFailureReason::PermitInvalid => wire::ExecutionFailureReason::PermitInvalid,
        ExecutionFailureReason::DeviceFailed => wire::ExecutionFailureReason::DeviceFailed,
        ExecutionFailureReason::AcknowledgementMissing => {
            wire::ExecutionFailureReason::AcknowledgementMissing
        }
        ExecutionFailureReason::ObservationInvalid => {
            wire::ExecutionFailureReason::ObservationInvalid
        }
        ExecutionFailureReason::VerificationInvalid => {
            wire::ExecutionFailureReason::VerificationInvalid
        }
        ExecutionFailureReason::RecordingDegraded => {
            wire::ExecutionFailureReason::RecordingDegraded
        }
        ExecutionFailureReason::FallbackUnavailable => {
            wire::ExecutionFailureReason::FallbackUnavailable
        }
        ExecutionFailureReason::FallbackFailed => wire::ExecutionFailureReason::FallbackFailed,
    }
}

pub(super) fn decode_failure_reason(value: i32) -> Result<ExecutionFailureReason, EvidenceError> {
    use wire::ExecutionFailureReason as Wire;
    match Wire::try_from(value).map_err(|_| EvidenceError::Invalid("execution failure reason"))? {
        Wire::WorldPreconditionFailed => Ok(ExecutionFailureReason::WorldPreconditionFailed),
        Wire::SkillFailed => Ok(ExecutionFailureReason::SkillFailed),
        Wire::CapabilityUnavailable => Ok(ExecutionFailureReason::CapabilityUnavailable),
        Wire::DeadlineExceeded => Ok(ExecutionFailureReason::DeadlineExceeded),
        Wire::StateUnavailable => Ok(ExecutionFailureReason::StateUnavailable),
        Wire::AuthorityDenied => Ok(ExecutionFailureReason::AuthorityDenied),
        Wire::IntentRejected => Ok(ExecutionFailureReason::IntentRejected),
        Wire::PolicyFailed => Ok(ExecutionFailureReason::PolicyFailed),
        Wire::CommandRejected => Ok(ExecutionFailureReason::CommandRejected),
        Wire::PermitInvalid => Ok(ExecutionFailureReason::PermitInvalid),
        Wire::DeviceFailed => Ok(ExecutionFailureReason::DeviceFailed),
        Wire::AcknowledgementMissing => Ok(ExecutionFailureReason::AcknowledgementMissing),
        Wire::ObservationInvalid => Ok(ExecutionFailureReason::ObservationInvalid),
        Wire::VerificationInvalid => Ok(ExecutionFailureReason::VerificationInvalid),
        Wire::RecordingDegraded => Ok(ExecutionFailureReason::RecordingDegraded),
        Wire::FallbackUnavailable => Ok(ExecutionFailureReason::FallbackUnavailable),
        Wire::FallbackFailed => Ok(ExecutionFailureReason::FallbackFailed),
        Wire::Unspecified => Err(EvidenceError::Invalid("execution failure reason")),
    }
}
