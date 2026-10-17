//! Actual bounded Worker observations; controlled calls are not cloud-model evidence.
use super::Recorded;
use kinetra_core::{ExecutionEventPayload, WorldEntityGeometry, WorldEntityRecord};
use serde_json::{Value, json};

fn query(recorded: &mut Recorded) -> Value {
    recorded.session.send("state");
    let body: Value = serde_json::from_str(&recorded.session.read()).expect("original state");
    assert_eq!(
        body["observation"]["robot_state"]["pose"]["x_meters"]
            .as_f64()
            .expect("pose X")
            .to_bits(),
        body["feedback"]["x"]
            .as_f64()
            .expect("feedback X")
            .to_bits()
    );
    assert_eq!(
        body["observation"]["robot_state"]["pose"]["y_meters"]
            .as_f64()
            .expect("pose Y")
            .to_bits(),
        body["feedback"]["y"]
            .as_f64()
            .expect("feedback Y")
            .to_bits()
    );
    assert_eq!(body["observation"]["execution_authority"], false);
    let prefix = body["task_prefix"].as_u64().expect("prefix");
    let world = kinetra_protocol::WorldSourceArchive::<256>::read_from(
        &mut std::fs::File::open(recorded.directory.join(format!("world-prefix-{prefix}.pb")))
            .expect("original world"),
    )
    .expect("canonical original");
    let original: Vec<_> = world
        .events()
        .iter()
        .filter_map(|event| {
            if let ExecutionEventPayload::WorldFrameEntity { entry } = event.payload() {
                Some(entry.record())
            } else {
                None
            }
        })
        .collect();
    let projected = body["observation"]["entities"]
        .as_array()
        .expect("finite entities");
    assert_eq!(projected.len(), 3);
    for entity in projected {
        let matching: Vec<_> = original
            .iter()
            .filter(|source| {
                entity["entity_id"] == format!("{:032x}", source.entity_id().as_u128())
                    && entity["version"] == source.version().get()
                    && entity["observed_at_nanos"] == source.observed_at().as_nanos()
            })
            .collect();
        assert_eq!(
            matching.len(),
            1,
            "exact original observation in cumulative history"
        );
        assert_geometry(*matching[0], entity, &body["observation"]["frame_id"]);
    }
    body
}
fn assert_geometry(source: WorldEntityRecord, entity: &Value, frame: &Value) {
    assert_eq!(
        entity["entity_id"],
        format!("{:032x}", source.entity_id().as_u128())
    );
    assert_eq!(
        entity["source_id"],
        format!("{:032x}", source.source().as_u128())
    );
    assert_eq!(entity["version"], source.version().get());
    assert_eq!(entity["observed_at_nanos"], source.observed_at().as_nanos());
    assert_eq!(entity["valid_until_nanos"], source.valid_until().as_nanos());
    assert_eq!(
        *frame,
        format!("{:032x}", source.geometry().frame().as_u128())
    );
    let center = source.geometry().pose();
    assert_eq!(
        entity["geometry"]["pose"],
        json!({"x_meters":center.x_meters(),
        "y_meters":center.y_meters(),"heading_radians":center.heading_radians()})
    );
    match source.geometry() {
        WorldEntityGeometry::Point { .. } => {
            assert_eq!(entity["geometry"]["kind"], "point");
            assert!(entity["geometry"].get("half_extent_x_meters").is_none());
        }
        WorldEntityGeometry::Box {
            half_extent_x_meters,
            half_extent_y_meters,
            ..
        } => {
            assert_eq!(entity["geometry"]["kind"], "box");
            assert_eq!(
                entity["geometry"]["half_extent_x_meters"],
                half_extent_x_meters
            );
            assert_eq!(
                entity["geometry"]["half_extent_y_meters"],
                half_extent_y_meters
            );
        }
    }
}
#[test]
fn actual_planning_geometry_exposes_changed_target_and_original_robot_pose_without_rewriting_source()
 {
    let mut recorded = Recorded::with_scenario(true);
    let before = query(&mut recorded);
    let prefix = before["task_prefix"].as_u64().expect("original prefix");
    let original_path = recorded.directory.join(format!("world-prefix-{prefix}.pb"));
    let original_bytes = std::fs::read(&original_path).expect("retain original bytes");
    recorded.session.send(&format!(
        "invoke {:032x} {}",
        4,
        before["scene_revision"].as_u64().expect("original scene")
    ));
    let failure: Value =
        serde_json::from_str(&recorded.session.read()).expect("actual failed motion");
    assert_eq!(failure["verified"], false);
    assert_eq!(failure["simulation_scene_change"], true);
    assert_eq!(failure["feedback"]["phase"], "RecoveryReady");
    assert_eq!(failure["feedback"]["stationary"], true);
    assert_eq!(failure["feedback"]["task_completed"], false);
    let after = query(&mut recorded);
    assert!(after["scene_revision"].as_u64() > before["scene_revision"].as_u64());
    let old = before["observation"]["entities"]
        .as_array()
        .expect("old geometry");
    let new = after["observation"]["entities"]
        .as_array()
        .expect("new geometry");
    // The actual owner moves entity 4 by 0.1m along X once after motion.
    for (n, (previous, current)) in old.iter().zip(new).enumerate() {
        assert_eq!(current["entity_id"], previous["entity_id"]);
        assert_eq!(
            current["geometry"]["pose"]["y_meters"],
            previous["geometry"]["pose"]["y_meters"]
        );
        assert_eq!(
            current["geometry"]["pose"]["heading_radians"],
            previous["geometry"]["pose"]["heading_radians"]
        );
        if n == 0 {
            assert_eq!(
                current["geometry"]["pose"]["x_meters"]
                    .as_f64()
                    .expect("new X")
                    .to_bits(),
                (previous["geometry"]["pose"]["x_meters"]
                    .as_f64()
                    .expect("old X")
                    + 0.1)
                    .to_bits()
            );
        } else {
            assert_eq!(current["geometry"], previous["geometry"]);
        }
    }
    assert_ne!(
        after["observation"]["robot_state"]["pose"],
        before["observation"]["robot_state"]["pose"]
    );
    assert_eq!(
        original_bytes,
        std::fs::read(original_path).expect("unchanged original")
    );
    recorded.session.send("stop");
    assert!(recorded.session.read().contains("\"task_completed\":false"));
    recorded.session.close();
}
