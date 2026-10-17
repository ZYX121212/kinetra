# 0.6 XL330 failed-command handoff evidence audit

Native owner first-fault diagnostics previously retained command identity,
reported write prefix and last verified local anchor, but did not expose the
first handoff sample held by the unique dispatched token. `Xl330OwnerFault` now
retains `handoff_at` independently of the last anchor and later failure publication.
`Xl330WriteIo::handoff_at` reads the active/failed token's original sample without
clock query, transport access or a new token.

Some identifies the actual authorized pre-offer local sample. It is not kernel
completion time, drive register acceptance or physical outcome. Native errors
may have unreported effects even when the known prefix is zero; zero prefix
cannot erase an authorized handoff. None identifies preparation/pre-offer failures
without authorizing a handoff. After successful ACK the executor no longer holds
the dispatched token; the ACK already preserves its own original dispatch sample.
No time is reconstructed from permit use, later clock recovery, acquisition or
failure settlement. First-fault metadata remains immutable through closing.

## Behavioral evidence

A new owner test exercises an actual native write call returning BrokenPipe with
zero reported prefix: handoff and anchor remain the real first offer sample, while
a later qualified query separately dates the Transport completion. No progress,
ACK, rejection-as-if-unexecuted, retry or Stop is fabricated. Existing tests now
check handoff retention through partial writes and post-write clock failure,
absence before a post-read quiet-boundary clock failure, getter behavior before
authorization/after ACK, and exact handoff time through real kernel EOF/corrupt ACK
failure composition and immutable owner settlement.

No extra mutable timestamp is stored in the transaction: the evidence comes
directly from its unique retained dispatch token. No new dependency, queue, crate,
wire schema, unsafe code or physical operation is added. This improves observable
native failure evidence; it does not implement production serial startup, qualify
sensor/USB timing or prove physical watchdog stopping. Those acceptance gates
remain open.

Final qualification passed: formatting, all-target workspace compilation, Clippy
with warnings denied and architecture metadata for 12 crates. All-target workspace
tests passed with both native ONNX variables selecting qualified 1.23.2:
1,295 passing tests across 31 groups, zero failures/ignored/native skips; hardware
library 146, native joint composition 4, read-only Unix probe 7, supervised process
integration 39 (8.98 s). Full output:
`/tmp/kinetra-xl330-handoff-qualified.log`.
