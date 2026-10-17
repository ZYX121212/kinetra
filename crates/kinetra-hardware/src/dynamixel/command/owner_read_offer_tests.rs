use super::*;
use crate::dynamixel::command::tests::{DEVICE, profile, time};
use crate::{JointControlExchange, joint_owner_exchange};
use kinetra_core::{EventId, SessionId};
use std::{cell::Cell, collections::VecDeque, io, rc::Rc};

#[derive(Clone, Copy)]
enum Mode {
    Joint,
    Operational,
    Startup,
}

struct Port {
    offered: Rc<Cell<usize>>,
    results: VecDeque<io::Result<usize>>,
}
impl Read for Port {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::WouldBlock.into())
    }
}
impl Write for Port {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        self.offered.set(self.offered.get() + 1);
        self.results.pop_front().expect("one planned offer")
    }
    fn flush(&mut self) -> io::Result<()> {
        panic!("no flush")
    }
}

fn fixture(
    mode: Mode,
    results: Vec<io::Result<usize>>,
) -> (JointControlExchange, Xl330OwnerIo<Port>, Rc<Cell<usize>>) {
    let (control, endpoint) = joint_owner_exchange(
        DEVICE,
        SessionId::from_u128(33),
        time(0),
        Duration::from_nanos(100),
    )
    .expect("exchange");
    let offered = Rc::new(Cell::new(0));
    let port = Port {
        offered: offered.clone(),
        results: results.into(),
    };
    let mut owner = Xl330OwnerIo::new(
        port,
        endpoint,
        DEVICE,
        DynamixelId::new(1).expect("ID"),
        profile(),
        Duration::from_nanos(30),
    )
    .expect("owner");
    let event = EventId::from_u128(78);
    match mode {
        Mode::Joint => owner.begin_feedback(event, Duration::from_nanos(30), || Ok(time(3))),
        Mode::Operational => {
            owner.begin_operational_status(event, Duration::from_nanos(30), || Ok(time(3)))
        }
        Mode::Startup => owner.begin_preflight(
            event,
            Duration::from_nanos(70),
            Duration::from_nanos(30),
            || Ok(time(3)),
        ),
    }
    .expect("reserve without native offer");
    owner.poll(|| Ok(time(4))).expect("quiet check");
    assert_eq!(offered.get(), 0);
    (control, owner, offered)
}

fn assert_fault(
    owner: &mut Xl330OwnerIo<Port>,
    first_offer: Option<Timestamp>,
    prefix: usize,
    anchor: Timestamp,
) {
    let background = owner.read_fault();
    let startup = owner.preflight_fault();
    let (event, offer, written, verified) = if let Some(fault) = background {
        (
            fault.event_id,
            fault.first_offer_at,
            fault.request_bytes_written,
            fault.last_verified_at,
        )
    } else {
        let fault = startup.expect("startup first fault");
        (
            fault.event_id,
            fault.first_offer_at,
            fault.request_bytes_written,
            fault.last_verified_at,
        )
    };
    assert_eq!(event, EventId::from_u128(78));
    assert_eq!(offer, first_offer);
    assert_eq!(written, prefix);
    assert_eq!(verified, anchor);
    assert_eq!(
        owner.poll(|| Ok(time(8))).expect("settle"),
        Xl330OwnerProgress::Closed
    );
    assert_eq!(owner.read_fault(), background);
    assert_eq!(owner.preflight_fault(), startup);
}

#[test]
fn first_offer_survives_unknown_zero_and_partial_native_effects_in_all_read_paths() {
    for mode in [Mode::Joint, Mode::Operational, Mode::Startup] {
        for partial in [false, true] {
            let mut results = Vec::new();
            if partial {
                results.push(Ok(5));
            }
            results.push(Err(io::ErrorKind::BrokenPipe.into()));
            let (_control, mut owner, offered) = fixture(mode, results);
            if partial {
                owner.poll(|| Ok(time(5))).expect("partial request");
            }
            let at = if partial { 6 } else { 5 };
            assert!(owner.poll(|| Ok(time(at))).is_err());
            assert_fault(
                &mut owner,
                Some(time(5)),
                if partial { 5 } else { 0 },
                time(at),
            );
            assert_eq!(offered.get(), if partial { 2 } else { 1 });
        }
        let (_control, mut owner, offered) = fixture(mode, vec![Ok(0)]);
        assert!(owner.poll(|| Ok(time(5))).is_err());
        assert_fault(&mut owner, Some(time(5)), 0, time(5));
        assert_eq!(offered.get(), 1);
    }
}

#[test]
fn first_offer_is_absent_before_native_gate_and_survives_post_offer_clock_failure() {
    for mode in [Mode::Joint, Mode::Operational, Mode::Startup] {
        let (_control, mut owner, offered) = fixture(mode, vec![]);
        let mut calls = 0;
        let error = owner.poll(|| {
            calls += 1;
            if calls == 1 {
                Ok(time(5))
            } else {
                Err(TimeError::Overflow)
            }
        });
        assert!(error.is_err());
        assert_fault(
            &mut owner,
            None,
            0,
            match mode {
                Mode::Startup => time(5),
                _ => time(4),
            },
        );
        assert_eq!(offered.get(), 0);
        let (_control, mut owner, offered) = fixture(mode, vec![Ok(5)]);
        let mut calls = 0;
        assert!(
            owner
                .poll(|| {
                    calls += 1;
                    if calls == 3 {
                        Err(TimeError::Overflow)
                    } else {
                        Ok(time(5))
                    }
                })
                .is_err()
        );
        assert_fault(&mut owner, Some(time(5)), 5, time(5));
        assert_eq!(offered.get(), 1);
    }
}
