use std::{
    io,
    process::{Child, ExitStatus},
    thread,
    time::Duration,
};

const REAP_RETRY_INTERVAL: Duration = Duration::from_millis(5);

pub(super) trait ChildOwner {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>;
    fn kill(&mut self) -> io::Result<()>;
    fn wait(&mut self) -> io::Result<ExitStatus>;
}

impl ChildOwner for Child {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        Child::try_wait(self)
    }

    fn kill(&mut self) -> io::Result<()> {
        Child::kill(self)
    }

    fn wait(&mut self) -> io::Result<ExitStatus> {
        Child::wait(self)
    }
}

/// Makes one termination-and-reap attempt without discarding ownership on error.
pub(super) fn terminate_and_reap(child: &mut impl ChildOwner) -> Option<ExitStatus> {
    match child.try_wait() {
        Ok(Some(status)) => return Some(status),
        Ok(None) => {}
        Err(_) => return None,
    }
    child.kill().ok()?;
    child.wait().ok()
}

/// Retains ownership and retries at a bounded rate until termination is observed.
pub(super) fn retain_until_reaped(child: &mut impl ChildOwner) -> ExitStatus {
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return status;
        }
        if child.kill().is_ok() {
            if let Ok(status) = child.wait() {
                return status;
            }
        }
        thread::sleep(REAP_RETRY_INTERVAL);
    }
}

/// Preserves pre-session ownership until an exit status has been collected.
pub(super) fn ensure_reaped(child: &mut impl ChildOwner) -> ExitStatus {
    terminate_and_reap(child).unwrap_or_else(|| retain_until_reaped(child))
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;

    use super::*;

    #[derive(Default)]
    struct KillFailureChild {
        try_wait_calls: usize,
        kill_calls: usize,
    }

    impl ChildOwner for KillFailureChild {
        fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
            self.try_wait_calls += 1;
            if self.try_wait_calls < 3 {
                Ok(None)
            } else {
                Ok(Some(ExitStatus::from_raw(0)))
            }
        }

        fn kill(&mut self) -> io::Result<()> {
            self.kill_calls += 1;
            Err(io::Error::other("injected kill failure"))
        }

        fn wait(&mut self) -> io::Result<ExitStatus> {
            panic!("wait must not follow a failed kill")
        }
    }

    #[derive(Default)]
    struct WaitFailureChild {
        observations: usize,
        kills: usize,
        waits: usize,
    }

    impl ChildOwner for WaitFailureChild {
        fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
            self.observations += 1;
            if self.observations == 1 {
                Ok(None)
            } else {
                Ok(Some(ExitStatus::from_raw(0)))
            }
        }

        fn kill(&mut self) -> io::Result<()> {
            self.kills += 1;
            Ok(())
        }

        fn wait(&mut self) -> io::Result<ExitStatus> {
            self.waits += 1;
            Err(io::Error::other("injected wait failure"))
        }
    }

    #[test]
    fn kill_failure_keeps_owner_alive_until_later_reap_observation() {
        let mut child = KillFailureChild::default();
        assert!(terminate_and_reap(&mut child).is_none());

        let status = retain_until_reaped(&mut child);

        assert!(status.success());
        assert_eq!(child.kill_calls, 2);
        assert_eq!(child.try_wait_calls, 3);
    }

    #[test]
    fn wait_failure_keeps_owner_alive_until_later_reap_observation() {
        let mut child = WaitFailureChild::default();
        assert!(terminate_and_reap(&mut child).is_none());

        let status = retain_until_reaped(&mut child);

        assert!(status.success());
        assert_eq!(child.kills, 1);
        assert_eq!(child.waits, 1);
        assert_eq!(child.observations, 2);
    }
}
