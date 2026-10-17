//! Finite planning-observation provenance. No permission or refreshed observation.
use super::super::{AutonomousSim, OwnerError, setup};
use kinetra_core::{PlanarPose, StateSnapshot, Timestamp, WorldEntityGeometry};
use serde_json::json;

pub(super) fn project(
    owner: &AutonomousSim,
    snapshot: &StateSnapshot<PlanarPose>,
    checked: Timestamp,
) -> Result<String, OwnerError> {
    setup::build(
        "planning state freshness",
        snapshot.require_fresh_at(checked),
    )?;
    let view = setup::build("planning scene freshness", owner.catalog.read_view(checked))?;
    if snapshot.version().get() != owner.state_version
        || view.scene_revision().get() != owner.world_version
    {
        return Err(OwnerError::Scope);
    }
    let entities = owner.entities().map(|id| {
        let record = view.get(id).ok_or(OwnerError::Scope)?;
        if record.observed_at().domain() != checked.domain()
            || record.geometry().frame() != snapshot.state().frame()
        {
            return Err(OwnerError::Scope);
        }
        Ok(json!({
            "entity_id":format!("{:032x}",id.as_u128()),
            "version":record.version().get(),
            "source_id":format!("{:032x}",record.source().as_u128()),
            "observed_at_nanos":record.observed_at().as_nanos(),
            "valid_until_nanos":record.valid_until().as_nanos(),
            "confidence":record.confidence().get(),
            "geometry":geometry(record.geometry())
        }))
    });
    let [a, b, c] = entities;
    let body = json!({
        "clock_id":format!("{:032x}",checked.domain().id().get()),
        "clock_kind":format!("{:?}",checked.domain().kind()),
        "evaluated_at_nanos":checked.as_nanos(),
        "validity_at_query":"fresh",
        "execution_authority":false,
        "frame_id":format!("{:032x}",snapshot.state().frame().as_u128()),
        "robot_state":{
            "pose":pose(snapshot.state()),
            "version":snapshot.version().get(),
            "source_id":format!("{:032x}",snapshot.source().as_u128()),
            "observed_at_nanos":snapshot.observed_at().as_nanos(),
            "valid_until_nanos":snapshot.valid_until().as_nanos()
        },
        "scene_revision":view.scene_revision().get(),
        "entities":[a?,b?,c?]
    })
    .to_string();
    if body.len() > 4096 {
        return Err(OwnerError::Scope);
    }
    Ok(body)
}

// These are original finite planar data, never actuator arguments or a transform.
fn pose(value: &PlanarPose) -> serde_json::Value {
    json!({"x_meters":value.x_meters(),"y_meters":value.y_meters(),
        "heading_radians":value.heading_radians()})
}
fn geometry(value: WorldEntityGeometry) -> serde_json::Value {
    match value {
        WorldEntityGeometry::Point { pose: center } => json!({"kind":"point","pose":pose(&center)}),
        WorldEntityGeometry::Box {
            pose: center,
            half_extent_x_meters,
            half_extent_y_meters,
        } => json!({"kind":"box","pose":pose(&center),
                "half_extent_x_meters":half_extent_x_meters,
                "half_extent_y_meters":half_extent_y_meters}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autonomous_sim::tests::{at, owner};
    use std::time::Duration;
    #[test]
    fn planning_metadata_preserves_original_source_time_frame_versions_and_no_authority() {
        let mut owner = owner();
        owner
            .refresh_world(at(0), Duration::from_secs(30))
            .expect("truth");
        let snapshot = owner.snapshot(at(10_000_000)).expect("original pose");
        let before = owner.source.events().len();
        let body: serde_json::Value = serde_json::from_str(
            &project(&owner, &snapshot, at(20_000_000)).expect("original provenance"),
        )
        .expect("body");
        assert_eq!(body["evaluated_at_nanos"], 20_000_000);
        assert_eq!(body["robot_state"]["observed_at_nanos"], 10_000_000);
        assert_eq!(body["robot_state"]["valid_until_nanos"], 60_000_000);
        assert_eq!(body["clock_kind"], "Simulation");
        assert_eq!(body["robot_state"]["pose"], pose(snapshot.state()));
        assert_eq!(body["execution_authority"], false);
        assert_eq!(body["scene_revision"], owner.world_version);
        let entities = body["entities"].as_array().expect("bounded entities");
        assert_eq!(entities.len(), 3);
        for (entity, id) in entities.iter().zip(owner.entities()) {
            let record = owner.catalog.get(id).expect("source entity");
            assert_eq!(
                entity["source_id"],
                format!("{:032x}", record.source().as_u128())
            );
            assert_eq!(entity["observed_at_nanos"], record.observed_at().as_nanos());
            assert_eq!(entity["valid_until_nanos"], record.valid_until().as_nanos());
            assert_eq!(entity["confidence"], record.confidence().get());
            assert_eq!(entity["geometry"], geometry(record.geometry()));
        }
        assert_eq!(
            owner.source.events().len(),
            before,
            "projection publishes no source"
        );
    }
    #[test]
    fn planning_geometry_preserves_point_box_heading_and_extents_without_transform() {
        let center = PlanarPose::new(kinetra_core::FrameId::from_u128(9), -1.25, 2.5, -0.7)
            .expect("original frame pose");
        let point = geometry(WorldEntityGeometry::point(center));
        let boxed =
            geometry(WorldEntityGeometry::planar_box(center, 0.3, 0.4).expect("original extents"));
        assert_eq!(
            point,
            json!({"kind":"point","pose":{
            "x_meters":-1.25,"y_meters":2.5,"heading_radians":-0.7}})
        );
        assert_eq!(
            boxed,
            json!({"kind":"box","pose":point["pose"],
            "half_extent_x_meters":0.3,"half_extent_y_meters":0.4})
        );
        assert!(point.get("execution_authority").is_none());
        assert!(boxed.get("transform").is_none());
    }
    #[test]
    fn planning_metadata_refuses_expiry_foreign_clock_old_version_and_refreshing_old_observation() {
        let mut owner = owner();
        owner
            .refresh_world(at(0), Duration::from_secs(30))
            .expect("truth");
        let snapshot = owner.snapshot(at(0)).expect("state");
        assert!(project(&owner, &snapshot, at(50_000_000)).is_err());
        assert!(
            project(
                &owner,
                &snapshot,
                Timestamp::from_nanos(
                    kinetra_core::ClockDomain::simulation(9).expect("foreign clock"),
                    1
                )
            )
            .is_err()
        );
        owner.snapshot(at(1)).expect("new version");
        assert!(project(&owner, &snapshot, at(1)).is_err());
        let snapshot = owner
            .snapshot(at(29_990_000_000))
            .expect("fresh robot old scene");
        assert!(
            project(&owner, &snapshot, at(30_000_000_000)).is_err(),
            "fresh robot does not renew scene"
        );
    }
}
