//! Out-of-workspace Zenoh candidate fixture for V0.4.3 qualification.
//!
//! The binary deliberately has two explicit roles so the caller can run them
//! as separate processes. It sends Kinetra reference metadata on one key and a
//! Zenoh SHM (or explicit copy) payload on another key. The receiver validates
//! the reference before examining or exposing the payload and emits a Kinetra
//! transport receipt. This is evidence for the adapter boundary, not a
//! production transport implementation.

use std::{env, error::Error, fmt, process, time::Duration};

use kinetra_core::{
    BulkDataDescriptor, BulkDataDigest, BulkDataHandle, BulkDataKind, BulkDataNamespace,
    BulkDataPoolGeneration, BulkDataSchemaRevision, BulkDataShape, BulkDataTransportReceipt,
    BulkDataTransportReference, ClockDomain, ClockKind, RuntimeGenerationId, StateSourceId,
    StateVersion, Timestamp,
};
use kinetra_runtime::{BulkDataCleanupOutcome, BulkDataSegmentRegistry};
use sha2::{Digest, Sha256};
use zenoh::{
    Config, Wait,
    bytes::ZBytes,
    qos::{CongestionControl, Reliability},
    shm::{GarbageCollect, PosixShmProviderBackend, ShmBuf, ShmProvider, ShmProviderBuilder},
};
use zenoh_buffers::ZBuf;

const ENDPOINT: &str = "tcp/127.0.0.1:17447";
const METADATA_KEY: &str = "kinetra/qualification/v043/metadata";
const PAYLOAD_KEY: &str = "kinetra/qualification/v043/payload";
const HELD_KEY: &str = "kinetra/qualification/v043/reader-held";
const SHM_BYTES: usize = 4096;
const MAX_METADATA_BYTES: usize = 192;
const PAYLOAD: &[u8] = &[0x4b; SHM_BYTES];
const CLOCK_ID: u128 = 0x4b_5452_5630_3433;
const CHECK_NANOS: u64 = 11;
const NAMESPACE: u128 = 0x4b_494e_4554_5241;
const RUNTIME_GENERATION: u128 = 43;
const POOL_GENERATION: u64 = 7;
const SLOT_GENERATION: u64 = 1;
const RECEIVE_TIMEOUT: Duration = Duration::from_secs(15);
const DROP_PAYLOAD_HANDOFF: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Publisher,
    Subscriber,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReferenceTamper {
    None,
    Namespace,
    RuntimeGeneration,
    PoolGeneration,
    Expired,
    ForeignClock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PayloadLengthTamper {
    None,
    Truncated,
    Oversized,
}

impl PayloadLengthTamper {
    const fn byte_length(self) -> usize {
        match self {
            Self::None => SHM_BYTES,
            Self::Truncated => SHM_BYTES - 1,
            Self::Oversized => SHM_BYTES + 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PayloadBoundsError {
    DescriptorExceedsCapacity,
    LengthMismatch { expected: u64, received: usize },
}

impl fmt::Display for PayloadBoundsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "fixture payload bounds rejected: {self:?}")
    }
}

impl Error for PayloadBoundsError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Options {
    mode: Mode,
    shared_memory: bool,
    abort_after_delivery: bool,
    drop_payload: bool,
    expect_fallback: bool,
    reference_tamper: ReferenceTamper,
    expect_rejection: bool,
    tamper_payload: bool,
    expect_digest_mismatch: bool,
    payload_length_tamper: PayloadLengthTamper,
    expect_length_rejection: bool,
    hold_reader: bool,
    pressure_gc: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FixtureError(&'static str);

impl fmt::Display for FixtureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl Error for FixtureError {}

fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    // Qualification-only vendor diagnostics are opt-in through RUST_LOG.
    // Without that variable, Zenoh does not install a logging subscriber.
    zenoh::try_init_log_from_env();
    if env::args().nth(1).as_deref() == Some("cleanup") {
        validate_cleanup_arguments(env::args().skip(2))?;
        if !cfg!(target_os = "linux") {
            return Err(Box::new(FixtureError(
                "explicit orphan cleanup requires Linux",
            )));
        }
        // Qualification-only synchronous scan, before any async runtime/session.
        // The isolated external observer owns its process deadline and verifies
        // the actual namespace afterward; this void API cannot prove success.
        zenoh::shm::cleanup_orphaned_shm_segments();
        println!("cleanup scan_returned=true");
        return Ok(());
    }
    let options = parse_options()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()?;
    runtime.block_on(async move {
        match options.mode {
            Mode::Publisher => publish(options).await,
            Mode::Subscriber => subscribe(options).await,
        }
    })
}

fn validate_cleanup_arguments(
    mut arguments: impl Iterator<Item = String>,
) -> Result<(), FixtureError> {
    if arguments.next().as_deref() != Some("--isolated-shm") || arguments.next().is_some() {
        return Err(FixtureError(
            "cleanup requires exactly --isolated-shm in a disposable private namespace",
        ));
    }
    Ok(())
}

fn parse_options() -> Result<Options, FixtureError> {
    parse_options_from(env::args().skip(1))
}

fn parse_options_from(
    mut arguments: impl Iterator<Item = String>,
) -> Result<Options, FixtureError> {
    let mode = match arguments.next().as_deref() {
        Some("publisher") => Mode::Publisher,
        Some("subscriber") => Mode::Subscriber,
        _ => {
            return Err(FixtureError(
                "usage: fixture <publisher|subscriber> [--copy] [--abort] [--drop-payload] [--expect-fallback] [--tamper-namespace|--tamper-runtime-generation|--tamper-pool-generation|--expired-reference|--foreign-clock] [--expect-rejection] [--tamper-payload] [--expect-digest-mismatch] [--truncate-payload|--oversize-payload] [--expect-length-rejection]",
            ));
        }
    };
    let mut shared_memory = true;
    let mut abort_after_delivery = false;
    let mut drop_payload = false;
    let mut expect_fallback = false;
    let mut reference_tamper = ReferenceTamper::None;
    let mut expect_rejection = false;
    let mut tamper_payload = false;
    let mut expect_digest_mismatch = false;
    let mut payload_length_tamper = PayloadLengthTamper::None;
    let mut expect_length_rejection = false;
    let mut hold_reader = false;
    let mut pressure_gc = false;
    for argument in arguments {
        match argument.as_str() {
            "--pressure-gc" => {
                if pressure_gc || mode != Mode::Publisher {
                    return Err(FixtureError("pressure probe requires one publisher flag"));
                }
                pressure_gc = true;
            }
            "--copy" => shared_memory = false,
            "--abort" => abort_after_delivery = true,
            "--drop-payload" => drop_payload = true,
            "--expect-fallback" => expect_fallback = true,
            flag @ ("--tamper-namespace"
            | "--tamper-runtime-generation"
            | "--tamper-pool-generation"
            | "--expired-reference"
            | "--foreign-clock") => {
                if reference_tamper != ReferenceTamper::None {
                    return Err(FixtureError("reference mutations must be unique"));
                }
                reference_tamper = match flag {
                    "--tamper-namespace" => ReferenceTamper::Namespace,
                    "--tamper-runtime-generation" => ReferenceTamper::RuntimeGeneration,
                    "--tamper-pool-generation" => ReferenceTamper::PoolGeneration,
                    "--expired-reference" => ReferenceTamper::Expired,
                    _ => ReferenceTamper::ForeignClock,
                };
            }
            "--expect-rejection" => expect_rejection = true,
            "--tamper-payload" => tamper_payload = true,
            "--expect-digest-mismatch" => expect_digest_mismatch = true,
            flag @ ("--truncate-payload" | "--oversize-payload") => {
                if payload_length_tamper != PayloadLengthTamper::None {
                    return Err(FixtureError("payload length mutations must be unique"));
                }
                payload_length_tamper = if flag == "--truncate-payload" {
                    PayloadLengthTamper::Truncated
                } else {
                    PayloadLengthTamper::Oversized
                };
            }
            "--expect-length-rejection" => expect_length_rejection = true,
            "--hold-reader" => {
                if hold_reader || mode != Mode::Subscriber {
                    return Err(FixtureError("reader hold requires one subscriber flag"));
                }
                hold_reader = true;
            }
            _ => return Err(FixtureError("unknown fixture option")),
        }
    }
    if pressure_gc
        && (!shared_memory
            || abort_after_delivery
            || drop_payload
            || expect_fallback
            || reference_tamper != ReferenceTamper::None
            || expect_rejection
            || tamper_payload
            || expect_digest_mismatch
            || payload_length_tamper != PayloadLengthTamper::None
            || expect_length_rejection)
    {
        return Err(FixtureError(
            "pressure probe requires an unchanged SHM payload",
        ));
    }
    Ok(Options {
        mode,
        shared_memory,
        abort_after_delivery,
        drop_payload,
        expect_fallback,
        reference_tamper,
        expect_rejection,
        tamper_payload,
        expect_digest_mismatch,
        payload_length_tamper,
        expect_length_rejection,
        hold_reader,
        pressure_gc,
    })
}

fn config_for(mode: Mode, shared_memory: bool) -> Result<Config, Box<dyn Error + Send + Sync>> {
    let mut config = Config::default();
    config.insert_json5("mode", "\"peer\"")?;
    config.insert_json5("scouting/multicast/enabled", "false")?;
    if shared_memory {
        // Initialize the SHM subsystem during session startup. The explicit
        // mode removes the lazy-init race from a two-process qualification
        // fixture and makes a failed SHM setup visible before publication.
        config.insert_json5("transport/shared_memory/mode", "\"init\"")?;
    }
    config
        .transport
        .shared_memory
        .set_enabled(shared_memory)
        .map_err(|_| FixtureError("invalid shared-memory setting"))?;
    config
        .transport
        .shared_memory
        .transport_optimization
        .set_message_size_threshold(1)
        .map_err(|_| FixtureError("invalid SHM message threshold"))?;
    match mode {
        Mode::Publisher => {
            let endpoint = ENDPOINT
                .parse::<zenoh::config::EndPoint>()
                .map_err(|_| FixtureError("invalid listener endpoint"))?;
            config
                .listen
                .endpoints
                .set(vec![endpoint])
                .map_err(|_| FixtureError("invalid listener endpoint list"))?;
            config
                .connect
                .endpoints
                .set(Vec::<zenoh::config::EndPoints>::new())
                .map_err(|_| FixtureError("invalid connector endpoint list"))?;
        }
        Mode::Subscriber => {
            config
                .listen
                .endpoints
                .set(Vec::<zenoh::config::EndPoint>::new())
                .map_err(|_| FixtureError("invalid listener endpoint list"))?;
            let endpoint = ENDPOINT
                .parse::<zenoh::config::EndPoint>()
                .map_err(|_| FixtureError("invalid connector endpoint"))?;
            config
                .connect
                .endpoints
                .set(vec![endpoint.into()])
                .map_err(|_| FixtureError("invalid connector endpoint list"))?;
        }
    }
    Ok(config)
}

async fn log_transport_state(
    session: &zenoh::Session,
    role: &'static str,
) -> Result<(), FixtureError> {
    if env::var_os("RUST_LOG").is_none() {
        return Ok(());
    }
    // The isolated fixture has exactly one peer. Inspect at most two entries;
    // this vendor snapshot is diagnostic work, never a control-path contract.
    let mut transports = session.info().transports().await;
    let transport = transports
        .next()
        .ok_or(FixtureError("native diagnostic requires one transport"))?;
    if transports.next().is_some() {
        return Err(FixtureError("native diagnostic found multiple transports"));
    }
    println!(
        "native_transport role={role} negotiated_shm={}",
        transport.is_shm()
    );
    Ok(())
}

async fn publish(options: Options) -> Result<(), Box<dyn Error + Send + Sync>> {
    let session = zenoh::open(config_for(Mode::Publisher, options.shared_memory)?).await?;
    let metadata_publisher = session
        .declare_publisher(METADATA_KEY)
        .reliability(Reliability::Reliable)
        .congestion_control(CongestionControl::Block)
        .await?;
    let payload_publisher = session
        .declare_publisher(PAYLOAD_KEY)
        .reliability(Reliability::Reliable)
        .congestion_control(CongestionControl::Block)
        .await?;

    let mut matched = false;
    for _ in 0..150 {
        let metadata_matched = metadata_publisher.matching_status().await?.matching();
        let payload_matched =
            options.drop_payload || payload_publisher.matching_status().await?.matching();
        if metadata_matched && payload_matched {
            matched = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if !matched {
        return Err(Box::new(FixtureError(
            "subscriber did not match both fixture publishers before deadline",
        )));
    }
    log_transport_state(&session, "publisher").await?;
    let held_subscriber = if options.pressure_gc {
        Some(session.declare_subscriber(HELD_KEY).await?)
    } else {
        None
    };
    let reference = fixture_reference()?;
    let advertised_reference = tampered_reference(reference, options.reference_tamper)?;
    metadata_publisher
        .put(ZBytes::from(encode_reference(advertised_reference)))
        .await?;
    let (payload, mut shm_provider) = if options.drop_payload {
        println!("publisher payload_dropped=true");
        (None, None)
    } else {
        let (payload, provider) = if options.shared_memory {
            let (payload, provider) = tokio::task::spawn_blocking(move || {
                allocate_shm_payload(
                    options.tamper_payload,
                    options.payload_length_tamper.byte_length(),
                )
            })
            .await??;
            (payload, Some(provider))
        } else {
            let mut bytes = PAYLOAD.to_vec();
            bytes.resize(options.payload_length_tamper.byte_length(), 0x4b);
            if options.tamper_payload {
                bytes[0] ^= 0x01;
            }
            (ZBytes::from(bytes), None)
        };
        println!(
            "publisher payload_len={} payload_is_shm={}",
            payload.len(),
            payload.as_shm().is_some()
        );
        (Some(payload), provider)
    };
    if let Some(payload) = payload {
        // Use the session-level put API, matching Zenoh's own SHM
        // qualification fixture. It preserves the application-owned SHM
        // buffer instead of introducing another publisher-builder conversion
        // layer.
        session
            .put(PAYLOAD_KEY, ZBuf::from(payload))
            .congestion_control(CongestionControl::Block)
            .await?;
    }
    if let Some(held_subscriber) = held_subscriber {
        let sample = tokio::time::timeout(RECEIVE_TIMEOUT, held_subscriber.recv_async())
            .await
            .map_err(|_| FixtureError("native reader hold acknowledgement timed out"))??;
        if sample.payload().len() != 1 || sample.payload().to_bytes().as_ref() != [1] {
            return Err(Box::new(FixtureError(
                "pressure probe requires an actual native held view",
            )));
        }
        let provider = shm_provider
            .take()
            .ok_or(FixtureError("pressure probe has no provider"))?;
        shm_provider = Some(
            tokio::task::spawn_blocking(move || {
                probe_allocator(&provider)?;
                Ok::<_, Box<dyn Error + Send + Sync>>(provider)
            })
            .await??,
        );
    }
    println!(
        "publisher shared_memory={} bytes={} reference={}",
        options.shared_memory,
        PAYLOAD.len(),
        advertised_reference.namespace()
    );
    if options.abort_after_delivery {
        tokio::time::sleep(Duration::from_millis(100)).await;
        process::abort();
    }
    // Keep the provider and publisher alive for a bounded hand-off window.
    // SHM receivers must attach before the application-owned segment is
    // dropped, but the fixture must not wait indefinitely.
    let handoff = if options.drop_payload {
        DROP_PAYLOAD_HANDOFF
    } else {
        Duration::from_secs(2)
    };
    tokio::time::sleep(handoff).await;
    session.close().await?;
    // Keep the application-owned provider alive through session shutdown.
    // This explicit drop is part of the qualification contract: a buffer
    // alone is not sufficient to keep its POSIX segment mappable by a peer.
    drop(shm_provider);
    Ok(())
}

async fn subscribe(options: Options) -> Result<(), Box<dyn Error + Send + Sync>> {
    let session = zenoh::open(config_for(Mode::Subscriber, options.shared_memory)?).await?;
    let metadata_subscriber = session.declare_subscriber(METADATA_KEY).await?;
    let payload_subscriber = session.declare_subscriber(PAYLOAD_KEY).await?;
    let metadata_sample = tokio::time::timeout(RECEIVE_TIMEOUT, metadata_subscriber.recv_async())
        .await
        .map_err(|_| FixtureError("metadata receive timeout"))??;
    log_transport_state(&session, "subscriber").await?;
    // Check transport length before collecting fragmented metadata into bytes.
    if metadata_sample.payload().len() > MAX_METADATA_BYTES {
        return Err(Box::new(FixtureError("metadata exceeds fixture capacity")));
    }
    let reference = decode_reference(&metadata_sample.payload().to_bytes())?;
    let checked_at = fixture_check_time()?;
    let expected_namespace =
        BulkDataNamespace::new(NAMESPACE).ok_or(FixtureError("namespace is zero"))?;
    let expected_runtime_generation = RuntimeGenerationId::new(RUNTIME_GENERATION)
        .ok_or(FixtureError("runtime generation is zero"))?;
    let expected_pool_generation = BulkDataPoolGeneration::new(POOL_GENERATION)
        .ok_or(FixtureError("pool generation is zero"))?;

    // Kinetra's gate: identity and freshness precede any payload inspection.
    let validation = reference.validate_at(
        expected_namespace,
        expected_runtime_generation,
        expected_pool_generation,
        checked_at,
    );
    if let Err(error) = validation {
        if options.expect_rejection {
            println!(
                "subscriber shared_memory={} validation_rejected={:?} payload_inspected=false reader_retained=false",
                options.shared_memory, error
            );
            session.close().await?;
            return Ok(());
        }
        return Err(Box::new(error));
    }
    if options.expect_rejection {
        return Err(Box::new(FixtureError(
            "reference accepted while rejection was expected",
        )));
    }
    validate_descriptor_capacity(reference.descriptor().byte_length())?;
    let mut registry = BulkDataSegmentRegistry::<1>::new()?;
    registry.register(reference, reference.descriptor().observed_at())?;
    registry.retain_reader(
        reference,
        expected_namespace,
        expected_runtime_generation,
        expected_pool_generation,
        checked_at,
    )?;

    let payload_sample = match tokio::time::timeout(
        RECEIVE_TIMEOUT,
        payload_subscriber.recv_async(),
    )
    .await
    {
        Ok(sample) => {
            if options.expect_fallback {
                return Err(Box::new(FixtureError(
                    "payload arrived while fallback was expected",
                )));
            }
            sample?
        }
        Err(_) if options.expect_fallback => {
            // The publisher has intentionally exited without a payload. The
            // registry records publisher loss first, then a bounded reader
            // lease timeout, and finally an explicit unavailable cleanup
            // outcome. No payload bytes are inspected on this path.
            let failure_at = Timestamp::from_nanos(
                reference.descriptor().observed_at().domain(),
                checked_at.as_nanos() + 1,
            );
            registry.mark_publisher_lost(reference.runtime_generation(), failure_at)?;
            registry
                .mark_reader_lost(reference, failure_at)?
                .ok_or(FixtureError(
                    "reader loss did not produce cleanup candidate",
                ))?;
            registry.record_cleanup(reference, BulkDataCleanupOutcome::Unavailable, failure_at)?;
            let receipt = BulkDataTransportReceipt::fallback(
                reference,
                kinetra_core::BulkDataTransportFallbackReason::PublisherLost,
                failure_at,
            )?;
            println!(
                "subscriber shared_memory={} fallback=true reason=PublisherLost registry_state={:?} outcome={:?}",
                options.shared_memory,
                registry.state(reference)?,
                receipt.outcome()
            );
            session.close().await?;
            return Ok(());
        }
        Err(_) => return Err(Box::new(FixtureError("payload receive timeout"))),
    };
    let payload = payload_sample.payload();
    let bounds = validate_payload_length(reference.descriptor().byte_length(), payload.len());
    if let Err(error) = bounds {
        registry.release_reader(reference, checked_at)?;
        if options.expect_length_rejection {
            println!(
                "subscriber shared_memory={} payload_rejected={:?} payload_inspected=false payload_copied=false reader_released=true",
                options.shared_memory, error
            );
            session.close().await?;
            return Ok(());
        }
        return Err(Box::new(error));
    }
    if options.expect_length_rejection {
        return Err(Box::new(FixtureError(
            "payload length accepted while rejection was expected",
        )));
    }
    let is_shm = payload.as_shm().is_some();
    if options.hold_reader {
        println!("subscriber reader_hold_started=true is_shm={is_shm} payload_copied=false");
        session.put(HELD_KEY, vec![u8::from(is_shm)]).await?;
        // Retain the transport sample and registry lease before any byte copy.
        // This is an external qualification observation window, not control work.
        tokio::time::sleep(Duration::from_secs(8)).await;
    }
    let bytes = if let Some(shm) = payload.as_shm() {
        shm.as_ref().to_vec()
    } else {
        payload.to_bytes().into_owned()
    };
    let digest = BulkDataDigest::from_bytes(Sha256::digest(&bytes).into());
    if digest != reference.descriptor().digest() {
        if options.expect_digest_mismatch {
            registry.release_reader(reference, checked_at)?;
            let receipt = BulkDataTransportReceipt::fallback(
                reference,
                kinetra_core::BulkDataTransportFallbackReason::DigestMismatch,
                checked_at,
            )?;
            println!(
                "subscriber shared_memory={} digest_mismatch=true payload_inspected=true outcome={:?}",
                options.shared_memory,
                receipt.outcome()
            );
            session.close().await?;
            return Ok(());
        }
        return Err(Box::new(FixtureError("payload digest mismatch")));
    }
    if bytes != PAYLOAD {
        return Err(Box::new(FixtureError(
            "payload bytes did not match fixture",
        )));
    }
    let receipt = if is_shm {
        BulkDataTransportReceipt::borrowed(reference, digest, checked_at)?
    } else {
        BulkDataTransportReceipt::copied(reference, digest, checked_at)?
    };
    registry.release_reader(reference, checked_at)?;
    println!(
        "subscriber shared_memory={} is_shm={} bytes_match=true outcome={:?}",
        options.shared_memory,
        is_shm,
        receipt.outcome()
    );
    if options.abort_after_delivery {
        process::abort();
    }
    session.close().await?;
    Ok(())
}

fn allocate_shm_payload(
    tamper_payload: bool,
    byte_length: usize,
) -> Result<(ZBytes, ShmProvider<PosixShmProviderBackend>), Box<dyn Error + Send + Sync>> {
    // Leave allocator metadata headroom; the backend size is not the payload
    // size and a segment exactly equal to one allocation is not portable
    // across Zenoh SHM backends.
    let backend = PosixShmProviderBackend::builder(SHM_BYTES * 4).wait()?;
    let provider = ShmProviderBuilder::backend(backend).wait();
    let layout = provider.alloc_layout(byte_length)?;
    // Fresh finite pool: refuse allocation failure rather than waiting for space.
    let mut buffer = layout.alloc().wait()?;
    if !buffer.is_valid() || buffer.as_ref().len() != byte_length {
        return Err(Box::new(FixtureError("allocated SHM buffer is invalid")));
    }
    buffer.as_mut().fill(0x4b);
    if tamper_payload {
        buffer.as_mut()[0] ^= 0x01;
    }
    Ok((ZBytes::from(buffer), provider))
}

// Runs on a blocking worker, never an async executor/control thread. The fixed
// provider and eight-attempt horizon keep both storage and work bounded. Native
// call duration is observed, not a guarantee of scheduling or hard real-time.
fn probe_allocator(
    provider: &ShmProvider<PosixShmProviderBackend>,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let layout = provider.alloc_layout(SHM_BYTES)?;
    let mut held = Vec::with_capacity(8);
    let mut exhausted = false;
    let mut longest = Duration::ZERO;
    for _ in 0..8 {
        let started = std::time::Instant::now();
        let allocation = layout.alloc().wait(); // JustAlloc: no BlockOn policy.
        longest = longest.max(started.elapsed());
        match allocation {
            Ok(mut buffer) => {
                buffer.as_mut().fill(0xa5);
                held.push(buffer);
            }
            Err(zenoh::shm::ZAllocError::OutOfMemory | zenoh::shm::ZAllocError::NeedDefragment) => {
                exhausted = true;
                break;
            }
            Err(error) => return Err(Box::new(error)),
        }
    }
    if !exhausted || held.is_empty() {
        return Err(Box::new(FixtureError(
            "bounded pressure did not establish exhaustion",
        )));
    }
    if longest > Duration::from_millis(100) {
        return Err(Box::new(FixtureError(
            "observed native allocation exceeded probe budget",
        )));
    }
    println!(
        "pressure reader_held=true exhausted=true retained={} max_alloc_us={}",
        held.len(),
        longest.as_micros()
    );
    drop(held.pop());
    let started = std::time::Instant::now();
    let mut recovered = layout.alloc().with_policy::<GarbageCollect>().wait()?;
    let elapsed = started.elapsed();
    if elapsed > Duration::from_millis(100)
        || !recovered.is_valid()
        || recovered.as_ref().len() != SHM_BYTES
    {
        return Err(Box::new(FixtureError(
            "native allocation recovery failed probe contract",
        )));
    }
    recovered.as_mut().fill(0x5a);
    println!(
        "pressure recovered=true safe_gc=true recovery_us={}",
        elapsed.as_micros()
    );
    Ok(())
}

fn fixture_reference() -> Result<BulkDataTransportReference, Box<dyn Error + Send + Sync>> {
    let clock = ClockDomain::monotonic(CLOCK_ID).ok_or(FixtureError("clock id is zero"))?;
    let observed_at = Timestamp::from_nanos(clock, 10);
    let valid_until = Timestamp::from_nanos(clock, 1_000_000_000);
    let digest = BulkDataDigest::from_bytes(Sha256::digest(PAYLOAD).into());
    let descriptor = BulkDataDescriptor::new(
        BulkDataHandle::new(0, SLOT_GENERATION)?,
        BulkDataKind::Tensor,
        BulkDataSchemaRevision::new(1)?,
        u64::try_from(PAYLOAD.len())?,
        BulkDataShape::new(1, [u32::try_from(PAYLOAD.len())?, 0, 0, 0])?,
        StateSourceId::from_u128(0x53454e534f52),
        observed_at,
        valid_until,
        StateVersion::new(1),
        digest,
        None,
    )?;
    Ok(BulkDataTransportReference::new(
        BulkDataNamespace::new(NAMESPACE).ok_or(FixtureError("namespace is zero"))?,
        RuntimeGenerationId::new(RUNTIME_GENERATION)
            .ok_or(FixtureError("runtime generation is zero"))?,
        BulkDataPoolGeneration::new(POOL_GENERATION)
            .ok_or(FixtureError("pool generation is zero"))?,
        descriptor,
    ))
}

fn validate_descriptor_capacity(byte_length: u64) -> Result<(), PayloadBoundsError> {
    if byte_length == 0 || byte_length > SHM_BYTES as u64 {
        return Err(PayloadBoundsError::DescriptorExceedsCapacity);
    }
    Ok(())
}

fn validate_payload_length(expected: u64, received: usize) -> Result<(), PayloadBoundsError> {
    validate_descriptor_capacity(expected)?;
    if u64::try_from(received).ok() != Some(expected) {
        return Err(PayloadBoundsError::LengthMismatch { expected, received });
    }
    Ok(())
}

fn tampered_reference(
    reference: BulkDataTransportReference,
    tamper: ReferenceTamper,
) -> Result<BulkDataTransportReference, Box<dyn Error + Send + Sync>> {
    let namespace = if tamper == ReferenceTamper::Namespace {
        BulkDataNamespace::new(NAMESPACE + 1).ok_or(FixtureError("tampered namespace is zero"))?
    } else {
        reference.namespace()
    };
    let runtime = if tamper == ReferenceTamper::RuntimeGeneration {
        RuntimeGenerationId::new(RUNTIME_GENERATION + 1)
            .ok_or(FixtureError("tampered runtime generation is zero"))?
    } else {
        reference.runtime_generation()
    };
    let pool = if tamper == ReferenceTamper::PoolGeneration {
        BulkDataPoolGeneration::new(POOL_GENERATION + 1)
            .ok_or(FixtureError("tampered pool generation is zero"))?
    } else {
        reference.pool_generation()
    };
    let original = reference.descriptor();
    let descriptor = if matches!(
        tamper,
        ReferenceTamper::Expired | ReferenceTamper::ForeignClock
    ) {
        let clock = if tamper == ReferenceTamper::ForeignClock {
            ClockDomain::monotonic(CLOCK_ID + 1).ok_or(FixtureError("foreign clock is zero"))?
        } else {
            original.observed_at().domain()
        };
        let (observed, until) = if tamper == ReferenceTamper::Expired {
            (0, CHECK_NANOS)
        } else {
            (
                original.observed_at().as_nanos(),
                original.valid_until().as_nanos(),
            )
        };
        BulkDataDescriptor::new(
            original.handle(),
            original.kind(),
            original.schema_revision(),
            original.byte_length(),
            original.shape(),
            original.source(),
            Timestamp::from_nanos(clock, observed),
            Timestamp::from_nanos(clock, until),
            original.state_version(),
            original.digest(),
            original.frame_id(),
        )?
    } else {
        original
    };
    Ok(BulkDataTransportReference::new(
        namespace, runtime, pool, descriptor,
    ))
}

fn fixture_check_time() -> Result<Timestamp, FixtureError> {
    // Independent deterministic receiver clock, never derived from received metadata.
    let clock = ClockDomain::monotonic(CLOCK_ID).ok_or(FixtureError("clock id is zero"))?;
    Ok(Timestamp::from_nanos(clock, CHECK_NANOS))
}

fn encode_reference(reference: BulkDataTransportReference) -> Vec<u8> {
    let descriptor = reference.descriptor();
    let mut bytes = Vec::with_capacity(MAX_METADATA_BYTES);
    put_u128(&mut bytes, reference.namespace().as_u128());
    put_u128(&mut bytes, reference.runtime_generation().as_u128());
    put_u64(&mut bytes, reference.pool_generation().get());
    put_u32(&mut bytes, descriptor.handle().slot_index());
    put_u64(&mut bytes, descriptor.handle().generation());
    bytes.push(0); // BulkDataKind::Tensor
    put_u32(&mut bytes, descriptor.schema_revision().get());
    put_u64(&mut bytes, descriptor.byte_length());
    bytes.push(descriptor.shape().rank());
    for dimension in descriptor.shape().dimensions() {
        put_u32(&mut bytes, dimension);
    }
    put_u128(&mut bytes, descriptor.source().as_u128());
    bytes.push(clock_kind_byte(descriptor.observed_at().domain().kind()));
    put_u128(&mut bytes, descriptor.observed_at().domain().id().get());
    put_u64(&mut bytes, descriptor.observed_at().as_nanos());
    put_u64(&mut bytes, descriptor.valid_until().as_nanos());
    put_u64(&mut bytes, descriptor.state_version().get());
    bytes.extend_from_slice(descriptor.digest().as_bytes());
    bytes
}

fn decode_reference(
    bytes: &[u8],
) -> Result<BulkDataTransportReference, Box<dyn Error + Send + Sync>> {
    if bytes.len() > MAX_METADATA_BYTES {
        return Err(Box::new(FixtureError("metadata exceeds fixture capacity")));
    }
    let mut reader = ByteReader::new(bytes);
    let namespace =
        BulkDataNamespace::new(reader.u128()?).ok_or(FixtureError("namespace is zero"))?;
    let runtime_generation = RuntimeGenerationId::new(reader.u128()?)
        .ok_or(FixtureError("runtime generation is zero"))?;
    let pool_generation = BulkDataPoolGeneration::new(reader.u64()?)
        .ok_or(FixtureError("pool generation is zero"))?;
    let handle = BulkDataHandle::new(reader.u32()?, reader.u64()?)?;
    if reader.u8()? != 0 {
        return Err(Box::new(FixtureError(
            "fixture supports tensor metadata only",
        )));
    }
    let schema_revision = BulkDataSchemaRevision::new(reader.u32()?)?;
    let byte_length = reader.u64()?;
    let rank = reader.u8()?;
    let mut dimensions = [0; BulkDataShape::MAX_RANK];
    for dimension in &mut dimensions {
        *dimension = reader.u32()?;
    }
    let shape = BulkDataShape::new(rank, dimensions)?;
    let source = StateSourceId::from_u128(reader.u128()?);
    let kind = match reader.u8()? {
        0 => ClockKind::Monotonic,
        1 => ClockKind::Realtime,
        2 => ClockKind::Simulation,
        3 => ClockKind::External,
        _ => return Err(Box::new(FixtureError("unknown clock kind"))),
    };
    let clock = ClockDomain::new(
        kind,
        kinetra_core::ClockId::new(reader.u128()?).ok_or(FixtureError("clock id is zero"))?,
    );
    let observed_at = Timestamp::from_nanos(clock, reader.u64()?);
    let valid_until = Timestamp::from_nanos(clock, reader.u64()?);
    let state_version = StateVersion::new(reader.u64()?);
    let mut digest_bytes = [0; 32];
    digest_bytes.copy_from_slice(reader.take(32)?);
    let descriptor = BulkDataDescriptor::new(
        handle,
        BulkDataKind::Tensor,
        schema_revision,
        byte_length,
        shape,
        source,
        observed_at,
        valid_until,
        state_version,
        BulkDataDigest::from_bytes(digest_bytes),
        None,
    )?;
    if !reader.is_empty() {
        return Err(Box::new(FixtureError("trailing metadata bytes")));
    }
    Ok(BulkDataTransportReference::new(
        namespace,
        runtime_generation,
        pool_generation,
        descriptor,
    ))
}

fn clock_kind_byte(kind: ClockKind) -> u8 {
    match kind {
        ClockKind::Monotonic => 0,
        ClockKind::Realtime => 1,
        ClockKind::Simulation => 2,
        ClockKind::External => 3,
    }
}

fn put_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn put_u64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn put_u128(bytes: &mut Vec<u8>, value: u128) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

#[derive(Debug)]
struct ByteReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> ByteReader<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], FixtureError> {
        let end = self
            .offset
            .checked_add(length)
            .ok_or(FixtureError("metadata length overflow"))?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or(FixtureError("metadata is truncated"))?;
        self.offset = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, FixtureError> {
        Ok(*self
            .take(1)?
            .first()
            .ok_or(FixtureError("metadata is truncated"))?)
    }

    fn u32(&mut self) -> Result<u32, FixtureError> {
        Ok(u32::from_be_bytes(
            self.take(4)?
                .try_into()
                .map_err(|_| FixtureError("invalid u32"))?,
        ))
    }

    fn u64(&mut self) -> Result<u64, FixtureError> {
        Ok(u64::from_be_bytes(
            self.take(8)?
                .try_into()
                .map_err(|_| FixtureError("invalid u64"))?,
        ))
    }

    fn u128(&mut self) -> Result<u128, FixtureError> {
        Ok(u128::from_be_bytes(
            self.take(16)?
                .try_into()
                .map_err(|_| FixtureError("invalid u128"))?,
        ))
    }

    const fn is_empty(&self) -> bool {
        self.offset == self.bytes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_probe_requires_unmodified_publisher_shm_and_unique_flag() {
        assert!(
            parse_options_from(
                ["publisher", "--pressure-gc"]
                    .map(str::to_owned)
                    .into_iter()
            )
            .unwrap()
            .pressure_gc
        );
        for args in [
            vec!["subscriber", "--pressure-gc"],
            vec!["publisher", "--pressure-gc", "--pressure-gc"],
            vec!["publisher", "--pressure-gc", "--copy"],
            vec!["publisher", "--copy", "--pressure-gc"],
            vec!["publisher", "--pressure-gc", "--drop-payload"],
            vec!["publisher", "--pressure-gc", "--tamper-payload"],
        ] {
            assert!(parse_options_from(args.into_iter().map(str::to_owned)).is_err());
        }
    }

    #[test]
    fn reader_hold_is_explicit_and_subscriber_only() {
        assert!(
            parse_options_from(
                ["subscriber", "--hold-reader"]
                    .map(str::to_owned)
                    .into_iter()
            )
            .unwrap()
            .hold_reader
        );
        for arguments in [
            vec!["publisher", "--hold-reader"],
            vec!["subscriber", "--hold-reader", "--hold-reader"],
        ] {
            assert!(parse_options_from(arguments.into_iter().map(str::to_owned)).is_err());
        }
    }

    #[test]
    fn cleanup_requires_explicit_isolation_and_no_other_options() {
        assert!(
            validate_cleanup_arguments(["--isolated-shm"].map(str::to_owned).into_iter()).is_ok()
        );
        for arguments in [
            vec![],
            vec!["--copy"],
            vec!["--isolated-shm", "--copy"],
            vec!["--isolated-shm", "--isolated-shm"],
        ] {
            assert!(validate_cleanup_arguments(arguments.into_iter().map(str::to_owned)).is_err());
        }
    }

    #[test]
    fn receiver_time_rejects_self_consistent_expired_and_foreign_clock_metadata() {
        use kinetra_core::{BulkDataTransportValidationError as E, TimeError};
        let original = fixture_reference().unwrap();
        for tamper in [ReferenceTamper::Expired, ReferenceTamper::ForeignClock] {
            let wire = encode_reference(tampered_reference(original, tamper).unwrap());
            let reference = decode_reference(&wire).unwrap();
            let descriptor = reference.descriptor();
            // The old reference-derived check accepted both malicious fixtures.
            let derived = Timestamp::from_nanos(
                descriptor.observed_at().domain(),
                descriptor.observed_at().as_nanos() + 1,
            );
            assert!(
                reference
                    .validate_at(
                        original.namespace(),
                        original.runtime_generation(),
                        original.pool_generation(),
                        derived
                    )
                    .is_ok()
            );
            let result = reference.validate_at(
                original.namespace(),
                original.runtime_generation(),
                original.pool_generation(),
                fixture_check_time().unwrap(),
            );
            match tamper {
                ReferenceTamper::Expired => assert_eq!(result, Err(E::Expired)),
                ReferenceTamper::ForeignClock => assert!(matches!(
                    result,
                    Err(E::InvalidCheckTime(TimeError::ClockDomainMismatch { .. }))
                )),
                _ => unreachable!("only time mutations are under test"),
            }
            assert_eq!(descriptor.digest(), original.descriptor().digest());
        }
    }

    #[test]
    fn payload_bounds_reject_capacity_and_length_before_copy() {
        let expected = u64::try_from(SHM_BYTES).unwrap();
        assert_eq!(validate_payload_length(expected, SHM_BYTES), Ok(()));
        for received in [0, SHM_BYTES - 1, SHM_BYTES + 1, usize::MAX] {
            assert_eq!(
                validate_payload_length(expected, received),
                Err(PayloadBoundsError::LengthMismatch { expected, received })
            );
        }
        for descriptor in [0, expected + 1, u64::MAX] {
            assert_eq!(
                validate_payload_length(descriptor, SHM_BYTES),
                Err(PayloadBoundsError::DescriptorExceedsCapacity)
            );
        }
    }

    #[test]
    fn metadata_capacity_and_every_truncation_are_rejected() {
        let wire = encode_reference(fixture_reference().unwrap());
        assert!(wire.len() <= MAX_METADATA_BYTES);
        assert!(decode_reference(&wire).is_ok());
        for length in 0..wire.len() {
            assert!(decode_reference(&wire[..length]).is_err());
        }
        let mut oversized = wire;
        oversized.resize(MAX_METADATA_BYTES + 1, 0);
        assert_eq!(
            decode_reference(&oversized).unwrap_err().to_string(),
            "metadata exceeds fixture capacity"
        );
    }

    #[test]
    fn payload_length_flags_cannot_silently_override_each_other() {
        for (flag, expected) in [
            ("--truncate-payload", PayloadLengthTamper::Truncated),
            ("--oversize-payload", PayloadLengthTamper::Oversized),
        ] {
            let options =
                parse_options_from(["publisher", flag].map(str::to_owned).into_iter()).unwrap();
            assert_eq!(options.payload_length_tamper, expected);
            for other in ["--truncate-payload", "--oversize-payload"] {
                assert!(
                    parse_options_from(["publisher", flag, other].map(str::to_owned).into_iter())
                        .is_err()
                );
            }
        }
    }

    #[test]
    fn transported_generation_substitution_preserves_payload_but_fails_identity() {
        use kinetra_core::BulkDataTransportValidationError as E;
        let original = fixture_reference().unwrap();
        for (tamper, expected) in [
            (ReferenceTamper::Namespace, E::NamespaceMismatch),
            (
                ReferenceTamper::RuntimeGeneration,
                E::RuntimeGenerationMismatch,
            ),
            (ReferenceTamper::PoolGeneration, E::PoolGenerationMismatch),
        ] {
            let wire = encode_reference(tampered_reference(original, tamper).unwrap());
            let decoded = decode_reference(&wire).unwrap();
            assert_eq!(decoded.descriptor(), original.descriptor());
            assert_eq!(
                decoded.validate_at(
                    original.namespace(),
                    original.runtime_generation(),
                    original.pool_generation(),
                    original.descriptor().observed_at(),
                ),
                Err(expected)
            );
        }
    }

    #[test]
    fn mutation_flags_are_explicit_and_cannot_override_each_other() {
        for (flag, expected) in [
            ("--tamper-namespace", ReferenceTamper::Namespace),
            (
                "--tamper-runtime-generation",
                ReferenceTamper::RuntimeGeneration,
            ),
            ("--tamper-pool-generation", ReferenceTamper::PoolGeneration),
            ("--expired-reference", ReferenceTamper::Expired),
            ("--foreign-clock", ReferenceTamper::ForeignClock),
        ] {
            let options =
                parse_options_from(["publisher", flag].map(str::to_owned).into_iter()).unwrap();
            assert_eq!(options.reference_tamper, expected);
            for other in [
                "--tamper-namespace",
                "--tamper-runtime-generation",
                "--tamper-pool-generation",
                "--expired-reference",
                "--foreign-clock",
            ] {
                assert!(
                    parse_options_from(["publisher", flag, other].map(str::to_owned).into_iter())
                        .is_err()
                );
            }
        }
    }
}
