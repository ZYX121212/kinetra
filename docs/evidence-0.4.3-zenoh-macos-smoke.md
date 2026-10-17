# V0.4.3 Zenoh SHM macOS smoke evidence

Date: 2026-09-04

Status: **smoke PASS; not a production qualification**

## Scope

This is an out-of-workspace candidate check for Zenoh `1.10.0`. It validates
that the candidate can build on this macOS host and that a same-host TCP peer
can carry an explicitly allocated SHM buffer. It does not add Zenoh to Kinetra,
change any Kinetra API, or qualify crash cleanup, permissions, timing, or
actuator-path behavior.

## Fixture

- Rust toolchain: `rustc 1.96.0`, workspace-compatible minimum `1.85`;
- dependency: `zenoh = 1.10.0`, features `shared-memory`, `unstable`,
  `transport_tcp`, with default features disabled;
- topology: two separate processes on this host, subscriber listening on
  `tcp/127.0.0.1:17447`, publisher connecting to that endpoint;
- payload: 4096 bytes, every byte `0x4b`, allocated from
  `PosixShmProviderBackend` and published as `ZBytes`.

## Results

### Shared-memory path

The subscriber and publisher both enabled shared-memory transport. Observed
result:

```text
subscriber_status=0 publisher_status=0
subscriber expect_shm=true is_shm=true bytes_match=true
```

### Explicit copy fallback

The publisher still sent the explicit SHM buffer, while the subscriber disabled
shared-memory support. Observed result:

```text
subscriber_status=0 publisher_status=0
subscriber expect_shm=false is_shm=false bytes_match=true
```

This proves the candidate's basic same-host SHM and non-SHM fallback paths can
be exercised on this host. It does not prove that the fallback is bounded or
safe for a Kinetra actuator path; Kinetra must record the path as a typed
borrowed or copied outcome.

### Publisher crash after delivery

The publisher was made to abort immediately after the subscriber acknowledged
the SHM payload. Observed result:

```text
subscriber_status=0 publisher_status=134
subscriber expect_shm=true is_shm=true bytes_match=true
```

The reader could finish its validation after the publisher's abnormal exit.
This is a crash-tolerance smoke result, not proof that orphaned POSIX segments
are cleaned up or that a Kinetra lease can outlive the publisher.

### Reader crash after receipt

The subscriber was made to abort from its callback after validating the SHM
payload. Observed result:

```text
subscriber_status=134 publisher_status=0
subscriber expect_shm=true is_shm=true bytes_match=true
```

The publisher completed normally despite the reader loss. Cleanup ownership,
stale-reader detection, and bounded lease reclamation remain unqualified.

## Source audit: macOS cleanup and permissions

The exact `zenoh-shm 1.10.0` source used by the fixture was inspected after the
crash smokes:

- the public `cleanup_orphaned_shm_segments` implementation delegates to a
  platform function that is empty on every non-Linux target;
- Apple/BSD targets use an external advisory lock file under the process temp
  directory;
- POSIX SHM creation uses owner-read and owner-write permissions (`0600`);
- normal `Drop` attempts `munmap` and removes the segment only when it can take
  the exclusive lock.

Primary source: [zenoh-shm cleanup implementation](https://github.com/eclipse-zenoh/zenoh/blob/main/commons/zenoh-shm/src/posix_shm/cleanup.rs)
and [Unix SHM implementation](https://github.com/eclipse-zenoh/zenoh/blob/main/commons/zenoh-shm/src/shm/unix.rs).

The resulting Kinetra inference is fail-closed: abnormal process exit bypasses
normal `Drop`, while the current public orphan-cleanup entry point does nothing
on macOS. The crash smokes therefore do not satisfy Kinetra's orphan cleanup
gate. Zenoh on macOS remains **HOLD** until a supervised, bounded cleanup design
is proved or upstream provides equivalent behavior.

## Not yet qualified

- namespace and process-generation binding to a Kinetra reference;
- OS permission denial, configurable ownership, and stale-segment isolation;
- publisher/reader crash cleanup and lease timeout;
- receiver stall, SHM buffer invalidation, and bounded recovery;
- latency/allocation bounds under load;
- replay evidence integrated with Kinetra receipts.

The candidate therefore remains **unqualified for a Kinetra adapter**. The next
fixture should wrap this smoke path behind the Kinetra transport reference, the
bounded supervisor registry, and receipt contracts, then exercise the failure
matrix before any workspace dependency is proposed.

## Reproducible Kinetra contract wrapper

The follow-up fixture now lives at
`tools/qualification/zenoh/` as an intentionally nested, out-of-workspace
package. It wraps the two-process path with a `BulkDataTransportReference`,
`BulkDataSegmentRegistry`, and a borrowed/copied `BulkDataTransportReceipt`.
The package uses `zenoh = 1.10.0` with `shared-memory`, `unstable`, and
`transport_tcp`; no production Kinetra crate depends on it.

The reproducible commands are:

```text
cargo check --all-targets
cargo build
target/debug/kinetra-zenoh-qualification subscriber
target/debug/kinetra-zenoh-qualification publisher
```

On this macOS host the current results are:

```text
subscriber shared_memory=true is_shm=true bytes_match=true outcome=Borrowed
subscriber shared_memory=false is_shm=false bytes_match=true outcome=Copied
```

The fixture also verifies that publisher abort and reader abort do not prevent
the peer from completing its bounded hand-off. A subtle but important adapter
invariant was fixed during qualification: the application-owned
`ShmProvider` must remain alive for the entire publication hand-off. Retaining
only a `ZBytes` buffer lets the publisher report `is_shm=true` while the
receiver cannot map the segment and eventually times out.

The failure path is now reproducible as well. Running the publisher with
`--drop-payload` and the subscriber with `--expect-fallback` produces:

```text
subscriber shared_memory=true fallback=true reason=PublisherLost
registry_state=CleanupUnavailable outcome=Fallback
```

The subscriber validates the reference and retains a bounded reader lease
before the timeout. It then records publisher loss, records the reader lease
timeout, and records the platform cleanup limitation before emitting the
typed fallback receipt. No payload bytes are inspected on this path.

An identity-substitution case is also reproducible. Running the publisher with
`--tamper-namespace` and the subscriber with `--expect-rejection` produces:

```text
subscriber shared_memory=true validation_rejected=NamespaceMismatch
payload_inspected=false
```

The publisher still sends a SHM payload, but the subscriber rejects the
advertised reference against its locally expected namespace before retaining a
reader lease or examining the payload. This proves the ordering of the
identity gate at the real transport boundary.

Payload lineage substitution is also typed. Running the publisher with
`--tamper-payload` and the subscriber with `--expect-digest-mismatch` produces
the same result on both the SHM and explicit-copy paths:

```text
subscriber digest_mismatch=true
outcome=Fallback { reason: DigestMismatch }
```

The subscriber may inspect the received bytes to compute the digest, but it
never constructs a borrowed or copied success receipt for a payload whose
content differs from the advertised descriptor.

All current scenarios can be replayed as one bounded matrix with:

```text
./tools/qualification/zenoh/qualify.sh
```

The runner builds the nested fixture once, starts fresh publisher/subscriber
pairs for each case, checks the expected subscriber evidence, accepts the
documented non-zero status for intentional abort cases, and retains per-case
logs under `/tmp`.

These results strengthen the candidate evidence but do not promote Zenoh to a
production dependency. macOS orphan cleanup, permission isolation, stale
reader reclamation, and actuator-path latency bounds remain outside this
qualification and continue to require a supervised adapter design.
