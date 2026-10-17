//! Single-slot, bounded local command ingress; reader owns no device.
use super::{OwnerError, build};
use kinetra_protocol::{
    LearningSimCommand, MAX_LEARNING_SIM_FRAME_BYTES, decode_learning_sim_command,
};
use serde_json::Value;
use std::{
    io::{self, BufRead, Write},
    sync::mpsc,
};
pub(super) fn ingress(tx: &mpsc::SyncSender<Result<LearningSimCommand, OwnerError>>) {
    let input = io::stdin();
    let mut input = input.lock();
    for _ in 0..96 {
        let mut bytes = Vec::with_capacity(4096);
        loop {
            let Ok(available) = input.fill_buf() else {
                let _ = tx.send(Err(OwnerError::Scope));
                return;
            };
            if available.is_empty() {
                return;
            }
            let n = available
                .iter()
                .position(|b| *b == b'\n')
                .map_or(available.len(), |n| n + 1);
            if bytes.len() + n > MAX_LEARNING_SIM_FRAME_BYTES {
                let _ = tx.send(Err(OwnerError::Scope));
                return;
            }
            bytes.extend_from_slice(&available[..n]);
            input.consume(n);
            if bytes.last() == Some(&b'\n') {
                break;
            }
        }
        let command = std::str::from_utf8(&bytes)
            .map_err(|_| OwnerError::Scope)
            .and_then(|text| build("learning local frame", decode_learning_sim_command(text)));
        if tx.send(command).is_err() {
            return;
        }
    }
}
pub(super) fn emit(value: &Value) -> Result<(), OwnerError> {
    let mut output = io::stdout().lock();
    build("learning response", writeln!(output, "{value}"))?;
    build("learning response flush", output.flush())
}
