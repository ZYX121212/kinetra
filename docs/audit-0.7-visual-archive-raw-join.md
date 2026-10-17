# Archived visual input to exact raw files and native rerun — 2026-10-03

The preceding checkpoint proved fixed raw retention and native file reload with
an independently supplied typed request. This checkpoint removes that duplicated
request requirement: the request is restored from the visual publication already
persisted in the episode, checked against an independently supplied profile, then
its references resolve the two digest-named raw files.

## Existing domain and storage boundary

`OnnxVisionRecording::request_from_publication` first calls the existing core
publication/profile validator. It rebuilds the two-field binding in its original
transport table order, independently configured camera/calibration/preparer roles,
original preparation/calibration, and original model request. Model/revision,
inference/execution IDs, requested time, deadline, state versions/sources/TTLs,
rectification and original references remain unchanged. Named publication,
request, field and payload failures retain their nested causes. No protocol,
request format or duplicate metadata codec is added.

`read_publication_from` verifies caller-selected raw streams using that recovered
request. `write_files_in` and `read_publication_files` provide an actual file
boundary: the caller chooses an existing raw directory, and each file has exactly
64 lowercase hexadecimal digest characters plus `.rgb` or `.f32`. Archive strings,
slot indices and handles never supply filesystem components. The selected fixed
image/tensor digest is the only content locator. This is bounded content lookup,
not an authority grant or authentication mechanism.

File creation is exclusive (`create_new`), never overwrites existing bytes, and
write/flush/sync/close occurs outside control. Two-file writes are not an atomic
transaction: partial caller-owned files may remain after failure. Reload validates
independent profile, original request window and original payload validity before
opening any file. It then uses the existing fixed-length/oversize/hash/preprocessing
checks, returning no reader on any failure. An original historical validation
instant is still supplied by the caller; there is no capture-time journal in these
raw files and reloading does not renew freshness.

The publication adapter does not validate the episode's runtime/generation,
independent source/calibration histories or physical outcome. Production joint
replay remains required for those contracts. The native harness performs that
replay first and recovers the publication from the newly reopened archive,
not from the original in-memory fixture. An independently configured profile
is still required; archive content is never used to invent trusted configuration.

## Actual producer/archive/native join

Native visual fixture production captures checked original pixels/tensor while
the original native backend owns its immutable reader, before control execution.
The backend is unloaded before control. The fixture retains fixed raw bytes
separately from state snapshots and actuator ownership.

Every existing saved visual episode scenario now writes/syncs/closes digest-named
raw files in its own temporary artifact directory, after completion/termination.
The already reopened and jointly replayed three-stream episode provides its
original visual publication. The new file API resolves both exact references,
reconstructs the original request, and a separate native backend reloads the
reviewed frozen model, runs known-image validation and performs actual inference.
The decoder uses the original completion/processing timestamps and independent
roles/calibration. The complete rerun projection (preparation, calibration,
bounds, area, centroid, confidence, metric record and time) equals the archive's
projection. This executes on successful and stopped tasks; rerunning perception
never promotes a stopped task to completion. Only owned files/directories are
removed after native unload.

The focused run passes 26 native Agent tests and 26 archive/raw native joins.
Evidence is `/tmp/kinetra-raw-join-source-native.log`, including:

    native_visual_archive_raw_join=true saved_closed_reopened=true original_request=true projection_matches=true

One new behavioral test additionally reconstructs a valid publication with its
two state table fields reversed and proves exact transport-envelope preservation.
Four independently valid substituted profiles (artifact, camera producer, field
roles, preparer) fail before either stream is read or a missing directory is
opened. Repeat writing rejects AlreadyExists and the original files still reload
unchanged. Exclusive deadline fails before missing-file I/O. Changed raw image
bytes fail digest validation before any inference. Its marker is:

    native_visual_archive_raw_rejections=true original_field_order=true profile_before_io=true no_overwrite=true wrong_bytes=true

## Scope and review

Only the existing approved ONNX payload adapter and existing Agent native test
file change. No dependency, crate, module, schema, live message, main CLI route,
real camera or actuator path is added. Temporary test artifact directories do not
change repository architecture. The payload adapter remains one fixed input/
retention boundary; its enlarged file is reviewed as approximately 700 production
lines plus behavioral tests. The Agent file remains a native integration test
boundary. A new large test helper was split into ordinary assertion/fixture
functions in that same test file after Clippy's function-size findings; no lint
was suppressed. Full focused workspace Clippy passed in
`/tmp/kinetra-raw-join-source-clippy.log`.

This closes typed-request restoration and digest-based file lookup for an
archived publication. It does not yet provide a user-facing model-rerun command,
a multi-input retention/eviction policy, a capture-time input journal, native
probability-map persistence, optional deployment attribution, physical sensor
qualification or automatic production recorder service integration. The existing
Agent archive command remains a World/calibration/physical replay tool. Separate
CLI and host replay dependency proposals remain pending, and the original full
vision goal remains active.


## Final frozen-source qualification

Final macOS gates all pass: exact current Agent archive example build, format,
workspace all-target check, Clippy with denied warnings, workspace all-target
tests, protocol generation and architecture metadata. Linux uses the same pinned
image, read-only source/registry/native-library mounts, locked/offline Cargo,
network disabled, private IPC and no device/privilege/port grant.

Each full suite passes **1,567 distinct tests / 37 groups / zero ignored**.
Linux additionally passes 26 actual native visual Agent tests, including **26
saved archive/raw file/native rerun joins**, the new profile/field-order/file
rejection matrix and existing actual offline command matrix; all 12 native vision
tests also pass. The independent native bootstrap preserves a 47-event Verified,
stationary, Clean and reaped archive. No unrelated process stress suite is
repeated or counted as new evidence for this unchanged process implementation.

Final evidence prefixes:

- `/tmp/kinetra-archive-raw-join-qualified-mac-driver.log`
- `/tmp/kinetra-archive-raw-join-qualified-final-{example-build,fmt,check,clippy,test,generation,metadata}.log`
- `/tmp/kinetra-archive-raw-join-qualified-linux-driver.log`
- `/tmp/kinetra-archive-raw-join-qualified-linux-{check,test,native-agent,native-vision,native}.log`
- `/tmp/kinetra-archive-raw-join-qualified-{mac,linux}-source-manifest.json`

Both independently collected inventories match all 510 input hashes; current
source is rehashed again after both drivers finish. Only the two existing source
files named above differ from the preceding checkpoint. The exact owned Linux
container `9225ef32074eb5021937ce1b87d14c6ea01d3c5fe8c274839866b1239fe24693` was stopped,
removed and independently confirmed absent. Final source remains unchanged.

This proves archived publication metadata plus exact raw-file lookup and actual
native rerun, within the stated caller-supplied profile/read-time/directory
boundary. It does not prove the remaining recorder-service, capture-journal,
multi-input/output persistence, user-facing command or real hardware scope.
Overall engineering estimate stays approximately 62%, and the original full
vision goal remains active.
