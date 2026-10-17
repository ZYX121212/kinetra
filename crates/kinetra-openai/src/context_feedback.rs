//! Pure complete Context-query projection for a model; no IO, refreshed state or authority.
use kinetra_core::{MemoryScope, TaskDeclaration};
use kinetra_protocol::{ContextQueryArchive, ContextQueryOutcome};
use serde::Deserialize;
use serde_json::{Value, json};
#[path = "context_compact.rs"]
mod compact;
#[path = "context_view.rs"]
mod view;
#[derive(Clone, Copy)]
enum Projection {
    LegacyDebug,
    TypedV2,
    TypedV3,
}
/// Explicit projection failure; rejected/unavailable data is never replaced with empty success.
#[derive(Debug)]
pub enum ContextFeedbackError {
    /// Bridge/result exceeds its finite byte budget.
    Capacity,
    /// Full task, independently selected scope or authority flags differ.
    Binding,
    /// Hex or complete original Context body has an invalid shape.
    Shape,
    /// Full canonical query archive could not be reopened.
    Archive(kinetra_protocol::ContextQueryArchiveError),
    /// JSON bridge/body/result is invalid.
    Json(serde_json::Error),
}
impl std::fmt::Display for ContextFeedbackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Context feedback rejected: {self:?}")
    }
}
impl std::error::Error for ContextFeedbackError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Archive(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bridge {
    context_query_archive_hex: String,
    historical_record: bool,
    execution_authority: bool,
    #[serde(default)]
    task_prefix: Option<u16>,
    #[serde(default)]
    world_source_count: Option<u64>,
}
/// Projects complete original Context data in a lossless versioned compact representation.
/// Includes a scalar decision guide and original whole-query digest; all packet fields remain.
/// The caller supplies the original authenticated task and operator-selected robot scope.
/// Original Current assessments describe assembly time only; all reopened data remains history.
/// This neither authenticates source files nor renews observations/permissions or executes tools.
/// # Errors
/// Rejects malformed/oversized/foreign archives and bridge authority/freshness claims.
pub fn context_tool_feedback(
    raw: &str,
    original: &TaskDeclaration,
    scope: MemoryScope,
) -> Result<String, ContextFeedbackError> {
    project(raw, original, scope, Projection::TypedV3)
}
/// Reconstructs complete original packet JSON data from a known bounded projection.
/// Clock domains, bytes and scalar values are restored exactly; no time is sampled.
/// This does not authenticate a query/source, restore a state snapshot or grant authority.
/// # Errors
/// Rejects unknown encoding, malformed references/hex and excessive bytes/depth/clock table.
pub fn original_context_packet(packet: &Value) -> Result<Value, ContextFeedbackError> {
    compact::unpack(packet)
}
pub(super) fn projected_context_matches(
    raw: &str,
    original: &TaskDeclaration,
    scope: MemoryScope,
    body: &str,
) -> Result<bool, ContextFeedbackError> {
    if body.len() > crate::MAX_CONTEXT_BYTES {
        return Err(ContextFeedbackError::Capacity);
    }
    let parsed = crate::json::decode(body.as_bytes()).map_err(|_| ContextFeedbackError::Shape)?;
    let projection = match parsed.get("context_projection") {
        None => Projection::LegacyDebug,
        Some(value) if value == "complete-typed-v2" => Projection::TypedV2,
        Some(value) if value == "complete-typed-v3" => Projection::TypedV3,
        Some(_) => return Err(ContextFeedbackError::Shape),
    };
    Ok(project(raw, original, scope, projection)? == body)
}
#[cfg(test)]
pub(super) fn typed_v2_context_tool_feedback(
    raw: &str,
    original: &TaskDeclaration,
    scope: MemoryScope,
) -> Result<String, ContextFeedbackError> {
    project(raw, original, scope, Projection::TypedV2)
}
#[cfg(test)]
pub(super) fn legacy_context_tool_feedback(
    raw: &str,
    original: &TaskDeclaration,
    scope: MemoryScope,
) -> Result<String, ContextFeedbackError> {
    project(raw, original, scope, Projection::LegacyDebug)
}
fn project(
    raw: &str,
    original: &TaskDeclaration,
    scope: MemoryScope,
    projection: Projection,
) -> Result<String, ContextFeedbackError> {
    let (bridge, bytes, archive) = decode(raw)?;
    let request = archive.outcome().request();
    if request.declaration() != original || scope.principal() != original.identity().principal() {
        return Err(ContextFeedbackError::Binding);
    }
    let query = match archive.outcome() {
        ContextQueryOutcome::Response(response) => {
            if response.archive().recorded_packet().scope() != scope {
                return Err(ContextFeedbackError::Binding);
            }
            let encoded =
                kinetra_protocol::ContextArchive::new(response.archive().recorded_packet().clone())
                    .encode()
                    .map_err(|_| ContextFeedbackError::Shape)?;
            // Normalize the complete decoded assertions to the unchanged v1 DTO for models.
            // Transport v2 dictionaries are not domain fields. The query reference still binds
            // the exact original transport bytes; no observation or timestamp is renewed.
            let payload: Value =
                serde_json::from_slice(encoded.get(48..).ok_or(ContextFeedbackError::Shape)?)
                    .map_err(ContextFeedbackError::Json)?;
            json!({"health":"Recorded","ordinal":response.ordinal(),"requested_at":stamp(projection,request.requested_at()),"assembled_at":stamp(projection,response.archive().recorded_packet().assembled_at()),"wall_elapsed_nanos":response.wall_elapsed().as_nanos(),"packet":match projection {Projection::LegacyDebug=>payload,Projection::TypedV2=>compact::pack(&payload)?,Projection::TypedV3=>compact::pack_world(&payload)?},"decision_view":match projection {Projection::LegacyDebug=>decision_view(response.archive().recorded_packet()),Projection::TypedV2=>view::decision_view(response.archive().recorded_packet()),Projection::TypedV3=>view::shared_decision_view(response.archive().recorded_packet())?}})
        }
        ContextQueryOutcome::Rejected(rejection) => {
            json!({"health":"Rejected","reason":format!("{:?}",rejection.code()),"ordinal":rejection.ordinal(),"requested_at":stamp(projection,request.requested_at()),"rejected_at":stamp(projection,rejection.at()),"wall_elapsed_nanos":rejection.wall_elapsed().map(|elapsed|elapsed.as_nanos()),"packet":null})
        }
    };
    let (_, digest) =
        ContextQueryArchive::decode_with_digest(&bytes).map_err(ContextFeedbackError::Archive)?;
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
    let mut result = json!({"context_query":query,"context_id":format!("{:032x}",request.context_id().get()),"query_archive_digest":digest,"task_prefix":bridge.task_prefix,"world_source_count":bridge.world_source_count,"historical_record":true,"execution_authority":false,"current_observation":false,"fresh_state_required":true});
    if matches!(projection, Projection::TypedV2) {
        result["context_projection"] = json!("complete-typed-v2");
    } else if matches!(projection, Projection::TypedV3) {
        result["context_projection"] = json!("complete-typed-v3");
    }
    let result = serde_json::to_string(&result).map_err(ContextFeedbackError::Json)?;
    if result.len() > crate::MAX_CONTEXT_BYTES {
        return Err(ContextFeedbackError::Capacity);
    }
    Ok(result)
}
fn stamp(projection: Projection, at: kinetra_core::Timestamp) -> Value {
    match projection {
        Projection::LegacyDebug => json!(format!("{at:?}")),
        Projection::TypedV2 | Projection::TypedV3 => view::timestamp(at),
    }
}
pub(super) fn context_bridge_archive(
    raw: &str,
) -> Result<ContextQueryArchive, ContextFeedbackError> {
    Ok(decode(raw)?.2)
}
fn decode(raw: &str) -> Result<(Bridge, Vec<u8>, ContextQueryArchive), ContextFeedbackError> {
    if raw.len() > 16_384 {
        return Err(ContextFeedbackError::Capacity);
    }
    let bridge: Bridge = serde_json::from_str(raw).map_err(ContextFeedbackError::Json)?;
    if !bridge.historical_record
        || bridge.execution_authority
        || bridge.task_prefix.is_some() != bridge.world_source_count.is_some()
    {
        return Err(ContextFeedbackError::Binding);
    }
    let hex = bridge.context_query_archive_hex.as_bytes();
    if hex.len() > 15_000 {
        return Err(ContextFeedbackError::Capacity);
    }
    if !hex.len().is_multiple_of(2)
        || !hex
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
    {
        return Err(ContextFeedbackError::Shape);
    }
    let bytes = hex
        .chunks_exact(2)
        .map(|pair| {
            let digit = |b| if b <= b'9' { b - b'0' } else { b - b'a' + 10 };
            digit(pair[0]) * 16 + digit(pair[1])
        })
        .collect::<Vec<_>>();
    let archive = ContextQueryArchive::read_from(&mut bytes.as_slice())
        .map_err(ContextFeedbackError::Archive)?;
    Ok((bridge, bytes, archive))
}

fn decision_view(packet: &kinetra_core::ContextPacket) -> Value {
    let original = packet.original();
    let progress = packet.progress();
    let world=packet.world().iter().map(|entity| {
        let record=entity.selection().record();
        let pose=record.geometry().pose();
        json!({"entity_id":format!("{:032x}",record.entity_id().as_u128()),"class":format!("{:?}",record.class()),"geometry":format!("{:?}",record.geometry()),"frame_id":format!("{:032x}",pose.frame().as_u128()),"x_meters":pose.x_meters(),"y_meters":pose.y_meters(),"heading_radians":pose.heading_radians(),"confidence":record.confidence().get(),"source_id":format!("{:032x}",record.source().as_u128()),"version":record.version().get(),"observed_at":format!("{:?}",record.observed_at()),"valid_until":format!("{:?}",record.valid_until()),"scene_revision":entity.selection().scene_revision().get(),"temporal_at_assembly":format!("{:?}",entity.temporal()),"frame_status":format!("{:?}",entity.frame()),"confidence_status":format!("{:?}",entity.confidence()),"scene_status":format!("{:?}",entity.scene())})
    }).collect::<Vec<_>>();
    json!({"original_task_id":format!("{:032x}",original.identity().id().as_u128()),"goal":{"targets":original.goal().targets().iter().map(|id|format!("{:032x}",id.as_u128())).collect::<Vec<_>>(),"home":format!("{:032x}",original.goal().home().as_u128())},"original_limits":format!("{:?}",original.limits()),"phase":format!("{:?}",progress.phase()),"visited":progress.visited().iter().map(|id|format!("{:032x}",id.as_u128())).collect::<Vec<_>>(),"usage":format!("{:?}",progress.usage()),"active_plan":format!("{:?}",progress.active_plan()),"robot":format!("{:?}",packet.robot()),"robot_temporal_at_assembly":format!("{:?}",packet.robot_temporal()),"robot_frame":format!("{:?}",packet.robot_frame()),"world":world,"capabilities":format!("{:?}",packet.capabilities()),"receipts":format!("{:?}",packet.receipts()),"memory_health":format!("{:?}",packet.memory().health()),"memory_entries":format!("{:?}",packet.memory().entries()),"omissions":format!("{:?}",packet.omissions()),"missing_goal_observations":packet.missing_goal_observations(),"observations_are_at_original_assembly":true})
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetra_core::*;
    use kinetra_protocol::{
        AgentContextQueryRejected, AgentContextQueryRequest, AgentContextRejectionCode,
    };
    #[test]
    fn original_charged_context_refusal_is_explicit_and_keeps_complete_task_binding() {
        let clock = ClockDomain::simulation(2).expect("test epoch");
        let at = |n| Timestamp::from_nanos(clock, n);
        let principal = PrincipalId::from_u128(3);
        let identity = TaskIdentity::new(
            TaskId::from_u128(20),
            SessionId::from_u128(21),
            principal,
            at(0),
            at(1_000_000_000),
        )
        .expect("original task");
        let declaration = TaskDeclaration::new(
            identity,
            VisitAndReturnGoal::new(&[WorldEntityId::from_u128(4)], WorldEntityId::from_u128(5))
                .expect("goal"),
            TaskLimits::new(2, 0, 1, 128).expect("original limits"),
        )
        .expect("declaration");
        let request = AgentContextQueryRequest::new(
            ContextId::new(44).expect("cause"),
            declaration.clone(),
            at(1_000_000),
        )
        .expect("original request");
        let rejected = AgentContextQueryRejected::new(
            request,
            at(102_000_000),
            AgentContextRejectionCode::Expired,
            Some(1),
            Some(std::time::Duration::from_millis(101)),
        )
        .expect("charged original refusal");
        let archive = ContextQueryArchive::new(ContextQueryOutcome::Rejected(Box::new(rejected)));
        let bytes = archive.encode().expect("full original record");
        let hex = bytes
            .iter()
            .flat_map(|byte| {
                let digits = b"0123456789abcdef";
                [
                    char::from(digits[usize::from(byte >> 4)]),
                    char::from(digits[usize::from(byte & 15)]),
                ]
            })
            .collect::<String>();
        let raw=json!({"context_query_archive_hex":hex,"historical_record":true,"execution_authority":false}).to_string();
        let scope =
            MemoryScope::new(principal, RobotId::new(77).expect("operator robot")).expect("scope");
        let value: Value = serde_json::from_str(
            &context_tool_feedback(&raw, &declaration, scope).expect("truthful original rejection"),
        )
        .expect("projection");
        assert_eq!(value["context_query"]["health"], "Rejected");
        assert_eq!(value["context_query"]["reason"], "Expired");
        assert_eq!(value["context_query"]["ordinal"], 1);
        assert!(value["context_query"]["packet"].is_null());
        assert_eq!(value["fresh_state_required"], true);
        let changed = TaskDeclaration::new(
            identity,
            declaration.goal().clone(),
            TaskLimits::new(2, 0, 1, 127).expect("changed limits"),
        )
        .expect("same identity different complete task");
        assert!(context_tool_feedback(&raw, &changed, scope).is_err());
    }
}

#[cfg(test)]
#[path = "context_compact_tests.rs"]
mod compact_tests;
