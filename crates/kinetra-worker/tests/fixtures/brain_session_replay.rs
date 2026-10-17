//! Original session component and offline replay behavior fixtures.
use super::{Recorded, command_close, command_records};

#[test]
fn actual_scene_change_stops_unvisited_child_then_requeries_and_replays_original_recovery() {
    // Controlled host stimulus, not a real provider choosing the following calls.
    let mut r = Recorded::with_scenario(true);
    let root = r.directory.join("independent-root.pb");
    std::fs::write(&root, r.prefix(0).origin().encode().expect("root")).expect("retain root");
    r.session.send("model");
    r.session.read();
    let failed_command = super::original_once(&mut r, 5, "failed_original", "failed_call");
    r.session.send(&failed_command);
    let failed = r.session.read();
    let value: serde_json::Value = serde_json::from_str(&failed).expect("actual feedback");
    assert_eq!(value["verified"], false);
    assert_eq!(value["simulation_scene_change"], true);
    assert_eq!(value["feedback"]["stationary"], true);
    assert_eq!(value["feedback"]["phase"], "RecoveryReady");
    assert_eq!(value["feedback"]["visited_targets"], serde_json::json!([]));
    assert_eq!(value["feedback"]["task_completed"], false);
    assert!(
        value["feedback"]["y"]
            .as_f64()
            .expect("actual displacement")
            > 0.0
    );
    // Repeated delivery returns the same original failure without another stimulus.
    r.session.send(&failed_command);
    assert_eq!(r.session.read(), failed);
    for (n, entity) in [5, 4, 6].into_iter().enumerate() {
        r.session.send("model");
        r.session.read();
        let command =
            super::original_once(&mut r, entity, &format!("retry_{n}"), &format!("call_{n}"));
        r.session.send(&command);
        let value: serde_json::Value =
            serde_json::from_str(&r.session.read()).expect("actual outcome");
        assert_eq!(value["verified"], true);
        assert_eq!(value["simulation_scene_change"], false);
        assert_eq!(value["feedback"]["stationary"], true);
        assert_eq!(value["feedback"]["recoveries"], 1);
        assert_eq!(value["feedback"]["task_completed"], entity == 6);
    }
    r.session.close();
    let before = bytes(&r);
    let output = replay(&r, &root);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).expect("original replay");
    assert!(report.contains("task_goal_verified=true"));
    assert!(report.contains("physical_children=4"));
    assert!(report.contains("new_execution=unavailable"));
    assert_eq!(before, bytes(&r));
}

#[test]
fn scene_change_recovery_can_be_cancelled_without_goal_or_second_motion() {
    let mut r = Recorded::with_scenario(true);
    let root = r.directory.join("independent-root.pb");
    std::fs::write(&root, r.prefix(0).origin().encode().expect("root")).expect("root");
    let command = super::original_once(&mut r, 4, "failed", "call");
    r.session.send(&command);
    assert!(r.session.read().contains("\"phase\":\"RecoveryReady\""));
    r.session.send("stop");
    let stopped = r.session.read();
    assert!(stopped.contains("\"stationary\":true"));
    assert!(stopped.contains("\"task_completed\":false"));
    r.session.close();
    let output = replay(&r, &root);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).expect("replay");
    assert!(report.contains("task_goal_verified=false"));
    assert!(report.contains("physical_children=1"));
    assert!(!r.directory.join("step-1.pb").exists());
}

#[test]
fn session_close_binds_original_final_prefix_world_and_ordered_physical_children() {
    use kinetra_protocol::{TaskSessionCloseRecord, WorldEpisodeArchive, WorldSourceArchive};
    let mut r = Recorded::new();
    // Retain the root before any state update or motion, independently of final components.
    let origin = r.prefix(0).origin().clone();
    for entity in [5, 4, 6] {
        r.session.send("model");
        r.session.read();
        let version = r.session.state();
        r.session.send(&format!("invoke {entity:032x} {version}"));
        let result = r.session.read();
        assert!(result.contains("\"verified\":true"));
        assert_eq!(result.contains("\"task_completed\":true"), entity == 6);
    }
    r.session.close();
    let bytes = std::fs::read(r.directory.join("session-close.pb")).expect("original binding");
    let close = TaskSessionCloseRecord::read_from(&mut bytes.as_slice(), &origin)
        .expect("independent original root");
    assert_eq!(close.child_count(), 3);
    assert_eq!(close.final_prefix_index(), 11);
    let task = r.prefix(usize::from(close.final_prefix_index()));
    assert_eq!(task.produced_count(), 18);
    let world = WorldSourceArchive::<256>::read_from(
        &mut std::fs::File::open(
            r.directory
                .join(format!("world-prefix-{}.pb", close.final_prefix_index())),
        )
        .expect("original final World"),
    )
    .expect("canonical final World");
    assert_eq!(close.world_count(), world.events().len());
    let mut children = (0..close.child_count())
        .map(|index| {
            WorldEpisodeArchive::<4096, 256, 1>::read_from(
                &mut std::fs::File::open(r.directory.join(format!("step-{index}.pb")))
                    .expect("original physical child"),
            )
            .expect("original child encoding")
        })
        .collect::<Vec<_>>();
    let records = command_records(&r);
    let verified = close
        .verify_components(&origin, &records, &task, Some(&world), &children)
        .expect("exact original finite session components");
    assert_eq!(verified.extent().input_count(), 10);
    assert_eq!(verified.undisposed_inputs(), 0);
    assert!(
        close
            .verify_components(&origin, &records, &r.prefix(0), Some(&world), &children)
            .is_err()
    );
    assert!(
        close
            .verify_components(&origin, &records, &task, Some(&world), &children[..2])
            .is_err()
    );
    children.swap(0, 1);
    assert!(
        close
            .verify_components(&origin, &records, &task, Some(&world), &children)
            .is_err()
    );
    children.swap(0, 1);
    let old_world = WorldSourceArchive::<256>::read_from(
        &mut std::fs::File::open(r.directory.join("world-prefix-2.pb")).expect("valid old World"),
    )
    .expect("individually valid old World");
    assert!(
        close
            .verify_components(&origin, &records, &task, Some(&old_world), &children)
            .is_err()
    );
    assert!(
        close
            .verify_components(
                &origin,
                &records[..records.len() - 1],
                &task,
                Some(&world),
                &children
            )
            .is_err()
    );
    let mut corrupt = bytes.clone();
    corrupt[0] ^= 1;
    assert!(TaskSessionCloseRecord::read_from(&mut corrupt.as_slice(), &origin).is_err());
    assert!(
        TaskSessionCloseRecord::read_from(&mut bytes[..bytes.len() - 1].as_ref(), &origin).is_err()
    );
    assert!(
        TaskSessionCloseRecord::read_from(&mut vec![0; 16 * 1024 + 1].as_slice(), &origin).is_err()
    );
    let mut foreign = Recorded::new();
    let foreign_origin = foreign.prefix(0).origin().clone();
    foreign.session.close();
    assert!(TaskSessionCloseRecord::read_from(&mut bytes.as_slice(), &foreign_origin).is_err());
}

#[test]
fn session_close_preserves_zero_source_and_exclusive_original_binding() {
    use kinetra_protocol::{TaskSessionCloseRecord, WorldEpisodeArchive};
    let mut r = Recorded::new();
    let origin = r.prefix(0).origin().clone();
    r.session.close();
    let close = TaskSessionCloseRecord::read_from(
        &mut std::fs::File::open(r.directory.join("session-close.pb")).expect("original binding"),
        &origin,
    )
    .expect("zero source binding");
    assert_eq!(close.child_count(), 0);
    assert_eq!(close.world_count(), 0);
    let task = r.prefix(usize::from(close.final_prefix_index()));
    assert_eq!(task.produced_count(), 1);
    assert!(
        !r.directory
            .join(format!("world-prefix-{}.pb", close.final_prefix_index()))
            .exists()
    );
    let children: Vec<WorldEpisodeArchive<4096, 256, 1>> = Vec::new();
    let verified = close
        .verify_components(&origin, &command_records(&r), &task, None, &children)
        .expect("complete original finite producer without fabricated World");
    assert_eq!(verified.extent().input_count(), 1);
    let mut collision = Recorded::new();
    let path = collision.directory.join("session-close.pb");
    std::fs::write(&path, b"original binding collision").expect("fixture");
    collision.session.close_with_status(false);
    assert_eq!(
        std::fs::read(&path).expect("original retained"),
        b"original binding collision"
    );
    assert!(!collision.directory.join("step-0.pb").exists());
    assert!(collision.directory.join("command-close.pb").exists());
}

fn replay(r: &Recorded, root: &std::path::Path) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
        .arg("--brain-sim-replay")
        .arg(root)
        .arg(&r.directory)
        .output()
        .expect("offline replay process")
}
fn bytes(r: &Recorded) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    std::fs::read_dir(&r.directory)
        .expect("original directory")
        .map(|item| {
            let path = item.expect("original entry").path();
            (path.clone(), std::fs::read(path).expect("original bytes"))
        })
        .collect()
}
fn rewrite_claim_with_consistent_binding(r: &Recorded) {
    use kinetra_protocol::{
        TaskSessionCloseRecord, TaskTransitionArchive, WorldEpisodeArchive, WorldSourceArchive,
    };
    let origin = r.prefix(0).origin().clone();
    let path = r.directory.join("session-close.pb");
    let binding = TaskSessionCloseRecord::read_from(
        &mut std::fs::File::open(&path).expect("original binding"),
        &origin,
    )
    .expect("original encoding");
    let prefix = binding.final_prefix_index();
    let task = r.prefix(usize::from(prefix));
    let mut records = task.records().map(<[u8]>::to_vec).collect::<Vec<_>>();
    // KTR1 decodes operation inputs separately; this changes only the last result claim.
    let claim = records
        .last_mut()
        .expect("original final claim")
        .last_mut()
        .expect("claim byte");
    *claim ^= 1;
    let altered = TaskTransitionArchive::new(origin.clone(), records, task.produced_count(), false)
        .expect("valid opaque archive; semantic claims remain untrusted");
    let task_path = r.directory.join(format!("session-prefix-{prefix}.pb"));
    std::fs::remove_file(&task_path).expect("replace test fixture only");
    altered
        .publish_new(&task_path)
        .expect("canonical changed fixture");
    let world = WorldSourceArchive::<256>::read_from(
        &mut std::fs::File::open(r.directory.join(format!("world-prefix-{prefix}.pb")))
            .expect("world"),
    )
    .expect("original world");
    let children = (0..binding.child_count())
        .map(|index| {
            WorldEpisodeArchive::<4096, 256, 1>::read_from(
                &mut std::fs::File::open(r.directory.join(format!("step-{index}.pb")))
                    .expect("child"),
            )
            .expect("original physical child")
        })
        .collect::<Vec<_>>();
    let rebound = TaskSessionCloseRecord::new(
        &command_close(r),
        prefix,
        &origin,
        &altered,
        Some(&world),
        &children,
    )
    .expect("self-consistent hashes are not semantic evidence");
    rebound
        .verify_components(
            &origin,
            &command_records(r),
            &altered,
            Some(&world),
            &children,
        )
        .expect("all structural component and input checks pass");
    std::fs::remove_file(&path).expect("replace test binding only");
    rebound
        .publish_new(&path, &origin)
        .expect("valid regenerated binding");
}
#[test]
fn offline_session_replay_reconstructs_physical_goal_and_rejects_rehashed_result_claim() {
    let mut r = Recorded::new();
    let root = r.directory.join("separately-retained-root.pb");
    std::fs::write(
        &root,
        r.prefix(0)
            .origin()
            .encode()
            .expect("independent root bytes"),
    )
    .expect("retain root before any motion");
    for entity in [5, 4, 6] {
        r.session.send("model");
        r.session.read();
        let revision = r.session.state();
        r.session.send(&format!("invoke {entity:032x} {revision}"));
        assert!(r.session.read().contains("\"verified\":true"));
    }
    r.session.close();
    let before = bytes(&r);
    let output = replay(&r, &root);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).expect("report");
    assert!(report.contains("task_goal_verified=true"));
    assert!(report.contains("physical_children=3"));
    assert!(report.contains("new_execution=unavailable"));
    assert!(report.contains("model_decisions=not_evaluated"));
    assert_eq!(
        before,
        bytes(&r),
        "readonly replay changes no archive or file set"
    );
    std::fs::remove_file(r.directory.join("step-2.pb")).expect("missing child fixture");
    assert!(!replay(&r, &root).status.success());
    std::fs::write(
        r.directory.join("step-2.pb"),
        &before[&r.directory.join("step-2.pb")],
    )
    .expect("restore original fixture");
    rewrite_claim_with_consistent_binding(&r);
    let forged = bytes(&r);
    let output = replay(&r, &root);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("original task byte replay"),
        "must reject at semantic reconstruction, after valid component binding"
    );
    assert_eq!(forged, bytes(&r));
}
#[test]
fn offline_session_replay_retains_cancel_without_goal_and_requires_independent_root_and_close() {
    let mut r = Recorded::new();
    let origin = r.prefix(0).origin().clone();
    let root = r.directory.join("separately-retained-root.pb");
    std::fs::write(&root, origin.encode().expect("root")).expect("retain before EOF");
    r.session.close();
    let output = replay(&r, &root);
    assert!(output.status.success());
    let report = String::from_utf8(output.stdout).expect("report");
    assert!(report.contains("task_goal_verified=false"));
    assert!(report.contains("physical_children=0"));
    assert!(!r.directory.join("step-0.pb").exists());
    let mut foreign = Recorded::new();
    std::fs::write(
        &root,
        foreign.prefix(0).origin().encode().expect("foreign root"),
    )
    .expect("fixture");
    foreign.session.close();
    assert!(!replay(&r, &root).status.success());
    std::fs::write(&root, origin.encode().expect("restore root")).expect("fixture");
    let original = command_close(&r);
    let identity = origin.declaration().identity();
    let scope = kinetra_protocol::TaskCommandScope::new(
        identity.id(),
        identity.session(),
        identity.declared_at().domain().id(),
    )
    .expect("scope");
    let unknown = kinetra_protocol::TaskCommandCloseRecord::new(
        scope,
        original.extent().expect("extent"),
        original.closed_at(),
        None,
    )
    .expect("truthful unknown termination");
    let close_path = r.directory.join("command-close.pb");
    std::fs::remove_file(&close_path).expect("replace fixture only");
    unknown
        .publish_new(&close_path)
        .expect("valid unknown close");
    let binding_path = r.directory.join("session-close.pb");
    let binding = kinetra_protocol::TaskSessionCloseRecord::read_from(
        &mut std::fs::File::open(&binding_path).expect("binding"),
        &origin,
    )
    .expect("original binding");
    let children: Vec<kinetra_protocol::WorldEpisodeArchive<4096, 256, 1>> = Vec::new();
    let rebound = kinetra_protocol::TaskSessionCloseRecord::new(
        &unknown,
        binding.final_prefix_index(),
        &origin,
        &r.prefix(usize::from(binding.final_prefix_index())),
        None,
        &children,
    )
    .expect("valid incomplete binding");
    std::fs::remove_file(&binding_path).expect("replace test fixture");
    rebound
        .publish_new(&binding_path, &origin)
        .expect("incomplete source remains explicit");
    assert!(!replay(&r, &root).status.success());
    assert!(
        !std::process::Command::new(env!("CARGO_BIN_EXE_kinetra-worker"))
            .arg("--brain-sim-replay")
            .output()
            .expect("missing arguments")
            .status
            .success()
    );
}
