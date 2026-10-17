# V0.4.3 Zenoh qualification process-status gate

On 2026-10-02 the existing candidate matrix was found to decide PASS from log
keywords alone. It printed child exit statuses but did not require them to match
the scenario. A subscriber or publisher that logged success and then failed could
therefore be counted as passing qualification.

`tools/qualification/zenoh/qualify.sh` now requires both child statuses before
checking the retained subscriber evidence. Ordinary scenarios require 0/0.
Intentional publisher abort requires subscriber 0/publisher 134; intentional
reader abort requires subscriber 134/publisher 0. Any mismatch returns failure
before the per-case PASS or final matrix PASS. Existing exact log checks remain.
The script also uses `cargo build --locked` to preserve the reviewed resolution.
No vendor/Rust code, dependency selection, actuator path or production adapter
boundary changed.

## Verification

`sh -n tools/qualification/zenoh/qualify.sh` passed. Two retained Python standard-
library regression tests in `tools/qualification/zenoh/test_qualify.py` simulate
success text followed by either subscriber exit 2 or publisher exit 2. Both prove
that the matrix returns nonzero and prints neither first-case nor final PASS.
`python3 tools/qualification/zenoh/test_qualify.py` completed with exit zero;
log: `/tmp/kinetra-zenoh-status-tests.log`.

The actual out-of-workspace macOS Zenoh candidate then ran all nine scenarios
with `CARGO_NET_OFFLINE=true sh tools/qualification/zenoh/qualify.sh`:

| Scenario | Subscriber | Publisher |
| --- | ---: | ---: |
| SHM borrowed | 0 | 0 |
| Explicit copy fallback | 0 | 0 |
| Publisher loss, SHM | 0 | 0 |
| Publisher loss, copy | 0 | 0 |
| Namespace rejection | 0 | 0 |
| Digest mismatch, SHM | 0 | 0 |
| Digest mismatch, copy | 0 | 0 |
| Intentional publisher abort | 0 | 134 |
| Intentional reader abort | 134 | 0 |

The matrix returned terminal exit status zero after all exact status and evidence
checks passed. Summary log: `/tmp/kinetra-zenoh-status-qualification.log`.
Per-process logs: `/tmp/kinetra-zenoh-qualification.SgfYzt`.
All children were waited on before the script returned; no qualification child
was left running. Architecture metadata validation still passed for 12 crates.
`git diff --check` passed. Root Rust source is unchanged from its 1,343-test
macOS/Linux qualification; those suites are not presented as newly rerun here.

## Remaining boundary

This strengthens the existing qualification-only candidate. It does not select
Zenoh for production, authenticate a remote Agent, establish OS permissions,
prove stale-reader/orphan cleanup or qualify actuator-path timing. The pending
supervised host replay and real hardware acceptance gates remain separate.
