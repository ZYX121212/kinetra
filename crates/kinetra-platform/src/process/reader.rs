use std::{
    net::Shutdown,
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use kinetra_protocol::{FrameIoError, FrameReader};

use super::validation::{ParentInbound, map_invocation_read_error, read_parent_inbound};
use super::{InvocationError, SpawnError};

const INBOUND_FRAME_CAPACITY: usize = 8;
const SEND_RETRY_INTERVAL: Duration = Duration::from_micros(100);

/// Owns the only blocking decoder for parent-side worker frames.
///
/// Complete decoded frames cross a fixed eight-slot channel so the monitor can
/// multiplex cancellation commands and heartbeat deadlines without placing a
/// timeout in the middle of a framed read.
pub(super) struct ParentReader {
    inbound: Receiver<Result<ParentInbound, FrameIoError>>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ParentReader {
    pub(super) fn start(
        mut stream: UnixStream,
        mut reader: FrameReader,
    ) -> Result<Self, SpawnError> {
        let (sender, inbound) = mpsc::sync_channel(INBOUND_FRAME_CAPACITY);
        let stopping = Arc::new(AtomicBool::new(false));
        let reader_stopping = Arc::clone(&stopping);
        let thread = thread::Builder::new()
            .name("kinetra-parent-reader".into())
            .spawn(move || {
                loop {
                    let result = read_parent_inbound(&mut reader, &mut stream);
                    let failed = result.is_err();
                    let mut pending = result;
                    loop {
                        match sender.try_send(pending) {
                            Ok(()) if failed => return,
                            Ok(()) => break,
                            Err(mpsc::TrySendError::Full(returned)) => {
                                if reader_stopping.load(Ordering::Acquire) {
                                    return;
                                }
                                pending = returned;
                                thread::sleep(SEND_RETRY_INTERVAL);
                            }
                            Err(mpsc::TrySendError::Disconnected(_)) => return,
                        }
                    }
                }
            })
            .map_err(SpawnError::MonitorThread)?;
        Ok(Self {
            inbound,
            stopping,
            thread: Some(thread),
        })
    }

    pub(super) fn receive(
        &self,
        timeout: Duration,
    ) -> Result<Option<ParentInbound>, InvocationError> {
        match self.inbound.recv_timeout(timeout) {
            Ok(Ok(inbound)) => Ok(Some(inbound)),
            Ok(Err(error)) => Err(map_invocation_read_error(error)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(InvocationError::MonitorDisconnected),
        }
    }

    pub(super) fn stop(&mut self, stream: &UnixStream) -> bool {
        self.stopping.store(true, Ordering::Release);
        let _ = stream.shutdown(Shutdown::Both);
        self.thread
            .take()
            .is_some_and(|thread| thread.join().is_ok())
    }
}
