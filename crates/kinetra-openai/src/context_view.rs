//! Readable scalar guide to complete Context data; original assembly only.
use kinetra_core::{ContextMemoryEntry, ContextPacket, ContextRobotState, Timestamp};
use serde_json::{Value, json};
pub(super) fn timestamp(at: Timestamp) -> Value {
    json!({"clock_kind":format!("{:?}",at.domain().kind()),"clock_id":format!("{:032x}",at.domain().id().get()),"nanos":at.as_nanos()})
}
pub(super) fn decision_view(packet: &ContextPacket) -> Value {
    let original = packet.original();
    let progress = packet.progress();
    let limits = original.limits();
    let usage = progress.usage();
    let omissions = packet.omissions();
    let world=packet.world().iter().map(|entity| {
        let record=entity.selection().record();let pose=record.geometry().pose();
        json!({"entity_id":format!("{:032x}",record.entity_id().as_u128()),"class":format!("{:?}",record.class()),
            "frame_id":format!("{:032x}",pose.frame().as_u128()),"x_meters":pose.x_meters(),"y_meters":pose.y_meters(),"heading_radians":pose.heading_radians(),
            "confidence":record.confidence().get(),"source_id":format!("{:032x}",record.source().as_u128()),"version":record.version().get(),
            "observed_at":timestamp(record.observed_at()),"valid_until":timestamp(record.valid_until()),"scene_revision":entity.selection().scene_revision().get(),
            "temporal_at_assembly":format!("{:?}",entity.temporal()),"frame_status":format!("{:?}",entity.frame()),"confidence_status":format!("{:?}",entity.confidence()),"scene_status":format!("{:?}",entity.scene())})
    }).collect::<Vec<_>>();
    let capabilities=packet.capabilities().iter().enumerate().map(|(index,c)|json!({
        "capability_id":format!("{:032x}",c.availability().capability_id().as_u128()),"status_at_assembly":format!("{:?}",c.status_at(packet.assembled_at())),
        "complete_record":format!("/context_query/packet/body/capabilities/{index}")
    })).collect::<Vec<_>>();
    let receipts=packet.receipts().iter().enumerate().map(|(index,r)|json!({
        "execution_id":format!("{:032x}",r.execution().as_u128()),"outcome":format!("{:?}",r.outcome()),
        "complete_record":format!("/context_query/packet/body/receipts/{index}")
    })).collect::<Vec<_>>();
    let memory=packet.memory().entries().iter().enumerate().map(|(index,e)|match e {
        ContextMemoryEntry::Historical {record,usage}=>json!({"kind":"Historical","id":format!("{:032x}",record.id().get()),"revision":record.revision().get(),"usage":format!("{:?}",usage),"complete_record":format!("/context_query/packet/body/history/entries/{index}")}),
        ContextMemoryEntry::Excluded {id,revision,reason}=>json!({"kind":"Excluded","id":format!("{:032x}",id.get()),"revision":revision.get(),"reason":format!("{:?}",reason),"complete_record":format!("/context_query/packet/body/history/entries/{index}")})
    }).collect::<Vec<_>>();
    json!({"original_task_id":format!("{:032x}",original.identity().id().as_u128()),
        "goal":{"targets":original.goal().targets().iter().map(|id|format!("{:032x}",id.as_u128())).collect::<Vec<_>>(),"home":format!("{:032x}",original.goal().home().as_u128())},
        "original_limits":{"motions":limits.motion_attempts(),"recoveries":limits.recoveries(),"model_calls":limits.model_calls(),"queries":limits.queries(),"searches":limits.searches(),"candidates":limits.candidates(),"trials":limits.trials()},
        "usage":{"motions":usage.motions,"recoveries":usage.recoveries,"model_calls":usage.model_calls,"queries":usage.queries,"memory_queries":usage.memory_queries,"searches":usage.searches,"candidates":usage.candidates,"trials":usage.trials},
        "phase":format!("{:?}",progress.phase()),"visited":progress.visited().iter().map(|id|format!("{:032x}",id.as_u128())).collect::<Vec<_>>(),
        "active_plan":progress.active_plan().map(|_|"/context_query/packet/body/progress/active"),"robot":robot(packet),"world":world,
        "capabilities":capabilities,"receipts":receipts,"memory_health":format!("{:?}",packet.memory().health()),"memory_entries":memory,
        "omissions":{"world":omissions.world,"capabilities":omissions.capabilities,"receipts":omissions.receipts,"receipt_sources_missing":omissions.receipt_sources_missing,"receipt_sources_corrupt":omissions.receipt_sources_corrupt,"receipt_sources_unchecked":omissions.receipt_sources_unchecked},
        "missing_goal_observations":packet.missing_goal_observations(),"observations_are_at_original_assembly":true,"complete_data":"/context_query/packet"})
}
fn robot(packet: &ContextPacket) -> Value {
    let Some(robot) = packet.robot() else {
        return Value::Null;
    };
    let (kind, device, source, version, observed, until, scalars) = match robot {
        ContextRobotState::Motion(s) => {
            let p = s.state().pose();
            let v = s.state().velocity();
            (
                "Motion",
                s.state().device_id(),
                s.source(),
                s.version(),
                s.observed_at(),
                s.valid_until(),
                json!({"pose":{"frame_id":format!("{:032x}",p.frame().as_u128()),"x_meters":p.x_meters(),"y_meters":p.y_meters(),"heading_radians":p.heading_radians()},"velocity":{"frame_id":format!("{:032x}",v.frame().as_u128()),"x_meters_per_second":v.x_meters_per_second(),"y_meters_per_second":v.y_meters_per_second(),"yaw_radians_per_second":v.yaw_radians_per_second()}}),
            )
        }
        ContextRobotState::Joint(s) => (
            "Joint",
            s.state().device_id(),
            s.source(),
            s.version(),
            s.observed_at(),
            s.valid_until(),
            json!({"position_radians":s.state().position().radians(),"velocity_radians_per_second":s.state().velocity().radians_per_second(),"current_amperes":s.state().current().amperes()}),
        ),
        ContextRobotState::Gripper(s) => (
            "Gripper",
            s.state().device_id(),
            s.source(),
            s.version(),
            s.observed_at(),
            s.valid_until(),
            json!({"width_millimetres":s.state().width().millimetres(),"force_newtons":s.state().force().newtons(),"velocity_millimetres_per_second":s.state().velocity().millimetres_per_second(),"contact":s.state().contact()}),
        ),
    };
    json!({"kind":kind,"device_id":format!("{:032x}",device.as_u128()),"source_id":format!("{:032x}",source.as_u128()),"version":version.get(),"observed_at":timestamp(observed),"valid_until":timestamp(until),"state":scalars,"temporal_at_assembly":packet.robot_temporal().map(|s|format!("{s:?}")),"frame_status":packet.robot_frame().map(|s|format!("{s:?}")),"complete_record":"/context_query/packet/body/robot"})
}

// v3 preserves every scalar field while sharing only values equal in all rows.
// Time, frame and source fields with different values remain separate columns.
pub(super) fn shared_decision_view(
    packet: &ContextPacket,
) -> Result<Value, super::ContextFeedbackError> {
    let mut view = decision_view(packet);
    let rows = view["world"]
        .as_array()
        .ok_or(super::ContextFeedbackError::Shape)?;
    view["world"] = shared_rows(rows)?;
    Ok(view)
}
pub(super) fn shared_rows(rows: &[Value]) -> Result<Value, super::ContextFeedbackError> {
    let mut shared = serde_json::Map::new();
    let mut columns = Vec::new();
    if let Some(first) = rows.first() {
        let first = first
            .as_object()
            .ok_or(super::ContextFeedbackError::Shape)?;
        if rows.iter().any(|row| {
            row.as_object()
                .is_none_or(|object| object.keys().ne(first.keys()))
        }) {
            return Err(super::ContextFeedbackError::Shape);
        }
        for (key, value) in first {
            if rows.iter().all(|row| row.get(key) == Some(value)) {
                shared.insert(key.clone(), value.clone());
            } else {
                columns.push(key.clone());
            }
        }
    }
    let values: Vec<Vec<Value>> = rows
        .iter()
        .map(|row| columns.iter().map(|key| row[key].clone()).collect())
        .collect();
    Ok(
        json!({"encoding":"shared-fields-and-rows-v1","shared":shared,"columns":columns,"rows":values}),
    )
}
