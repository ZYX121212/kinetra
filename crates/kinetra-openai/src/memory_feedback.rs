//! Pure projection of original historical query records for model tools; no IO or authority.
use kinetra_core::{MemoryScope, MemorySearchTerms, TaskDeclaration};
use kinetra_protocol::{MemoryQueryArchive, MemoryQueryOutcome};
use serde::Deserialize;
use serde_json::{Value, json};

/// Exact boundary failure; history is never replaced with healthy empty data.
#[derive(Debug)]
pub enum MemoryFeedbackError {
    /// Oversized bridge data or model projection.
    Capacity,
    /// Foreign task/scope/terms or an authority/freshness claim.
    Binding,
    /// Invalid finite bridge shape or hexadecimal record bytes.
    Shape,
    /// Original canonical query decoding failed.
    Archive(kinetra_protocol::MemoryQueryArchiveError),
    /// JSON encoding/decoding failed.
    Json(serde_json::Error),
}
impl std::fmt::Display for MemoryFeedbackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Memory feedback rejected: {self:?}")
    }
}
impl std::error::Error for MemoryFeedbackError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Archive(e) => Some(e),
            Self::Json(e) => Some(e),
            _ => None,
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bridge {
    memory_query_archive_hex: String,
    historical_record: bool,
    execution_authority: bool,
    #[serde(default)]
    task_prefix: Option<u16>,
    #[serde(default)]
    world_source_count: Option<u64>,
}
/// Strictly decodes the original finite Worker record and projects complete historical metadata.
/// Caller supplies the original authenticated declaration/operator scope and actual model terms.
/// Digest equality is a record reference, never source authentication or a refreshed observation.
/// Performs no file, transport, model, device or actuator operation.
/// # Errors
/// Rejects foreign task/scope/terms, malformed/oversized data and claimed execution authority.
pub fn memory_tool_feedback(
    raw: &str,
    original: &TaskDeclaration,
    scope: MemoryScope,
    terms: &MemorySearchTerms,
) -> Result<String, MemoryFeedbackError> {
    let (bridge, bytes, archive) = decode_bridge(raw)?;
    let request = archive.outcome().request();
    if request.declaration() != original
        || request.terms() != terms.as_str()
        || scope.principal() != original.identity().principal()
    {
        return Err(MemoryFeedbackError::Binding);
    }
    let query = match archive.outcome() {
        MemoryQueryOutcome::Response(response) => {
            if response.scope() != scope {
                return Err(MemoryFeedbackError::Binding);
            }
            let snapshot = response
                .hits()
                .map(|snapshot| {
                    let encoded = kinetra_protocol::MemoryArchive::new(snapshot.clone())
                        .encode()
                        .map_err(|_| MemoryFeedbackError::Shape)?;
                    let envelope: Value =
                        serde_json::from_slice(&encoded).map_err(MemoryFeedbackError::Json)?;
                    serde_json::from_str::<Value>(
                        envelope["payload"]
                            .as_str()
                            .ok_or(MemoryFeedbackError::Shape)?,
                    )
                    .map_err(MemoryFeedbackError::Json)
                })
                .transpose()?;
            json!({"health":format!("{:?}",response.health()),"ordinal":response.ordinal(),"query_ordinal":response.query_ordinal(),"requested_at":format!("{:?}",request.requested_at()),"completed_at":format!("{:?}",response.completed_at()),"wall_elapsed_nanos":response.wall_elapsed().as_nanos(),"conditions":format!("{:?}",response.conditions()),"retention_now":format!("{:?}",response.retention_now()),"snapshot":snapshot,
                "omitted":response.omitted_count(),"exclusions":{"task_scope":response.exclusions().task_scope,"conditions":response.exclusions().conditions,"expired":response.exclusions().expired,"clock_uncertain":response.exclusions().clock_uncertain,"source_missing":response.exclusions().source_missing,"source_corrupt":response.exclusions().source_corrupt,"source_unchecked":response.exclusions().source_unchecked,"keywords":response.exclusions().keywords}})
        }
        MemoryQueryOutcome::Rejected(rejection) => {
            json!({"health":"Rejected","reason":format!("{:?}",rejection.code()),"charge":rejection.charge(),"requested_at":format!("{:?}",request.requested_at()),"rejected_at":format!("{:?}",rejection.at()),"wall_elapsed_nanos":rejection.wall_elapsed().map(|elapsed|elapsed.as_nanos()),"snapshot":null})
        }
    };
    let digest = kinetra_protocol::WorldEpisodeArchive::<4096, 256, 1>::original_bytes_digest(
        &mut bytes.as_slice(),
    )
    .map_err(|_| MemoryFeedbackError::Shape)?;
    let digest: String = digest
        .iter()
        .flat_map(|byte| {
            let digits = b"0123456789abcdef";
            [
                char::from(digits[usize::from(byte >> 4)]),
                char::from(digits[usize::from(byte & 15)]),
            ]
        })
        .collect();
    let result = serde_json::to_string(&json!({"memory_query":query,"query_id":format!("{:032x}",request.query_id().as_u128()),"query_archive_digest":digest,"task_prefix":bridge.task_prefix,"world_source_count":bridge.world_source_count,"historical_record":true,"execution_authority":false,"current_observation":false,"fresh_state_required":true})).map_err(MemoryFeedbackError::Json)?;
    if result.len() > crate::MAX_CONTEXT_BYTES {
        return Err(MemoryFeedbackError::Capacity);
    }
    Ok(result)
}

/// Strict original bridge reopening for independent record association; no IO.
pub(super) fn memory_bridge_archive(raw: &str) -> Result<MemoryQueryArchive, MemoryFeedbackError> {
    Ok(decode_bridge(raw)?.2)
}
fn decode_bridge(raw: &str) -> Result<(Bridge, Vec<u8>, MemoryQueryArchive), MemoryFeedbackError> {
    if raw.len() > 16_384 {
        return Err(MemoryFeedbackError::Capacity);
    }
    let bridge: Bridge = serde_json::from_str(raw).map_err(MemoryFeedbackError::Json)?;
    if !bridge.historical_record
        || bridge.execution_authority
        || bridge.task_prefix.is_some() != bridge.world_source_count.is_some()
    {
        return Err(MemoryFeedbackError::Binding);
    }
    let hex = bridge.memory_query_archive_hex.as_bytes();
    if hex.len() > 15_000 {
        return Err(MemoryFeedbackError::Capacity);
    }
    if !hex.len().is_multiple_of(2)
        || !hex
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    {
        return Err(MemoryFeedbackError::Shape);
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.chunks_exact(2) {
        let digit = |b| if b <= b'9' { b - b'0' } else { b - b'a' + 10 };
        bytes.push(digit(pair[0]) * 16 + digit(pair[1]));
    }
    let archive = MemoryQueryArchive::read_from(&mut bytes.as_slice())
        .map_err(MemoryFeedbackError::Archive)?;
    Ok((bridge, bytes, archive))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::*;
    use kinetra_protocol::*;
    use std::time::Duration;
    fn at(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::simulation(7).expect("task epoch"), n)
    }
    fn realtime(n: u64) -> Timestamp {
        Timestamp::from_nanos(ClockDomain::realtime(1).expect("retention epoch"), n)
    }
    fn scope() -> MemoryScope {
        MemoryScope::new(PrincipalId::from_u128(3), RobotId::new(9).expect("robot")).expect("scope")
    }
    fn declaration() -> TaskDeclaration {
        TaskDeclaration::new(
            TaskIdentity::new(
                TaskId::from_u128(20),
                SessionId::from_u128(21),
                scope().principal(),
                at(0),
                at(1_000_000_000),
            )
            .expect("identity"),
            VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
                .expect("goal"),
            TaskLimits::new(2, 0, 1, 128).expect("original budget"),
        )
        .expect("declaration")
    }
    fn request() -> AgentMemoryQueryRequest {
        AgentMemoryQueryRequest::new(
            CorrelationId::new(44).expect("cause"),
            declaration(),
            at(1_000_000),
            "knowledge",
        )
        .expect("finite request")
    }
    fn record(n: u128) -> MemoryRecord {
        let clock = ClockDomain::simulation(3).expect("old source epoch");
        let time = |n| Timestamp::from_nanos(clock, n);
        let old = TaskIdentity::new(
            TaskId::from_u128(1),
            SessionId::from_u128(2),
            scope().principal(),
            time(0),
            time(100),
        )
        .expect("old source identity");
        let source = MemorySourceReference::new(
            scope(),
            old,
            MemorySourceKind::Task,
            [1; 32],
            StateVersion::new(1),
            time(50),
        )
        .expect("source assertion");
        MemoryRecord::new(
            MemoryId::new(n).expect("record"),
            MemoryRevision::FIRST,
            scope(),
            MemoryKind::Knowledge,
            time(50),
            MemoryRetention::new(realtime(0), realtime(1000)).expect("retention"),
            MemoryEvidence::RecordedFact,
            Some(
                MemoryConditions::new(StateVersion::new(1), SkillRevision::new(3).expect("skill"))
                    .expect("conditions"),
            ),
            "knowledge",
            &[],
            &[source],
        )
        .expect("historical assertion")
    }
    fn completion(records: &[MemoryRecord]) -> AgentMemoryReadCompletion {
        AgentMemoryReadCompletion {
            ordinal: 1,
            query_ordinal: 2,
            completed_at: at(2_000_000),
            wall_elapsed: Duration::from_millis(1),
            conditions: Some(
                MemoryConditions::new(StateVersion::new(1), SkillRevision::new(3).expect("skill"))
                    .expect("conditions"),
            ),
            retention_now: Some(realtime(10)),
            health: AgentMemoryReadHealth::Available,
            hits: Some(
                MemorySnapshot::new(scope(), MemoryRevision::FIRST, records, &[])
                    .expect("snapshot"),
            ),
            omitted: 0,
            exclusions: MemoryExclusions::default(),
        }
    }
    fn response() -> AgentMemoryQueryResponse {
        AgentMemoryQueryResponse::new(request(), scope(), completion(&[record(1)]))
            .expect("bound result")
    }

    fn bridge(outcome: MemoryQueryOutcome) -> String {
        let archive = MemoryQueryArchive::new(outcome).encode().expect("archive");
        let hex: String = archive
            .iter()
            .flat_map(|byte| {
                let digits = b"0123456789abcdef";
                [
                    char::from(digits[usize::from(byte >> 4)]),
                    char::from(digits[usize::from(byte & 15)]),
                ]
            })
            .collect();
        json!({"memory_query_archive_hex":hex,"historical_record":true,"execution_authority":false})
            .to_string()
    }
    #[test]
    fn model_history_projection_retains_complete_records_and_cannot_refresh_state_or_authority() {
        let response = response();
        let raw = bridge(MemoryQueryOutcome::Response(Box::new(response.clone())));
        let result = memory_tool_feedback(
            &raw,
            &declaration(),
            scope(),
            &MemorySearchTerms::new("knowledge").expect("terms"),
        )
        .expect("bound projection");
        let value: Value = serde_json::from_str(&result).expect("json");
        let archive = MemoryArchive::new(response.hits().expect("records").clone())
            .encode()
            .expect("snapshot");
        let envelope: Value = serde_json::from_slice(&archive).expect("envelope");
        let payload: Value = serde_json::from_str(envelope["payload"].as_str().expect("payload"))
            .expect("payload json");
        assert_eq!(value["memory_query"]["snapshot"], payload);
        for (key, flag) in [
            ("historical_record", true),
            ("execution_authority", false),
            ("current_observation", false),
            ("fresh_state_required", true),
        ] {
            assert_eq!(value[key], flag);
        }
        assert_eq!(
            value["query_id"],
            format!("{:032x}", request().query_id().as_u128())
        );
        assert_eq!(
            value["query_archive_digest"]
                .as_str()
                .expect("digest")
                .len(),
            64
        );
        assert!(value.get("memory_query_archive_hex").is_none());
    }
    #[test]
    fn foreign_full_declaration_scope_or_terms_and_authority_are_refused() {
        let raw = bridge(MemoryQueryOutcome::Response(Box::new(response())));
        let terms = MemorySearchTerms::new("knowledge").expect("terms");
        let changed = TaskDeclaration::new(
            declaration().identity(),
            declaration().goal().clone(),
            TaskLimits::new(3, 0, 1, 128).expect("limits"),
        )
        .expect("different budget");
        assert!(memory_tool_feedback(&raw, &changed, scope(), &terms).is_err());
        let foreign =
            MemoryScope::new(scope().principal(), RobotId::new(10).expect("robot")).expect("scope");
        assert!(memory_tool_feedback(&raw, &declaration(), foreign, &terms).is_err());
        assert!(
            memory_tool_feedback(
                &raw,
                &declaration(),
                scope(),
                &MemorySearchTerms::new("other").expect("terms")
            )
            .is_err()
        );
        for (key, value) in [
            ("historical_record", json!(false)),
            ("execution_authority", json!(true)),
            ("directory", json!("/tmp")),
        ] {
            let mut data: Value = serde_json::from_str(&raw).expect("bridge");
            data[key] = value;
            assert!(
                memory_tool_feedback(&data.to_string(), &declaration(), scope(), &terms).is_err()
            );
        }
    }
    #[test]
    fn malformed_oversized_or_trailing_query_records_never_become_healthy_empty() {
        let raw = bridge(MemoryQueryOutcome::Response(Box::new(response())));
        let terms = MemorySearchTerms::new("knowledge").expect("terms");
        let original: Value = serde_json::from_str(&raw).expect("bridge");
        let original_hex = original["memory_query_archive_hex"].as_str().expect("hex");
        for hex in [
            "0".into(),
            "gg".into(),
            original_hex.to_uppercase(),
            format!("{original_hex}00"),
            "00".repeat(7501),
        ] {
            let mut data = original.clone();
            data["memory_query_archive_hex"] = json!(hex);
            assert!(
                memory_tool_feedback(&data.to_string(), &declaration(), scope(), &terms).is_err()
            );
        }
        assert!(memory_tool_feedback(&" ".repeat(16385), &declaration(), scope(), &terms).is_err());
    }
    #[test]
    fn rejected_or_degraded_query_remains_explicit_and_original_charge_survives() {
        let rejected = AgentMemoryQueryRejected::new(
            request(),
            at(2_000_000_000),
            AgentMemoryRejectionCode::Expired,
            Some((1, 2)),
        )
        .expect("expired");
        let raw = bridge(MemoryQueryOutcome::Rejected(Box::new(rejected)));
        let result = memory_tool_feedback(
            &raw,
            &declaration(),
            scope(),
            &MemorySearchTerms::new("knowledge").expect("terms"),
        )
        .expect("recorded rejection");
        let value: Value = serde_json::from_str(&result).expect("json");
        assert_eq!(value["memory_query"]["health"], "Rejected");
        assert_eq!(value["memory_query"]["reason"], "Expired");
        assert_eq!(value["memory_query"]["charge"], json!([1, 2]));
        assert!(value["memory_query"]["snapshot"].is_null());
        let mut completed = completion(&[]);
        completed.health = AgentMemoryReadHealth::Degraded;
        completed.exclusions.source_missing = 1;
        let response =
            AgentMemoryQueryResponse::new(request(), scope(), completed).expect("degraded");
        let result = memory_tool_feedback(
            &bridge(MemoryQueryOutcome::Response(Box::new(response))),
            &declaration(),
            scope(),
            &MemorySearchTerms::new("knowledge").expect("terms"),
        )
        .expect("degradation");
        let value: Value = serde_json::from_str(&result).expect("json");
        assert_eq!(value["memory_query"]["health"], "Degraded");
        assert_eq!(value["memory_query"]["exclusions"]["source_missing"], 1);
    }
}
