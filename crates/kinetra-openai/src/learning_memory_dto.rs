//! Closed DTOs for the independently selected local learning-memory profile.
use serde::Deserialize;
use serde_json::Value;
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Limits {
    pub model_calls: u16,
    pub motions: u16,
    pub queries: u16,
    pub recoveries: u16,
    pub searches: u16,
    pub candidates: u16,
    pub trials: u16,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bootstrap {
    pub session: String,
    pub task_id: String,
    pub session_id: String,
    pub principal_id: String,
    pub clock_kind: String,
    pub clock_id: String,
    pub declared_at_nanos: u64,
    pub deadline_nanos: u64,
    pub learning_memory_profile: String,
    pub evidence_directory: String,
    pub goal: String,
    pub duration_ms: u64,
    pub minimum_cues: usize,
    pub memory_enabled: bool,
    pub memory_maximum_queries: u16,
    pub original_limits: Limits,
    pub host_deadline_seconds: u64,
    pub simulation_deadline_seconds: u64,
    pub video_learning: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Envelope {
    pub version: u32,
    pub payload: String,
    pub sha256: [u8; 32],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(super) enum Health {
    Available,
    Disabled,
    Unavailable,
    Expired,
    Cancelled,
    Capacity,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    pub profile: String,
    pub historical_only: Flag<true>,
    pub caller_delivery_verified: Flag<false>,
    pub execution_authority: Flag<false>,
    pub new_execution: Flag<false>,
    pub principal_id: String,
    pub query_id: String,
    pub task_id: String,
    pub session_id: String,
    pub clock_id: String,
    pub clock_kind: String,
    pub declared_at_nanos: u64,
    pub task_deadline_nanos: u64,
    pub duration_ms: u64,
    pub minimum_cues: usize,
    pub original_limits: Limits,
    pub query: String,
    pub requested_at_nanos: u64,
    pub memory_ordinal: u16,
    pub query_ordinal: u16,
    pub body_version: u64,
    pub skill_revision: u64,
    pub health: Health,
    pub completed_at_nanos: u64,
    pub robot_id: Option<String>,
    pub retention_now_nanos: Option<u64>,
    pub retention_clock_kind: Option<String>,
    pub retention_clock_id: Option<String>,
    pub deadline_nanos: Option<u64>,
    pub memory_archive_hex: Option<String>,
    pub omitted_count: Option<usize>,
    pub exclusions: Option<Exclusions>,
    pub reason: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Exclusions {
    pub task_scope: usize,
    pub conditions: usize,
    pub expired: usize,
    pub clock_uncertain: usize,
    pub source_missing: usize,
    pub source_corrupt: usize,
    pub source_unchecked: usize,
    pub keywords: usize,
}
impl Exclusions {
    pub(super) fn total(&self) -> Option<usize> {
        [
            self.task_scope,
            self.conditions,
            self.expired,
            self.clock_uncertain,
            self.source_missing,
            self.source_corrupt,
            self.source_unchecked,
            self.keywords,
        ]
        .into_iter()
        .try_fold(0usize, usize::checked_add)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Status {
    pub phase: String,
    pub candidate_revision: u64,
    pub task_completed: bool,
    pub continuation_blocked_by: Option<Value>,
    pub model_calls: u16,
    pub candidates: u16,
    pub trials: u16,
    pub queries: u16,
    pub motions: u16,
    pub simulation_time_nanos: u64,
}

pub(super) struct Flag<const EXPECTED: bool>(bool);
impl<const EXPECTED: bool> Flag<EXPECTED> {
    pub(super) const fn get(&self) -> bool {
        self.0
    }
}
impl<'de, const EXPECTED: bool> serde::Deserialize<'de> for Flag<EXPECTED> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = bool::deserialize(d)?;
        if value != EXPECTED {
            return Err(serde::de::Error::custom("invalid prepared-history flag"));
        }
        Ok(Self(value))
    }
}
