//! Explicit accepted absence, bounded historical retention and replay causality.
use kinetra_core::*;
use kinetra_runtime::*;

fn time(n: u64) -> Timestamp {
    Timestamp::from_nanos(ClockDomain::simulation(90).expect("clock"), n)
}
fn record(version: u64, observed: u64, source: u128, entity: u128) -> WorldEntityRecord {
    WorldEntityRecord::new(
        WorldEntityId::from_u128(entity),
        WorldEntityClass::Landmark,
        WorldEntityGeometry::point(
            PlanarPose::new(FrameId::from_u128(3), 0.25, 0.0, 0.0).expect("pose"),
        ),
        WorldEntityConfidence::new(0.95).expect("confidence"),
        StateVersion::new(version),
        StateSourceId::from_u128(source),
        time(observed),
        time(100),
    )
    .expect("record")
}
fn fixture(
    capacity: usize,
) -> (
    WorldEntityCatalog<1>,
    BoundedEventRecorder,
    WorldEntitySelection,
) {
    let mut catalog = WorldEntityCatalog::new().expect("bounded catalog");
    let mut history = BoundedEventRecorder::new(
        EpisodeId::from_u128(10),
        EventBufferCapacity::new(capacity).expect("history capacity"),
    );
    catalog
        .publish_frame_with_full_recording(
            [record(1, 10, 1, 2)],
            [EventId::from_u128(12)],
            EventId::from_u128(13),
            &mut history,
            ExecutionId::from_u128(11),
            time(20),
        )
        .expect("complete accepted source frame");
    let selection = WorldEntitySelection::new(record(1, 10, 1, 2), catalog.scene_revision());
    (catalog, history, selection)
}
fn invalidate(
    catalog: &mut WorldEntityCatalog<1>,
    history: &mut BoundedEventRecorder,
    selection: WorldEntitySelection,
) -> Result<WorldEntityInvalidation, WorldEntityCatalogError> {
    catalog.invalidate_with_full_recording(
        selection,
        WorldEntityInvalidationReason::PerceptionLost,
        time(30),
        EventId::from_u128(14),
        ExecutionId::from_u128(11),
        history,
    )
}

#[test]
fn explicit_absence_hides_every_read_but_retains_bounded_ownership_until_reappearance() {
    let (mut catalog, mut history, selection) = fixture(8);
    let evidence = invalidate(&mut catalog, &mut history, selection).expect("recorded absence");
    assert_eq!(evidence.selection(), selection);
    assert_eq!(evidence.revision(), WorldSceneRevision::new(2));
    assert_eq!(
        evidence.reason(),
        WorldEntityInvalidationReason::PerceptionLost
    );
    assert_eq!(history.len(), 3);
    assert!(catalog.is_empty());
    assert_eq!(catalog.retained_identity_count(), 1);
    assert!(catalog.get(WorldEntityId::from_u128(2)).is_none());
    assert!(
        catalog.read_view(time(29)).is_err(),
        "cannot read future accepted absence as an earlier view"
    );
    assert!(
        catalog
            .read_view(Timestamp::from_nanos(
                ClockDomain::simulation(91).expect("other clock"),
                40
            ))
            .is_err()
    );
    let view = catalog
        .read_view(time(200))
        .expect("hidden expired record does not poison empty view");
    assert!(view.is_empty());
    assert!(view.iter().next().is_none());
    assert!((&view).into_iter().next().is_none());
    assert_eq!(
        catalog.publish(record(1, 40, 1, 4)),
        Err(WorldEntityCatalogError::CapacityExhausted),
        "historical identity cannot be silently evicted"
    );
    catalog
        .publish_frame_with_full_recording(
            [record(2, 40, 1, 2)],
            [EventId::from_u128(15)],
            EventId::from_u128(16),
            &mut history,
            ExecutionId::from_u128(11),
            time(40),
        )
        .expect("new accepted observation after absence");
    assert_eq!(
        catalog.get(WorldEntityId::from_u128(2)),
        Some(record(2, 40, 1, 2))
    );
    assert_eq!(catalog.len(), 1);
    assert_eq!(
        catalog
            .read_view(time(40))
            .expect("fresh view")
            .iter()
            .count(),
        1
    );
    let events: Vec<_> = history.events().copied().collect();
    let replay = CausalReplay::replay_world_catalog::<1, _>(events.iter(), None)
        .expect("reappearance replay");
    assert_eq!(replay.invalidations_applied(), 1);
    assert_eq!(replay.frames_committed(), 2);
    assert_eq!(
        replay.catalog().get(WorldEntityId::from_u128(2)),
        catalog.get(WorldEntityId::from_u128(2))
    );
}

#[test]
fn old_version_old_acquisition_and_changed_owner_cannot_resurrect_absent_entity() {
    let (mut catalog, mut history, selection) = fixture(8);
    invalidate(&mut catalog, &mut history, selection).expect("absence");
    for attempted in [
        record(1, 40, 1, 2),
        record(2, 29, 1, 2),
        record(2, 40, 9, 2),
    ] {
        assert!(catalog.publish(attempted).is_err());
        assert!(
            catalog
                .publish_frame_with_full_recording(
                    [attempted],
                    [EventId::from_u128(15)],
                    EventId::from_u128(16),
                    &mut history,
                    ExecutionId::from_u128(11),
                    time(40)
                )
                .is_err()
        );
        assert_eq!(catalog.scene_revision(), WorldSceneRevision::new(2));
        assert!(catalog.is_empty());
        assert_eq!(history.len(), 3);
        assert!(history.loss().is_none());
    }
}

#[test]
fn absent_record_and_scene_stay_visible_when_invalidation_cannot_be_recorded() {
    let (mut catalog, mut history, selection) = fixture(2);
    let sequence = history.next_sequence();
    assert!(invalidate(&mut catalog, &mut history, selection).is_err());
    assert_eq!(
        catalog.get(WorldEntityId::from_u128(2)),
        Some(selection.record())
    );
    assert_eq!(catalog.scene_revision(), selection.scene_revision());
    assert_eq!(history.len(), 2);
    assert_eq!(history.next_sequence(), sequence);
    assert!(history.loss().is_none());
}

#[test]
fn invalid_invalidation_identity_time_selection_and_duplicate_events_are_atomic() {
    let (mut catalog, mut history, selection) = fixture(8);
    let changed = WorldEntitySelection::new(record(1, 10, 9, 2), selection.scene_revision());
    let wrong_scene = WorldEntitySelection::new(selection.record(), WorldSceneRevision::new(2));
    for (selected, at, id, execution) in [
        (selection, time(30), 0, 11),
        (selection, time(30), 12, 11),
        (selection, time(30), 14, 0),
        (selection, time(9), 14, 11),
        (selection, time(15), 14, 11),
        (changed, time(30), 14, 11),
        (wrong_scene, time(30), 14, 11),
    ] {
        assert!(
            catalog
                .invalidate_with_full_recording(
                    selected,
                    WorldEntityInvalidationReason::OwnerRevoked,
                    at,
                    EventId::from_u128(id),
                    ExecutionId::from_u128(execution),
                    &mut history
                )
                .is_err()
        );
        assert_eq!(
            catalog.get(WorldEntityId::from_u128(2)),
            Some(selection.record())
        );
        assert_eq!(catalog.scene_revision(), selection.scene_revision());
        assert_eq!(history.len(), 2);
        assert!(history.loss().is_none());
    }
    let evidence =
        invalidate(&mut catalog, &mut history, selection).expect("one valid invalidation");
    assert!(
        invalidate(&mut catalog, &mut history, selection).is_err(),
        "absence cannot be applied twice"
    );
    assert_eq!(evidence.invalidated_at(), time(30));
    assert_eq!(history.len(), 3);
}

#[test]
fn source_replay_requires_exact_invalidated_record_and_committed_predecessor() {
    let (mut catalog, mut history, selection) = fixture(8);
    invalidate(&mut catalog, &mut history, selection).expect("absence");
    let events: Vec<_> = history.events().copied().collect();
    assert!(
        CausalReplay::replay_world_catalog::<1, _>(events.iter(), None)
            .expect("complete history")
            .catalog()
            .is_empty()
    );
    let changed = WorldEntityInvalidation::new(
        WorldEntitySelection::new(record(1, 10, 9, 2), selection.scene_revision()),
        WorldSceneRevision::new(2),
        WorldEntityInvalidationReason::PerceptionLost,
        time(30),
    )
    .expect("valid but substituted selection");
    let mut forged = events.clone();
    forged[2] = ExecutionEvent::new(
        events[2].event_id(),
        events[2].episode_id(),
        events[2].execution_id(),
        events[2].sequence(),
        events[2].recorded_at(),
        ExecutionEventPayload::WorldEntityInvalidated {
            invalidation: changed,
        },
    )
    .expect("structural event");
    assert!(CausalReplay::replay_world_catalog::<1, _>(forged.iter(), None).is_err());
    let interleaved: Vec<_> = [events[0], events[2], events[1]]
        .iter()
        .enumerate()
        .map(|(i, e)| {
            ExecutionEvent::new(
                e.event_id(),
                e.episode_id(),
                e.execution_id(),
                EventSequence::new(i as u64),
                time(30),
                e.payload(),
            )
            .expect("renumbered partial frame")
        })
        .collect();
    assert!(CausalReplay::replay_world_catalog::<1, _>(interleaved.iter(), None).is_err());
}

#[test]
fn absence_contract_rejects_skipped_scene_missing_identity_and_invalid_clocks() {
    let selection = WorldEntitySelection::new(record(1, 10, 1, 2), WorldSceneRevision::new(1));
    assert_eq!(
        WorldEntityInvalidation::new(
            selection,
            WorldSceneRevision::new(3),
            WorldEntityInvalidationReason::SourceUnavailable,
            time(30)
        ),
        Err(WorldEntityInvalidationError::Revision)
    );
    let missing = WorldEntitySelection::new(selection.record(), WorldSceneRevision::new(0));
    assert_eq!(
        WorldEntityInvalidation::new(
            missing,
            WorldSceneRevision::new(1),
            WorldEntityInvalidationReason::SourceUnavailable,
            time(30)
        ),
        Err(WorldEntityInvalidationError::Identity)
    );
    let other = Timestamp::from_nanos(ClockDomain::simulation(91).expect("other clock"), 30);
    for at in [other, time(9)] {
        assert!(matches!(
            WorldEntityInvalidation::new(
                selection,
                WorldSceneRevision::new(2),
                WorldEntityInvalidationReason::SourceUnavailable,
                at
            ),
            Err(WorldEntityInvalidationError::Time(_))
        ));
    }
}
