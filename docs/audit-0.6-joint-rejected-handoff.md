# Preserve rejected joint completion handoffs

Date: 2026-09-12

Previously, `take_pending_completion` cleared the router cache and returned its
raw evidence to the external fault handler. A recorded execution then retained
only its generic completion-rejection marker. It could no longer report the
first rejected raw completion from its own journal after this transfer.

Recorded execution now copies the first handed-off `JointPendingCompletion` into
one fixed journal slot before releasing the router cache. The slot remains
available after normal event capture freezes. It preserves the original typed
completion and poll-start timestamp. The timestamp is only the actual lower
sampling boundary: no successful routing or reception timestamp is invented
when the post-poll clock failed. Unknown identities and incoherent completion
timestamps remain untrusted raw evidence rather than being rewritten or approved.

Later rejected handoffs still return their exact evidence to the caller. They
increment `unretained_rejected_completions`, saturating at `u64::MAX`, instead of
overwriting the first slot. This reports what this journal did not retain, not
what an external fault handler might have recorded. An empty handoff or a retry
against the same pending cache does not count. Separate identical completions
with identical timestamps do count when separately handed off. The retention
operation allocates nothing, does bounded work and never blocks Stop routing.

The behavioral test exercises both unknown-action rejection and a clock failure
after polling, retries without another queue poll, empty and repeated handoffs,
unchanged raw future timestamps, and separate identical rejected completions.
After these handoffs it routes the real primary supersession and independent
Stop ACK, verifies stationary state, and confirms that the original raw record,
unretained count and incomplete-history marker survive physical settlement.

Formatting, all-target workspace compilation, warnings-as-errors Clippy and the
12-crate architecture metadata check passed. Workspace all-target tests: 1,046
passed in 28 groups, zero failed or ignored. The qualified ONNX Runtime 1.23.2
library was selected through both native-library variables; no native skip
notices occurred. All 39 supervised-process tests passed. Final test log:
`/tmp/kinetra-joint-rejected-handoff-qualified.log`.

No crate, dependency or protocol changed. Tests reuse the existing prepared
joint fixture; production retention remains inside the approved joint module.
This auxiliary slot and count are not yet encoded in an Episode file. Complete
fault recording/export/replay must include this metadata and must not present
the frozen normal event prefix as a complete fault history. The broad goal,
including hardware qualification and complete fault paths, remains unfinished.
