//! Bounded evidence delivery after Stop and archive verification, never control.
use super::BootstrapError;
use crate::{
    app::AppError,
    motion::MotionEventDelta,
    transport::{EvidenceCompletion, EvidenceDelta, EvidenceEnvelope, EvidenceStatus},
};
use kinetra_core::{CorrelationId, ExecutionEvent};
use kinetra_platform::process::{LaneConsumer, LaneProducer};

use std::time::{Duration, Instant};

/// One outstanding batch of at most 13 original World/physical events. The
/// existing physical-motion delta is a lossless event carrier, not a coordinate
/// proposal: every typed World/calibration check remains in the wire payload.
#[expect(
    clippy::large_stack_arrays,
    reason = "existing bounded 13-event inline lane packet on the ordinary owner thread only after Stop; never a control stack allocation"
)]
pub(super) fn send(
    events: &[ExecutionEvent],
    receipt: &EvidenceCompletion,
    correlation: CorrelationId,
    output: &mut LaneProducer<EvidenceEnvelope>,
    statuses: &mut LaneConsumer<EvidenceStatus>,
) -> Result<(), BootstrapError> {
    if events.is_empty() || events.len() > 4096 {
        return Err(BootstrapError::contract(AppError::Evidence));
    }
    let until = Instant::now() + Duration::from_secs(5);
    let execution = match receipt {
        EvidenceCompletion::VerifiedMotion(receipt) => receipt.acknowledgement().execution_id(),
        EvidenceCompletion::Terminal(receipt) => receipt.execution_id(),
        #[cfg(not(feature = "mujoco-worker-shared"))]
        EvidenceCompletion::VerifiedGripper(_) => {
            return Err(BootstrapError::contract(AppError::Evidence));
        }
    };
    let episode = events[0].episode_id();
    for (i, chunk) in events.chunks(crate::motion::MAX_EVENT_DELTA).enumerate() {
        if chunk
            .iter()
            .any(|event| event.execution_id() != execution || event.episode_id() != episode)
        {
            return Err(BootstrapError::contract(AppError::Evidence));
        }
        let mut delta = MotionEventDelta {
            event_count: chunk.len(),
            events: [None; crate::motion::MAX_EVENT_DELTA],
        };
        for (slot, event) in delta.events.iter_mut().zip(chunk) {
            *slot = Some(*event);
        }
        let last = chunk
            .last()
            .ok_or_else(|| BootstrapError::contract(AppError::Evidence))?
            .sequence();
        let completion =
            ((i + 1) * crate::motion::MAX_EVENT_DELTA >= events.len()).then(|| match receipt {
                EvidenceCompletion::VerifiedMotion(receipt) => {
                    EvidenceCompletion::VerifiedMotion(receipt.clone())
                }
                EvidenceCompletion::Terminal(receipt) => EvidenceCompletion::Terminal(*receipt),
                #[cfg(not(feature = "mujoco-worker-shared"))]
                EvidenceCompletion::VerifiedGripper(_) => {
                    unreachable!("World sender rejects gripper completion before delivery")
                }
            });
        if Instant::now() >= until {
            return Err(BootstrapError::Deadline);
        }
        output
            .push(EvidenceEnvelope {
                correlation,
                execution_id: execution,
                delta: EvidenceDelta::Motion(delta),
                completion,
            })
            .map_err(|error| BootstrapError::contract(AppError::from(error)))?;
        loop {
            if Instant::now() >= until {
                return Err(BootstrapError::Deadline);
            }
            if let Some(status) = statuses.pop() {
                match status {
                    EvidenceStatus::Retained {
                        episode_id,
                        contiguous_sequence,
                        outstanding_events: 0,
                    } if episode_id == episode && contiguous_sequence == last => break,
                    _ => return Err(BootstrapError::contract(AppError::Evidence)),
                }
            }
            if statuses.is_abandoned() {
                return Err(BootstrapError::Disconnected);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    Ok(())
}
