use super::*;
const SESSION: SessionId = SessionId::from_u128(33);
fn mailbox() -> JointOwnerMailbox {
    JointOwnerMailbox::with_session(DEVICE, time(0), SESSION, Duration::from_nanos(10)).unwrap()
}
fn moving() -> JointAction {
    JointAction::Velocity(JointVelocity::new(0.2).unwrap())
}
#[test]
fn expiry_rejects_queued_motion_and_background_traffic_without_fabricating_stop() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(90), time(4)).unwrap();
    assert!(q.io_allowed(JointOwnerIo::BackgroundRead, time(9)).unwrap());
    assert!(
        !q.io_allowed(JointOwnerIo::BackgroundRead, time(10))
            .unwrap()
    );
    assert_eq!(
        q.session_fault(),
        Some(JointOwnerSessionFault::Expired {
            deadline: time(10),
            detected_at: time(10)
        })
    );
    assert!(q.take_next(time(11)).unwrap().is_none());
    assert_eq!(
        q.poll_completion(),
        Some(JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(8),
            detected_at: time(10),
            reason: JointDeviceFailure::Rejected
        })
    );
    assert!(q.poll_completion().is_none());
    assert_eq!(
        q.heartbeat(SESSION, time(11)),
        Err(JointMailboxError::SessionClosed)
    );
    assert_eq!(
        q.submit(token_at(9, moving(), 12), time(90), time(12)),
        Err(JointMailboxError::SessionClosed)
    );
    // A real separately authorized Stop still occupies its independent slot.
    q.submit(token_at(10, JointAction::Stop, 12), time(90), time(12))
        .unwrap();
    let _stop = q.take_next(time(13)).unwrap().unwrap();
    assert!(q.io_allowed(JointOwnerIo::ReservedStop, time(14)).unwrap());
    assert!(
        !q.io_allowed(JointOwnerIo::BackgroundRead, time(14))
            .unwrap()
    );
}
#[test]
fn renewal_is_exact_local_and_cannot_extend_an_accepted_command_cutoff() {
    let mut q = mailbox();
    assert_eq!(q.session_id(), Some(SESSION));
    assert_eq!(
        q.heartbeat(SessionId::from_u128(44), time(4)),
        Err(JointMailboxError::SessionIdentity)
    );
    q.submit(token(8, moving()), time(8), time(4)).unwrap();
    q.heartbeat(SESSION, time(7)).unwrap();
    assert_eq!(
        q.heartbeat(SESSION, time(7)),
        Err(JointMailboxError::Heartbeat)
    );
    assert!(q.take_next(time(8)).unwrap().is_none());
    assert_eq!(
        q.poll_completion(),
        Some(JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(8),
            detected_at: time(8),
            reason: JointDeviceFailure::Expired
        })
    );
    assert!(
        q.io_allowed(JointOwnerIo::BackgroundRead, time(16))
            .unwrap()
    );
    assert!(
        !q.io_allowed(JointOwnerIo::BackgroundRead, time(17))
            .unwrap()
    );
    let first = q.session_fault();
    q.revoke_session(SESSION, time(18)).unwrap();
    assert_eq!(q.session_fault(), first);
}
#[test]
fn clock_fault_keeps_actual_anchor_and_closes_without_a_false_detection_time() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(90), time(4)).unwrap();
    let bad = Timestamp::from_nanos(ClockDomain::monotonic(9).unwrap(), 5);
    assert!(matches!(
        q.io_allowed(JointOwnerIo::BackgroundRead, bad),
        Err(JointMailboxError::Clock(_))
    ));
    assert!(
        matches!(q.session_fault(),Some(JointOwnerSessionFault::Clock { last_verified_at, .. }) if last_verified_at==time(4))
    );
    assert!(q.poll_completion().is_none());
    assert_eq!(
        q.heartbeat(SESSION, time(5)),
        Err(JointMailboxError::SessionClosed)
    );
    assert_eq!(
        q.poll_completion(),
        Some(JointDeviceCompletion::Failed {
            action_id: ActionId::from_u128(8),
            detected_at: time(5),
            reason: JointDeviceFailure::Rejected
        })
    );
    assert!(!q.io_allowed(JointOwnerIo::BackgroundRead, time(6)).unwrap());
}
#[test]
fn explicit_revocation_preserves_active_custody_and_exact_completion() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(90), time(4)).unwrap();
    let _active = q.take_next(time(5)).unwrap().unwrap();
    assert!(q.io_allowed(JointOwnerIo::Motion, time(6)).unwrap());
    assert_eq!(
        q.revoke_session(SessionId::from_u128(44), time(6)),
        Err(JointMailboxError::SessionIdentity)
    );
    assert!(q.session_fault().is_none());
    q.revoke_session(SESSION, time(7)).unwrap();
    assert!(!q.io_allowed(JointOwnerIo::Motion, time(8)).unwrap());
    assert!(q.take_next(time(8)).unwrap().is_none());
    assert!(q.poll_completion().is_none());
    let failure = JointDeviceCompletion::Failed {
        action_id: ActionId::from_u128(8),
        detected_at: time(8),
        reason: JointDeviceFailure::Rejected,
    };
    q.complete(failure, time(8)).unwrap();
    assert_eq!(q.poll_completion(), Some(failure));
    assert_eq!(
        q.session_fault(),
        Some(JointOwnerSessionFault::Revoked {
            revoked_at: time(7)
        })
    );
}
#[test]
fn missing_supervision_zero_timeout_and_deadline_overflow_cannot_grant_bus_liveness() {
    assert!(matches!(
        JointOwnerMailbox::with_session(DEVICE, time(0), SESSION, Duration::ZERO),
        Err(JointMailboxError::SessionTimeout)
    ));
    assert!(matches!(
        JointOwnerMailbox::with_session(DEVICE, time(u64::MAX), SESSION, Duration::from_nanos(1)),
        Err(JointMailboxError::Clock(TimeError::Overflow))
    ));
    let mut q = JointOwnerMailbox::new(DEVICE, time(0)).unwrap();
    assert_eq!(
        q.io_allowed(JointOwnerIo::BackgroundRead, time(4)),
        Err(JointMailboxError::SessionIdentity)
    );
    assert_eq!(
        q.heartbeat(SESSION, time(4)),
        Err(JointMailboxError::SessionIdentity)
    );
    let mut q = mailbox();
    assert!(!q.io_allowed(JointOwnerIo::ReservedStop, time(4)).unwrap());
}

#[test]
fn exact_owner_io_binding_rejects_changed_action_cutoff_and_permit_evidence() {
    let mut q = mailbox();
    q.submit(token(8, moving()), time(90), time(4)).unwrap();
    let request = q.take_next(time(5)).unwrap().unwrap();
    let original = request.evidence();
    for wrong in [
        JointCommandEvidence::new(JointAction::Stop, original.permit(), time(90)).unwrap(),
        JointCommandEvidence::new(
            JointAction::Velocity(JointVelocity::ZERO),
            original.permit(),
            time(90),
        )
        .unwrap(),
        JointCommandEvidence::new(original.action(), original.permit(), time(80)).unwrap(),
        JointCommandEvidence::new(original.action(), token(9, moving()).evidence(), time(90))
            .unwrap(),
        JointCommandEvidence::new(
            original.action(),
            token_at(8, moving(), 4).evidence(),
            time(90),
        )
        .unwrap(),
    ] {
        assert_eq!(
            q.io_allowed_for(wrong, time(6)),
            Err(JointMailboxError::RequestIdentity)
        );
        assert!(q.poll_completion().is_none());
        assert!(q.session_fault().is_none());
    }
    assert!(q.io_allowed_for(original, time(7)).unwrap());
    q.revoke_session(SESSION, time(8)).unwrap();
    assert!(!q.io_allowed_for(original, time(9)).unwrap());
}
