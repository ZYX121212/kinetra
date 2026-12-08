//! Configuration rejection before native loading and process-level check behavior.
use super::*;
fn trust() -> VisualReplayTrustData {
    read_profile(&mut &include_bytes!("../tests/vision_check_trust.pb")[..])
        .expect("independent historical check profile")
}
#[test]
fn startup_paths_are_complete_absolute_and_unambiguous_before_io() {
    for arguments in [
        vec![],
        vec!["/trust", "/lib"],
        vec!["/trust", "/lib", "model"],
        vec!["/trust", "/lib", "/model", "extra"],
    ] {
        assert!(matches!(
            Configuration::parse(arguments.into_iter().map(str::to_owned)),
            Err(BootstrapError::Arguments)
        ));
    }
    assert!(
        Configuration::parse(["/trust", "/lib", "/model"].into_iter().map(str::to_owned)).is_ok()
    );
}
#[test]
fn independent_profile_rejects_roles_frame_identity_and_verification_limits() {
    let valid = trust();
    for case in 0..4 {
        let mut invalid = valid;
        match case {
            0 => invalid.visual.fields[1] = invalid.visual.fields[0],
            1 => invalid.control_frame = kinetra_core::FrameId::from_u128(999),
            2 => invalid.visual.producer = kinetra_core::StateSourceId::from_u128(0),
            _ => invalid.verification_tolerances[0] = -1.0,
        }
        let bytes =
            kinetra_protocol::encode_visual_replay_trust(&invalid).expect("structural encoding");
        assert!(read_profile(&mut bytes.as_slice()).is_err());
    }
}
#[test]
fn oversized_or_malformed_trust_fails_before_missing_native_files() {
    assert!(read_profile(&mut &[0_u8; 8193][..]).is_err());
    assert!(read_profile(&mut &[0_u8; 8][..]).is_err());
}

const IMAGE_0_SHA: [u8; 32] = [
    93, 197, 201, 124, 144, 64, 233, 101, 101, 234, 42, 200, 78, 115, 189, 225, 157, 34, 141, 211,
    125, 213, 5, 15, 216, 147, 45, 25, 48, 183, 221, 184,
];
const TENSOR_0_SHA: [u8; 32] = [
    205, 98, 77, 233, 130, 139, 65, 103, 198, 227, 72, 82, 64, 183, 74, 51, 31, 42, 144, 202, 0,
    71, 251, 117, 206, 169, 36, 64, 58, 203, 31, 124,
];
const IMAGE_2_SHA: [u8; 32] = [
    26, 139, 247, 65, 141, 251, 58, 193, 116, 52, 14, 227, 222, 168, 83, 78, 21, 75, 208, 46, 188,
    100, 154, 17, 63, 99, 226, 0, 142, 130, 107, 244,
];
const TENSOR_2_SHA: [u8; 32] = [
    12, 132, 98, 212, 52, 188, 226, 127, 222, 21, 26, 103, 243, 127, 6, 70, 45, 56, 236, 145, 128,
    234, 177, 166, 119, 45, 56, 176, 94, 32, 222, 121,
];

use super::{
    recording::{VisionJournal, VisionRunFailure},
    task::{VisionClient, VisionRequest, VisionTask},
};
use kinetra_core::*;
use kinetra_onnx::{OnnxVisionPayload, OnnxVisionReader};
use kinetra_platform::process::ExchangeError;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};

struct NativeFixture {
    path: PathBuf,
    profile: VisualReplayTrustData,
    origin: Instant,
    clock: ClockId,
    prepared: VisionPreparationEvidence,
    reads: Arc<AtomicUsize>,
}
struct ObservedReader {
    image: Vec<u8>,
    tensor: Vec<u8>,
    origin: Instant,
    clock: ClockId,
    generation: RuntimeGenerationId,
    reads: Arc<AtomicUsize>,
    gate: Option<(usize, mpsc::SyncSender<()>, mpsc::Receiver<()>)>,
}
impl OnnxVisionReader for ObservedReader {
    fn read_into(
        &mut self,
        reference: BulkDataTransportReference,
        destination: &mut [u8],
    ) -> Result<usize, ModelBackendFailure> {
        let read = self.reads.fetch_add(1, Ordering::Relaxed) + 1;
        if self
            .gate
            .as_ref()
            .is_some_and(|(trigger, _, _)| *trigger == read)
        {
            let (_, started, release) = self.gate.take().expect("matching test gate");
            started.send(()).expect("announce blocked model input");
            release
                .recv_timeout(STARTUP_TIMEOUT)
                .expect("release bounded test reader");
        }
        reference
            .validate_at(
                BulkDataNamespace::new(701).expect("namespace"),
                self.generation,
                BulkDataPoolGeneration::new(703).expect("pool"),
                crate::app::control_timestamp(self.origin, self.clock),
            )
            .map_err(|_| ModelBackendFailure::new(ModelBackendFailureCode::InvalidOutput))?;
        let data = match reference.descriptor().kind() {
            BulkDataKind::Image => &self.image,
            BulkDataKind::Tensor => &self.tensor,
            _ => {
                return Err(ModelBackendFailure::new(
                    ModelBackendFailureCode::InvalidOutput,
                ));
            }
        };
        if destination.len() != data.len() {
            return Err(ModelBackendFailure::new(
                ModelBackendFailureCode::InvalidOutput,
            ));
        }
        destination.copy_from_slice(data);
        Ok(data.len())
    }
}
impl NativeFixture {
    fn start(
        index: usize,
        corrupt: bool,
        require_resource: bool,
        gate: Option<(usize, mpsc::SyncSender<()>, mpsc::Receiver<()>)>,
    ) -> Option<(Self, VisionTask, VisionClient)> {
        Self::start_with_profile(index, corrupt, require_resource, gate, trust())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "fixture preserves actual file acquisition and each complete provenance field"
    )]
    fn start_with_profile(
        index: usize,
        corrupt: bool,
        require_resource: bool,
        gate: Option<(usize, mpsc::SyncSender<()>, mpsc::Receiver<()>)>,
        mut profile: VisualReplayTrustData,
    ) -> Option<(Self, VisionTask, VisionClient)> {
        let Ok(library) = std::env::var("KINETRA_ONNXRUNTIME_LIBRARY") else {
            eprintln!("native visual task test skipped: KINETRA_ONNXRUNTIME_LIBRARY is not set");
            return None;
        };
        let origin = Instant::now();
        let clock = ClockId::new(317).expect("host fixture clock");
        let resources = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../kinetra-onnx/resources/visual_landmark_v1");
        let mut image = std::fs::read(resources.join(format!("validation_{index:02}.rgb")))
            .expect("frozen RGB file");
        assert_eq!(image.len(), 12288);
        // This is observed frozen-file acquisition, not a camera timestamp.
        let acquired = crate::app::control_timestamp(origin, clock);
        let until = acquired
            .checked_add(Duration::from_secs(20))
            .expect("fixture lifetime");
        let mut spec = profile.visual.calibration.spec();
        spec.observed_at = acquired;
        spec.valid_until = until;
        profile.visual.calibration =
            PlanarImageCalibration::new(spec).expect("explicit simulation calibration");
        if require_resource {
            let model = profile.visual.model;
            let requirements = model
                .requirements()
                .with_execution_resource(ModelResourceRequirement::new(
                    ResourceId::from_u128(9001),
                    ResourceGeneration::new(1).expect("generation"),
                    ResourceCapacity::new(1).expect("one slot"),
                ))
                .expect("explicit resource");
            profile.visual.model = ModelDescriptor::new(
                model.model_id(),
                model.revision(),
                model.artifact_digest(),
                model.backend_id(),
                model.policy_id(),
                model.maximum_input_bytes(),
                model.maximum_output_bytes(),
                model.policy_contract_revision(),
                model.latency(),
                requirements,
                model.fallback(),
            )
            .expect("resource model");
        }
        if corrupt {
            image[0] ^= 1;
        }
        let tensor: Vec<_> = (0..3)
            .flat_map(|channel| {
                (0..4096)
                    .flat_map(|pixel| (f32::from(image[pixel * 3 + channel]) / 255.0).to_le_bytes())
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(tensor.len(), 49152);
        let reference = |kind: BulkDataKind| {
            let (slot, shape, rank, source, size, digest) = match kind {
                BulkDataKind::Image => (
                    0,
                    [64, 64, 3, 0],
                    3,
                    profile.visual.camera_source,
                    12288,
                    if index == 0 { IMAGE_0_SHA } else { IMAGE_2_SHA },
                ),
                _ => (
                    1,
                    [1, 3, 64, 64],
                    4,
                    profile.visual.preparer_source,
                    49152,
                    if index == 0 {
                        TENSOR_0_SHA
                    } else {
                        TENSOR_2_SHA
                    },
                ),
            };
            BulkDataTransportReference::new(
                BulkDataNamespace::new(701).expect("namespace"),
                profile.generation,
                BulkDataPoolGeneration::new(703).expect("pool"),
                BulkDataDescriptor::new(
                    BulkDataHandle::new(slot, 1).expect("slot"),
                    kind,
                    BulkDataSchemaRevision::new(1).expect("schema"),
                    size,
                    BulkDataShape::new(rank, shape).expect("shape"),
                    source,
                    acquired,
                    until,
                    StateVersion::new(1),
                    BulkDataDigest::from_bytes(digest),
                    Some(spec.camera_frame),
                )
                .expect("descriptor"),
            )
        };
        let prepared = VisionPreparationEvidence::new(
            LandmarkImage::new(reference(BulkDataKind::Image), spec.rectification)
                .expect("RGB metadata"),
            reference(BulkDataKind::Tensor),
            crate::app::control_timestamp(origin, clock),
        )
        .expect("observed preparation");
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kinetra-vision-task-{}-{:?}-{nonce}",
            std::process::id(),
            thread::current().id()
        ));
        std::fs::create_dir(&path).expect("exclusive fixture directory");
        let trust_file = path.join("trust.pb");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&trust_file)
            .expect("new config");
        kinetra_protocol::write_visual_replay_trust(&profile, &mut file)
            .expect("independent config");
        file.sync_all().expect("closed coordinator config");
        drop(file);
        let reads = Arc::new(AtomicUsize::new(0));
        let fixture = Self {
            path,
            profile,
            origin,
            clock,
            prepared,
            reads: Arc::clone(&reads),
        };
        let reader = ObservedReader {
            image,
            tensor,
            origin,
            clock,
            generation: profile.generation,
            reads,
            gate,
        };
        let mut task = VisionTask::start(
            Configuration {
                trust: trust_file,
                library: PathBuf::from(library),
                artifact: resources.join("landmark_rgb_v1.onnx"),
                recording: Some(fixture.path.join("attempts")),
            },
            reader,
            origin,
            clock,
        )
        .expect("actual native model task");
        let client = task.take_client().expect("unique metadata endpoint");
        assert!(matches!(
            task.take_client(),
            Err(BootstrapError::ClientTransferred)
        ));
        Some((fixture, task, client))
    }
    fn request(&self, identity: u128, deadline: Duration) -> VisionRequest {
        self.request_at(
            identity,
            crate::app::control_timestamp(self.origin, self.clock),
            deadline,
        )
    }
    fn request_at(
        &self,
        identity: u128,
        requested: Timestamp,
        deadline: Duration,
    ) -> VisionRequest {
        let visual = self.profile.visual;
        let image = self.prepared.image().reference().descriptor();
        let spec = visual.calibration.spec();
        let state = StateViewBinding::new(StateViewLineage::new(
            requested,
            [
                StateFieldLineage::new(
                    visual.fields[0],
                    visual.camera_source,
                    image.state_version(),
                    image.observed_at(),
                    image.valid_until(),
                ),
                StateFieldLineage::new(
                    visual.fields[1],
                    spec.source,
                    spec.version,
                    spec.observed_at,
                    spec.valid_until,
                ),
            ],
        ))
        .expect("two roles");
        let roles = VisionInputRoles::new(
            visual.fields[0],
            visual.fields[1],
            visual.camera_source,
            spec.source,
            visual.preparer_source,
        )
        .expect("roles");
        let bound = BoundModelStateInput::new(
            ModelStateInput::new(
                visual.model.model_id(),
                visual.model.revision(),
                InferenceId::from_u128(identity),
                ExecutionId::from_u128(4400),
                requested,
                requested.checked_add(deadline).expect("deadline"),
                state,
            )
            .expect("input"),
            OnnxVisionPayload::new(state, self.prepared, visual.calibration, roles)
                .expect("payload"),
        )
        .expect("bound");
        VisionRequest::from((&bound, ModelResourceLeaseSet::default()))
    }
}
impl Drop for NativeFixture {
    fn drop(&mut self) {
        if thread::panicking() {
            eprintln!("retained_failed_native_fixture={}", self.path.display());
            return;
        }
        std::fs::remove_dir_all(&self.path).expect("remove only owned fixture directory");
    }
}
fn response(client: &mut VisionClient) -> (VisionRequest, super::recording::VisionResponse) {
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(response) = client.try_take_response().expect("live response lane") {
            return response;
        }
        assert!(
            Instant::now() < until,
            "model response deadline in native harness"
        );
        thread::yield_now();
    }
}
fn finish(task: VisionTask, client: VisionClient) -> VisionJournal {
    drop(client);
    task.finish().expect("native unload and model-thread exit")
}

#[test]
fn native_visual_task_pairs_real_candidate_preserves_raw_outputs_and_stops_at_capacity() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    for id in 1..=3 {
        let request = fixture.request(id, Duration::from_millis(500));
        client.try_submit(&request).expect("one flight");
        assert_eq!(client.try_submit(&request), Err(ExchangeError::Busy));
        let (paired, response) = response(&mut client);
        assert_eq!(paired, request);
        let candidate = response.outcome.expect("actual single marker candidate");
        assert_eq!(
            candidate.record().observed_at(),
            fixture
                .prepared
                .image()
                .reference()
                .descriptor()
                .observed_at()
        );
        assert!(response.output_digest.is_some());
        assert_eq!(
            response.persistence,
            super::recording::VisionPersistence::Confirmed
        );
    }
    let fourth = fixture.request(4, Duration::from_millis(500));
    client.try_submit(&fourth).expect("reserved failure flight");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Capacity)
    );
    let journal = finish(task, client);
    assert_eq!(journal.records().len(), 4);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 12);
    for (index, record) in journal.records()[..3].iter().enumerate() {
        verify_persisted_attempt(&fixture, index, record);
        let raw = record
            .raw
            .as_ref()
            .expect("pre-inference original retention");
        assert_eq!(raw.request(), &record.request.bound().expect("request"));
        assert!(
            raw.captured_at()
                .checked_duration_since(raw.request().input().requested_at())
                .is_ok()
        );
        let probabilities = record
            .probabilities
            .as_ref()
            .expect("all native output pixels");
        assert_eq!(record.response.output_digest, Some(probabilities.digest()));
        let mut bytes = Vec::new();
        probabilities
            .write_to(&mut bytes)
            .expect("raw output outside control");
        let reopened =
            OnnxVisionProbabilities::read_from(&mut bytes.as_slice(), probabilities.digest())
                .expect("all bits read back");
        probabilities
            .verify_exact(&reopened)
            .expect("4096 exact output bits");
        assert!(
            record
                .response
                .observed_at
                .checked_duration_since(record.native_completed_at.expect("actual completion"))
                .is_ok()
        );
    }
    assert!(journal.records()[3].raw.is_none());
    eprintln!(
        "native_visual_task=true paired=true pre_inference_raw=true complete_output=true reserve_failure=true unload=true"
    );
    eprintln!(
        "native_visual_persistence=true request_before_inference=true synced_closed_reopened=true original_input=true complete_output_bits=4096 bounded_slots=4 handoff_retained=true"
    );
}
#[test]
fn native_visual_task_rejects_queue_expiry_and_duplicate_inference_before_bulk_reads() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let expired = fixture.request(11, Duration::from_nanos(1));
    client
        .try_submit(&expired)
        .expect("expired metadata submitted");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Deadline)
    );
    client.try_submit(&expired).expect("duplicate retry");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::DuplicateInference)
    );
    let early = fixture.request_at(12, fixture.prepared.prepared_at(), Duration::from_secs(1));
    client
        .try_submit(&early)
        .expect("historical pre-readiness request");
    assert!(matches!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Time(_))
    ));
    let journal = finish(task, client);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 0);
    assert_eq!(journal.records().len(), 3);
    assert!(
        journal
            .records()
            .iter()
            .all(|r| r.raw.is_none() && r.probabilities.is_none())
    );
    eprintln!(
        "native_visual_task_rejections=true expired=true duplicate=true before_readiness=true bulk_reads=0"
    );
}
#[test]
fn native_visual_task_keeps_input_and_output_when_candidate_extraction_fails() {
    let Some((fixture, task, mut client)) = NativeFixture::start(2, false, false, None) else {
        return;
    };
    client
        .try_submit(&fixture.request(21, Duration::from_millis(500)))
        .expect("multiple markers input");
    assert!(matches!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Decode(_))
    ));
    let journal = finish(task, client);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 4);
    assert!(journal.records()[0].raw.is_some() && journal.records()[0].probabilities.is_some());
    eprintln!(
        "native_visual_task_failed_candidate=true raw_retained=true complete_output_retained=true publication=false"
    );
}
#[test]
fn native_visual_task_preserves_named_input_retention_failure_and_never_infers() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, true, false, None) else {
        return;
    };
    client
        .try_submit(&fixture.request(31, Duration::from_millis(500)))
        .expect("bad bytes");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Retention)
    );
    let journal = finish(task, client);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 1);
    assert!(journal.records()[0].retention_error.is_some());
    assert!(
        journal.records()[0].native_completed_at.is_none()
            && journal.records()[0].probabilities.is_none()
    );
    eprintln!(
        "native_visual_task_retention_failure=true cause_preserved=true native_entered=false"
    );
}
#[test]
fn native_visual_task_requires_exact_model_resource_evidence_before_raw_capture() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, true, None) else {
        return;
    };
    client
        .try_submit(&fixture.request(41, Duration::from_millis(500)))
        .expect("missing resource evidence");
    assert!(matches!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Resource(_))
    ));
    let journal = finish(task, client);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 0);
    assert!(journal.records()[0].raw.is_none());
    eprintln!("native_visual_task_resource_gate=true missing_lease=true bulk_reads=0");
}
#[test]
fn native_visual_task_cancellation_is_nonblocking_while_input_reader_is_parked() {
    let (started, observed) = mpsc::sync_channel(1);
    let (release, held) = mpsc::sync_channel(1);
    let Some((fixture, task, mut client)) =
        NativeFixture::start(0, false, false, Some((1, started, held)))
    else {
        return;
    };
    client
        .try_submit(&fixture.request(51, Duration::from_secs(2)))
        .expect("parked model input");
    observed
        .recv_timeout(STARTUP_TIMEOUT)
        .expect("model owns blocking reader");
    assert_eq!(client.try_take_response(), Ok(None));
    task.cancel();
    assert_eq!(client.try_take_response(), Ok(None));
    release
        .send(())
        .expect("control returned from cancel without waiting");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Cancelled)
    );
    let journal = task
        .finish()
        .expect("cancelled generation exits even with client retained");
    assert_eq!(
        client.try_submit(&fixture.request(52, Duration::from_secs(1))),
        Err(ExchangeError::Disconnected)
    );
    assert_eq!(journal.records().len(), 1);
    assert!(journal.records()[0].raw.is_some() && journal.records()[0].probabilities.is_none());
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 2);
    eprintln!(
        "native_visual_task_cancel=true control_nonblocking=true raw_retained=true native_entered=false unload=true"
    );
}

#[test]
fn native_visual_task_retains_late_native_output_and_refuses_candidate() {
    let (started, observed) = mpsc::sync_channel(1);
    let (release, held) = mpsc::sync_channel(1);
    let Some((fixture, task, mut client)) =
        NativeFixture::start(0, false, false, Some((3, started, held)))
    else {
        return;
    };
    let request = fixture.request(61, Duration::from_millis(500));
    client
        .try_submit(&request)
        .expect("native read will be parked");
    observed
        .recv_timeout(STARTUP_TIMEOUT)
        .expect("raw retained, backend read in progress");
    assert_eq!(client.try_take_response(), Ok(None));
    let deadline = request.bound().expect("request").input().deadline();
    while crate::app::control_timestamp(fixture.origin, fixture.clock).as_nanos()
        <= deadline.as_nanos()
    {
        thread::yield_now();
    }
    release.send(()).expect("release after original deadline");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Deadline)
    );
    let journal = finish(task, client);
    let record = &journal.records()[0];
    assert_eq!(
        record.deadline_evidence.expect("deadline location").stage,
        super::recording::VisionDeadlineStage::ManagedCompletion
    );
    assert!(record.raw.is_some() && record.probabilities.is_some());
    assert!(
        record
            .native_completed_at
            .expect("actual native completion")
            .as_nanos()
            >= deadline.as_nanos()
    );
    assert_eq!(record.request, request);
    let directory = fixture.path.join("attempts/attempt-0");
    let archived = kinetra_protocol::VisualAttemptArchive::read_from(
        &mut File::open(directory.join("result.pb")).expect("late result file"),
    )
    .expect("late original timing");
    assert_eq!(
        archived.spec().outcome,
        kinetra_protocol::VisualAttemptOutcome::Rejected(
            kinetra_protocol::VisualAttemptRejection::Deadline
        )
    );
    let saved = OnnxVisionProbabilities::read_from(
        &mut File::open(directory.join("output.f32le")).expect("late native output"),
        archived.spec().output_digest.expect("late full digest"),
    )
    .expect("late output reopen");
    record
        .probabilities
        .as_ref()
        .expect("actual output")
        .verify_exact(&saved)
        .expect("late output all bits");
    eprintln!(
        "native_visual_task_late=true original_deadline=true complete_output_retained=true candidate=false"
    );
}
#[test]
fn native_visual_task_rejects_coherent_model_role_and_calibration_substitution_before_capture() {
    let Some((mut fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let original = fixture.profile;
    let old = original.visual.model;
    fixture.profile.visual.model = ModelDescriptor::new(
        ModelId::from_u128(9901),
        old.revision(),
        old.artifact_digest(),
        old.backend_id(),
        old.policy_id(),
        old.maximum_input_bytes(),
        old.maximum_output_bytes(),
        old.policy_contract_revision(),
        old.latency(),
        old.requirements(),
        old.fallback(),
    )
    .expect("coherent different model");
    client
        .try_submit(&fixture.request(71, Duration::from_secs(1)))
        .expect("model substitution");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Profile)
    );
    fixture.profile = original;
    fixture.profile.visual.fields.swap(0, 1);
    client
        .try_submit(&fixture.request(72, Duration::from_secs(1)))
        .expect("role substitution");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Profile)
    );
    fixture.profile = original;
    let mut spec = original.visual.calibration.spec();
    spec.version = StateVersion::new(2);
    fixture.profile.visual.calibration =
        PlanarImageCalibration::new(spec).expect("coherent changed calibration");
    client
        .try_submit(&fixture.request(73, Duration::from_secs(1)))
        .expect("calibration substitution");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Profile)
    );
    let journal = finish(task, client);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 0);
    assert_eq!(journal.records().len(), 3);
    eprintln!(
        "native_visual_task_profile=true model=true roles=true calibration=true bulk_reads=0"
    );
}
#[test]
fn native_visual_task_client_loss_preserves_inflight_evidence_without_claiming_delivery() {
    let (started, observed) = mpsc::sync_channel(1);
    let (release, held) = mpsc::sync_channel(1);
    let Some((fixture, task, mut client)) =
        NativeFixture::start(0, false, false, Some((1, started, held)))
    else {
        return;
    };
    client
        .try_submit(&fixture.request(81, Duration::from_secs(2)))
        .expect("in-flight input");
    observed
        .recv_timeout(STARTUP_TIMEOUT)
        .expect("model owns request");
    drop(client);
    release
        .send(())
        .expect("client loss did not block teardown caller");
    let journal = task
        .finish()
        .expect("in-flight model completed and unloaded");
    assert_eq!(journal.records().len(), 1);
    let record = &journal.records()[0];
    assert_eq!(record.handoff, super::recording::VisionHandoff::ClientLost);
    assert!(record.raw.is_some() && record.probabilities.is_some());
    eprintln!(
        "native_visual_task_client_loss=true inflight_retained=true delivery=false unload=true"
    );
}

#[test]
fn native_visual_task_rejects_missing_causal_identity_without_bulk_reads() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    client
        .try_submit(&fixture.request(0, Duration::from_secs(1)))
        .expect("missing causal identity metadata");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Request)
    );
    let bound = fixture
        .request(91, Duration::from_secs(1))
        .bound()
        .expect("input");
    let envelope = bound.input();
    let changed = BoundModelStateInput::new(
        ModelStateInput::new(
            envelope.model_id(),
            envelope.model_revision(),
            envelope.inference_id(),
            ExecutionId::from_u128(0),
            envelope.requested_at(),
            envelope.deadline(),
            envelope.state(),
        )
        .expect("structural zero execution"),
        *bound.payload(),
    )
    .expect("bound roles");
    client
        .try_submit(&VisionRequest::from((
            &changed,
            ModelResourceLeaseSet::default(),
        )))
        .expect("missing execution identity");
    assert_eq!(
        response(&mut client).1.outcome,
        Err(VisionRunFailure::Request)
    );
    let journal = finish(task, client);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 0);
    assert_eq!(journal.records().len(), 2);
    assert!(journal.records().iter().all(|r| r.raw.is_none()));
    eprintln!(
        "native_visual_task_identity=true missing_inference=true missing_execution=true bulk_reads=0"
    );
}

#[test]
fn native_visual_task_recording_failure_blocks_inference_and_never_overwrites() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let occupied = fixture.path.join("attempts/attempt-0");
    std::fs::create_dir(&occupied).expect("inject occupied slot");
    std::fs::write(occupied.join("sentinel"), b"original").expect("existing evidence");
    client
        .try_submit(&fixture.request(91, Duration::from_millis(500)))
        .expect("request");
    let reply = response(&mut client).1;
    assert_eq!(reply.outcome, Err(VisionRunFailure::Persistence));
    assert_eq!(
        reply.persistence,
        super::recording::VisionPersistence::Failed
    );
    let journal = finish(task, client);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 0);
    assert!(journal.records()[0].persistence_error.is_some());
    assert_eq!(
        std::fs::read(occupied.join("sentinel")).expect("unchanged file"),
        b"original"
    );
    assert!(!occupied.join("result.pb").exists());
    eprintln!(
        "native_visual_persistence_failure=true pre_inference=true no_overwrite=true degraded=true unload=true"
    );
}

#[test]
fn native_visual_task_partial_input_write_is_incomplete_and_stops_before_native() {
    let (started, observed) = mpsc::sync_channel(1);
    let (release, held) = mpsc::sync_channel(1);
    let Some((fixture, task, mut client)) =
        NativeFixture::start(0, false, false, Some((1, started, held)))
    else {
        return;
    };
    client
        .try_submit(&fixture.request(92, Duration::from_secs(2)))
        .expect("request");
    observed
        .recv_timeout(STARTUP_TIMEOUT)
        .expect("capture parked");
    let directory = fixture.path.join("attempts/attempt-0");
    let pending = kinetra_protocol::VisualAttemptArchive::read_from(
        &mut File::open(directory.join("request.pb")).expect("request precedes input"),
    )
    .expect("pending request");
    assert_eq!(
        pending.spec().outcome,
        kinetra_protocol::VisualAttemptOutcome::Pending
    );
    assert_eq!(client.try_take_response(), Ok(None));
    // Remove only this fixture's directory, making subsequent raw-file creation fail.
    std::fs::remove_file(directory.join("request.pb")).expect("inject disk loss");
    std::fs::remove_dir(&directory).expect("inject disk loss");
    release.send(()).expect("release capture");
    let reply = response(&mut client).1;
    assert_eq!(reply.outcome, Err(VisionRunFailure::Persistence));
    let journal = finish(task, client);
    let record = &journal.records()[0];
    assert!(record.raw.is_some() && record.probabilities.is_none());
    assert!(record.persistence_error.is_some());
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 2);
    assert!(record.native_completed_at.is_none());
    eprintln!(
        "native_visual_persistence_partial=true pending_before_capture=true control_nonblocking=true native_entered=false unload=true"
    );
}

fn verify_persisted_attempt(
    fixture: &NativeFixture,
    index: usize,
    record: &super::recording::VisionRecord,
) {
    let directory = fixture
        .path
        .join("attempts")
        .join(format!("attempt-{index}"));
    let read = |name| {
        kinetra_protocol::VisualAttemptArchive::read_from(
            &mut File::open(directory.join(name)).expect("closed stage file"),
        )
        .expect("canonical attempt")
    };
    let pending = read("request.pb");
    assert_eq!(
        pending.spec().outcome,
        kinetra_protocol::VisualAttemptOutcome::Pending
    );
    assert_eq!(
        pending.spec().request,
        kinetra_core::ModelStateTransportInput::from_input(
            record.request.bound().expect("original bound").input()
        )
        .expect("original metadata")
    );
    assert!(pending.spec().captured_at.is_none());
    let capture = read("input.pb");
    assert!(capture.spec().captured_at.is_some());
    assert!(capture.spec().native_completed_at.is_none());
    let result = read("result.pb");
    assert_eq!(result.spec().configured, fixture.profile);
    assert_eq!(
        result.spec().native_completed_at,
        record.native_completed_at
    );
    assert_eq!(result.spec().output_digest, record.response.output_digest);
    assert!(matches!(
        result.spec().outcome,
        kinetra_protocol::VisualAttemptOutcome::Candidate(_)
    ));
    assert_eq!(
        std::fs::read(directory.join("handoff")).expect("persisted handoff"),
        b"queued"
    );
    let disk_output = OnnxVisionProbabilities::read_from(
        &mut File::open(directory.join("output.f32le")).expect("closed full output"),
        record.response.output_digest.expect("all-byte digest"),
    )
    .expect("reopened full output");
    record
        .probabilities
        .as_ref()
        .expect("actual output")
        .verify_exact(&disk_output)
        .expect("all disk bits match");
    let mut raw_files = std::fs::read_dir(&directory)
        .expect("owned fixture")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "rgb" || e == "f32"))
        .collect::<Vec<_>>();
    raw_files.sort_by_key(|p| std::fs::metadata(p).expect("metadata").len());
    assert_eq!(raw_files.len(), 2);
    let restored = kinetra_onnx::OnnxVisionRecording::read_from(
        &record.request.bound().expect("original bound"),
        capture.spec().captured_at.expect("capture"),
        &mut File::open(&raw_files[0]).expect("image"),
        &mut File::open(&raw_files[1]).expect("tensor"),
    )
    .expect("disk preprocessing and digest");
    assert_eq!(
        restored.request(),
        record.raw.as_ref().expect("original raw").request()
    );
}

#[test]
fn native_visual_task_partial_raw_file_never_becomes_a_confirmed_input() {
    let (started, observed) = mpsc::sync_channel(1);
    let (release, held) = mpsc::sync_channel(1);
    let Some((fixture, task, mut client)) =
        NativeFixture::start(0, false, false, Some((1, started, held)))
    else {
        return;
    };
    client
        .try_submit(&fixture.request(93, Duration::from_secs(2)))
        .expect("request");
    observed
        .recv_timeout(STARTUP_TIMEOUT)
        .expect("capture parked");
    let directory = fixture.path.join("attempts/attempt-0");
    let digest_name = |digest: BulkDataDigest, extension: &str| {
        let hex: String = digest
            .as_bytes()
            .iter()
            .flat_map(|b| {
                let hex = b"0123456789abcdef";
                [
                    char::from(hex[usize::from(b >> 4)]),
                    char::from(hex[usize::from(b & 15)]),
                ]
            })
            .collect();
        directory.join(format!("{hex}.{extension}"))
    };
    let tensor = digest_name(fixture.prepared.tensor().descriptor().digest(), "f32");
    std::fs::write(&tensor, b"existing tensor evidence").expect("inject occupied tensor file");
    release.send(()).expect("release input capture");
    let reply = response(&mut client).1;
    assert_eq!(reply.outcome, Err(VisionRunFailure::Persistence));
    assert_eq!(
        reply.persistence,
        super::recording::VisionPersistence::Failed
    );
    let journal = finish(task, client);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 2);
    assert!(journal.records()[0].native_completed_at.is_none());
    assert_eq!(
        std::fs::read(&tensor).expect("existing tensor intact"),
        b"existing tensor evidence"
    );
    let image = digest_name(
        fixture.prepared.image().reference().descriptor().digest(),
        "rgb",
    );
    assert_eq!(
        std::fs::metadata(image)
            .expect("partial image file remains")
            .len(),
        0
    );
    assert!(!directory.join("input.pb").exists() && !directory.join("result.pb").exists());
    let error = journal.records()[0]
        .persistence_error
        .as_ref()
        .expect("original failure");
    let source = std::error::Error::source(error).expect("retention source");
    assert!(std::error::Error::source(source).is_some());
    eprintln!(
        "native_visual_persistence_partial_file=true original_error=true old_tensor_intact=true no_input_confirmation=true native_entered=false unload=true"
    );
}

#[test]
fn native_visual_task_delivery_rechecks_original_source_ttl_inside_request_deadline() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let request = fixture.request(94, Duration::from_secs(30));
    client.try_submit(&request).expect("request");
    let original = response(&mut client).1;
    assert!(original.outcome.is_ok());
    let until = fixture
        .prepared
        .image()
        .reference()
        .descriptor()
        .valid_until();
    assert!(
        until.as_nanos()
            < request
                .bound()
                .expect("request")
                .input()
                .deadline()
                .as_nanos()
    );
    // Evaluate the already produced response at the exclusive original expiry;
    // no wall-clock renewal, sleep or second inference is involved.
    let mut stale = original;
    stale.check_delivery(&request, until, false);
    assert_eq!(stale.outcome, Err(VisionRunFailure::Deadline));
    let mut cancelled = original;
    cancelled.check_delivery(&request, original.observed_at, true);
    assert_eq!(cancelled.outcome, Err(VisionRunFailure::Cancelled));
    let journal = finish(task, client);
    assert_eq!(journal.records().len(), 1);
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 4);
    eprintln!(
        "native_visual_persistence_delivery=true original_source_expiry=true request_still_open=true cancellation=true no_second_inference=true unload=true"
    );
}

#[test]
fn native_visual_task_world_consumer_preserves_completion_and_rejects_foreign_or_unrecorded_input()
{
    use kinetra_runtime::{BoundedEventRecorder, EventBufferCapacity, WorldEntityCatalog};
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let mut catalog = WorldEntityCatalog::<1>::new().expect("startup catalog");
    let mut source = BoundedEventRecorder::new(
        EpisodeId::from_u128(950),
        EventBufferCapacity::new(3).expect("fixed source capacity"),
    );
    let mut owner = prepared_visual_owner(&fixture.profile);
    let request = fixture.request(95, Duration::from_secs(2));
    client.try_submit(&request).expect("request");
    let (paired, response) = response(&mut client);
    assert_eq!(paired, request);
    let at = crate::app::control_timestamp(fixture.origin, fixture.clock);
    check_world_candidate_rejections(&fixture, &request, &response, at);
    assert!(source.is_empty() && catalog.is_empty());
    let result = response
        .bind_world_result(&paired, &fixture.profile.visual, at, false)
        .expect("recorded exact request and original completion");
    assert_eq!(Some(result.completed_at()), response.native_completed_at);
    assert!(result.completed_at().as_nanos() < response.observed_at.as_nanos());
    let publication = catalog
        .publish_visual_frame_with_full_recording(
            &result,
            &fixture.profile.visual,
            [
                EventId::from_u128(951),
                EventId::from_u128(952),
                EventId::from_u128(953),
            ],
            &mut source,
            at,
        )
        .expect("accepted original visual source frame");
    assert_eq!(publication.completed_at(), result.completed_at());
    assert_eq!(publication.input(), response.original);
    assert_eq!(
        publication.projection(),
        response.outcome.expect("candidate")
    );
    assert_eq!(source.len(), 3);
    assert_eq!(
        catalog.get(fixture.profile.visual.entity),
        Some(publication.projection().record())
    );
    owner
        .bind_visual_model_publication(publication, &fixture.profile.visual)
        .expect("independent calibration matches publication");
    assert_eq!(owner.phase(), kinetra_runtime::MotionExecutionPhase::Ready);
    assert_eq!(owner.events().count(), 0); // No authority/permit/device action was synthesized.
    let journal = finish(task, client);
    let record = &journal.records()[0];
    assert_eq!(record.native_completed_at, response.native_completed_at);
    assert_eq!(
        record
            .raw
            .as_ref()
            .map(kinetra_onnx::OnnxVisionRecording::captured_at),
        response.captured_at
    );
    assert_eq!(fixture.reads.load(Ordering::Relaxed), 4);
    eprintln!(
        "native_visual_world_handoff=true paired_original=true capture_completion_preserved=true durable_gate=true actual_source_frame=true independent_calibration=true authority=false"
    );
}

fn check_world_candidate_rejections(
    fixture: &NativeFixture,
    request: &VisionRequest,
    response: &super::recording::VisionResponse,
    at: Timestamp,
) {
    use super::recording::VisionPersistence;
    let bind = |reply: super::recording::VisionResponse| {
        reply.bind_world_result(request, &fixture.profile.visual, at, false)
    };
    for status in [VisionPersistence::MemoryOnly, VisionPersistence::Failed] {
        let mut copy = *response;
        copy.persistence = status;
        assert_eq!(
            bind(copy).expect_err("not durably retained"),
            VisionRunFailure::Persistence
        );
    }
    let mut copy = *response;
    copy.native_completed_at = None;
    assert_eq!(
        bind(copy).expect_err("missing completion"),
        VisionRunFailure::Request
    );
    let mut copy = *response;
    copy.captured_at = None;
    assert_eq!(
        bind(copy).expect_err("missing capture"),
        VisionRunFailure::Retention
    );
    let mut copy = *response;
    copy.output_digest = None;
    assert_eq!(
        bind(copy).expect_err("missing complete output"),
        VisionRunFailure::Retention
    );
    let foreign = fixture.request(96, Duration::from_secs(2));
    assert_eq!(
        response
            .bind_world_result(&foreign, &fixture.profile.visual, at, false)
            .expect_err("foreign request"),
        VisionRunFailure::Request
    );
    let mut profile = fixture.profile.visual;
    profile.entity = WorldEntityId::from_u128(99);
    assert_eq!(
        response
            .bind_world_result(request, &profile, at, false)
            .expect_err("foreign profile"),
        VisionRunFailure::Profile
    );
    assert_eq!(
        response
            .bind_world_result(request, &fixture.profile.visual, at, true)
            .expect_err("cancelled"),
        VisionRunFailure::Cancelled
    );
    let deadline = request.bound().expect("original").input().deadline();
    assert_eq!(
        response
            .bind_world_result(request, &fixture.profile.visual, deadline, false)
            .expect_err("deadline never renewed"),
        VisionRunFailure::Deadline
    );
    let mut copy = *response;
    copy.observed_at = response.captured_at.expect("capture precedes processing");
    assert!(matches!(bind(copy), Err(VisionRunFailure::Time(_))));
    let mut copy = *response;
    copy.captured_at = Some(
        response
            .native_completed_at
            .expect("native completion")
            .checked_add(Duration::from_nanos(1))
            .expect("after completion"),
    );
    assert!(matches!(bind(copy), Err(VisionRunFailure::Time(_))));
}

fn prepared_visual_owner(
    trust: &VisualReplayTrustData,
) -> kinetra_runtime::WorldMotionExecutionOrchestrator {
    use kinetra_runtime::*;
    let body = crate::motion::BODY;
    let map = trust.control_frame;
    let mut owner = WorldMotionExecutionOrchestrator::new(
        EpisodeId::from_u128(960),
        EventBufferCapacity::new(64).expect("physical journal capacity"),
        EventId::from_u128(961),
        MoveToPolicy::new(
            PolicyId::from_u128(962),
            body,
            LinearControllerConfig::new(1.0, 1.0, 0.01).expect("linear"),
            AngularControllerConfig::new(1.0, 1.0, 0.01).expect("angular"),
        ),
        MotionSafetyRuntime::new(
            SafetyRuleId::from_u128(963),
            WorkspaceLimitRule::new(SafetyRuleId::from_u128(964), map, -5.0, 5.0, -5.0, 5.0)
                .expect("workspace"),
            VelocityLimitRule::new(SafetyRuleId::from_u128(965), body, 0.25, 0.25, 0.25)
                .expect("velocity"),
        ),
        MotionVerifier::new(
            MotionVerificationConfig::new(0.01, 0.01, 0.01, 0.01).expect("verification"),
        ),
        WorldMotionProfile::new(map, trust.minimum_confidence),
    );
    owner
        .bind_visual_calibration_source(
            VisualCalibrationSource::new(
                trust.owner,
                EpisodeId::from_u128(966),
                ExecutionId::from_u128(4400),
                EventBufferCapacity::new(4).expect("calibration source capacity"),
            )
            .expect("independent source"),
        )
        .expect("source binding");
    let at = trust.visual.calibration.spec().observed_at;
    owner
        .accept_visual_calibration(
            CalibrationAcceptance::new(
                trust.owner,
                StateVersion::new(1),
                at,
                CalibrationAcceptanceChange::Accepted(trust.visual.calibration),
            )
            .expect("independent owner acceptance"),
            at,
        )
        .expect("recorded independent calibration");
    owner
}

#[test]
fn native_visual_task_owned_file_frame_captures_prepares_and_records_actual_input() {
    use kinetra_onnx::OnnxVisionCapturedFrame;
    let Some((mut fixture, old_task, old_client)) = NativeFixture::start(0, false, false, None)
    else {
        return;
    };
    assert!(finish(old_task, old_client).records().is_empty());
    let spec = owned_capture_spec(&fixture.profile);
    let origin = fixture.origin;
    let clock = fixture.clock;
    let rgb = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../kinetra-onnx/resources/visual_landmark_v1/validation_00.rgb");
    let prepared = thread::spawn(move || {
        OnnxVisionCapturedFrame::capture(
            &mut File::open(rgb).expect("frozen input file"),
            spec,
            move || crate::app::control_timestamp(origin, clock),
        )
        .expect("actual bounded file acquisition and preprocessing")
    })
    .join()
    .expect("non-control acquisition thread");
    fixture.prepared = prepared.preparation();
    assert_eq!(
        fixture.prepared.image().reference().descriptor().digest(),
        BulkDataDigest::from_bytes(IMAGE_0_SHA)
    );
    assert_eq!(
        fixture.prepared.tensor().descriptor().digest(),
        BulkDataDigest::from_bytes(TENSOR_0_SHA)
    );
    let library =
        std::env::var("KINETRA_ONNXRUNTIME_LIBRARY").expect("native fixture already qualified");
    let mut task = VisionTask::start(
        Configuration {
            trust: fixture.path.join("trust.pb"),
            library: PathBuf::from(library),
            artifact: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../kinetra-onnx/resources/visual_landmark_v1/landmark_rgb_v1.onnx"),
            recording: Some(fixture.path.join("captured-attempts")),
        },
        prepared,
        fixture.origin,
        fixture.clock,
    )
    .expect("actual model-owned input adapter");
    let mut client = task.take_client().expect("metadata-only endpoint");
    let request = fixture.request(97, Duration::from_secs(2));
    client.try_submit(&request).expect("fixed request");
    let (paired, response) = response(&mut client);
    assert_eq!(paired, request);
    assert!(response.outcome.is_ok());
    assert_eq!(
        response.persistence,
        super::recording::VisionPersistence::Confirmed
    );
    let acquired = fixture
        .prepared
        .image()
        .reference()
        .descriptor()
        .observed_at();
    assert!(
        response
            .captured_at
            .expect("retained capture")
            .checked_duration_since(fixture.prepared.prepared_at())
            .is_ok()
    );
    assert!(
        fixture
            .prepared
            .prepared_at()
            .checked_duration_since(acquired)
            .is_ok()
    );
    let journal = finish(task, client);
    let record = &journal.records()[0];
    let directory = fixture.path.join("captured-attempts/attempt-0");
    let archived = kinetra_protocol::VisualAttemptArchive::read_from(
        &mut File::open(directory.join("result.pb")).expect("closed result"),
    )
    .expect("reopened original metadata");
    assert_eq!(archived.spec().preparation, fixture.prepared);
    assert_eq!(archived.spec().request, response.original);
    let saved = OnnxVisionProbabilities::read_from(
        &mut File::open(directory.join("output.f32le")).expect("actual output"),
        response.output_digest.expect("complete digest"),
    )
    .expect("reopened output");
    record
        .probabilities
        .as_ref()
        .expect("native output")
        .verify_exact(&saved)
        .expect("all 4096 bits");
    eprintln!(
        "native_visual_file_capture=true actual_acquisition=true actual_preparation=true exact_frozen_digests=true model_thread_reader=true bounded_owned_buffers=true original_time_recorded=true complete_output_reopened=true"
    );
}

fn owned_capture_spec(profile: &VisualReplayTrustData) -> kinetra_onnx::OnnxVisionCaptureSpec {
    use kinetra_onnx::OnnxVisionCaptureSpec;
    OnnxVisionCaptureSpec {
        namespace: BulkDataNamespace::new(701).expect("namespace"),
        generation: profile.generation,
        pool: BulkDataPoolGeneration::new(703).expect("pool"),
        handles: [
            BulkDataHandle::new(0, 1).expect("image slot"),
            BulkDataHandle::new(1, 1).expect("tensor slot"),
        ],
        version: StateVersion::new(1),
        roles: VisionInputRoles::new(
            profile.visual.fields[0],
            profile.visual.fields[1],
            profile.visual.camera_source,
            profile.visual.calibration.spec().source,
            profile.visual.preparer_source,
        )
        .expect("independent roles"),
        calibration: profile.visual.calibration,
        validity: Duration::from_secs(5),
    }
}

#[test]
fn native_visual_file_entry_selects_explicit_simulation_epoch_and_reopens_complete_data() {
    let Some((fixture, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    assert!(finish(task, client).records().is_empty());
    let root = fixture.path.join("file-entry");
    let arguments = visual_file_arguments(&fixture, &root, "validation_00.rgb");
    super::check_file(arguments.clone().into_iter()).expect("actual finite file entry");
    let template =
        super::read_profile(&mut File::open(root.join("template.pb")).expect("template"))
            .expect("unchanged independent template");
    assert_eq!(template, fixture.profile);
    let selected =
        super::read_profile(&mut File::open(root.join("simulation.pb")).expect("simulation"))
            .expect("explicit run configuration");
    let mut expected = template.visual.calibration.spec();
    let actual = selected.visual.calibration.spec();
    expected.version = expected
        .version
        .checked_next()
        .expect("new simulation version");
    expected.observed_at = actual.observed_at;
    expected.valid_until = actual.valid_until;
    assert_eq!(expected, actual);
    assert_eq!(
        actual
            .valid_until
            .checked_duration_since(actual.observed_at)
            .expect("finite epoch"),
        Duration::from_secs(60)
    );
    assert_eq!(
        std::fs::read(root.join("mode")).expect("explicit mode"),
        b"simulation-file-check-v1\nexecution=unavailable\n"
    );
    let source = kinetra_protocol::WorldSourceArchive::<3>::read_from(
        &mut File::open(root.join("world-source.pb")).expect("durable World source"),
    )
    .expect("complete original World history");
    let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
        &mut File::open(root.join("calibration-source.pb")).expect("durable calibration source"),
        selected.owner,
    )
    .expect("independently owned calibration history");
    assert_eq!(source.events().len(), 3);
    assert_eq!(calibration.events().len(), 1);
    assert_eq!(source.runtime_id(), selected.runtime);
    assert_eq!(source.generation(), selected.generation);
    assert_eq!(calibration.runtime_id(), selected.runtime);
    assert_eq!(calibration.generation(), selected.generation);
    let before =
        std::fs::read(root.join("attempts/attempt-0/result.pb")).expect("immutable result");
    assert!(matches!(
        super::check_file(arguments.into_iter()),
        Err(BootstrapError::Io(_))
    ));
    assert_eq!(
        std::fs::read(root.join("attempts/attempt-0/result.pb")).expect("preserved"),
        before
    );
    eprintln!(
        "native_visual_file_entry=true explicit_simulation=true original_template=true input_output_reopened=true no_overwrite=true native_unload=true execution=false"
    );
}

#[test]
fn native_visual_file_entry_rejects_unfrozen_rgb_and_never_publishes_a_candidate() {
    let Some((fixture, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    assert!(finish(task, client).records().is_empty());
    let root = fixture.path.join("wrong-file-entry");
    let arguments = visual_file_arguments(&fixture, &root, "validation_02.rgb");
    assert!(matches!(
        super::check_file(arguments.into_iter()),
        Err(BootstrapError::Configuration)
    ));
    assert!(root.join("simulation.pb").is_file());
    assert!(!root.join("attempts/attempt-0").exists());
    eprintln!(
        "native_visual_file_entry_rejection=true frozen_input_only=true no_attempt=true preparation_failure_unload=true"
    );
}

fn visual_file_arguments(
    fixture: &NativeFixture,
    root: &std::path::Path,
    rgb: &str,
) -> Vec<String> {
    let resources = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../kinetra-onnx/resources/visual_landmark_v1");
    vec![
        fixture.path.join("trust.pb").to_string_lossy().into_owned(),
        std::env::var("KINETRA_ONNXRUNTIME_LIBRARY").expect("native fixture qualified"),
        resources
            .join("landmark_rgb_v1.onnx")
            .to_string_lossy()
            .into_owned(),
        resources.join(rgb).to_string_lossy().into_owned(),
        root.to_string_lossy().into_owned(),
    ]
}

#[test]
fn visual_file_entry_rejects_missing_relative_and_extra_paths_before_io() {
    for args in [
        vec![],
        vec!["relative".to_owned(); 5],
        vec!["/nonexistent".to_owned(); 4],
        vec!["/nonexistent".to_owned(); 6],
    ] {
        assert!(matches!(
            super::check_file(args.into_iter()),
            Err(BootstrapError::FileArguments)
        ));
    }
}

#[test]
fn native_visual_file_entry_never_fabricates_named_resource_leases() {
    let Some((fixture, task, client)) = NativeFixture::start(0, false, true, None) else {
        return;
    };
    assert!(finish(task, client).records().is_empty());
    let root = fixture.path.join("named-resource-file-entry");
    let arguments = visual_file_arguments(&fixture, &root, "validation_00.rgb");
    assert!(matches!(
        super::check_file(arguments.into_iter()),
        Err(BootstrapError::Configuration)
    ));
    assert!(!root.exists());
    eprintln!(
        "native_visual_file_resource_rejection=true no_fake_lease=true before_recording_creation=true"
    );
}

#[test]
fn native_visual_residency_releases_only_after_backend_reader_retirement() {
    struct ReaderDrop(std::sync::Arc<std::sync::atomic::AtomicBool>);
    impl OnnxVisionReader for ReaderDrop {
        fn read_into(
            &mut self,
            _: BulkDataTransportReference,
            _: &mut [u8],
        ) -> Result<usize, ModelBackendFailure> {
            Err(ModelBackendFailure::new(
                ModelBackendFailureCode::InvalidOutput,
            ))
        }
    }
    impl Drop for ReaderDrop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    let Some((fixture, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    assert!(finish(task, client).records().is_empty());
    let released = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reader = ReaderDrop(std::sync::Arc::clone(&released));
    let config = Configuration {
        trust: fixture.path.join("trust.pb"),
        library: PathBuf::from(
            std::env::var("KINETRA_ONNXRUNTIME_LIBRARY").expect("native qualified"),
        ),
        artifact: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../kinetra-onnx/resources/visual_landmark_v1/landmark_rgb_v1.onnx"),
        recording: None,
    };
    let origin = fixture.origin;
    let clock = fixture.clock;
    let flag = std::sync::Arc::clone(&released);
    thread::spawn(move || {
        let owner = super::start_on_model_thread(config, reader, origin, clock)
            .expect("actual native residency");
        owner
            .residency
            .authorize(owner.now())
            .expect("actual grants remain held");
        assert!(!flag.load(Ordering::Acquire));
        owner
            .finish()
            .expect("native unload and reader retirement before reservation release");
        assert!(flag.load(Ordering::Acquire));
    })
    .join()
    .expect("dedicated model owner exited");
    eprintln!(
        "native_visual_residency=true independent_budget=true actual_registry_grants=true native_unload=true reader_dropped=true explicit_release=true"
    );
}

#[test]
fn visual_residency_oversized_profile_is_rejected_before_native_and_record_creation() {
    let mut profile = trust();
    let model = profile.visual.model;
    let requirements = ModelRuntimeRequirements::new(
        model.requirements().cpu_threads(),
        32 * 1024 * 1024 + 1,
        model.requirements().execution_target_id(),
    )
    .expect("typed declaration");
    profile.visual.model = ModelDescriptor::new(
        model.model_id(),
        model.revision(),
        model.artifact_digest(),
        model.backend_id(),
        model.policy_id(),
        model.maximum_input_bytes(),
        model.maximum_output_bytes(),
        model.policy_contract_revision(),
        model.latency(),
        requirements,
        model.fallback(),
    )
    .expect("valid model");
    let bytes = kinetra_protocol::encode_visual_replay_trust(&profile).expect("canonical template");
    assert!(matches!(
        super::read_profile(&mut bytes.as_slice()),
        Err(BootstrapError::ResidencyBudget { .. })
    ));
}

#[test]
fn native_visual_world_owner_requires_durable_prefixes_and_rejects_expired_selection() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let mut owner = crate::vision_motion::VisionWorldOwner::new(&fixture.profile, now())
        .expect("independent stopped simulation owner");
    assert!(owner.selected(now()).is_err());
    let request = fixture.request(501, Duration::from_secs(2));
    client.try_submit(&request).expect("original request");
    let (paired, result) = response(&mut client);
    owner
        .publish(&paired, &result, now())
        .expect("original native publication");
    assert!(owner.selected(now()).is_err());
    let journal = finish(task, client);
    assert_eq!(
        journal.records()[0].native_completed_at,
        result.native_completed_at
    );
    let directory = fixture.path.join("world-owner");
    std::fs::create_dir(&directory).expect("exclusive evidence directory");
    owner
        .persist_startup(&directory, now)
        .expect("sync, close and full reopen");
    let selection = owner.selected(now()).expect("fresh persisted source");
    assert_eq!(
        selection.record().entity_id(),
        fixture.profile.visual.entity
    );
    let world = kinetra_protocol::WorldSourceArchive::<3>::read_from(
        &mut File::open(directory.join("world-source.pb")).expect("World file"),
    )
    .expect("sealed World source");
    assert_eq!(world.events().len(), 3);
    let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
        &mut File::open(directory.join("calibration-source.pb")).expect("calibration file"),
        fixture.profile.owner,
    )
    .expect("independent source");
    assert_eq!(calibration.events().len(), 1);
    let expiry = fixture
        .prepared
        .image()
        .reference()
        .descriptor()
        .valid_until();
    assert!(owner.selected(expiry).is_err());
    assert!(owner.selected(now()).is_err()); // Failure cannot be repaired by rewinding time.
    eprintln!(
        "native_visual_world_owner=true durable_prefixes=true reopened=true source_expiry=true failed_generation_latched=true motion=false"
    );
}

#[test]
fn native_visual_world_owner_persistence_failure_preserves_existing_file_and_suppresses_selection()
{
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let mut owner =
        crate::vision_motion::VisionWorldOwner::new(&fixture.profile, now()).expect("owner");
    let request = fixture.request(502, Duration::from_secs(2));
    client.try_submit(&request).expect("request");
    let (paired, result) = response(&mut client);
    owner.publish(&paired, &result, now()).expect("publication");
    finish(task, client);
    let directory = fixture.path.join("occupied-world");
    std::fs::create_dir(&directory).expect("directory");
    std::fs::write(
        directory.join("calibration-source.pb"),
        b"original evidence",
    )
    .expect("occupied calibration path");
    assert!(matches!(
        owner.persist_startup(&directory, now),
        Err(BootstrapError::Io(_))
    ));
    assert_eq!(
        std::fs::read(directory.join("calibration-source.pb")).expect("retained"),
        b"original evidence"
    );
    assert!(directory.join("world-source.pb").is_file()); // Retain the partial prefix, never claim Ready.
    assert!(owner.selected(now()).is_err());
    assert!(owner.persist_startup(&directory, now).is_err());
    eprintln!(
        "native_visual_world_owner_failure=true partial_prefix_retained=true no_overwrite=true selection=false motion=false"
    );
}

#[test]
fn native_visual_world_owner_rejects_unrecorded_response_and_never_reuses_failed_generation() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let mut owner =
        crate::vision_motion::VisionWorldOwner::new(&fixture.profile, now()).expect("owner");
    let request = fixture.request(503, Duration::from_secs(2));
    client.try_submit(&request).expect("request");
    let (paired, original) = response(&mut client);
    let mut unrecorded = original;
    unrecorded.persistence = super::recording::VisionPersistence::MemoryOnly;
    assert!(matches!(
        owner.publish(&paired, &unrecorded, now()),
        Err(BootstrapError::WorldCandidate(
            VisionRunFailure::Persistence
        ))
    ));
    assert!(owner.publish(&paired, &original, now()).is_err());
    assert!(owner.selected(now()).is_err());
    assert!(owner.persist_startup(&fixture.path, now).is_err());
    assert!(!fixture.path.join("world-source.pb").exists());
    finish(task, client);
    eprintln!(
        "native_visual_world_owner_rejection=true original_cause=true unrecorded_rejected=true retry_rejected=true source_file=false motion=false"
    );
}

#[test]
fn native_visual_world_owner_rechecks_original_expiry_after_startup_persistence() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let mut owner =
        crate::vision_motion::VisionWorldOwner::new(&fixture.profile, now()).expect("owner");
    let request = fixture.request(504, Duration::from_secs(2));
    client.try_submit(&request).expect("request");
    let (paired, result) = response(&mut client);
    owner.publish(&paired, &result, now()).expect("publication");
    finish(task, client);
    let directory = fixture.path.join("expired-world");
    std::fs::create_dir(&directory).expect("directory");
    let expiry = fixture
        .prepared
        .image()
        .reference()
        .descriptor()
        .valid_until();
    // Inject the original exclusive expiry at the post-I/O decision boundary.
    // This is a deterministic clock fault, not evidence of five seconds elapsed.
    assert!(owner.persist_startup(&directory, || expiry).is_err());
    assert!(directory.join("world-source.pb").is_file());
    assert!(directory.join("calibration-source.pb").is_file());
    assert!(owner.selected(now()).is_err());
    eprintln!(
        "native_visual_world_owner_post_io=true original_expiry=true durable_files_not_authority=true selection=false motion=false"
    );
}

fn reopened_world_publication(
    source: &kinetra_protocol::WorldSourceArchive<3>,
) -> WorldVisualPublication {
    source
        .events()
        .iter()
        .find_map(|event| match event.payload_ref() {
            ExecutionEventPayload::WorldVisualPublicationBound { publication } => {
                Some(*publication)
            }
            _ => None,
        })
        .expect("original complete source witness")
}

#[test]
fn native_visual_reopened_sources_use_independent_trust_and_reconstruct_exact_selection() {
    let Some((fixture, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    finish(task, client);
    let directory = fixture.path.join("source-reconstruction");
    super::check_file(visual_file_arguments(&fixture, &directory, "validation_00.rgb").into_iter())
        .expect("actual file/native/World entry");
    let selected =
        super::read_profile(&mut File::open(directory.join("simulation.pb")).expect("trust"))
            .expect("independent simulation configuration");
    let world = kinetra_protocol::WorldSourceArchive::<3>::read_from(
        &mut File::open(directory.join("world-source.pb")).expect("World file"),
    )
    .expect("canonical complete source");
    let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
        &mut File::open(directory.join("calibration-source.pb")).expect("calibration file"),
        selected.owner,
    )
    .expect("independently decoded history");
    let expected = reopened_world_publication(&world);
    crate::vision_motion::validate_reopened_sources(&selected, &world, &calibration, &expected)
        .expect("independent reconstruction matches original selection");
    for mutation in 0..8 {
        let mut foreign = selected;
        match mutation {
            0 => foreign.runtime = kinetra_core::RuntimeId::new(1001).expect("runtime"),
            1 => {
                foreign.generation =
                    kinetra_core::RuntimeGenerationId::new(1002).expect("generation");
            }
            2 => foreign.owner = StateSourceId::from_u128(1003),
            3 => foreign.control_frame = FrameId::from_u128(1004),
            4 => foreign.visual.producer = StateSourceId::from_u128(1005),
            5 => foreign.visual.entity = WorldEntityId::from_u128(1006),
            6 => foreign.visual.camera_source = StateSourceId::from_u128(1007),
            _ => {
                let mut spec = foreign.visual.calibration.spec();
                spec.version = spec.version.checked_next().expect("version");
                foreign.visual.calibration =
                    PlanarImageCalibration::new(spec).expect("valid foreign calibration");
            }
        }
        assert!(
            crate::vision_motion::validate_reopened_sources(
                &foreign,
                &world,
                &calibration,
                &expected
            )
            .is_err(),
            "foreign trust {mutation}"
        );
    }
    eprintln!(
        "native_visual_source_reconstruction=true reopened=true exact_selection=true independent_trust_rejections=8 physical_execution=false"
    );
}

#[test]
fn native_visual_reopened_calibration_record_cannot_become_available_retroactively() {
    let Some((fixture, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    finish(task, client);
    let directory = fixture.path.join("late-source-record");
    super::check_file(visual_file_arguments(&fixture, &directory, "validation_00.rgb").into_iter())
        .expect("actual file/native/World entry");
    let selected =
        super::read_profile(&mut File::open(directory.join("simulation.pb")).expect("trust"))
            .expect("independent configuration");
    let world = kinetra_protocol::WorldSourceArchive::<3>::read_from(
        &mut File::open(directory.join("world-source.pb")).expect("World file"),
    )
    .expect("source");
    let original = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
        &mut File::open(directory.join("calibration-source.pb")).expect("calibration file"),
        selected.owner,
    )
    .expect("source");
    let expected = reopened_world_publication(&world);
    let event = original.events()[0];
    let late = expected
        .published_at()
        .checked_add(Duration::from_millis(1))
        .expect("same clock");
    let delayed = ExecutionEvent::new(
        event.event_id(),
        event.episode_id(),
        event.execution_id(),
        event.sequence(),
        late,
        event.payload(),
    )
    .expect("coherent later recording of original acceptance");
    let bytes = kinetra_protocol::CalibrationSourceArchive::<4>::new(
        selected.runtime,
        selected.generation,
        selected.owner,
        vec![delayed],
        1,
    )
    .expect("valid standalone source history")
    .encode()
    .expect("sealed canonical bytes");
    let reopened = kinetra_protocol::CalibrationSourceArchive::<4>::decode(&bytes, selected.owner)
        .expect("checksum and complete history are independently valid");
    assert_eq!(
        original
            .history()
            .at(expected.published_at())
            .expect("original lookup"),
        reopened
            .history()
            .at(expected.published_at())
            .expect("historical lookup")
    );
    assert!(
        crate::vision_motion::validate_reopened_sources(&selected, &world, &reopened, &expected)
            .is_err()
    );
    eprintln!(
        "native_visual_calibration_causal_record=true canonical_source=true historical_acceptance_unchanged=true later_record_rejected=true physical_execution=false"
    );
}

fn world_call_context(at: Timestamp) -> crate::vision_motion::WorldCallContext {
    crate::vision_motion::WorldCallContext {
        invocation: InvocationId::from_u128(601),
        execution: ExecutionId::from_u128(602),
        intent: IntentId::from_u128(603),
        principal: PrincipalId::from_u128(604),
        session: SessionId::from_u128(605),
        at,
    }
}

#[test]
fn native_visual_entity_request_proposes_original_selection_with_exact_causal_scope() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let mut owner =
        crate::vision_motion::VisionWorldOwner::new(&fixture.profile, now()).expect("owner");
    let input = fixture.request(601, Duration::from_secs(2));
    client.try_submit(&input).expect("native input");
    let (paired, result) = response(&mut client);
    owner
        .publish(&paired, &result, now())
        .expect("native publication");
    finish(task, client);
    let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
        fixture.profile.visual.entity,
        kinetra_protocol::MIN_WORLD_DURATION_NANOS,
    )
    .expect("entity-only invocation");
    assert!(
        owner
            .propose_request(request, world_call_context(now()))
            .is_err()
    );
    let directory = fixture.path.join("typed-world-call");
    std::fs::create_dir(&directory).expect("directory");
    owner
        .persist_startup(&directory, now)
        .expect("durable verified sources");
    let context = world_call_context(now());
    let selection = owner
        .selected(context.at)
        .expect("accepted original selection");
    let bridged = owner
        .propose_request(request, context)
        .expect("typed World Skill and bridge");
    let proposal = bridged.proposal();
    assert_eq!(proposal.intent().selection(), selection);
    assert_eq!(proposal.invocation_id(), context.invocation);
    assert_eq!(proposal.execution_id(), context.execution);
    assert_eq!(proposal.intent_id(), context.intent);
    assert_eq!(proposal.principal_id(), context.principal);
    assert_eq!(proposal.session_id(), context.session);
    assert_eq!(proposal.invoked_at(), context.at);
    assert_eq!(bridged.requested_at(), context.at);
    assert_eq!(
        proposal.deadline(),
        context
            .at
            .checked_add(Duration::from_nanos(request.max_duration_nanos()))
            .expect("original budget")
    );
    assert_eq!(bridged.device_id(), DeviceId::from_u128(0xfd01));
    eprintln!(
        "native_visual_entity_proposal=true original_selection=true causal_scope=true exact_budget=true trusted_bridge=true authority=false motion=false"
    );
}

#[test]
fn native_visual_entity_request_rejects_foreign_target_and_source_budget_extension() {
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let mut owner =
        crate::vision_motion::VisionWorldOwner::new(&fixture.profile, now()).expect("owner");
    let input = fixture.request(602, Duration::from_secs(2));
    client.try_submit(&input).expect("native input");
    let (paired, result) = response(&mut client);
    owner.publish(&paired, &result, now()).expect("publication");
    finish(task, client);
    let directory = fixture.path.join("typed-world-rejection");
    std::fs::create_dir(&directory).expect("directory");
    owner.persist_startup(&directory, now).expect("sources");
    let foreign = kinetra_protocol::WorldMoveToInvocationRequest::new(
        WorldEntityId::from_u128(999),
        kinetra_protocol::MIN_WORLD_DURATION_NANOS,
    )
    .expect("nonzero foreign identity");
    assert!(
        owner
            .propose_request(foreign, world_call_context(now()))
            .is_err()
    );
    let extended = kinetra_protocol::WorldMoveToInvocationRequest::new(
        fixture.profile.visual.entity,
        kinetra_protocol::MAX_WORLD_DURATION_NANOS,
    )
    .expect("finite but extends original source");
    let bounded = kinetra_protocol::WorldMoveToInvocationRequest::new(
        fixture.profile.visual.entity,
        kinetra_protocol::MIN_WORLD_DURATION_NANOS,
    )
    .expect("short request");
    assert!(
        owner
            .propose_request(bounded, world_call_context(now()))
            .is_ok()
    );
    let expiry = fixture
        .prepared
        .image()
        .reference()
        .descriptor()
        .valid_until();
    // Evaluate the original descriptor near its exclusive expiry. This is
    // deterministic decision-time injection, not elapsed wall-clock evidence.
    let near_expiry = Timestamp::from_nanos(expiry.domain(), expiry.as_nanos() - 1_000_000_000);
    assert!(
        owner
            .propose_request(extended, world_call_context(near_expiry))
            .is_err()
    );
    assert!(
        owner
            .propose_request(bounded, world_call_context(near_expiry))
            .is_ok()
    );
    assert!(
        owner
            .propose_request(bounded, world_call_context(expiry))
            .is_err()
    );
    assert!(
        owner
            .propose_request(bounded, world_call_context(now()))
            .is_err()
    );
    eprintln!(
        "native_visual_entity_proposal_rejection=true foreign_entity=true source_budget_extension=true original_expiry=true failed_generation=true motion=false"
    );
}

fn local_execution_fixture() -> Option<(
    NativeFixture,
    crate::vision_motion::VisionWorldOwner,
    PathBuf,
)> {
    local_execution_fixture_for_profile(&trust())
}

fn local_execution_fixture_for_profile(
    profile: &VisualReplayTrustData,
) -> Option<(
    NativeFixture,
    crate::vision_motion::VisionWorldOwner,
    PathBuf,
)> {
    let (fixture, task, mut client) =
        NativeFixture::start_with_profile(0, false, false, None, *profile)?;
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let mut owner =
        crate::vision_motion::VisionWorldOwner::new(&fixture.profile, now()).expect("owner");
    let input = fixture.request(701, Duration::from_secs(2));
    client.try_submit(&input).expect("actual native input");
    let (paired, result) = response(&mut client);
    owner
        .publish(&paired, &result, now())
        .expect("original native publication");
    finish(task, client);
    let directory = fixture.path.join("local-execution");
    std::fs::create_dir(&directory).expect("owned directory");
    owner
        .persist_startup(&directory, now)
        .expect("durable source prefixes");
    Some((fixture, owner, directory))
}

fn local_context(at: Timestamp) -> crate::vision_motion::WorldCallContext {
    crate::vision_motion::WorldCallContext {
        principal: PrincipalId::from_u128(0xfd63),
        session: SessionId::from_u128(0xfd64),
        ..world_call_context(at)
    }
}
fn execution_archive(
    directory: &std::path::Path,
    owner: StateSourceId,
) -> kinetra_protocol::VisualEpisodeArchive<4096, 3, 4, 1> {
    kinetra_protocol::VisualEpisodeArchive::read_from(
        &mut std::fs::File::open(directory.join("visual-episode.pb"))
            .expect("closed physical archive"),
        owner,
    )
    .expect("complete sealed three-stream archive")
}
fn assert_stationary_archive(archive: &kinetra_protocol::VisualEpisodeArchive<4096, 3, 4, 1>) {
    let observation = archive
        .world()
        .execution()
        .events()
        .iter()
        .rev()
        .find_map(|event| {
            if let ExecutionEventPayload::Observed { observation } = event.payload() {
                Some(observation)
            } else {
                None
            }
        })
        .expect("actual retained device feedback");
    assert!(observation.velocity().is_stationary());
    assert_eq!(archive.world().source().events().len(), 3);
    assert_eq!(archive.calibration().events().len(), 1);
}

#[test]
fn native_visual_local_execution_arrives_stops_and_replays_actual_three_streams() {
    // This tests causal execution on an ordinary host, not a 20 ms scheduling
    // guarantee. Declare its finite latency before native startup. The default
    // fixture and explicit 20 ms native-latency rejection test remain unchanged.
    let mut profile = trust();
    let model = profile.visual.model;
    profile.visual.model = ModelDescriptor::new(
        model.model_id(),
        model.revision(),
        model.artifact_digest(),
        model.backend_id(),
        model.policy_id(),
        model.maximum_input_bytes(),
        model.maximum_output_bytes(),
        model.policy_contract_revision(),
        ModelLatencyContract::new(Duration::from_millis(100)).expect("finite test latency"),
        model.requirements(),
        model.fallback(),
    )
    .expect("explicit non-real-time test deployment");
    let Some((fixture, mut owner, directory)) = local_execution_fixture_for_profile(&profile)
    else {
        return;
    };
    let attempt = kinetra_protocol::VisualAttemptArchive::read_from(
        &mut File::open(fixture.path.join("attempts/attempt-0/result.pb"))
            .expect("original native attempt"),
    )
    .expect("cold original native attempt");
    assert_eq!(
        attempt.spec().configured.visual.model.latency(),
        profile.visual.model.latency()
    );
    assert!(matches!(
        attempt.spec().outcome,
        kinetra_protocol::VisualAttemptOutcome::Candidate(_)
    ));
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
        fixture.profile.visual.entity,
        4_000_000_000,
    )
    .expect("finite run");
    let proposal = owner
        .propose_request(request, local_context(now()))
        .expect("typed original World intent");
    let original_selection = proposal.proposal().intent().selection();
    owner
        .run_local(&proposal, now, || {
            std::thread::sleep(Duration::from_millis(10));
        })
        .expect("actual monotonic paced simulation arrives and Stops");
    owner
        .persist_execution(&directory)
        .expect("save close reopen and independent causal replay");
    let archive = execution_archive(&directory, fixture.profile.owner);
    assert_stationary_archive(&archive);
    assert_visual_child_settlement(&archive, &fixture.profile, &proposal);
    assert!(
        archive
            .world()
            .execution()
            .events()
            .iter()
            .any(|event| matches!(
                event.payload(),
                ExecutionEventPayload::VerificationCompleted {
                    conclusion: kinetra_core::VerificationConclusion::Verified,
                    ..
                }
            ))
    );
    assert!(archive.world().execution().events().iter().any(|event| matches!(event.payload(),
        ExecutionEventPayload::WorldIntentProposed { proposal } if proposal.intent().selection() == original_selection)));
    assert!(
        owner.persist_execution(&directory).is_err(),
        "exclusive archive cannot be overwritten"
    );
    eprintln!(
        "native_visual_local_execution=true actual_monotonic=true authority=true sole_sim_device=true arrived=true stationary=true three_stream_reopened=true causal_replay=true no_overwrite=true"
    );
}

#[test]
fn native_visual_local_execution_task_expiry_stops_without_success_or_source_renewal() {
    let Some((fixture, mut owner, directory)) = local_execution_fixture() else {
        return;
    };
    let start = crate::app::control_timestamp(fixture.origin, fixture.clock);
    let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
        fixture.profile.visual.entity,
        100_000_000,
    )
    .expect("finite run");
    let proposal = owner
        .propose_request(request, local_context(start))
        .expect("request");
    let tick = std::cell::Cell::new(start.as_nanos());
    // Inject a missed task deadline into the actual native source epoch, without
    // claiming elapsed wall time or changing that source's original validity.
    assert!(
        owner
            .run_local(
                &proposal,
                || Timestamp::from_nanos(start.domain(), tick.get()),
                || tick.set(tick.get() + 100_000_000)
            )
            .is_err()
    );
    owner
        .persist_execution(&directory)
        .expect("actual Stop terminal replay");
    let archive = execution_archive(&directory, fixture.profile.owner);
    assert_stationary_archive(&archive);
    assert!(matches!(
        archive
            .world()
            .execution()
            .events()
            .last()
            .expect("terminal")
            .payload(),
        ExecutionEventPayload::Terminal { .. }
    ));
    assert!(
        !archive
            .world()
            .execution()
            .events()
            .iter()
            .any(|event| matches!(
                event.payload(),
                ExecutionEventPayload::VerificationCompleted {
                    conclusion: kinetra_core::VerificationConclusion::Verified,
                    ..
                }
            ))
    );
    eprintln!(
        "native_visual_local_deadline=true injected_decision_time=true actual_stop=true terminal=true three_stream_reopened=true causal_replay=true success=false"
    );
}

#[test]
fn native_visual_local_execution_cycle_bound_reserves_actual_cancellation_settlement() {
    let Some((fixture, mut owner, directory)) = local_execution_fixture() else {
        return;
    };
    let at = crate::app::control_timestamp(fixture.origin, fixture.clock);
    let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
        fixture.profile.visual.entity,
        4_000_000_000,
    )
    .expect("request");
    let proposal = owner
        .propose_request(request, local_context(at))
        .expect("typed request");
    let outcome = owner.run_local(&proposal, || at, || {});
    assert!(
        outcome.is_err(),
        "frozen clock cannot create an unbounded run"
    );
    let original_error = outcome
        .as_ref()
        .expect_err("original bounded failure")
        .to_string();
    let original_source = outcome
        .as_ref()
        .expect_err("original bounded failure")
        .source()
        .expect("original execution cause")
        .to_string();
    let mut original_refusal = None;
    let (eligible, rejected) = super::endpoint::terminal_delivery_outcome(
        outcome,
        super::endpoint::EvidenceDelivery::Acknowledged,
        || {
            let proof = owner.terminal_delivery_receipt();
            original_refusal = Some(
                proof
                    .as_ref()
                    .expect_err("no local session proof")
                    .to_string(),
            );
            proof
        },
    );
    assert!(
        !eligible,
        "a local terminal archive has no independent session proof"
    );
    let BootstrapError::TerminalEvidence {
        execution,
        rejection,
    } = rejected.expect_err("original bound failure must remain a failure")
    else {
        panic!("original execution and proof refusal must both survive");
    };
    assert_eq!(execution.to_string(), original_error);
    assert_eq!(
        execution
            .source()
            .expect("original source remains")
            .to_string(),
        original_source
    );
    assert_eq!(Some(rejection.to_string()), original_refusal);
    assert!(rejection.source().is_some());
    owner
        .persist_execution(&directory)
        .expect("bounded cancellation retains and replays Stop");
    let archive = execution_archive(&directory, fixture.profile.owner);
    assert_stationary_archive(&archive);
    assert!(archive.world().execution().events().len() <= 4096);
    assert!(matches!(
        archive
            .world()
            .execution()
            .events()
            .last()
            .expect("terminal")
            .payload(),
        ExecutionEventPayload::Terminal { .. }
    ));
    eprintln!(
        "native_visual_local_bound=true frozen_clock=true bounded_cycles=true cancellation_reserve=true actual_stop=true terminal=true causal_replay=true success=false"
    );
    eprintln!(
        "native_visual_terminal_proof_refusal=true actual_native_source=true actual_owner_stop=true frozen_control_clock=true original_execution_error=true original_proof_error=true delivery=false archive_reopened=true terminal_replay=true success=false"
    );
}

#[test]
fn native_visual_local_execution_foreign_identity_is_rejected_before_authority_or_action() {
    let Some((fixture, mut owner, directory)) = local_execution_fixture() else {
        return;
    };
    let at = crate::app::control_timestamp(fixture.origin, fixture.clock);
    let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
        fixture.profile.visual.entity,
        4_000_000_000,
    )
    .expect("request");
    for field in 0..2 {
        let mut context = local_context(at);
        if field == 0 {
            context.principal = PrincipalId::from_u128(999);
        } else {
            context.session = SessionId::from_u128(999);
        }
        let proposal = owner
            .propose_request(request, context)
            .expect("proposal never grants authority");
        assert!(owner.run_local(&proposal, || at, || {}).is_err());
        assert!(
            owner.persist_execution(&directory).is_err(),
            "no terminal physical stream exists"
        );
        assert!(!directory.join("visual-episode.pb").exists());
        assert!(
            owner.selected(at).is_ok(),
            "no admission event was recorded"
        );
    }
    eprintln!(
        "native_visual_local_scope=true foreign_principal=true foreign_session=true before_authority=true action=false terminal_archive=false"
    );
}

struct ParentWorldFixture {
    native: NativeFixture,
    expected: kinetra_platform::process::WorldEvidenceExpectation,
    receipt: kinetra_protocol::VerifiedMotionReceipt,
    events: Vec<kinetra_platform::process::RetainedExecutionEvent>,
    session: Option<kinetra_platform::process::WorldSessionEvidenceExpectation>,
}
fn parent_world_fixture() -> Option<ParentWorldFixture> {
    parent_world_fixture_mode(false)
}
fn parent_world_fixture_mode(transport: bool) -> Option<ParentWorldFixture> {
    parent_world_fixture_profile(transport, false)
}
#[expect(
    clippy::too_many_lines,
    reason = "Independent durable sources and original pre-admission session policy remain in one native fixture transaction"
)]
fn parent_world_fixture_profile(transport: bool, session: bool) -> Option<ParentWorldFixture> {
    let (native, mut owner, directory) = local_execution_fixture()?;
    // Expectations come from the separately saved/reopened source and the actual
    // pre-admission proposal, never from consuming physical evidence.
    let source = kinetra_protocol::WorldSourceArchive::<3>::read_from(
        &mut std::fs::File::open(directory.join("world-source.pb")).expect("independent source"),
    )
    .expect("complete source prefix");
    let publication = source
        .events()
        .iter()
        .find_map(|event| {
            if let ExecutionEventPayload::WorldVisualPublicationBound { publication } =
                event.payload()
            {
                Some(publication)
            } else {
                None
            }
        })
        .expect("actual source publication");
    let mut at = crate::app::control_timestamp(native.origin, native.clock);
    let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
        native.profile.visual.entity,
        4_000_000_000,
    )
    .expect("bounded request");
    let request = if transport {
        let received = crate::transport::receive_world_for_test(
            request,
            native.profile.runtime,
            native.profile.generation,
            native.clock,
            native.origin,
        );
        assert_eq!(
            received.correlation,
            kinetra_core::CorrelationId::new(3).expect("test correlation")
        );
        at = received.received_at;
        received.invocation
    } else {
        request
    };
    let proposal = owner
        .propose_request(request, local_context(at))
        .expect("original proposal");
    let calibration_source = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
        &mut std::fs::File::open(directory.join("calibration-source.pb"))
            .expect("independent owner source"),
        native.profile.owner,
    )
    .expect("original source acceptance");
    let prepared = kinetra_platform::process::WorldPreparedEvidence::new(
        native.profile,
        native.clock,
        &source,
        &calibration_source,
    )
    .expect("independent complete source and calibration preparation");
    assert_eq!(prepared.publication(), publication);
    let expected = prepared
        .bind(
            proposal.proposal(),
            DeviceId::from_u128(0xfd01),
            crate::motion::BODY,
            kinetra_core::PermitUseLimit::new(402).expect("finite owner budget"),
        )
        .expect("independent invocation joins original prepared sources");
    let tick = std::cell::Cell::new(at.as_nanos());
    // Native preparation is real; these finite owner decision times are injected.
    let session_expected = if session {
        use crate::vision_motion::{WorldControlInbox, WorldSessionScope};
        use kinetra_core::{AuthorityEvaluation, AuthorityId};
        use kinetra_platform::process::{LaneCapacity, bounded_lane};
        let authority = AuthorityEvaluation::new(
            AuthorityId::from_u128(0xfd66),
            proposal.proposal().principal_id(),
            proposal.proposal().capability_id(),
            DeviceId::from_u128(0xfd01),
            at,
            publication.selection().record().valid_until(),
        )
        .expect("independent original grant");
        let lease_until = at
            .checked_add(Duration::from_millis(500))
            .expect("short initial lease");
        let scope = WorldSessionScope::new(
            authority,
            kinetra_runtime::SessionLease::new(proposal.proposal().session_id(), at, lease_until)
                .expect("lease"),
        )
        .expect("scope");
        let session = kinetra_platform::process::WorldSessionEvidenceExpectation {
            world: expected,
            authority,
            heartbeat_at: at,
            lease_until,
            heartbeat_window: Duration::from_secs(1),
        };
        let (_critical, critical_rx) =
            bounded_lane::<crate::transport::CriticalCommand>(LaneCapacity::new(1).expect("bound"));
        let (mut heartbeat, lease_rx) = bounded_lane(LaneCapacity::new(1).expect("bound"));
        let inbox = WorldControlInbox::new(critical_rx, lease_rx, scope, session.heartbeat_window)
            .expect("policy");
        let next = std::cell::Cell::new(at.as_nanos() + 200_000_000);
        owner
            .run_ingress_controlled(
                &proposal,
                inbox,
                || {
                    let current = Timestamp::from_nanos(at.domain(), tick.get());
                    if tick.get() >= next.get() {
                        assert!(
                            heartbeat
                                .push(crate::transport::LeaseHeartbeat {
                                    session_id: proposal.proposal().session_id(),
                                    received_at: current
                                })
                                .is_ok()
                        );
                        next.set(tick.get() + 200_000_000);
                    }
                    current
                },
                || tick.set(tick.get() + 10_000_000),
            )
            .expect("actual simulated arrival/Stop with renewal");
        Some(session)
    } else {
        owner
            .run_local(
                &proposal,
                || Timestamp::from_nanos(at.domain(), tick.get()),
                || tick.set(tick.get() + 10_000_000),
            )
            .expect("actual simulated arrival/Stop");
        None
    };
    let receipt = owner.retained_receipt().expect("actual completed receipt");
    owner
        .persist_execution(&directory)
        .expect("both parent profile and independent three-stream replay");
    let archive = execution_archive(&directory, native.profile.owner);
    let events = archive
        .world()
        .execution()
        .events()
        .iter()
        .copied()
        .map(|event| kinetra_platform::process::RetainedExecutionEvent { event })
        .collect();
    Some(ParentWorldFixture {
        native,
        expected,
        receipt,
        events,
        session: session_expected,
    })
}
fn world_batch(
    events: &[kinetra_platform::process::RetainedExecutionEvent],
) -> kinetra_protocol::wire::ExecutionEventBatch {
    kinetra_protocol::wire::ExecutionEventBatch {
        first_sequence: events.first().map_or(0, |e| e.event.sequence().get()),
        events: events
            .iter()
            .map(|e| {
                kinetra_protocol::encode_execution_event(&e.event)
                    .expect("actual typed event encoding")
            })
            .collect(),
        terminal_receipt: None,
        non_success_receipt: None,
        gripper_receipt: None,
    }
}
fn replace_world_event(
    events: &mut [kinetra_platform::process::RetainedExecutionEvent],
    index: usize,
    payload: &ExecutionEventPayload,
) {
    let original = events[index].event;
    events[index].event = kinetra_core::ExecutionEvent::new(
        original.event_id(),
        original.episode_id(),
        original.execution_id(),
        original.sequence(),
        original.recorded_at(),
        *payload,
    )
    .expect("structural event only; deliberately untrusted causal replacement");
}

#[test]
fn native_visual_parent_world_batches_preserve_all_original_witnesses_and_stop_receipt() {
    use kinetra_platform::process::{
        WorldEvidenceAccumulator, validate_verified_motion_evidence,
        validate_verified_world_evidence,
    };
    let Some(fixture) = parent_world_fixture() else {
        return;
    };
    let reads = fixture.native.reads.load(Ordering::Relaxed);
    assert!(fixture.events.len() > 64 && fixture.events.len() <= 4096);
    let mut store = WorldEvidenceAccumulator::new();
    let receipt = kinetra_protocol::decode_verified_motion_receipt(
        kinetra_protocol::encode_verified_motion_receipt(&fixture.receipt),
    )
    .expect("wire receipt preserves actual measured outcome");
    for batch in fixture.events.chunks(13) {
        let ack = store
            .retain(
                world_batch(batch),
                fixture.expected.proposal.execution_id(),
                fixture.expected.clock,
            )
            .expect("atomic original Monotonic retention");
        assert_eq!(ack, batch.last().expect("nonempty").event.sequence().get());
    }
    assert_eq!(store.retained(), fixture.events);
    store
        .validate_verified(&fixture.expected, &receipt)
        .expect("all World/visual/authority/permit/command/Stop joins");
    validate_verified_world_evidence(&fixture.events, &fixture.expected, &receipt)
        .expect("same public parent assessor");
    assert!(
        validate_verified_motion_evidence(
            &fixture.events,
            fixture.expected.proposal.invocation_id(),
            fixture.expected.proposal.execution_id(),
            fixture.expected.proposal.intent().target(),
            &receipt
        )
        .is_err(),
        "World evidence was not converted to ordinary coordinate motion"
    );
    assert_eq!(
        reads,
        fixture.native.reads.load(Ordering::Relaxed),
        "parent touches no retired model or bulk reader"
    );
    eprintln!(
        "native_visual_parent_world=true original_monotonic=true every_world_event=true bounded_batches=true exact_ack=true actual_receipt=true coordinate_profile_rejected=true native_reads=unchanged injected_control_time=true"
    );
}

fn assert_parent_expectation_rejections(fixture: &ParentWorldFixture) {
    use kinetra_platform::process::validate_verified_world_evidence;
    for case in 0..11 {
        let mut expected = fixture.expected;
        match case {
            0 => expected.device = DeviceId::from_u128(999),
            1 => expected.clock = ClockId::new(999).expect("foreign clock"),
            2 => {
                expected.permit_use_limit =
                    kinetra_core::PermitUseLimit::new(403).expect("unsupported profile");
            }
            3 => {
                expected.permit_use_limit =
                    kinetra_core::PermitUseLimit::new(401).expect("substituted budget");
            }
            4 => expected.body_frame = kinetra_core::FrameId::from_u128(999),
            5 => expected.trust.verification_tolerances[0] = 0.000_001,
            6 => expected.trust.visual.entity = WorldEntityId::from_u128(999),
            7 => {
                let mut spec = expected.trust.visual.calibration.spec();
                spec.version = spec.version.checked_next().expect("foreign version");
                expected.trust.visual.calibration = kinetra_core::PlanarImageCalibration::new(spec)
                    .expect("structural foreign calibration");
            }
            8 => expected.trust.owner = StateSourceId::from_u128(999),
            9 => {
                expected.calibration_recorded_at = expected
                    .publication
                    .published_at()
                    .checked_add(Duration::from_nanos(1))
                    .expect("late source record");
            }
            _ => {
                expected.trust.minimum_confidence = kinetra_core::WorldEntityConfidence::new(0.5)
                    .expect("substituted independent threshold");
            }
        }
        assert!(
            validate_verified_world_evidence(&fixture.events, &expected, &fixture.receipt).is_err(),
            "independent expectation case {case}"
        );
    }
}
#[allow(
    clippy::too_many_lines,
    reason = "domain counterexample matrix preserves original headers while substituting one witness"
)]
fn assert_parent_event_rejections(fixture: &ParentWorldFixture) {
    use kinetra_platform::process::validate_verified_world_evidence;
    for end in 0..fixture.events.len() {
        assert!(
            validate_verified_world_evidence(
                &fixture.events[..end],
                &fixture.expected,
                &fixture.receipt
            )
            .is_err(),
            "incomplete prefix {end} cannot complete"
        );
    }
    for case in 0..7 {
        let mut events = fixture.events.clone();
        let payload = match case {
            0 => {
                if let ExecutionEventPayload::SkillInvoked {
                    invocation_id,
                    intent_id,
                    skill_id,
                    revision,
                    principal_id,
                    session_id,
                    capability_id,
                    invoked_at,
                    deadline,
                } = events[1].event.payload()
                {
                    ExecutionEventPayload::SkillInvoked {
                        invocation_id,
                        intent_id,
                        skill_id,
                        revision,
                        principal_id,
                        session_id,
                        capability_id,
                        invoked_at,
                        deadline: deadline
                            .checked_add(Duration::from_nanos(1))
                            .expect("substituted original budget"),
                    }
                } else {
                    panic!("skill")
                }
            }
            1 => {
                if let ExecutionEventPayload::WorldCommandPrepared {
                    intent_id,
                    action_id,
                    target,
                    action,
                    prepared_at,
                } = events[16].event.payload()
                {
                    ExecutionEventPayload::WorldCommandPrepared {
                        intent_id,
                        action_id,
                        target: kinetra_core::PlanarPose::new(
                            target.frame(),
                            target.x_meters() + 0.1,
                            target.y_meters(),
                            target.heading_radians(),
                        )
                        .expect("substituted geometry"),
                        action,
                        prepared_at,
                    }
                } else {
                    panic!("command witness")
                }
            }
            2 => {
                if let ExecutionEventPayload::WorldCommandPrepared {
                    intent_id,
                    action_id,
                    target,
                    prepared_at,
                    ..
                } = events[16].event.payload()
                {
                    ExecutionEventPayload::WorldCommandPrepared {
                        intent_id,
                        action_id,
                        target,
                        action: kinetra_core::MotionAction::Stop,
                        prepared_at,
                    }
                } else {
                    panic!("command")
                }
            }
            3 => {
                if let ExecutionEventPayload::VisualMotionChecked { intent_id, check } =
                    events[12].event.payload()
                {
                    ExecutionEventPayload::VisualMotionChecked {
                        intent_id,
                        check: kinetra_core::VisualMotionCheck::evaluate(
                            check.selected(),
                            None,
                            check.stage(),
                            check.checked_at(),
                        ),
                    }
                } else {
                    panic!("calibration check")
                }
            }
            4 => {
                if let ExecutionEventPayload::PermitUsed {
                    evidence,
                    remaining_uses,
                } = events[15].event.payload()
                {
                    ExecutionEventPayload::PermitUsed {
                        evidence,
                        remaining_uses: remaining_uses + 1,
                    }
                } else {
                    panic!("permit")
                }
            }
            5 => {
                if let ExecutionEventPayload::Acknowledged { acknowledgement: a } =
                    events[18].event.payload()
                {
                    ExecutionEventPayload::Acknowledged {
                        acknowledgement: kinetra_core::DeviceDispatchAck::new(
                            a.device_id(),
                            a.execution_id(),
                            a.intent_id(),
                            kinetra_core::ActionId::from_u128(999),
                            a.dispatched_at(),
                            a.acknowledged_at(),
                        )
                        .expect("foreign ACK"),
                    }
                } else {
                    panic!("ACK")
                }
            }
            _ => {
                if let ExecutionEventPayload::WorldMotionChecked { intent_id, check } =
                    events[11].event.payload()
                {
                    ExecutionEventPayload::WorldMotionChecked {
                        intent_id,
                        check: kinetra_core::WorldMotionCheck::evaluate(
                            check.intent(),
                            check.stage(),
                            check.control_frame(),
                            check.minimum_confidence(),
                            check.current_revision(),
                            None,
                            check.checked_at(),
                        ),
                    }
                } else {
                    panic!("World check")
                }
            }
        };
        let index = match case {
            0 => 1,
            1 | 2 => 16,
            3 => 12,
            4 => 15,
            5 => 18,
            _ => 11,
        };
        replace_world_event(&mut events, index, &payload);
        assert!(
            validate_verified_world_evidence(&events, &fixture.expected, &fixture.receipt).is_err(),
            "World event substitution {case}"
        );
    }
}
fn assert_parent_batch_rejections(fixture: &ParentWorldFixture) {
    use kinetra_platform::process::{WorldEvidenceAccumulator, WorldEvidenceRejection};
    for case in 0..6 {
        let mut store = WorldEvidenceAccumulator::new();
        let mut batch = world_batch(&fixture.events[..13]);
        match case {
            0 => batch.events.last_mut().expect("event").event_id = vec![0; 16],
            1 => batch.events[12].event_id = batch.events[0].event_id.clone(),
            2 => batch.first_sequence = 1,
            3 => {
                batch.events[12]
                    .recorded_at
                    .as_mut()
                    .expect("time")
                    .clock_id = 999_u128.to_be_bytes().to_vec();
            }
            4 => batch = world_batch(&fixture.events[..14]),
            _ => {
                batch.gripper_receipt =
                    Some(kinetra_protocol::wire::VerifiedGripperReceipt::default());
            }
        }
        assert!(
            store
                .retain(
                    batch,
                    fixture.expected.proposal.execution_id(),
                    fixture.expected.clock
                )
                .is_err()
        );
        assert!(
            store.retained().is_empty(),
            "batch failure {case} must not retain/ACK a prefix"
        );
        assert_eq!(
            store.retain(
                world_batch(&fixture.events[..13]),
                fixture.expected.proposal.execution_id(),
                fixture.expected.clock
            ),
            Err(WorldEvidenceRejection::Poisoned)
        );
        assert_eq!(
            store.validate_verified(&fixture.expected, &fixture.receipt),
            Err(WorldEvidenceRejection::Poisoned)
        );
    }
    for foreign in 0..2 {
        let mut store = WorldEvidenceAccumulator::new();
        store
            .retain(
                world_batch(&fixture.events[..13]),
                fixture.expected.proposal.execution_id(),
                fixture.expected.clock,
            )
            .expect("first batch");
        let execution = if foreign == 0 {
            ExecutionId::from_u128(999)
        } else {
            fixture.expected.proposal.execution_id()
        };
        let clock = if foreign == 1 {
            ClockId::new(999).expect("foreign clock")
        } else {
            fixture.expected.clock
        };
        assert!(
            store
                .retain(world_batch(&fixture.events[13..26]), execution, clock)
                .is_err()
        );
        assert_eq!(
            store.retained(),
            &fixture.events[..13],
            "accepted prefix remains byte-identical"
        );
    }
}

#[test]
fn native_visual_parent_world_rejects_incomplete_foreign_or_substituted_evidence_atomically() {
    let Some(fixture) = parent_world_fixture() else {
        return;
    };
    assert_parent_expectation_rejections(&fixture);
    assert_parent_event_rejections(&fixture);
    assert_parent_batch_rejections(&fixture);
    assert_parent_retention_horizon(&fixture);
    eprintln!(
        "native_visual_parent_world_rejections=true every_incomplete_prefix=true independent_scope=true original_budget=true target=true calibration=true owner=true late_acceptance_record=true threshold=true permit=true ack=true atomic_batches=true poisoned_retry=true prefix_unchanged=true horizon=4096 overflow_rejected=true injected_control_time=true"
    );
}

fn assert_parent_retention_horizon(fixture: &ParentWorldFixture) {
    use kinetra_platform::process::{
        RetainedExecutionEvent, WorldEvidenceAccumulator, WorldEvidenceRejection,
    };
    let mut store = WorldEvidenceAccumulator::default();
    for batch in fixture.events.chunks(13) {
        store
            .retain(
                world_batch(batch),
                fixture.expected.proposal.execution_id(),
                fixture.expected.clock,
            )
            .expect("original complete physical stream");
    }
    let last = fixture.events.last().expect("native completion").event;
    let observation = fixture.receipt.observation();
    // Synthetic tail records test only the store horizon. They are never actual
    // additional device actions and must not pass complete outcome validation.
    for index in fixture.events.len()..4096 {
        let event = kinetra_core::ExecutionEvent::new(
            kinetra_core::EventId::from_u128(0x40000 + index as u128),
            last.episode_id(),
            last.execution_id(),
            kinetra_core::EventSequence::new(index as u64),
            last.recorded_at(),
            ExecutionEventPayload::Observed {
                observation: *observation,
            },
        )
        .expect("synthetic bounded counterexample");
        let entry = RetainedExecutionEvent { event };
        assert_eq!(
            store
                .retain(
                    world_batch(&[entry]),
                    fixture.expected.proposal.execution_id(),
                    fixture.expected.clock
                )
                .expect("exact horizon"),
            index as u64
        );
    }
    assert_eq!(store.retained().len(), 4096);
    assert!(
        store
            .validate_verified(&fixture.expected, &fixture.receipt)
            .is_err(),
        "appended synthetic metadata cannot claim success"
    );
    let event = kinetra_core::ExecutionEvent::new(
        kinetra_core::EventId::from_u128(0x50000),
        last.episode_id(),
        last.execution_id(),
        kinetra_core::EventSequence::new(4096),
        last.recorded_at(),
        ExecutionEventPayload::Observed {
            observation: *observation,
        },
    )
    .expect("overflow counterexample");
    assert_eq!(
        store.retain(
            world_batch(&[RetainedExecutionEvent { event }]),
            fixture.expected.proposal.execution_id(),
            fixture.expected.clock
        ),
        Err(WorldEvidenceRejection::Stream)
    );
    assert_eq!(
        store.retained().len(),
        4096,
        "overflow is atomic and never ACKed"
    );
    assert_eq!(
        store.validate_verified(&fixture.expected, &fixture.receipt),
        Err(WorldEvidenceRejection::Poisoned)
    );
}

#[test]
fn native_visual_world_socket_selector_executes_original_intent_stops_and_replays() {
    let Some(fixture) = parent_world_fixture_mode(true) else {
        return;
    };
    kinetra_platform::process::validate_verified_world_evidence(
        &fixture.events,
        &fixture.expected,
        &fixture.receipt,
    )
    .expect("actual socket selector and original World witnesses");
    assert_eq!(
        fixture.expected.proposal.intent().selection(),
        fixture.expected.publication.selection()
    );
    assert!(fixture.receipt.observation().velocity().is_stationary());
    eprintln!(
        "native_visual_world_ingress=true actual_socket_frame=true entity_only=true original_received_clock=true trusted_local_scope=true actual_stop=true parent_evidence=true three_stream_replay=true injected_control_time=true"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "native stop matrix retains independent scope, original signal times and actual terminal archive in one transaction"
)]
fn native_visual_session_controls_stop_real_owner_and_replay_original_three_streams() {
    use crate::vision_motion::{WorldControlSignal as Signal, WorldSessionScope};
    use kinetra_platform::process::{
        WorldSessionStopCause as Cause, validate_terminal_world_session_evidence as validate,
    };
    let Some(success) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let stop_poll = success
        .events
        .iter()
        .filter(|event| {
            matches!(
                event.event.payload(),
                ExecutionEventPayload::WorldCommandPrepared { .. }
            )
        })
        .count()
        * 2;
    assert!(stop_poll > 2 && stop_poll <= 800);
    for case in 0..10 {
        let Some((native, mut owner, directory)) = local_execution_fixture() else {
            return;
        };
        let at = crate::app::control_timestamp(native.origin, native.clock);
        let mut context = local_context(at);
        context.principal = PrincipalId::from_u128(0xfd70);
        context.session = kinetra_core::SessionId::from_u128(0xfd71);
        let until = owner
            .selected(at)
            .expect("original source")
            .record()
            .valid_until();
        let authority = kinetra_core::AuthorityEvaluation::new(
            kinetra_core::AuthorityId::from_u128(0xfd72),
            context.principal,
            kinetra_core::CapabilityId::from_u128(0xfd50),
            DeviceId::from_u128(0xfd01),
            at,
            until,
        )
        .expect("independent startup grant");
        let scope = WorldSessionScope::new(
            authority,
            kinetra_runtime::SessionLease::new(
                context.session,
                at,
                at.checked_add(Duration::from_millis(if case >= 6 { 4_000 } else { 150 }))
                    .expect("lease end"),
            )
            .expect("finite lease"),
        )
        .expect("scope");
        let request = owner
            .propose_request(
                kinetra_protocol::WorldMoveToInvocationRequest::new(
                    native.profile.visual.entity,
                    4_000_000_000,
                )
                .expect("request"),
                context,
            )
            .expect("World proposal");
        let source = kinetra_protocol::WorldSourceArchive::<3>::read_from(
            &mut File::open(directory.join("world-source.pb")).expect("original World prefix"),
        )
        .expect("decoded source");
        let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
            &mut File::open(directory.join("calibration-source.pb"))
                .expect("original calibration prefix"),
            native.profile.owner,
        )
        .expect("decoded acceptance");
        let prepared = kinetra_platform::process::WorldPreparedEvidence::new(
            native.profile,
            native.clock,
            &source,
            &calibration,
        )
        .expect("independent source before motion");
        let expected = kinetra_platform::process::WorldSessionEvidenceExpectation {
            world: prepared
                .bind(
                    request.proposal(),
                    DeviceId::from_u128(0xfd01),
                    crate::motion::BODY,
                    kinetra_core::PermitUseLimit::new(402).expect("original horizon"),
                )
                .expect("original proposal binding"),
            authority,
            heartbeat_at: at,
            lease_until: at
                .checked_add(Duration::from_millis(if case >= 6 { 4_000 } else { 150 }))
                .expect("independent initial lease"),
            heartbeat_window: Duration::from_millis(if case == 3 { 200 } else { 150 }),
        };
        let tick = std::cell::Cell::new(at.as_nanos());
        let mut sent = false;
        let mut boundary_polls = 0;
        let mut renewed = false;
        let result = if case >= 6 {
            use kinetra_platform::process::{LaneCapacity, bounded_lane};
            let (mut critical, critical_rx) =
                bounded_lane(LaneCapacity::new(1).expect("one original cancellation"));
            let (_heartbeat_producer, heartbeat_rx) =
                bounded_lane(LaneCapacity::new(1).expect("one lease slot"));
            let inbox = crate::vision_motion::WorldControlInbox::new(
                critical_rx,
                heartbeat_rx,
                scope,
                expected.heartbeat_window,
            )
            .expect("original independent ingress policy");
            let mut clock_polls = 0;
            owner.run_ingress_controlled(
                &request,
                inbox,
                || {
                    clock_polls += 1;
                    // Admission reads once before the injected owner transition.
                    if clock_polls == stop_poll + 1 + if case >= 8 { case - 8 } else { case - 6 } {
                        if case >= 8 {
                            tick.set(expected.lease_until.as_nanos());
                        } else {
                            tick.set(tick.get() + 1);
                            assert!(
                                critical
                                    .push(crate::transport::CriticalCommand::Cancel {
                                        invocation_id: context.invocation,
                                    })
                                    .is_ok(),
                                "bounded trusted original cancellation"
                            );
                        }
                    }
                    Timestamp::from_nanos(at.domain(), tick.get())
                },
                || tick.set(tick.get() + 10_000_000),
            )
        } else {
            owner.run_controlled(
                &request,
                scope,
                || Timestamp::from_nanos(at.domain(), tick.get()),
                || tick.set(tick.get() + 10_000_000),
                |now| {
                    let elapsed = now.as_nanos() - at.as_nanos();
                    if case == 5 && elapsed >= 100_000_000 {
                        boundary_polls += 1;
                        // First poll dispatches; cancellation at the next poll precedes observation.
                        if boundary_polls == 2 {
                            sent = true;
                            return Signal::Cancel {
                                invocation: context.invocation,
                            };
                        }
                    }
                    if case == 3 && !renewed && elapsed >= 100_000_000 {
                        renewed = true;
                        return Signal::Heartbeat {
                            session: context.session,
                            received_at: now,
                            valid_until: at
                                .checked_add(Duration::from_millis(300))
                                .expect("original receipt-based lease"),
                        };
                    }
                    if case != 5
                        && !sent
                        && elapsed >= if case == 3 { 250_000_000 } else { 100_000_000 }
                    {
                        sent = true;
                        return match case {
                            0 | 3 => Signal::Cancel {
                                invocation: context.invocation,
                            },
                            4 => Signal::Shutdown {
                                session: context.session,
                            },
                            1 => Signal::SessionEnded {
                                session: context.session,
                            },
                            _ => Signal::Continue,
                        };
                    }
                    Signal::Continue
                },
            )
        };
        assert!(result.is_err(), "stopping is not success");
        owner
            .persist_execution(&directory)
            .expect("stopped terminal three-stream replay");
        let archive = execution_archive(&directory, native.profile.owner);
        let events = archive.world().execution().events();
        assert!(events.iter().any(|e| matches!(
            e.payload(),
            ExecutionEventPayload::WorldCommandPrepared {
                action: MotionAction::ApplyVelocity { .. },
                ..
            }
        )));
        let receipt = events
            .iter()
            .find_map(|e| {
                if let ExecutionEventPayload::Terminal { receipt } = e.payload() {
                    Some(receipt)
                } else {
                    None
                }
            })
            .expect("actual terminal receipt");
        let cause = match case {
            2 | 8 | 9 => Cause::WatchdogExpired,
            1 => Cause::Cancellation(kinetra_core::CancellationReason::SessionEnded),
            4 => Cause::Cancellation(kinetra_core::CancellationReason::Shutdown),
            _ => Cause::Cancellation(kinetra_core::CancellationReason::CallerRequested),
        };
        let retained: Vec<_> = events
            .iter()
            .map(|e| kinetra_platform::process::RetainedExecutionEvent { event: *e })
            .collect();
        if case == 5 {
            let cause_index = retained.len() - 10;
            assert_eq!(
                retained[cause_index - 1].event.kind(),
                kinetra_core::ExecutionEventKind::Acknowledged
            );
            assert_eq!(
                retained[cause_index - 8].event.kind(),
                kinetra_core::ExecutionEventKind::WorldMotionChecked
            );
            for mutation in 0..3 {
                let mut changed = retained.clone();
                let index = if mutation == 2 {
                    cause_index - 1
                } else {
                    cause_index - 3
                };
                let payload = if mutation == 2 {
                    retained[cause_index - 4].event.payload()
                } else if let ExecutionEventPayload::WorldCommandPrepared {
                    intent_id,
                    action_id,
                    target,
                    action,
                    prepared_at,
                } = retained[index].event.payload()
                {
                    ExecutionEventPayload::WorldCommandPrepared {
                        intent_id,
                        action_id,
                        prepared_at,
                        target: if mutation == 0 {
                            PlanarPose::new(target.frame(), 1.0, 1.0, 0.0)
                                .expect("foreign partial target")
                        } else {
                            target
                        },
                        action: if mutation == 1 {
                            MotionAction::Stop
                        } else {
                            action
                        },
                    }
                } else {
                    panic!("partial original command");
                };
                replace_world_event(&mut changed, index, &payload);
                assert!(
                    validate(&changed, &expected, cause, receipt).is_err(),
                    "partial command substitution {mutation}"
                );
            }
        }
        if matches!(case, 6 | 7) {
            let cause_index = retained.len() - if case == 6 { 4 } else { 3 };
            assert!(matches!(
                retained[cause_index].event.payload(),
                ExecutionEventPayload::CancellationRequested {
                    disposition: kinetra_core::CancellationDisposition::AdoptedStop { .. },
                    ..
                }
            ));
            assert_eq!(
                retained[cause_index - 1].event.kind(),
                if case == 6 {
                    kinetra_core::ExecutionEventKind::Acknowledged
                } else {
                    kinetra_core::ExecutionEventKind::Observed
                }
            );
            assert!(!retained.iter().any(
                |event| event.event.kind() == kinetra_core::ExecutionEventKind::FallbackStarted
            ));
            let commands = retained
                .iter()
                .filter(|event| {
                    event.event.kind() == kinetra_core::ExecutionEventKind::WorldCommandPrepared
                })
                .count();
            assert_eq!(commands, stop_poll / 2);
            assert_eq!(
                retained
                    .iter()
                    .filter(
                        |event| event.event.kind() == kinetra_core::ExecutionEventKind::PermitUsed
                    )
                    .count(),
                commands
            );
            for mutation in 0..if case == 6 { 4 } else { 3 } {
                let mut changed = retained.clone();
                let index = if mutation == 1 {
                    retained.len() - 2
                } else if mutation >= 2 {
                    if case == 6 {
                        cause_index + 1
                    } else {
                        cause_index - 1
                    }
                } else {
                    cause_index
                };
                let payload = match retained[index].event.payload() {
                    ExecutionEventPayload::CancellationRequested {
                        reason,
                        requested_at,
                        ..
                    } => ExecutionEventPayload::CancellationRequested {
                        reason,
                        requested_at,
                        disposition: kinetra_core::CancellationDisposition::AdoptedStop {
                            action_id: kinetra_core::ActionId::from_u128(999),
                        },
                    },
                    ExecutionEventPayload::FallbackVerified {
                        conclusion,
                        verified_at,
                        ..
                    } => ExecutionEventPayload::FallbackVerified {
                        conclusion,
                        verified_at,
                        action_id: kinetra_core::ActionId::from_u128(999),
                    },
                    ExecutionEventPayload::Observed { observation } => {
                        let velocity = retained
                            .iter()
                            .find_map(|event| {
                                if let ExecutionEventPayload::WorldCommandPrepared {
                                    action: MotionAction::ApplyVelocity { velocity },
                                    ..
                                } = event.event.payload()
                                {
                                    Some(velocity)
                                } else {
                                    None
                                }
                            })
                            .expect("original moving command");
                        ExecutionEventPayload::Observed {
                            observation: kinetra_core::MotionObservation::new(
                                observation.device_id(),
                                if mutation == 3 {
                                    Timestamp::from_nanos(
                                        observation.observed_at().domain(),
                                        observation.observed_at().as_nanos() - 1,
                                    )
                                } else {
                                    observation.observed_at()
                                },
                                observation.pose(),
                                if mutation == 3 {
                                    observation.velocity()
                                } else {
                                    velocity
                                },
                            ),
                        }
                    }
                    _ => panic!("known adopted witness"),
                };
                replace_world_event(&mut changed, index, &payload);
                assert!(
                    validate(&changed, &expected, cause, receipt).is_err(),
                    "adopted identity/feedback substitution {mutation}"
                );
            }
        }
        if case >= 8 {
            let index = retained.len() - 10;
            assert_eq!(
                retained[index - 1].event.kind(),
                if case == 8 {
                    kinetra_core::ExecutionEventKind::Acknowledged
                } else {
                    kinetra_core::ExecutionEventKind::Observed
                }
            );
            assert_eq!(
                retained[index].event.kind(),
                kinetra_core::ExecutionEventKind::WatchdogExpired
            );
            assert!(!retained.iter().any(|event| event.event.kind()
                == kinetra_core::ExecutionEventKind::CancellationRequested));
            let commands = retained
                .iter()
                .filter(|event| {
                    event.event.kind() == kinetra_core::ExecutionEventKind::WorldCommandPrepared
                })
                .count();
            assert_eq!(
                commands,
                stop_poll / 2 + 1,
                "original ordinary Stop plus truthful reserved watchdog Stop"
            );
            assert_eq!(
                retained
                    .iter()
                    .filter(
                        |event| event.event.kind() == kinetra_core::ExecutionEventKind::PermitUsed
                    )
                    .count(),
                commands
            );
            assert_eq!(
                retained
                    .iter()
                    .filter(|event| matches!(
                        event.event.payload(),
                        ExecutionEventPayload::WorldCommandPrepared {
                            action: MotionAction::Stop,
                            ..
                        }
                    ))
                    .count(),
                2
            );
            let original_stop = index - if case == 8 { 3 } else { 4 };
            let ExecutionEventPayload::WorldCommandPrepared {
                intent_id,
                action_id,
                target,
                action,
                prepared_at,
            } = retained[original_stop].event.payload()
            else {
                panic!("original ordinary Stop");
            };
            let mut changed = retained.clone();
            replace_world_event(
                &mut changed,
                original_stop,
                &ExecutionEventPayload::WorldCommandPrepared {
                    intent_id,
                    action_id,
                    target: PlanarPose::new(
                        target.frame(),
                        target.x_meters() + 1.0,
                        target.y_meters(),
                        target.heading_radians(),
                    )
                    .expect("foreign ordinary target"),
                    action,
                    prepared_at,
                },
            );
            assert!(
                validate(&changed, &expected, cause, receipt).is_err(),
                "ordinary Stop still bound to original target"
            );
            if case == 9 {
                let ExecutionEventPayload::Observed { observation } =
                    retained[index - 1].event.payload()
                else {
                    panic!("original ordinary feedback");
                };
                let moving = retained
                    .iter()
                    .find_map(|event| {
                        if let ExecutionEventPayload::WorldCommandPrepared {
                            action: MotionAction::ApplyVelocity { velocity },
                            ..
                        } = event.event.payload()
                        {
                            Some(velocity)
                        } else {
                            None
                        }
                    })
                    .expect("prior physical motion");
                let mut changed = retained.clone();
                replace_world_event(
                    &mut changed,
                    index - 1,
                    &ExecutionEventPayload::Observed {
                        observation: kinetra_core::MotionObservation::new(
                            observation.device_id(),
                            observation.observed_at(),
                            observation.pose(),
                            moving,
                        ),
                    },
                );
                assert!(
                    validate(&changed, &expected, cause, receipt).is_err(),
                    "original ordinary Stop must also have stationary feedback"
                );
            }
        }
        validate(&retained, &expected, cause, receipt)
            .expect("all original World and reserved Stop witnesses");
        if case >= 6 {
            assert_eq!(
                owner
                    .terminal_delivery_receipt()
                    .expect("actual stopped-only sender eligibility"),
                receipt
            );
            let original_failure = result
                .as_ref()
                .expect_err("actual stopped task")
                .to_string();
            let (eligible, outcome) = super::endpoint::terminal_delivery_outcome(
                result,
                super::endpoint::EvidenceDelivery::Acknowledged,
                || owner.terminal_delivery_receipt(),
            );
            assert!(eligible, "complete original session proof allows delivery");
            assert_eq!(
                outcome
                    .expect_err("delivery eligibility is not task success")
                    .to_string(),
                original_failure
            );
            if case == 6 {
                eprintln!(
                    "native_visual_terminal_proof_acceptance=true original_session_proof=true actual_owner_stop=true original_execution_error=true delivery_eligible=true task_success=false injected_control_time=true"
                );
            }
        }
        terminal_receiver_socket(&retained, &expected, cause, receipt, case == 0);
        outcome_terminal_policy_matrix(&retained, &expected, cause, receipt);
        let mut store = kinetra_platform::process::WorldEvidenceAccumulator::new();
        let chunks: Vec<_> = retained.chunks(13).collect();
        for (index, chunk) in chunks.iter().enumerate() {
            let mut batch = world_batch(chunk);
            if index + 1 == chunks.len() {
                batch.non_success_receipt =
                    Some(kinetra_protocol::encode_terminal_receipt(receipt));
            }
            let result = store
                .retain_terminal_session_batch(batch, &expected, cause)
                .expect("atomic full terminal profile before ACK token");
            assert_eq!(
                result.contiguous_sequence,
                chunk.last().expect("batch").event.sequence().get()
            );
            assert_eq!(result.receipt.is_some(), index + 1 == chunks.len());
        }
        assert_eq!(store.retained(), retained);
        assert!(
            store
                .retain_terminal_session_batch(world_batch(&retained[..1]), &expected, cause)
                .is_err()
        );
        for mutation in 0..4 {
            let mut store = kinetra_platform::process::WorldEvidenceAccumulator::new();
            for chunk in &chunks[..chunks.len() - 1] {
                store
                    .retain_terminal_session_batch(world_batch(chunk), &expected, cause)
                    .expect("retained original prefix");
            }
            let before = store.retained().to_vec();
            let mut final_batch = world_batch(chunks.last().expect("final chunk"));
            final_batch.non_success_receipt =
                Some(kinetra_protocol::encode_terminal_receipt(receipt));
            match mutation {
                0 => final_batch.non_success_receipt = None,
                1 => {
                    final_batch
                        .non_success_receipt
                        .as_mut()
                        .expect("receipt")
                        .execution_id = 999_u128.to_be_bytes().to_vec();
                }
                2 => {
                    final_batch.terminal_receipt =
                        Some(kinetra_protocol::wire::VerifiedMotionReceipt::default());
                }
                _ => final_batch.first_sequence += 1,
            }
            assert!(
                store
                    .retain_terminal_session_batch(final_batch, &expected, cause)
                    .is_err()
            );
            assert_eq!(store.retained(), before);
            assert!(matches!(
                store.retain_terminal_session_batch(
                    world_batch(chunks.last().expect("retry")),
                    &expected,
                    cause
                ),
                Err(kinetra_platform::process::WorldEvidenceRejection::Poisoned)
            ));
        }
        for end in 0..retained.len() {
            assert!(
                validate(&retained[..end], &expected, cause, receipt).is_err(),
                "incomplete {end}"
            );
        }
        assert!(
            validate(
                &retained,
                &expected,
                Cause::Cancellation(if case == 4 {
                    kinetra_core::CancellationReason::CallerRequested
                } else {
                    kinetra_core::CancellationReason::Shutdown
                }),
                receipt
            )
            .is_err()
        );
        let moving = retained
            .iter()
            .find_map(|e| match e.event.payload() {
                ExecutionEventPayload::WorldCommandPrepared {
                    action: MotionAction::ApplyVelocity { velocity },
                    ..
                } => Some(velocity),
                _ => None,
            })
            .expect("actual prior motion");
        if !(6..8).contains(&case) {
            for mutation in 0..4 {
                let mut changed = retained.clone();
                let index = match mutation {
                    0 | 1 => retained.len() - 6,
                    2 => retained.len() - 3,
                    _ => retained.len() - 2,
                };
                let payload = match changed[index].event.payload() {
                    ExecutionEventPayload::WorldCommandPrepared {
                        intent_id,
                        action_id,
                        target,
                        prepared_at,
                        ..
                    } => ExecutionEventPayload::WorldCommandPrepared {
                        intent_id,
                        action_id,
                        target: if mutation == 1 {
                            PlanarPose::new(target.frame(), 1.0, 1.0, 0.0).expect("foreign target")
                        } else {
                            target
                        },
                        action: if mutation == 0 {
                            MotionAction::ApplyVelocity { velocity: moving }
                        } else {
                            MotionAction::Stop
                        },
                        prepared_at,
                    },
                    ExecutionEventPayload::Observed { observation } => {
                        ExecutionEventPayload::Observed {
                            observation: kinetra_core::MotionObservation::new(
                                observation.device_id(),
                                observation.observed_at(),
                                observation.pose(),
                                moving,
                            ),
                        }
                    }
                    ExecutionEventPayload::FallbackVerified {
                        conclusion,
                        verified_at,
                        ..
                    } => ExecutionEventPayload::FallbackVerified {
                        action_id: kinetra_core::ActionId::from_u128(999),
                        conclusion,
                        verified_at,
                    },
                    _ => panic!("known stopped tail index"),
                };
                replace_world_event(&mut changed, index, &payload);
                assert!(
                    validate(&changed, &expected, cause, receipt).is_err(),
                    "substituted Stop witness {mutation}"
                );
            }
        }
        for mutation in 0..4 {
            let mut changed = expected;
            match mutation {
                0 => {
                    changed.lease_until = changed
                        .lease_until
                        .checked_add(Duration::from_nanos(1))
                        .expect("altered original lease");
                }
                1 => changed.world.device = DeviceId::from_u128(999),
                2 => changed.world.body_frame = kinetra_core::FrameId::from_u128(999),
                _ => {
                    changed.world.permit_use_limit =
                        kinetra_core::PermitUseLimit::new(401).expect("changed original horizon");
                }
            }
            assert!(validate(&retained, &changed, cause, receipt).is_err());
        }
        let reason = if matches!(case, 0 | 3 | 5 | 6 | 7) {
            kinetra_core::CancellationReason::CallerRequested
        } else if case == 4 {
            kinetra_core::CancellationReason::Shutdown
        } else {
            kinetra_core::CancellationReason::SessionEnded
        };
        assert!(
            matches!(receipt.termination(),kinetra_core::ExecutionTermination::Cancelled{reason:actual,..} if actual==reason)
        );
        assert!(
            events
                .iter()
                .rev()
                .find_map(
                    |e| if let ExecutionEventPayload::Observed { observation } = e.payload() {
                        Some(observation)
                    } else {
                        None
                    }
                )
                .expect("actual feedback")
                .velocity()
                .is_stationary()
        );
        assert!(!events.iter().any(|e| matches!(
            e.payload(),
            ExecutionEventPayload::VerificationCompleted {
                conclusion: kinetra_core::VerificationConclusion::Verified,
                ..
            }
        )));
        if matches!(case, 2 | 8 | 9) {
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(
                        e.payload(),
                        ExecutionEventPayload::WatchdogExpired { .. }
                    ))
                    .count(),
                1
            );
        }
        if case == 3 {
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(
                        e.payload(),
                        ExecutionEventPayload::WatchdogHeartbeat { .. }
                    ))
                    .count(),
                1
            );
        }
    }
    eprintln!(
        "native_visual_watchdog_ordinary_stop=true bounded_ingress=true original_exclusive_lease=true before_observation=true after_observation=true original_ordinary_stop=true independent_reserved_stop=true two_truthful_stops=true exact_permits=true stationary_feedback=true original_target_rejected=true original_moving_feedback_rejected=true sender_eligible=true original_receipt=true original_socket_ack=true four_policies=true three_stream_replay=true injected_control_time=true"
    );
    eprintln!(
        "native_visual_terminal_adopted=true bounded_ingress=true sender_eligible=true stale_before_cause_rejected=true original_stop=true before_observation=true after_observation=true no_second_dispatch=true no_second_permit=true original_world_checks=true exact_action=true stationary_feedback=true original_receipt=true three_stream_replay=true atomic_final=true substituted_identity_rejected=true moving_feedback_rejected=true injected_control_time=true"
    );
    eprintln!(
        "native_visual_terminal_partial=true original_dispatch=true original_ack=true before_observation=true actual_reserved_stop=true stationary_feedback=true three_stream_replay=true no_synthetic_feedback=true command_substitution_rejected=true exact_receipt=true atomic_final=true injected_control_time=true"
    );
    eprintln!(
        "native_visual_terminal_policy=true original_owner_events=true independent_four_policies=true watchdog_all=true caller_only_authorized=true shutdown_only_authorized=true session_end_disallowed=true final_atomic=true missing_receipt=true mixed_outcome=true foreign_receipt=true poisoned_retry=true sealed=true injected_control_time=true"
    );
    eprintln!(
        "native_visual_terminal_profile=true independent_scope=true original_events=true all_incomplete_prefixes=true exact_cause=true original_lease=true permit=true actual_stationary=true caller_cancel=true session_end=true shutdown=true watchdog=true renewal=true controlled_stop=true atomic_final=true missing_receipt=true foreign_receipt=true mixed_outcome=true gap=true poisoned_retry=true sealed=true substituted_stop=true moving_feedback_rejected=true adopted_stop=true transport=not_evaluated"
    );
    eprintln!(
        "native_visual_session_stop=true independent_scope=true caller_cancel=true session_end=true exclusive_watchdog=true heartbeat_then_cancel=true moving_prefix=true actual_stationary=true terminal_only=true three_stream_replay=true injected_control_time=true"
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "actual socket ACK suppression matrix preserves original native owner evidence"
)]
fn terminal_receiver_socket(
    events: &[kinetra_platform::process::RetainedExecutionEvent],
    expected: &kinetra_platform::process::WorldSessionEvidenceExpectation,
    cause: kinetra_platform::process::WorldSessionStopCause,
    receipt: kinetra_core::ExecutionTerminalReceipt,
    rejection_matrix: bool,
) {
    use kinetra_platform::process::{
        WorldSessionReceiverRejection as E, WorldSessionStopCause as Cause,
        WorldSessionTerminalEvidenceReceiver as Receiver,
    };
    use kinetra_protocol::{FrameReader, FrameWriter, MessageKind, wire};
    let runtime = expected.world.trust.runtime;
    let generation = expected.world.trust.generation;
    let correlation = kinetra_core::CorrelationId::new(7).expect("independent call");
    for mutation in 0..if rejection_matrix { 7 } else { 1 } {
        let (mut parent, mut worker) =
            std::os::unix::net::UnixStream::pair().expect("private socket");
        for peer in [&parent, &worker] {
            peer.set_read_timeout(Some(Duration::from_secs(5)))
                .expect("bounded evidence wait");
            peer.set_write_timeout(Some(Duration::from_secs(2)))
                .expect("bounded write");
        }
        let mut original = events.to_vec();
        if mutation == 5 {
            let index = original.len() - 3;
            let moving = original
                .iter()
                .find_map(|e| match e.event.payload() {
                    ExecutionEventPayload::Observed { observation }
                        if !observation.velocity().is_stationary() =>
                    {
                        Some(observation.velocity())
                    }
                    _ => None,
                })
                .expect("actual earlier movement");
            let ExecutionEventPayload::Observed { observation } = original[index].event.payload()
            else {
                panic!("known Stop feedback")
            };
            replace_world_event(
                &mut original,
                index,
                &ExecutionEventPayload::Observed {
                    observation: kinetra_core::MotionObservation::new(
                        observation.device_id(),
                        observation.observed_at(),
                        observation.pose(),
                        moving,
                    ),
                },
            );
        }
        let sender = thread::spawn(move || {
            let mut writer = FrameWriter::new(runtime, generation);
            let mut reader = FrameReader::new(runtime, generation);
            let mut acknowledged = 0;
            for (index, chunk) in original.chunks(13).enumerate() {
                let final_batch = (index + 1) * 13 >= original.len();
                let mut batch = world_batch(chunk);
                if final_batch {
                    batch.non_success_receipt =
                        Some(kinetra_protocol::encode_terminal_receipt(receipt));
                    match mutation {
                        1 => batch.non_success_receipt = None,
                        2 => {
                            batch
                                .non_success_receipt
                                .as_mut()
                                .expect("receipt")
                                .execution_id = 999_u128.to_be_bytes().to_vec();
                        }
                        3 => batch.terminal_receipt = Some(wire::VerifiedMotionReceipt::default()),
                        4 => batch.first_sequence += 1,
                        _ => {}
                    }
                }
                writer
                    .write(
                        &mut worker,
                        MessageKind::ExecutionEventBatch,
                        correlation,
                        &batch,
                    )
                    .expect("original finite batch");
                let ack = reader.read::<wire::EvidenceAck>(&mut worker, MessageKind::EvidenceAck);
                if final_batch && mutation != 0 {
                    assert!(ack.is_err(), "rejected final batch received no ACK");
                    let mut byte = [0];
                    assert_eq!(
                        std::io::Read::read(&mut worker, &mut byte)
                            .expect("peer closed after rejection"),
                        0
                    );
                    return acknowledged;
                }
                let ack = ack.expect("post-validation retention credit");
                assert_eq!(ack.header.correlation_id(), correlation);
                assert_eq!(
                    ack.body.episode_id,
                    chunk[0].event.episode_id().as_u128().to_be_bytes()
                );
                assert_eq!(
                    ack.body.contiguous_sequence,
                    chunk.last().expect("batch").event.sequence().get()
                );
                acknowledged += chunk.len();
            }
            acknowledged
        });
        let configured_cause = if mutation == 6 {
            Cause::Cancellation(kinetra_core::CancellationReason::Shutdown)
        } else {
            cause
        };
        let mut receiver = Receiver::new(*expected, correlation, configured_cause)
            .expect("frozen independent scope/cause");
        let mut reader = FrameReader::new(runtime, generation);
        let mut writer = FrameWriter::new(runtime, generation);
        loop {
            let frame = reader
                .read::<wire::ExecutionEventBatch>(&mut parent, MessageKind::ExecutionEventBatch)
                .expect("framing before reception");
            let prefix = receiver.retained().to_vec();
            let result = receiver.retain_frame(frame);
            if mutation != 0 && prefix.len() + 13 >= events.len() {
                assert!(
                    matches!(result, Err(E::Evidence(_))),
                    "invalid terminal profile"
                );
                assert_eq!(receiver.retained(), prefix);
                assert!(matches!(
                    receiver.retain_frame(world_received_frame(
                        runtime,
                        generation,
                        correlation,
                        MessageKind::ExecutionEventBatch,
                        &world_batch(&events[..13])
                    )),
                    Err(E::Poisoned)
                ));
                drop(parent);
                assert_eq!(sender.join().expect("sender reaped"), prefix.len());
                break;
            }
            let accepted =
                result.expect("complete retained batch or fully validated final outcome");
            writer
                .write(
                    &mut parent,
                    MessageKind::EvidenceAck,
                    correlation,
                    &wire::EvidenceAck {
                        episode_id: accepted.episode_id.as_u128().to_be_bytes().to_vec(),
                        contiguous_sequence: accepted.contiguous_sequence.get(),
                    },
                )
                .expect("ACK after atomic validation only");
            if let Some(actual) = accepted.receipt {
                assert_eq!(actual, receipt);
                assert_eq!(receiver.retained(), events);
                assert_eq!(sender.join().expect("sender reaped"), events.len());
                assert!(matches!(
                    receiver.retain_frame(world_received_frame(
                        runtime,
                        generation,
                        correlation,
                        MessageKind::ExecutionEventBatch,
                        &world_batch(&events[..13])
                    )),
                    Err(E::Completed)
                ));
                assert_eq!(receiver.retained(), events);
                break;
            }
        }
    }
    if rejection_matrix {
        terminal_receiver_scope_rejections(events, expected, cause, correlation);
        eprintln!(
            "native_visual_terminal_receiver=true actual_socket=true original_owner_events=true independent_scope=true frozen_cause=true exact_ack=true caller_cancel=true session_end=true shutdown=true watchdog=true renewal=true missing_receipt=true foreign_receipt=true mixed_outcome=true gap=true moving_feedback=true wrong_cause=true no_final_ack=true original_prefix=true header_substitution=true reader_reset=true poisoned_retry=true sealed=true injected_control_time=true production_monitor=not_evaluated"
        );
    }
}

fn terminal_receiver_scope_rejections(
    events: &[kinetra_platform::process::RetainedExecutionEvent],
    expected: &kinetra_platform::process::WorldSessionEvidenceExpectation,
    cause: kinetra_platform::process::WorldSessionStopCause,
    correlation: kinetra_core::CorrelationId,
) {
    use kinetra_platform::process::{
        WorldSessionReceiverRejection as E, WorldSessionStopCause as Cause,
        WorldSessionTerminalEvidenceReceiver as Receiver,
    };
    use kinetra_protocol::MessageKind;
    let runtime = expected.world.trust.runtime;
    let generation = expected.world.trust.generation;
    for case in 0..5 {
        let mut receiver =
            Receiver::new(*expected, correlation, cause).expect("independent startup");
        receiver
            .retain_frame(world_received_frame(
                runtime,
                generation,
                correlation,
                MessageKind::ExecutionEventBatch,
                &world_batch(&events[..13]),
            ))
            .expect("original prefix");
        let prefix = receiver.retained().to_vec();
        let (mut r, mut g, mut c, mut k) = (
            runtime,
            generation,
            correlation,
            MessageKind::ExecutionEventBatch,
        );
        match case {
            0 => r = kinetra_core::RuntimeId::new(999).expect("foreign runtime"),
            1 => g = kinetra_core::RuntimeGenerationId::new(999).expect("foreign generation"),
            2 => c = kinetra_core::CorrelationId::new(999).expect("foreign call"),
            3 => k = MessageKind::EvidenceAck,
            _ => {}
        }
        let err = receiver
            .retain_frame(world_received_frame(
                r,
                g,
                c,
                k,
                &world_batch(&events[13..26]),
            ))
            .expect_err("fresh reader cannot substitute startup or reset evidence sequence");
        assert_eq!(
            err,
            if case == 4 {
                E::FrameOrder
            } else {
                E::FrameScope
            }
        );
        assert_eq!(receiver.retained(), prefix);
        assert!(matches!(
            receiver.retain_frame(world_received_frame(
                runtime,
                generation,
                correlation,
                MessageKind::ExecutionEventBatch,
                &world_batch(&events[..13])
            )),
            Err(E::Poisoned)
        ));
    }
    let mut changed = *expected;
    changed.heartbeat_window = Duration::from_millis(99);
    assert!(matches!(
        Receiver::new(changed, correlation, cause),
        Err(E::Configuration)
    ));
    assert!(matches!(
        Receiver::new(
            *expected,
            correlation,
            Cause::Cancellation(kinetra_core::CancellationReason::Superseded)
        ),
        Err(E::Configuration)
    ));
}

#[test]
fn native_visual_session_foreign_or_expired_scope_never_activates_authority() {
    use crate::vision_motion::{WorldControlSignal as Signal, WorldSessionScope};
    for case in 0..6 {
        let Some((native, mut owner, _directory)) = local_execution_fixture() else {
            return;
        };
        let at = crate::app::control_timestamp(native.origin, native.clock);
        let context = local_context(at);
        let request = owner
            .propose_request(
                kinetra_protocol::WorldMoveToInvocationRequest::new(
                    native.profile.visual.entity,
                    4_000_000_000,
                )
                .expect("request"),
                context,
            )
            .expect("proposal");
        let principal = if case == 0 {
            PrincipalId::from_u128(999)
        } else {
            context.principal
        };
        let session = if case == 1 {
            kinetra_core::SessionId::from_u128(999)
        } else {
            context.session
        };
        let start = if case == 4 {
            Timestamp::from_nanos(
                kinetra_core::ClockDomain::monotonic(999).expect("foreign clock"),
                0,
            )
        } else if case == 5 {
            at.checked_add(Duration::from_secs(1))
                .expect("future grant")
        } else {
            at
        };
        let end = start
            .checked_add(Duration::from_secs(if case == 3 { 3 } else { 10 }))
            .expect("grant end");
        let authority = kinetra_core::AuthorityEvaluation::new(
            kinetra_core::AuthorityId::from_u128(0xfd72),
            principal,
            kinetra_core::CapabilityId::from_u128(0xfd50),
            DeviceId::from_u128(0xfd01),
            start,
            end,
        )
        .expect("structural grant");
        let lease = kinetra_runtime::SessionLease::new(
            session,
            start,
            start
                .checked_add(Duration::from_millis(100))
                .expect("lease deadline"),
        )
        .expect("lease");
        let scope = WorldSessionScope::new(authority, lease).expect("independent structural scope");
        let decision_at = if case == 2 {
            at.checked_add(Duration::from_millis(100))
                .expect("exclusive expiry")
        } else {
            at
        };
        assert!(
            owner
                .run_controlled(&request, scope, || decision_at, || {}, |_| Signal::Continue)
                .is_err(),
            "scope case {case}"
        );
        assert!(
            owner.selected(decision_at).is_ok(),
            "no physical admission for case {case}"
        );
    }
    eprintln!(
        "native_visual_session_scope_rejections=true independent_principal=true independent_session=true expired_lease=true bounded_grant=true wrong_clock=true future_grant=true authority=false action=false"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Each rejected live signal retains its own native moving prefix and terminal replay"
)]
fn native_visual_session_invalid_live_signal_preserves_error_and_stops() {
    use crate::vision_motion::{WorldControlSignal as Signal, WorldSessionScope};
    for case in 0..5 {
        let Some((native, mut owner, directory)) = local_execution_fixture() else {
            return;
        };
        let at = crate::app::control_timestamp(native.origin, native.clock);
        let context = local_context(at);
        let until = owner.selected(at).expect("source").record().valid_until();
        let grant = kinetra_core::AuthorityEvaluation::new(
            kinetra_core::AuthorityId::from_u128(0xfd72),
            context.principal,
            kinetra_core::CapabilityId::from_u128(0xfd50),
            DeviceId::from_u128(0xfd01),
            at,
            until,
        )
        .expect("grant");
        let scope = WorldSessionScope::new(
            grant,
            kinetra_runtime::SessionLease::new(
                context.session,
                at,
                at.checked_add(Duration::from_millis(500))
                    .expect("lease expiry"),
            )
            .expect("lease"),
        )
        .expect("scope");
        let request = owner
            .propose_request(
                kinetra_protocol::WorldMoveToInvocationRequest::new(
                    native.profile.visual.entity,
                    4_000_000_000,
                )
                .expect("request"),
                context,
            )
            .expect("intent");
        let tick = std::cell::Cell::new(at.as_nanos());
        let mut sent = false;
        let result = owner.run_controlled(
            &request,
            scope,
            || Timestamp::from_nanos(at.domain(), tick.get()),
            || tick.set(tick.get() + 10_000_000),
            |now| {
                if sent || now.as_nanos() - at.as_nanos() < 100_000_000 {
                    return Signal::Continue;
                }
                sent = true;
                match case {
                    0 => Signal::Heartbeat {
                        session: kinetra_core::SessionId::from_u128(999),
                        received_at: now,
                        valid_until: until,
                    },
                    1 => Signal::Heartbeat {
                        session: context.session,
                        received_at: now
                            .checked_add(Duration::from_nanos(1))
                            .expect("future receipt"),
                        valid_until: until,
                    },
                    2 => Signal::Heartbeat {
                        session: context.session,
                        received_at: now,
                        valid_until: until
                            .checked_add(Duration::from_nanos(1))
                            .expect("outside grant"),
                    },
                    3 => Signal::Cancel {
                        invocation: kinetra_core::InvocationId::from_u128(999),
                    },
                    _ => Signal::SessionEnded {
                        session: kinetra_core::SessionId::from_u128(999),
                    },
                }
            },
        );
        assert!(result.is_err(), "original signal rejection remains failure");
        owner
            .persist_execution(&directory)
            .expect("actual recovery Stop and terminal replay");
        let archive = execution_archive(&directory, native.profile.owner);
        let events = archive.world().execution().events();
        assert!(events.iter().any(|e| matches!(
            e.payload(),
            ExecutionEventPayload::WorldCommandPrepared {
                action: MotionAction::ApplyVelocity { .. },
                ..
            }
        )));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e.payload(), ExecutionEventPayload::WatchdogHeartbeat { .. }))
        );
        assert!(
            events
                .iter()
                .rev()
                .find_map(
                    |e| if let ExecutionEventPayload::Observed { observation } = e.payload() {
                        Some(observation)
                    } else {
                        None
                    }
                )
                .expect("feedback")
                .velocity()
                .is_stationary()
        );
        assert!(events.iter().any(|e|matches!(e.payload(),ExecutionEventPayload::Terminal{receipt}
            if matches!(receipt.termination(),kinetra_core::ExecutionTermination::Cancelled{reason:kinetra_core::CancellationReason::Shutdown,..}))));
    }
    eprintln!(
        "native_visual_session_signal_rejections=true foreign_session=true future_receipt=true grant_extension=true foreign_cancel=true foreign_session_end=true moving_prefix=true original_error=true actual_stop=true terminal_replay=true heartbeat=false injected_control_time=true"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Real socket ingress, owner motion and retained terminal evidence form one seven-case native transaction"
)]
fn native_visual_live_ingress_controls_stop_owner_and_replay_original_history() {
    use crate::transport::{CriticalCommand, LeaseHeartbeat, ProtocolState};
    use crate::vision_motion::{WorldControlInbox, WorldSessionScope};
    use kinetra_core::{AuthorityEvaluation, AuthorityId, CancellationReason, CorrelationId};
    use kinetra_platform::process::{LaneCapacity, bounded_lane};
    use kinetra_protocol::{FrameReader, FrameWriter, MessageKind, encode_world_invocation, wire};
    use std::{net::Shutdown, os::unix::net::UnixStream};
    fn lane<T>(
        n: usize,
    ) -> (
        kinetra_platform::process::LaneProducer<T>,
        kinetra_platform::process::LaneConsumer<T>,
    ) {
        bounded_lane(LaneCapacity::new(n).expect("fixed test lane"))
    }
    for case in 0..7 {
        let Some((native, mut owner, directory)) = local_execution_fixture() else {
            return;
        };
        let now = || crate::app::control_timestamp(native.origin, native.clock);
        let scope_at = now();
        let until = owner
            .selected(scope_at)
            .expect("durable native source")
            .record()
            .valid_until();
        let context = local_context(scope_at);
        let initial_window = if case == 5 {
            Duration::from_millis(150)
        } else {
            Duration::from_secs(2)
        };
        let scope = WorldSessionScope::new(
            AuthorityEvaluation::new(
                AuthorityId::from_u128(0xfd72),
                context.principal,
                kinetra_core::CapabilityId::from_u128(0xfd50),
                DeviceId::from_u128(0xfd01),
                scope_at,
                until,
            )
            .expect("independent grant"),
            kinetra_runtime::SessionLease::new(
                context.session,
                scope_at,
                scope_at.checked_add(initial_window).expect("finite lease"),
            )
            .expect("lease"),
        )
        .expect("trusted startup scope");
        let (mut stream, mut peer) = UnixStream::pair().expect("actual socket");
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .expect("bounded ingress");
        peer.set_write_timeout(Some(Duration::from_secs(1)))
            .expect("bounded writer");
        let (mut critical_tx, critical_rx) = lane::<CriticalCommand>(2);
        let (mut lease_tx, lease_rx) = lane::<LeaseHeartbeat>(2);
        let (mut discovery_tx, mut discovery_rx) = lane(1);
        let (mut world_tx, mut world_rx) = lane(1);
        let (mut credit_tx, _credit_rx) = lane(2);
        let (mut state_tx, mut state_rx) = lane(1);
        let mut reader = FrameReader::new(native.profile.runtime, native.profile.generation);
        let runtime = native.profile.runtime;
        let generation = native.profile.generation;
        let clock = native.clock;
        let origin = native.origin;
        let ingress = thread::spawn(move || {
            crate::transport::ingress_world_loop(
                &mut stream,
                &mut reader,
                &mut critical_tx,
                &mut lease_tx,
                &mut discovery_tx,
                &mut world_tx,
                &mut credit_tx,
                &mut state_rx,
                context.session,
                clock,
                origin,
            )
        });
        let correlation = CorrelationId::new(3).expect("call identity");
        let mut writer = FrameWriter::new(runtime, generation);
        writer
            .write(
                &mut peer,
                MessageKind::DiscoveryRequest,
                correlation,
                &wire::DiscoveryRequest {},
            )
            .expect("discovery frame");
        let selector = kinetra_protocol::WorldMoveToInvocationRequest::new(
            native.profile.visual.entity,
            4_000_000_000,
        )
        .expect("entity only");
        writer
            .write(
                &mut peer,
                MessageKind::WorldMoveToSkillInvocation,
                correlation,
                &encode_world_invocation(selector),
            )
            .expect("selector frame");
        let wait_until = Instant::now() + Duration::from_secs(1);
        let received = loop {
            if let Some(value) = world_rx.pop() {
                break value;
            }
            assert!(
                Instant::now() < wait_until,
                "actual ingress selector delivery"
            );
            thread::sleep(Duration::from_millis(1));
        };
        assert!(discovery_rx.pop().is_some());
        assert_eq!(received.correlation, correlation);
        assert_eq!(received.invocation, selector);
        let mut context = context;
        context.at = received.received_at;
        let proposal = owner
            .propose_request(received.invocation, context)
            .expect("original received proposal");
        // Test composition establishes the accepted protocol scope. This does
        // not claim an endpoint handshake or an egress acceptance proof.
        assert!(
            state_tx
                .push(ProtocolState::Accepted {
                    correlation,
                    invocation_id: context.invocation,
                })
                .is_ok(),
            "accepted routing scope"
        );
        let parent = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            match case {
                0 | 3 => {
                    if case == 3 {
                        writer
                            .write(
                                &mut peer,
                                MessageKind::SessionHeartbeat,
                                correlation,
                                &wire::SessionHeartbeat {
                                    session_id: context.session.as_u128().to_be_bytes().to_vec(),
                                },
                            )
                            .expect("live heartbeat frame");
                        thread::sleep(Duration::from_millis(300));
                    }
                    writer
                        .write(
                            &mut peer,
                            MessageKind::CancellationRequest,
                            correlation,
                            &wire::CancellationRequest {
                                invocation_id: context.invocation.as_u128().to_be_bytes().to_vec(),
                            },
                        )
                        .expect("live cancel frame");
                    // Keep producers live until owner has time to apply the frame.
                    thread::sleep(Duration::from_millis(100));
                }
                1 => {
                    writer
                        .write(
                            &mut peer,
                            MessageKind::GracefulShutdown,
                            correlation,
                            &wire::GracefulShutdown {},
                        )
                        .expect("live shutdown frame");
                    thread::sleep(Duration::from_millis(100));
                }
                2 => {}
                4 => {
                    writer
                        .write(
                            &mut peer,
                            MessageKind::SessionHeartbeat,
                            correlation,
                            &wire::SessionHeartbeat {
                                session_id: 999_u128.to_be_bytes().to_vec(),
                            },
                        )
                        .expect("foreign heartbeat frame");
                }
                6 => {
                    for _ in 0..16 {
                        if writer
                            .write(
                                &mut peer,
                                MessageKind::SessionHeartbeat,
                                correlation,
                                &wire::SessionHeartbeat {
                                    session_id: context.session.as_u128().to_be_bytes().to_vec(),
                                },
                            )
                            .is_err()
                        {
                            break;
                        }
                    }
                }
                _ => thread::sleep(Duration::from_millis(200)),
            }
            if let Err(error) = peer.shutdown(Shutdown::Both) {
                assert_eq!(
                    error.kind(),
                    std::io::ErrorKind::NotConnected,
                    "only already closed peer is equivalent"
                );
            }
        });
        let inbox = WorldControlInbox::new(critical_rx, lease_rx, scope, Duration::from_secs(3))
            .expect("trusted renewal window");
        let result = owner.run_ingress_controlled(&proposal, inbox, now, || {
            thread::sleep(Duration::from_millis(if case == 6 { 200 } else { 10 }));
        });
        assert!(result.is_err(), "terminal stop cannot be successful");
        parent.join().expect("finite parent joined");
        let ingress_result = ingress.join().expect("actual ingress joined");
        assert_eq!(
            ingress_result.is_err(),
            case == 4 || case == 6,
            "case {case}: {ingress_result:?}"
        );
        if case == 6 {
            assert!(matches!(
                ingress_result,
                Err(crate::app::AppError::LaneFull)
            ));
        }
        owner
            .persist_execution(&directory)
            .expect("actual stationary terminal three-stream replay");
        let archive = execution_archive(&directory, native.profile.owner);
        let events = archive.world().execution().events();
        assert!(events.iter().any(|event| matches!(
            event.payload(),
            ExecutionEventPayload::WorldCommandPrepared {
                action: MotionAction::ApplyVelocity { .. },
                ..
            }
        )));
        let reason = match case {
            0 | 3 => CancellationReason::CallerRequested,
            1 => CancellationReason::Shutdown,
            _ => CancellationReason::SessionEnded,
        };
        assert!(events.iter().any(|event| matches!(event.payload(), ExecutionEventPayload::Terminal { receipt } if matches!(receipt.termination(), kinetra_core::ExecutionTermination::Cancelled { reason: found, .. } if found == reason))));
        assert!(
            events
                .iter()
                .rev()
                .find_map(|event| match event.payload() {
                    ExecutionEventPayload::Observed { observation } =>
                        Some(observation.velocity().is_stationary()),
                    _ => None,
                })
                .expect("actual stop observation")
        );
        if case == 5 {
            let expired: Vec<_> = events
                .iter()
                .filter_map(|event| match event.payload() {
                    ExecutionEventPayload::WatchdogExpired {
                        session_id,
                        valid_until,
                        detected_at,
                        handled_at,
                    } => Some((session_id, valid_until, detected_at, handled_at)),
                    _ => None,
                })
                .collect();
            assert_eq!(
                expired.len(),
                1,
                "lease expiry must be detected before parent closes"
            );
            let (session, expiry, detected, handled) = expired[0];
            assert_eq!(session, context.session);
            assert_eq!(
                expiry,
                scope_at
                    .checked_add(initial_window)
                    .expect("original exclusive lease")
            );
            assert!(detected.checked_duration_since(expiry).is_ok());
            assert_eq!(detected, handled);
        }
        let heartbeats: Vec<_> = events
            .iter()
            .filter(|event| {
                matches!(
                    event.kind(),
                    kinetra_core::ExecutionEventKind::WatchdogHeartbeat
                )
            })
            .collect();
        assert_eq!(
            heartbeats.len(),
            usize::from(case == 3),
            "only actual accepted live heartbeat"
        );
        if case == 3 {
            let ExecutionEventPayload::WatchdogHeartbeat {
                received_at,
                applied_at,
                valid_until,
                ..
            } = heartbeats[0].payload()
            else {
                panic!("heartbeat payload");
            };
            assert!(received_at.as_nanos() >= scope_at.as_nanos() + 50_000_000);
            assert!(applied_at.checked_duration_since(received_at).is_ok());
            assert_eq!(
                valid_until,
                received_at
                    .checked_add(Duration::from_secs(3))
                    .expect("original receipt plus trusted window")
            );
        }
    }
    eprintln!(
        "native_visual_live_ingress=true actual_socket=true actual_monotonic=true bounded_owner_poll=true cancel=true shutdown=true peer_loss=true heartbeat_then_cancel=true foreign_heartbeat_loss=true lane_pressure_loss=true exclusive_watchdog=true moving_prefix=true actual_stop=true terminal_three_stream_replay=true handshake=not_evaluated accepted_scope=test_composition"
    );
}

struct VisualSessionSocket(PathBuf);
impl Drop for VisualSessionSocket {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0)
            .expect("remove only the socket successfully bound by this fixture");
    }
}

struct VisualSessionChild(std::process::Child);
impl Drop for VisualSessionChild {
    fn drop(&mut self) {
        if self.0.try_wait().expect("owned child status").is_none() {
            self.0.kill().expect("terminate only this owned child");
            self.0.wait().expect("reap only this owned child");
        }
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Seven real executable session cases retain handshake, scoped calls, physical Stop, archive and reaping in one transaction"
)]
fn native_visual_executable_session_handshakes_accepts_stops_archives_and_reaps() {
    use kinetra_core::{CancellationReason, CorrelationId};
    use kinetra_protocol::{
        FrameReader, FrameWriter, HandshakeManifest, MessageKind, decode_discovery_snapshot,
        encode_world_invocation, wire,
    };
    use std::{
        io::Read,
        net::Shutdown,
        os::unix::net::UnixListener,
        process::{Command, Stdio},
    };
    let binary = std::env::current_exe()
        .expect("test executable")
        .parent()
        .expect("deps")
        .parent()
        .expect("target debug")
        .join("kinetra-worker");
    for case in 0..19 {
        let Some((native, task, client)) = NativeFixture::start(0, false, false, None) else {
            return;
        };
        finish(task, client);
        assert!(
            binary.is_file(),
            "build actual worker before native session tests: {}",
            binary.display()
        );
        let root = native.path.join("session-recording");
        let socket = PathBuf::from("/tmp").join(format!("kvs-{}-{case}", std::process::id()));
        let listener = UnixListener::bind(&socket).expect("owned private endpoint");
        let _socket_guard = VisualSessionSocket(socket.clone());
        listener
            .set_nonblocking(true)
            .expect("bounded accept polling");
        let generation =
            RuntimeGenerationId::new(0xaa00 + case).expect("distinct trusted spawn generation");
        let mut arguments = visual_file_arguments(&native, &root, "validation_00.rgb");
        if case == 5 {
            arguments[2] = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../kinetra-onnx/resources/visual_landmark_v1/reject_input_shape.onnx")
                .to_string_lossy()
                .into_owned();
        }
        arguments.push(socket.to_string_lossy().into_owned());
        arguments.push(format!("{:032x}", generation.as_u128()));
        let mut child = VisualSessionChild(
            Command::new(&binary)
                .arg(if case >= 8 {
                    "--vision-sim-session-stream"
                } else {
                    "--vision-sim-session"
                })
                .args(arguments)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("actual worker child"),
        );
        let until = Instant::now() + Duration::from_secs(3);
        let mut peer = loop {
            match listener.accept() {
                Ok((peer, _)) => break peer,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= until {
                        let status = child.0.try_wait().expect("actual owned child status");
                        let mut detail = String::new();
                        if status.is_some() {
                            child
                                .0
                                .stderr
                                .take()
                                .expect("owned child stderr")
                                .read_to_string(&mut detail)
                                .expect("terminal stderr");
                        }
                        panic!(
                            "worker never connected: case={case} status={status:?} detail={detail}"
                        );
                    }
                    thread::sleep(Duration::from_millis(1));
                }
                Err(error) => panic!("accept failed: {error}"),
            }
        };
        peer.set_nonblocking(false)
            .expect("accepted stream uses bounded blocking I/O");
        peer.set_read_timeout(Some(Duration::from_secs(if case >= 7 { 15 } else { 3 })))
            .expect("finite peer read");
        peer.set_write_timeout(Some(Duration::from_secs(1)))
            .expect("finite peer write");
        let correlation = CorrelationId::new(3).expect("finite call");
        let role = if case >= 8 {
            "visual-sim-stream-worker"
        } else {
            "visual-sim-worker"
        };
        let mut delivered_events = None;
        let manifest = HandshakeManifest::new(role, env!("CARGO_PKG_VERSION"), 1, 4096, 4096)
            .expect("compiled profile");
        let mut writer = FrameWriter::new(native.profile.runtime, generation);
        let mut reader = FrameReader::new(native.profile.runtime, generation);
        writer
            .write(
                &mut peer,
                MessageKind::Hello,
                correlation,
                &wire::Hello {
                    challenge: vec![7; 32],
                    role: role.into(),
                    configuration_digest: if case == 6 {
                        vec![0; 32]
                    } else {
                        manifest.digest().to_vec()
                    },
                },
            )
            .expect("real Hello");
        if case == 6 {
            assert!(
                reader
                    .read::<wire::HelloAccepted>(&mut peer, MessageKind::HelloAccepted)
                    .is_err()
            );
        } else {
            let accepted = reader
                .read::<wire::HelloAccepted>(&mut peer, MessageKind::HelloAccepted)
                .expect("real challenge response")
                .body;
            assert_eq!(accepted.challenge, vec![7; 32]);
            assert_eq!(accepted.role, role);
            assert_eq!(accepted.build, env!("CARGO_PKG_VERSION"));
            assert_eq!(
                (accepted.invocation_budget, accepted.event_capacity),
                (1, 4096)
            );
            let session = accepted.session_id;
            assert_eq!(session.len(), 16);
            assert_ne!(session, vec![0; 16]);
            assert_eq!(accepted.clock_ids.len(), 2);
            assert_ne!(accepted.clock_ids[0], accepted.clock_ids[1]);
            let control_clock = kinetra_core::ClockId::new(u128::from_be_bytes(
                accepted.clock_ids[0]
                    .as_slice()
                    .try_into()
                    .expect("control clock"),
            ))
            .expect("nonzero handshake clock");
            writer
                .write(
                    &mut peer,
                    MessageKind::DiscoveryRequest,
                    correlation,
                    &wire::DiscoveryRequest {},
                )
                .expect("actual discovery");
            let discovery =
                reader.read::<wire::DiscoverySnapshot>(&mut peer, MessageKind::DiscoverySnapshot);
            if case == 5 {
                assert!(discovery.is_err(), "failed model cannot become ready");
            } else {
                let snapshot = decode_discovery_snapshot(
                    &discovery
                        .expect("ready after durable native retirement")
                        .body,
                )
                .expect("semantic surface");
                assert_eq!(
                    snapshot.digest().into_bytes().as_slice(),
                    accepted.capability_digest
                );
                assert_eq!(snapshot.capabilities().len(), 1);
                assert_eq!(snapshot.skills().len(), 1);
                assert_eq!(
                    snapshot.capabilities()[0].capability_id(),
                    kinetra_core::CapabilityId::from_u128(0xfd50)
                );
                // Independent launch template and handshake scope are checked before
                // sending any selector or consuming any physical execution event.
                let prepared_trust = super::read_profile(
                    &mut File::open(root.join("simulation.pb"))
                        .expect("durable prepared configuration"),
                )
                .expect("bounded profile");
                let source = kinetra_protocol::WorldSourceArchive::<3>::read_from(
                    &mut File::open(root.join("world-source.pb"))
                        .expect("independent World prefix"),
                )
                .expect("decoded source");
                let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
                    &mut File::open(root.join("calibration-source.pb"))
                        .expect("independent calibration prefix"),
                    native.profile.owner,
                )
                .expect("decoded calibration");
                let prepared =
                    kinetra_platform::process::WorldPreparedEvidence::from_simulation_launch(
                        native.profile,
                        prepared_trust,
                        control_clock,
                        generation,
                        &source,
                        &calibration,
                    )
                    .expect("launch-anchored source preparation before invocation");
                assert_eq!(
                    prepared.publication().selection().record().entity_id(),
                    native.profile.visual.entity
                );
                let call = kinetra_platform::process::WorldSessionCallExpectation {
                    request: kinetra_protocol::WorldMoveToInvocationRequest::new(
                        native.profile.visual.entity,
                        4_000_000_000,
                    )
                    .expect("original entity-only call"),
                    correlation,
                    invocation: kinetra_core::InvocationId::from_u128(0xfd60),
                    execution: ExecutionId::from_u128(0xfd61),
                    intent: kinetra_core::IntentId::from_u128(0xfd62),
                    principal: kinetra_core::PrincipalId::from_u128(0xfd63),
                    session: kinetra_core::SessionId::from_u128(u128::from_be_bytes(
                        session
                            .as_slice()
                            .try_into()
                            .expect("checked handshake session"),
                    )),
                    skill: kinetra_core::SkillId::from_u128(0xfd51),
                    revision: kinetra_core::SkillRevision::new(1).expect("compiled Skill"),
                    capability: kinetra_core::CapabilityId::from_u128(0xfd50),
                    authority: kinetra_core::AuthorityId::from_u128(0xfd66),
                    device: DeviceId::from_u128(0xfd01),
                    body_frame: crate::motion::BODY,
                    heartbeat_window: Duration::from_secs(1),
                    permit_use_limit: kinetra_core::PermitUseLimit::new(402)
                        .expect("compiled finite bound"),
                };
                writer
                    .write(
                        &mut peer,
                        MessageKind::WorldMoveToSkillInvocation,
                        correlation,
                        &encode_world_invocation(
                            kinetra_protocol::WorldMoveToInvocationRequest::new(
                                native.profile.visual.entity,
                                4_000_000_000,
                            )
                            .expect("entity only"),
                        ),
                    )
                    .expect("actual selector");
                let invocation = reader
                    .read::<wire::InvocationAccepted>(&mut peer, MessageKind::InvocationAccepted)
                    .expect("actual acceptance after authority admission")
                    .body;
                assert_eq!(invocation.invocation_id, 0xfd60_u128.to_be_bytes());
                assert_eq!(invocation.execution_id, 0xfd61_u128.to_be_bytes());
                let expected = if case >= 8 {
                    let preparation = kinetra_protocol::WorldSessionPreparation::read_from(
                        &mut File::open(root.join("world-session-preparation.pb"))
                            .expect("persisted before admission"),
                    )
                    .expect("canonical original preparation");
                    Some(
                        prepared
                            .bind_session(&preparation, &call)
                            .expect("independent call and original pre-admission scope"),
                    )
                } else {
                    None
                };
                thread::sleep(Duration::from_millis(100));
                match case {
                    0 | 1 => {
                        if case == 1 {
                            writer
                                .write(
                                    &mut peer,
                                    MessageKind::SessionHeartbeat,
                                    correlation,
                                    &wire::SessionHeartbeat {
                                        session_id: session.clone(),
                                    },
                                )
                                .expect("scoped heartbeat");
                            thread::sleep(Duration::from_millis(100));
                        }
                        writer
                            .write(
                                &mut peer,
                                MessageKind::CancellationRequest,
                                correlation,
                                &wire::CancellationRequest {
                                    invocation_id: invocation.invocation_id,
                                },
                            )
                            .expect("scoped cancellation");
                        assert_eq!(
                            reader
                                .read::<wire::WorkerDraining>(
                                    &mut peer,
                                    MessageKind::WorkerDraining
                                )
                                .expect("only drain after archived stop")
                                .body
                                .reason,
                            wire::DrainReason::BudgetExhausted as i32
                        );
                    }
                    2 => peer.shutdown(Shutdown::Both).expect("parent loss"),
                    3 => {
                        writer
                            .write(
                                &mut peer,
                                MessageKind::SessionHeartbeat,
                                correlation,
                                &wire::SessionHeartbeat {
                                    session_id: 999_u128.to_be_bytes().to_vec(),
                                },
                            )
                            .expect("foreign session");
                        assert_eq!(
                            reader
                                .read::<wire::WorkerDraining>(
                                    &mut peer,
                                    MessageKind::WorkerDraining
                                )
                                .expect("rejected ingress still permits finite stopped drain")
                                .body
                                .reason,
                            wire::DrainReason::BudgetExhausted as i32
                        );
                    }
                    12..=17 => {
                        delivered_events = Some(receive_executable_terminal(
                            case,
                            &mut peer,
                            &mut reader,
                            &mut writer,
                            &expected.expect("independent original call"),
                            &prepared,
                            correlation,
                            &session,
                            &invocation.invocation_id,
                        ));
                    }
                    7..=11 | 18 => {
                        let stopped_session = session.clone();
                        let mut heartbeat_peer = peer.try_clone().expect("parent heartbeat writer");
                        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                        let sender_done = done.clone();
                        let sender = thread::spawn(move || {
                            while !sender_done.load(std::sync::atomic::Ordering::Acquire) {
                                if writer
                                    .write(
                                        &mut heartbeat_peer,
                                        MessageKind::SessionHeartbeat,
                                        correlation,
                                        &wire::SessionHeartbeat {
                                            session_id: session.clone(),
                                        },
                                    )
                                    .is_err()
                                {
                                    break;
                                }
                                thread::sleep(Duration::from_millis(100));
                            }
                            writer
                        });
                        if case == 7 {
                            let draining = reader.read::<wire::WorkerDraining>(
                                &mut peer,
                                MessageKind::WorkerDraining,
                            );
                            done.store(true, std::sync::atomic::Ordering::Release);
                            writer = sender.join().expect("finite parent sender reaped");
                            assert_eq!(
                                draining
                                    .expect("successful stopped archive before drain")
                                    .body
                                    .reason,
                                wire::DrainReason::BudgetExhausted as i32
                            );
                        } else {
                            let first = reader.read::<wire::ExecutionEventBatch>(
                                &mut peer,
                                MessageKind::ExecutionEventBatch,
                            );
                            done.store(true, std::sync::atomic::Ordering::Release);
                            writer = sender
                                .join()
                                .expect("one frame writer transferred after Stop");
                            let mut batch = first.expect("actual stopped child evidence");
                            if case == 18 {
                                writer
                                    .write(
                                        &mut peer,
                                        MessageKind::CancellationRequest,
                                        correlation,
                                        &wire::CancellationRequest {
                                            invocation_id: invocation.invocation_id,
                                        },
                                    )
                                    .expect("late original scoped cancellation");
                                writer
                                    .write(
                                        &mut peer,
                                        MessageKind::GracefulShutdown,
                                        CorrelationId::new(9).expect("late management correlation"),
                                        &wire::GracefulShutdown {},
                                    )
                                    .expect("late shutdown after actual Stop");
                            }
                            let mut retained =
                                kinetra_platform::process::WorldSessionEvidenceReceiver::new(
                                    expected.expect(
                                        "original startup scope before consuming physical events",
                                    ),
                                    correlation,
                                )
                                .expect("frozen receiver");
                            loop {
                                // Capture only bounded final receipt metadata for an actual
                                // rejection; raw sensor/model payloads remain in the archive.
                                let claimed_success = batch.body.terminal_receipt.clone();
                                let claimed_failure = batch.body.non_success_receipt.clone();
                                let first_sequence = batch.body.first_sequence;
                                let result = retained.retain_frame(batch).unwrap_or_else(|error| {
                                    let archive = execution_archive(&root, native.profile.owner);
                                    for event in archive.world().execution().events().iter().rev()
                                        .take(12).rev() {
                                        eprintln!("original_receipt_failure seq={} payload={:?}",
                                            event.sequence().get(), event.payload());
                                    }
                                    panic!("atomic bound batch and final independent receipt: case={case} error={error:?} first_sequence={first_sequence} success={claimed_success:?} failure={claimed_failure:?}");
                                });
                                let ack = result.contiguous_sequence.get();
                                let receipt = result.receipt;
                                prepared
                                    .validate_consuming_episode(result.episode_id)
                                    .expect("physical Episode cannot alias independent sources");
                                if case == 11 {
                                    let until = Instant::now() + Duration::from_millis(5100);
                                    while Instant::now() < until {
                                        if writer
                                            .write(
                                                &mut peer,
                                                MessageKind::SessionHeartbeat,
                                                correlation,
                                                &wire::SessionHeartbeat {
                                                    session_id: stopped_session.clone(),
                                                },
                                            )
                                            .is_err()
                                        {
                                            break;
                                        }
                                        thread::sleep(Duration::from_millis(100));
                                    }
                                }
                                if case != 9 {
                                    let credit = writer.write(
                                        &mut peer,
                                        MessageKind::EvidenceAck,
                                        correlation,
                                        &wire::EvidenceAck {
                                            episode_id: (if case == 10 {
                                                kinetra_core::EpisodeId::from_u128(999)
                                            } else {
                                                retained.retained()[0].event.episode_id()
                                            })
                                            .as_u128()
                                            .to_be_bytes()
                                            .to_vec(),
                                            contiguous_sequence: ack,
                                        },
                                    );
                                    if case != 11 {
                                        credit.expect("actual bounded retention credit");
                                    }
                                }
                                if (9..12).contains(&case) {
                                    assert!(
                                        reader
                                            .read::<wire::ExecutionEventBatch>(
                                                &mut peer,
                                                MessageKind::ExecutionEventBatch
                                            )
                                            .is_err(),
                                        "bad/missing ACK cannot authorize another batch"
                                    );
                                    break;
                                }
                                if let Some(receipt) = receipt {
                                    assert!(receipt.observation().velocity().is_stationary());
                                    reader
                                        .read::<wire::WorkerDraining>(
                                            &mut peer,
                                            MessageKind::WorkerDraining,
                                        )
                                        .expect("drain only after final exact ACK");
                                    break;
                                }
                                batch = reader
                                    .read::<wire::ExecutionEventBatch>(
                                        &mut peer,
                                        MessageKind::ExecutionEventBatch,
                                    )
                                    .expect("next original batch after ACK");
                            }
                            delivered_events = Some(retained.retained().to_vec());
                        }
                    }
                    _ => {
                        reader
                            .read::<wire::WorkerDraining>(&mut peer, MessageKind::WorkerDraining)
                            .expect("lease expiry stops before ingress read deadline");
                    }
                }
            }
        }
        let until = Instant::now() + Duration::from_secs(6);
        let status = loop {
            if let Some(status) = child.0.try_wait().expect("owned status") {
                break status;
            }
            assert!(Instant::now() < until, "worker did not terminate");
            thread::sleep(Duration::from_millis(1));
        };
        let mut stdout = String::new();
        let mut stderr = String::new();
        child
            .0
            .stdout
            .take()
            .expect("stdout")
            .read_to_string(&mut stdout)
            .expect("closed output");
        child
            .0
            .stderr
            .take()
            .expect("stderr")
            .read_to_string(&mut stderr)
            .expect("closed error");
        assert_eq!(
            status.code(),
            Some(if case == 7 || case == 8 || case == 18 {
                0
            } else {
                2
            }),
            "only verified archived completion is successful: case={case}: {stderr} / {stdout}"
        );
        if case == 7 || case == 8 || case == 18 {
            assert_eq!(
                stdout,
                if case == 8 || case == 18 {
                    "visual_session=verified stationary=true archive=reopened archive_profile=local-validator evidence_ack=confirmed\n"
                } else {
                    "visual_session=verified stationary=true archive=reopened archive_profile=local-validator evidence_ack=unavailable\n"
                },
                "{stderr}"
            );
        } else {
            assert!(
                stdout.is_empty() && !stderr.is_empty(),
                "{stdout} / {stderr}"
            );
        }
        if case == 3 {
            assert!(
                stderr.contains("worker protocol state is invalid"),
                "foreign session rejection retained: {stderr}"
            );
        }
        if case == 5 || case == 6 {
            assert!(
                !root.join("world-source.pb").exists() && !root.join("visual-episode.pb").exists()
            );
            if case == 6 {
                assert!(!root.exists());
            }
            continue;
        }
        assert_eq!(
            std::fs::read(root.join("mode")).expect("durable marker"),
            b"simulation-session-v1\nexecution=private-session-simulation\n"
        );
        let archive = execution_archive(&root, native.profile.owner);
        let events = archive.world().execution().events();
        assert!(events.iter().any(|e| matches!(
            e.payload(),
            ExecutionEventPayload::WorldCommandPrepared {
                action: MotionAction::ApplyVelocity { .. },
                ..
            }
        )));
        assert!(
            events
                .iter()
                .rev()
                .find_map(|e| match e.payload() {
                    ExecutionEventPayload::Observed { observation } =>
                        Some(observation.velocity().is_stationary()),
                    _ => None,
                })
                .expect("actual final feedback")
        );
        if let Some(delivered) = delivered_events {
            let originals: Vec<_> = events
                .iter()
                .map(|event| kinetra_platform::process::RetainedExecutionEvent { event: *event })
                .collect();
            if case == 8 || case == 18 || (12..15).contains(&case) {
                assert_eq!(
                    delivered, originals,
                    "actual wire retained every original archived event"
                );
            } else {
                assert_eq!(
                    delivered,
                    originals[..delivered.len()],
                    "failed transfer preserves exact prefix and stopped archive"
                );
            }
        }
        let heartbeat_count = events
            .iter()
            .filter(|e| matches!(e.payload(), ExecutionEventPayload::WatchdogHeartbeat { .. }))
            .count();
        if (7..12).contains(&case) || case == 18 {
            assert!(heartbeat_count > 3);
            assert!(events.iter().any(|e| matches!(
                e.payload(),
                ExecutionEventPayload::VerificationCompleted {
                    conclusion: kinetra_core::VerificationConclusion::Verified,
                    ..
                }
            )));
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e.payload(), ExecutionEventPayload::Terminal { .. }))
            );
        } else {
            let reason = if case == 13 {
                CancellationReason::Shutdown
            } else if case <= 1 || case >= 12 && case != 14 {
                CancellationReason::CallerRequested
            } else {
                CancellationReason::SessionEnded
            };
            assert!(events.iter().any(|e| matches!(e.payload(), ExecutionEventPayload::Terminal { receipt }
                if matches!(receipt.termination(), kinetra_core::ExecutionTermination::Cancelled { reason: found, .. } if found == reason))));
            assert_eq!(heartbeat_count, usize::from(case == 1));
        }
        let example = std::env::var_os("KINETRA_VISUAL_REPLAY_EXAMPLE").map_or_else(
            || {
                binary
                    .parent()
                    .expect("debug directory")
                    .join("examples/episode_archive")
            },
            PathBuf::from,
        );
        let replay = Command::new(example)
            .args(["--visual"])
            .arg(root.join("visual-episode.pb"))
            .arg("--trust")
            .arg(root.join("simulation.pb"))
            .output()
            .expect("independent SDK executable");
        assert!(
            replay.status.success(),
            "{}",
            String::from_utf8_lossy(&replay.stderr)
        );
        let replay = String::from_utf8(replay.stdout).expect("SDK text");
        assert!(
            replay.contains(if (7..12).contains(&case) || case == 18 {
                "visual_replay=Completed"
            } else {
                "visual_replay=Terminal"
            }) && replay.contains("world_events=3 calibration_events=1"),
            "{replay}"
        );
        assert!(
            replay.contains(&format!(
                "generation=runtime-generation:{:032x}",
                generation.as_u128()
            )),
            "{replay}"
        );
        if (7..12).contains(&case) || case == 18 {
            assert!(replay.contains("verification=Some(Verified)"), "{replay}");
        }
        if case == 4 || case == 14 {
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(
                        e.payload(),
                        ExecutionEventPayload::WatchdogExpired { .. }
                    ))
                    .count(),
                1
            );
        }
    }
    eprintln!(
        "native_visual_executable_session=true actual_process=true hello=true discovery_after_native_retirement=true accepted_after_admission=true scoped_heartbeat=true scoped_cancel=true parent_loss=true foreign_session_loss=true watchdog=true moving_prefix=true actual_stop=true terminal_archive_reopened=true independent_sdk_terminal_replay=true startup_rejection=true handshake_rejection=true reaped=true exit=non_success parent_evidence=not_evaluated"
    );
    eprintln!(
        "native_visual_executable_session_success=true continuous_heartbeat=true actual_monotonic=true actual_arrival=true actual_stop=true session_profile=true archive_reopened=true independent_sdk_completed_replay=true reaped=true exit=success evidence_ack=unavailable"
    );
    eprintln!(
        "native_visual_executable_preparation=true actual_process=true before_invocation=true independent_template=true handshake_clock=true exact_launch_transform=true complete_source_frame=true original_calibration=true physical_profile=not_evaluated"
    );
    eprintln!(
        "native_visual_executable_pre_admission=true original_file=true before_admission=true independent_call=true frozen_grant=true original_lease=true actual_admission_clock=true final_profile_before_ack=true source_expiry_not_renewed=true parent_profile=independent_prepared worker_session_monitor=not_evaluated"
    );
    eprintln!(
        "native_visual_executable_terminal_stream=true actual_process=true independent_startup=true actual_monotonic=true caller_cancel=true shutdown=true watchdog=true actual_stop=true original_archive_equal=true after_reopen=true exact_final_ack=true missing_ack_failure=true foreign_ack_failure=true late_ack_failure=true one_delivery_deadline=true terminal_exit=non_success independent_sdk_terminal_replay=true reaped=true production_monitor=not_evaluated"
    );
    eprintln!(
        "native_visual_late_control_race=true actual_process=true after_stop=true scoped_cancel=true scoped_shutdown=true retired_control=true actual_success=true unchanged_original_events=true exact_final_ack=true independent_sdk_completed_replay=true reaped=true"
    );
    eprintln!(
        "native_visual_executable_stream=true actual_process=true distinct_handshake=true actual_monotonic=true after_stop=true bounded_batches=true original_archive_equal=true actual_ack=true final_receipt=true missing_ack_failure=true foreign_ack_failure=true late_ack_failure=true stationary_archive=true independent_sdk_replay=true reaped=true parent_profile=independent_prepared"
    );
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one actual executable transfer keeps independent startup, finite delivery and original prefix checks together"
)]
fn receive_executable_terminal(
    scenario: u128,
    peer: &mut std::os::unix::net::UnixStream,
    reader: &mut kinetra_protocol::FrameReader,
    writer: &mut kinetra_protocol::FrameWriter,
    expected: &kinetra_platform::process::WorldSessionEvidenceExpectation,
    prepared: &kinetra_platform::process::WorldPreparedEvidence,
    correlation: kinetra_core::CorrelationId,
    session: &[u8],
    invocation: &[u8],
) -> Vec<kinetra_platform::process::RetainedExecutionEvent> {
    use kinetra_platform::process::{
        WorldSessionStopCause as Cause, WorldSessionTerminalEvidenceReceiver,
    };
    use kinetra_protocol::{MessageKind, wire};
    // This policy is established from the original parent lifecycle action,
    // before reading any physical batch or peer-provided terminal receipt.
    let cause = match scenario {
        13 => Cause::Cancellation(CancellationReason::Shutdown),
        14 => Cause::WatchdogExpired,
        _ => Cause::Cancellation(CancellationReason::CallerRequested),
    };
    let mut retained = WorldSessionTerminalEvidenceReceiver::new(*expected, correlation, cause)
        .expect("frozen original scope and independent stop cause");
    if scenario == 13 {
        writer
            .write(
                peer,
                MessageKind::GracefulShutdown,
                correlation,
                &wire::GracefulShutdown {},
            )
            .expect("authorized shutdown");
    } else if scenario != 14 {
        writer
            .write(
                peer,
                MessageKind::CancellationRequest,
                correlation,
                &wire::CancellationRequest {
                    invocation_id: invocation.to_vec(),
                },
            )
            .expect("authorized original cancellation");
    }
    loop {
        let batch = reader
            .read::<wire::ExecutionEventBatch>(peer, MessageKind::ExecutionEventBatch)
            .expect("actual stopped-only terminal evidence");
        let result = retained
            .retain_frame(batch)
            .expect("full original profile before final ACK");
        prepared
            .validate_consuming_episode(result.episode_id)
            .expect("physical Episode cannot alias independent sources");
        if scenario == 17 {
            let until = Instant::now() + Duration::from_millis(5100);
            while Instant::now() < until {
                if writer
                    .write(
                        peer,
                        MessageKind::SessionHeartbeat,
                        correlation,
                        &wire::SessionHeartbeat {
                            session_id: session.to_vec(),
                        },
                    )
                    .is_err()
                {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        if scenario != 15 {
            let ack = writer.write(
                peer,
                MessageKind::EvidenceAck,
                correlation,
                &wire::EvidenceAck {
                    episode_id: (if scenario == 16 {
                        kinetra_core::EpisodeId::from_u128(999)
                    } else {
                        result.episode_id
                    })
                    .as_u128()
                    .to_be_bytes()
                    .to_vec(),
                    contiguous_sequence: result.contiguous_sequence.get(),
                },
            );
            if scenario != 17 {
                ack.expect("post-validation retention credit");
            }
        }
        if scenario >= 15 {
            assert!(
                reader
                    .read::<wire::ExecutionEventBatch>(peer, MessageKind::ExecutionEventBatch)
                    .is_err(),
                "missing/foreign/late ACK cannot grant another batch"
            );
            return retained.retained().to_vec();
        }
        if let Some(receipt) = result.receipt {
            assert!(matches!(
                receipt.termination(),
                kinetra_core::ExecutionTermination::Cancelled { .. }
            ));
            assert_eq!(
                receipt.execution_id(),
                expected.world.proposal.execution_id()
            );
            assert_eq!(
                reader
                    .read::<wire::WorkerDraining>(peer, MessageKind::WorkerDraining)
                    .expect("drain only after exact final ACK")
                    .body
                    .reason,
                wire::DrainReason::BudgetExhausted as i32
            );
            return retained.retained().to_vec();
        }
    }
}

#[test]
fn native_visual_session_acceptance_publication_failure_stops_before_motion_and_replays() {
    use crate::vision_motion::{WorldControlInbox, WorldSessionScope};
    use kinetra_core::{AuthorityEvaluation, AuthorityId};
    use kinetra_platform::process::{LaneCapacity, bounded_lane};
    let Some((native, mut owner, directory)) = local_execution_fixture() else {
        return;
    };
    let now = || crate::app::control_timestamp(native.origin, native.clock);
    let at = now();
    let context = local_context(at);
    let until = owner
        .selected(at)
        .expect("original source")
        .record()
        .valid_until();
    let proposal = owner
        .propose_request(
            kinetra_protocol::WorldMoveToInvocationRequest::new(
                native.profile.visual.entity,
                4_000_000_000,
            )
            .expect("selector"),
            context,
        )
        .expect("original proposal");
    let scope = WorldSessionScope::new(
        AuthorityEvaluation::new(
            AuthorityId::from_u128(0xfd66),
            context.principal,
            kinetra_core::CapabilityId::from_u128(0xfd50),
            DeviceId::from_u128(0xfd01),
            at,
            until,
        )
        .expect("trusted grant"),
        kinetra_runtime::SessionLease::new(context.session, at, until).expect("finite lease"),
    )
    .expect("scope");
    let (_critical, critical_rx) =
        bounded_lane::<crate::transport::CriticalCommand>(LaneCapacity::new(1).expect("bound"));
    let (_lease, lease_rx) =
        bounded_lane::<crate::transport::LeaseHeartbeat>(LaneCapacity::new(1).expect("bound"));
    let mut inbox = WorldControlInbox::new(critical_rx, lease_rx, scope, Duration::from_secs(1))
        .expect("window");
    let calls = std::cell::Cell::new(0);
    let error = owner
        .run_ingress_accepted(
            &proposal,
            &mut inbox,
            now,
            || {},
            || {
                calls.set(calls.get() + 1);
                false
            },
        )
        .expect_err("failed acceptance delivery");
    assert!(
        error.to_string().contains("AcceptancePublication"),
        "{error}"
    );
    assert_eq!(calls.get(), 1);
    owner
        .persist_execution(&directory)
        .expect("actual Stop and terminal three-stream replay");
    let archive = execution_archive(&directory, native.profile.owner);
    let events = archive.world().execution().events();
    assert!(!events.iter().any(|e| matches!(
        e.payload(),
        ExecutionEventPayload::WorldCommandPrepared {
            action: MotionAction::ApplyVelocity { .. },
            ..
        }
    )));
    assert!(
        events
            .iter()
            .rev()
            .find_map(|e| match e.payload() {
                ExecutionEventPayload::Observed { observation } =>
                    Some(observation.velocity().is_stationary()),
                _ => None,
            })
            .expect("real stationary feedback")
    );
    assert!(events.iter().any(|e| matches!(e.payload(), ExecutionEventPayload::Terminal { receipt }
        if matches!(receipt.termination(), kinetra_core::ExecutionTermination::Cancelled { reason: kinetra_core::CancellationReason::Shutdown, .. }))));
    eprintln!(
        "native_visual_acceptance_failure=true after_admission=true publication_once=true original_error=true velocity_action=false actual_stop=true terminal_three_stream_replay=true"
    );
}

#[test]
fn native_visual_world_session_success_validates_original_renewals_and_atomic_batches() {
    use kinetra_platform::process::{
        WorldEvidenceAccumulator, validate_verified_world_evidence,
        validate_verified_world_session_evidence,
    };
    let Some(fixture) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let expected = fixture.session.expect("pre-admission independent scope");
    assert!(
        fixture
            .events
            .iter()
            .filter(|e| matches!(
                e.event.payload(),
                ExecutionEventPayload::WatchdogHeartbeat { .. }
            ))
            .count()
            >= 3
    );
    assert!(
        validate_verified_world_evidence(&fixture.events, &fixture.expected, &fixture.receipt)
            .is_err(),
        "legacy profile remains strict"
    );
    validate_verified_world_session_evidence(&fixture.events, &expected, &fixture.receipt)
        .expect("all original lease and physical witnesses");
    let mut retained = WorldEvidenceAccumulator::new();
    for batch in fixture.events.chunks(13) {
        let ack = retained
            .retain(
                world_batch(batch),
                expected.world.proposal.execution_id(),
                expected.world.clock,
            )
            .expect("atomic original batch");
        assert_eq!(ack, batch.last().expect("nonempty").event.sequence().get());
    }
    assert_eq!(retained.retained(), fixture.events);
    retained
        .validate_verified_session(&expected, &fixture.receipt)
        .expect("independent accumulated profile");
    eprintln!(
        "native_visual_session_success=true independent_startup_scope=true short_initial_lease=true original_heartbeats=true legacy_profile_rejected=true actual_arrival=true actual_stop=true original_events_retained=true atomic_batches=true exact_ack=true three_stream_replay=true injected_control_time=true"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "independent lease/grant and original-heartbeat corruption matrix preserves each causal counterexample"
)]
fn native_visual_world_session_rejects_scope_substitution_and_renewal_gaps() {
    use kinetra_platform::process::validate_verified_world_session_evidence as validate;
    let Some(fixture) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let expected = fixture.session.expect("independent scope");
    for end in 0..fixture.events.len() {
        assert!(validate(&fixture.events[..end], &expected, &fixture.receipt).is_err());
    }
    for case in 0..6 {
        let mut changed = expected;
        match case {
            0 => changed.heartbeat_window = Duration::from_millis(99),
            1 => changed.heartbeat_window = Duration::from_millis(900),
            2 => {
                changed.lease_until = expected
                    .lease_until
                    .checked_add(Duration::from_nanos(1))
                    .expect("changed initial lease");
            }
            3 => {
                changed.heartbeat_at = expected
                    .heartbeat_at
                    .checked_add(Duration::from_nanos(1))
                    .expect("changed initial receipt");
            }
            4 => {
                changed.authority = kinetra_core::AuthorityEvaluation::new(
                    kinetra_core::AuthorityId::from_u128(999),
                    expected.authority.principal_id(),
                    expected.authority.capability_id(),
                    expected.authority.device_id(),
                    expected.authority.evaluated_at(),
                    expected.authority.valid_until(),
                )
                .expect("substituted grant");
            }
            _ => {
                changed.authority = kinetra_core::AuthorityEvaluation::new(
                    expected.authority.authority_id(),
                    expected.authority.principal_id(),
                    expected.authority.capability_id(),
                    expected.authority.device_id(),
                    expected.authority.evaluated_at(),
                    Timestamp::from_nanos(
                        expected.authority.valid_until().domain(),
                        expected.authority.valid_until().as_nanos() - 1,
                    ),
                )
                .expect("shortened grant");
            }
        }
        assert!(
            validate(&fixture.events, &changed, &fixture.receipt).is_err(),
            "independent scope {case}"
        );
    }
    let indices: Vec<_> = fixture
        .events
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            matches!(
                e.event.payload(),
                ExecutionEventPayload::WatchdogHeartbeat { .. }
            )
            .then_some(i)
        })
        .collect();
    let index = indices[1];
    let ExecutionEventPayload::WatchdogHeartbeat {
        session_id,
        received_at,
        valid_until,
        applied_at,
    } = fixture.events[index].event.payload()
    else {
        panic!("heartbeat");
    };
    for case in 0..5 {
        let mut events = fixture.events.clone();
        let mut payload = ExecutionEventPayload::WatchdogHeartbeat {
            session_id,
            received_at,
            valid_until,
            applied_at,
        };
        if let ExecutionEventPayload::WatchdogHeartbeat {
            session_id,
            received_at,
            valid_until,
            applied_at,
        } = &mut payload
        {
            match case {
                0 => *session_id = SessionId::from_u128(999),
                1 => {
                    *valid_until = valid_until
                        .checked_add(Duration::from_nanos(1))
                        .expect("extended renewal");
                }
                2 => {
                    *applied_at =
                        Timestamp::from_nanos(applied_at.domain(), applied_at.as_nanos() - 1);
                    *received_at =
                        Timestamp::from_nanos(received_at.domain(), received_at.as_nanos() - 1);
                }
                3 => *received_at = expected.heartbeat_at,
                _ => *valid_until = expected.lease_until,
            }
        }
        replace_world_event(&mut events, index, &payload);
        assert!(
            validate(&events, &expected, &fixture.receipt).is_err(),
            "heartbeat substitution {case}"
        );
    }
    // An exact-expiry receipt cannot revive even a structurally valid history.
    let mut expired = expected;
    expired.lease_until = expected
        .heartbeat_at
        .checked_add(Duration::from_millis(200))
        .expect("exclusive first renewal deadline");
    let mut expired_events = fixture.events.clone();
    let ExecutionEventPayload::WatchdogArmed {
        session_id,
        heartbeat_at,
        armed_at,
        ..
    } = expired_events[10].event.payload()
    else {
        panic!("original arm");
    };
    replace_world_event(
        &mut expired_events,
        10,
        &ExecutionEventPayload::WatchdogArmed {
            session_id,
            heartbeat_at,
            armed_at,
            valid_until: expired.lease_until,
        },
    );
    assert!(
        validate(&expired_events, &expired, &fixture.receipt).is_err(),
        "renewal at exclusive expiry cannot revive lease"
    );
    // Suppress all renewals while preserving exact original headers: a gap or
    // unknown event never becomes a silent renewal or re-sequenced success.
    let early_observation = fixture
        .events
        .iter()
        .find_map(|e| match e.event.payload() {
            ExecutionEventPayload::Observed { observation } => Some(observation),
            _ => None,
        })
        .expect("original early observation");
    let mut gaps = fixture.events.clone();
    for index in indices {
        let original = gaps[index].event;
        replace_world_event(
            &mut gaps,
            index,
            &ExecutionEventPayload::Observed {
                observation: early_observation,
            },
        );
        assert_eq!(gaps[index].event.sequence(), original.sequence());
    }
    assert!(validate(&gaps, &expected, &fixture.receipt).is_err());
    eprintln!(
        "native_visual_session_profile_rejections=true all_incomplete_prefixes=true original_grant=true initial_lease=true original_receipt=true renewal_window=true foreign_session=true renewal_extension=true rewritten_application=true old_receipt=true nonextension=true missing_renewals=true original_headers=true injected_control_time=true"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one bounded native fixture and duplex frame/ACK transaction retains original sender and receiver witnesses"
)]
fn native_visual_world_session_wire_batches_ack_only_after_atomic_receipt_validation() {
    use kinetra_platform::process::{WorldSessionEvidenceReceiver, WorldSessionReceiverRejection};
    use kinetra_protocol::{FrameReader, FrameWriter, MessageKind, wire};
    let Some(fixture) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let expected = fixture.session.expect("independent startup scope");
    let runtime = fixture.native.profile.runtime;
    let generation = fixture.native.profile.generation;
    let correlation = kinetra_core::CorrelationId::new(7).expect("trusted call");
    let (mut parent, mut worker) =
        std::os::unix::net::UnixStream::pair().expect("actual private socket");
    for peer in [&parent, &worker] {
        peer.set_read_timeout(Some(Duration::from_secs(15)))
            .expect("finite offline evidence read");
        peer.set_write_timeout(Some(Duration::from_secs(2)))
            .expect("finite evidence write");
    }
    let original = fixture.events.clone();
    let receipt = fixture.receipt.clone();
    let sender = thread::spawn(move || {
        let mut writer = FrameWriter::new(runtime, generation);
        let mut reader = FrameReader::new(runtime, generation);
        let mut acknowledged = 0;
        for (i, events) in original.chunks(13).enumerate() {
            let mut batch = world_batch(events);
            if (i + 1) * 13 >= original.len() {
                batch.terminal_receipt =
                    Some(kinetra_protocol::encode_verified_motion_receipt(&receipt));
            }
            writer
                .write(
                    &mut worker,
                    MessageKind::ExecutionEventBatch,
                    correlation,
                    &batch,
                )
                .expect("original bounded batch frame");
            let ack = reader
                .read::<wire::EvidenceAck>(&mut worker, MessageKind::EvidenceAck)
                .expect("retention credit");
            assert_eq!(ack.header.correlation_id(), correlation);
            assert_eq!(
                ack.body.episode_id,
                events[0].event.episode_id().as_u128().to_be_bytes()
            );
            assert_eq!(
                ack.body.contiguous_sequence,
                events.last().expect("nonempty").event.sequence().get()
            );
            acknowledged += events.len();
        }
        acknowledged
    });
    let mut reader = FrameReader::new(runtime, generation);
    let mut writer = FrameWriter::new(runtime, generation);
    let mut retained =
        WorldSessionEvidenceReceiver::new(expected, correlation).expect("frozen startup");
    let verified = loop {
        let batch = reader
            .read::<wire::ExecutionEventBatch>(&mut parent, MessageKind::ExecutionEventBatch)
            .expect("validated runtime/generation frame");
        let result = retained
            .retain_frame(batch)
            .expect("atomic complete batch and final independent receipt");
        assert_eq!(
            usize::try_from(result.contiguous_sequence.get()).expect("bounded 4096-event sequence")
                + 1,
            retained.retained().len()
        );
        writer
            .write(
                &mut parent,
                MessageKind::EvidenceAck,
                correlation,
                &wire::EvidenceAck {
                    episode_id: result.episode_id.as_u128().to_be_bytes().to_vec(),
                    contiguous_sequence: result.contiguous_sequence.get(),
                },
            )
            .expect("ACK only after retention and final validation");
        if let Some(receipt) = result.receipt {
            break receipt;
        }
    };
    assert_eq!(
        sender.join().expect("finite sender reaped"),
        fixture.events.len()
    );
    assert_eq!(retained.retained(), fixture.events);
    assert_eq!(verified, fixture.receipt);
    assert!(matches!(
        retained.retain_frame(world_received_frame(
            runtime,
            generation,
            correlation,
            MessageKind::ExecutionEventBatch,
            &world_batch(&fixture.events[..1]),
        )),
        Err(WorldSessionReceiverRejection::Completed)
    ));
    eprintln!(
        "native_visual_session_bound_receiver=true actual_socket=true independent_startup=true frozen_scope=true runtime_generation=true correlation=true atomic_final=true exact_ack=true original_events=true sealed=true injected_control_time=true worker_session_monitor=not_evaluated"
    );
    eprintln!(
        "native_visual_session_wire_ack=true actual_socket=true frame_identity=true correlation=true original_events=true atomic_batches=true final_receipt_before_ack=true independent_scope=true exact_credit=true sender_reaped=true sealed=true injected_control_time=true endpoint_streaming=not_evaluated"
    );
}

#[test]
fn native_visual_world_session_final_batch_rejection_preserves_prefix_and_suppresses_ack() {
    use kinetra_platform::process::{WorldEvidenceAccumulator, WorldEvidenceRejection};
    let Some(fixture) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let expected = fixture.session.expect("independent startup scope");
    let final_start = (fixture.events.len() - 1) / 13 * 13;
    for case in 0..6 {
        let mut retained = WorldEvidenceAccumulator::new();
        for events in fixture.events[..final_start].chunks(13) {
            let result = retained
                .retain_verified_session_batch(world_batch(events), &expected)
                .expect("original retained prefix");
            assert!(result.receipt.is_none());
        }
        let prefix = retained.retained().to_vec();
        let mut batch = world_batch(&fixture.events[final_start..]);
        batch.terminal_receipt = Some(kinetra_protocol::encode_verified_motion_receipt(
            &fixture.receipt,
        ));
        let mut changed = expected;
        match case {
            0 => {
                batch.terminal_receipt =
                    Some(kinetra_protocol::wire::VerifiedMotionReceipt::default());
            }
            1 => {
                batch
                    .terminal_receipt
                    .as_mut()
                    .expect("wire receipt")
                    .recorded_at = None;
            }
            2 => batch.terminal_receipt = None,
            3 => changed.heartbeat_window = Duration::from_millis(900),
            4 => {
                batch.non_success_receipt =
                    Some(kinetra_protocol::wire::ExecutionTerminalReceipt::default());
            }
            _ => batch.first_sequence += 1,
        }
        assert!(
            retained
                .retain_verified_session_batch(batch, &changed)
                .is_err(),
            "no ACK token for final corruption {case}"
        );
        assert_eq!(
            retained.retained(),
            prefix,
            "no final batch prefix committed"
        );
        assert!(matches!(
            retained.retain_verified_session_batch(
                world_batch(&fixture.events[final_start..]),
                &expected
            ),
            Err(WorldEvidenceRejection::Poisoned)
        ));
        assert!(
            retained
                .validate_verified_session(&expected, &fixture.receipt)
                .is_err()
        );
    }
    let mut early = WorldEvidenceAccumulator::new();
    let mut batch = world_batch(&fixture.events[..13]);
    batch.terminal_receipt = Some(kinetra_protocol::encode_verified_motion_receipt(
        &fixture.receipt,
    ));
    assert!(
        early
            .retain_verified_session_batch(batch, &expected)
            .is_err()
    );
    assert!(early.retained().is_empty());
    eprintln!(
        "native_visual_session_final_atomic=true malformed_receipt=true missing_time=true missing_receipt=true independent_window=true mixed_outcome=true sequence_gap=true early_receipt=true no_batch_prefix=true no_ack_token=true poisoned_retry=true injected_control_time=true"
    );
}

fn world_received_frame(
    runtime: kinetra_core::RuntimeId,
    generation: kinetra_core::RuntimeGenerationId,
    correlation: kinetra_core::CorrelationId,
    kind: kinetra_protocol::MessageKind,
    body: &kinetra_protocol::wire::ExecutionEventBatch,
) -> kinetra_protocol::ReceivedFrame<kinetra_protocol::wire::ExecutionEventBatch> {
    let mut bytes = Vec::new();
    kinetra_protocol::FrameWriter::new(runtime, generation)
        .write(&mut bytes, kind, correlation, body)
        .expect("actual frame");
    kinetra_protocol::FrameReader::new(runtime, generation)
        .read_with(&mut std::io::Cursor::new(bytes), |header, bytes| {
            Ok(kinetra_protocol::ReceivedFrame {
                header,
                body: kinetra_protocol::decode_body(bytes)?,
            })
        })
        .expect("reader validates chosen context; receiver independently binds startup")
}

#[test]
fn native_visual_world_receiver_rejects_reader_scope_substitution_and_frame_replay() {
    use kinetra_platform::process::{
        WorldSessionEvidenceReceiver, WorldSessionReceiverRejection as E,
    };
    use kinetra_protocol::{MessageKind, wire};
    let Some(fixture) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let expected = fixture.session.expect("independent startup");
    let runtime = expected.world.trust.runtime;
    let generation = expected.world.trust.generation;
    let correlation = kinetra_core::CorrelationId::new(7).expect("call");
    for case in 0..6 {
        let mut receiver =
            WorldSessionEvidenceReceiver::new(expected, correlation).expect("startup");
        let mut batch = world_batch(&fixture.events[..13]);
        let (mut r, mut g, mut c, mut k) = (
            runtime,
            generation,
            correlation,
            MessageKind::ExecutionEventBatch,
        );
        let rejected = match case {
            0 => {
                r = kinetra_core::RuntimeId::new(999).expect("foreign");
                E::FrameScope
            }
            1 => {
                g = kinetra_core::RuntimeGenerationId::new(999).expect("foreign");
                E::FrameScope
            }
            2 => {
                c = kinetra_core::CorrelationId::new(999).expect("foreign");
                E::FrameScope
            }
            3 => {
                k = MessageKind::EvidenceAck;
                E::FrameScope
            }
            4 => {
                batch.terminal_receipt = Some(wire::VerifiedMotionReceipt::default());
                E::Evidence(kinetra_platform::process::WorldEvidenceRejection::Stream)
            }
            _ => {
                receiver
                    .retain_frame(world_received_frame(r, g, c, k, &batch))
                    .expect("first original batch");
                batch = world_batch(&fixture.events[13..26]);
                E::FrameOrder
            }
        };
        let prefix = receiver.retained().to_vec();
        let error = receiver
            .retain_frame(world_received_frame(r, g, c, k, &batch))
            .expect_err("no ACK token");
        if case == 4 {
            assert!(matches!(error, E::Evidence(_)));
        } else {
            assert_eq!(error, rejected);
        }
        assert_eq!(receiver.retained(), prefix);
        assert!(matches!(
            receiver.retain_frame(world_received_frame(
                runtime,
                generation,
                correlation,
                MessageKind::ExecutionEventBatch,
                &world_batch(&fixture.events[..13])
            )),
            Err(E::Poisoned)
        ));
    }
    let mut invalid = expected;
    invalid.heartbeat_window = Duration::from_millis(99);
    assert!(matches!(
        WorldSessionEvidenceReceiver::new(invalid, correlation),
        Err(E::Configuration)
    ));
    eprintln!(
        "native_visual_session_receiver_rejections=true reader_scope_substitution=true frame_replay=true configuration=true no_batch_prefix=true no_ack_token=true poisoned_retry=true injected_control_time=true"
    );
}

#[test]
fn native_visual_world_receiver_final_rejection_preserves_prefix_and_frozen_scope() {
    use kinetra_platform::process::{
        WorldSessionEvidenceReceiver, WorldSessionReceiverRejection as E,
    };
    use kinetra_protocol::{FrameReader, FrameWriter, MessageKind, wire};
    let Some(fixture) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let expected = fixture.session.expect("independent startup");
    let runtime = expected.world.trust.runtime;
    let generation = expected.world.trust.generation;
    let correlation = kinetra_core::CorrelationId::new(7).expect("call");
    let final_start = (fixture.events.len() - 1) / 13 * 13;
    for case in 0..3 {
        let mut configured = expected;
        if case == 1 {
            configured.heartbeat_window = Duration::from_millis(900);
        }
        let mut receiver = WorldSessionEvidenceReceiver::new(configured, correlation)
            .expect("frozen configuration");
        let mut writer = FrameWriter::new(runtime, generation);
        let mut reader = FrameReader::new(runtime, generation);
        let mut framed = |batch: wire::ExecutionEventBatch| {
            let mut bytes = Vec::new();
            writer
                .write(
                    &mut bytes,
                    MessageKind::ExecutionEventBatch,
                    correlation,
                    &batch,
                )
                .expect("bounded actual frame");
            reader
                .read::<wire::ExecutionEventBatch>(
                    &mut std::io::Cursor::new(bytes),
                    MessageKind::ExecutionEventBatch,
                )
                .expect("continuous frame order")
        };
        for events in fixture.events[..final_start].chunks(13) {
            assert!(
                receiver
                    .retain_frame(framed(world_batch(events)))
                    .expect("prefix retained")
                    .receipt
                    .is_none()
            );
        }
        let prefix = receiver.retained().to_vec();
        let mut batch = world_batch(&fixture.events[final_start..]);
        batch.terminal_receipt = match case {
            0 => None,
            1 => Some(kinetra_protocol::encode_verified_motion_receipt(
                &fixture.receipt,
            )),
            _ => Some(wire::VerifiedMotionReceipt::default()),
        };
        assert!(
            matches!(receiver.retain_frame(framed(batch)), Err(E::Evidence(_))),
            "no final ACK for case {case}"
        );
        assert_eq!(receiver.retained(), prefix);
        let mut valid = world_batch(&fixture.events[final_start..]);
        valid.terminal_receipt = Some(kinetra_protocol::encode_verified_motion_receipt(
            &fixture.receipt,
        ));
        assert!(matches!(
            receiver.retain_frame(framed(valid)),
            Err(E::Poisoned)
        ));
        assert_eq!(receiver.retained(), prefix);
    }
    eprintln!(
        "native_visual_session_receiver_final=true missing_receipt=true malformed_receipt=true frozen_window=true no_batch_prefix=true no_ack_token=true poisoned_retry=true injected_control_time=true"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one native source fixture with independently sealed causal substitutions and preparation checks"
)]
fn native_visual_parent_preparation_rejects_structurally_valid_source_substitution() {
    use kinetra_platform::process::WorldPreparedEvidence;
    use kinetra_protocol::{CalibrationSourceArchive, WorldSourceArchive};
    let Some((native, mut owner, root)) = local_execution_fixture() else {
        return;
    };
    let source = WorldSourceArchive::<3>::read_from(
        &mut File::open(root.join("world-source.pb")).expect("source"),
    )
    .expect("decoded");
    let calibration = CalibrationSourceArchive::<4>::read_from(
        &mut File::open(root.join("calibration-source.pb")).expect("calibration"),
        native.profile.owner,
    )
    .expect("decoded");
    let prepared = WorldPreparedEvidence::new(native.profile, native.clock, &source, &calibration)
        .expect("independent source");
    assert_eq!(prepared.publication(), reopened_world_publication(&source));
    assert!(
        prepared
            .validate_consuming_episode(source.episode_id())
            .is_err()
    );
    assert!(
        prepared
            .validate_consuming_episode(calibration.episode_id())
            .is_err()
    );
    assert!(
        prepared
            .validate_consuming_episode(kinetra_core::EpisodeId::from_u128(0xfd10))
            .is_ok()
    );
    let mut alias = local_context(crate::app::control_timestamp(native.origin, native.clock));
    alias.execution = source.execution_id();
    let request = owner
        .propose_request(
            kinetra_protocol::WorldMoveToInvocationRequest::new(
                native.profile.visual.entity,
                1_000_000_000,
            )
            .expect("bounded call"),
            alias,
        )
        .expect("typed call does not itself validate source execution separation");
    assert!(
        prepared
            .bind(
                request.proposal(),
                DeviceId::from_u128(0xfd01),
                crate::motion::BODY,
                kinetra_core::PermitUseLimit::new(402).expect("bounded policy")
            )
            .is_err()
    );
    for case in 0..5 {
        let mut events = source.events().to_vec();
        let mut generation = native.profile.generation;
        match case {
            0 => generation = kinetra_core::RuntimeGenerationId::new(999).expect("foreign"),
            1 => {
                let original = events[2];
                let ExecutionEventPayload::WorldFrameCommitted { frame } = original.payload()
                else {
                    panic!("original commit");
                };
                let changed = kinetra_core::WorldFrameMetadata::new(
                    kinetra_core::EventId::from_u128(999),
                    frame.previous_revision(),
                    frame.revision(),
                    frame.entity_count(),
                    frame.published_at(),
                )
                .expect("standalone frame");
                events[2] = ExecutionEvent::new(
                    changed.commit_id(),
                    original.episode_id(),
                    original.execution_id(),
                    original.sequence(),
                    original.recorded_at(),
                    ExecutionEventPayload::WorldFrameCommitted { frame: changed },
                )
                .expect("valid commit now disagrees with entry boundary");
            }
            2 => {
                let original = events[0];
                let later = original
                    .recorded_at()
                    .checked_add(Duration::from_nanos(1))
                    .expect("later");
                for event in &mut events {
                    *event = ExecutionEvent::new(
                        event.event_id(),
                        event.episode_id(),
                        event.execution_id(),
                        event.sequence(),
                        later,
                        event.payload(),
                    )
                    .expect("structurally coherent recording delay");
                }
            }
            3 => {
                for event in &mut events {
                    *event = ExecutionEvent::new(
                        event.event_id(),
                        event.episode_id(),
                        kinetra_core::ExecutionId::from_u128(999),
                        event.sequence(),
                        event.recorded_at(),
                        event.payload(),
                    )
                    .expect("consistent foreign source execution");
                }
            }
            _ => {
                events.remove(1);
                let event = events[1];
                events[1] = ExecutionEvent::new(
                    event.event_id(),
                    event.episode_id(),
                    event.execution_id(),
                    kinetra_core::EventSequence::new(1),
                    event.recorded_at(),
                    event.payload(),
                )
                .expect("complete standalone tail but missing entity");
            }
        }
        let count = events.len() as u64;
        let altered =
            WorldSourceArchive::<3>::new(native.profile.runtime, generation, events, count)
                .expect("standalone structure is insufficient");
        let reopened = WorldSourceArchive::<3>::decode(&altered.encode().expect("sealed"))
            .expect("checksum valid");
        assert!(
            WorldPreparedEvidence::new(native.profile, native.clock, &reopened, &calibration)
                .is_err(),
            "causal preparation rejects case {case}"
        );
    }
    let event = calibration.events()[0];
    let late = prepared
        .publication()
        .published_at()
        .checked_add(Duration::from_millis(1))
        .expect("late");
    let delayed = ExecutionEvent::new(
        event.event_id(),
        event.episode_id(),
        event.execution_id(),
        event.sequence(),
        late,
        event.payload(),
    )
    .expect("historical acceptance recorded too late");
    let delayed = CalibrationSourceArchive::<4>::new(
        native.profile.runtime,
        native.profile.generation,
        native.profile.owner,
        vec![delayed],
        1,
    )
    .expect("structural calibration valid");
    assert!(WorldPreparedEvidence::new(native.profile, native.clock, &source, &delayed).is_err());
    eprintln!(
        "native_visual_parent_preparation_rejections=true sealed_structure_insufficient=true foreign_generation=true commit_identity=true publication_time=true source_execution=true missing_entity=true late_calibration=true distinct_episodes=true execution_alias=true physical_execution=false"
    );
}

#[test]
fn native_visual_parent_launch_preparation_is_anchored_to_original_template() {
    use kinetra_platform::process::WorldPreparedEvidence;
    let Some((native, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    finish(task, client);
    let root = native.path.join("parent-launch-preparation");
    super::run_file(visual_file_arguments(&native, &root, "validation_00.rgb").into_iter())
        .expect("actual Run preparation and motion");
    let selected = super::read_profile(
        &mut File::open(root.join("simulation.pb")).expect("selected metadata"),
    )
    .expect("bounded metadata");
    let source = kinetra_protocol::WorldSourceArchive::<3>::read_from(
        &mut File::open(root.join("world-source.pb")).expect("source"),
    )
    .expect("source");
    let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
        &mut File::open(root.join("calibration-source.pb")).expect("calibration"),
        native.profile.owner,
    )
    .expect("calibration");
    let clock = reopened_world_publication(&source)
        .published_at()
        .domain()
        .id();
    WorldPreparedEvidence::from_simulation_launch(
        native.profile,
        selected,
        clock,
        selected.generation,
        &source,
        &calibration,
    )
    .expect("exact independent launch transform");
    for case in 0..7 {
        let mut altered = selected;
        let mut generation = selected.generation;
        let mut checked_clock = clock;
        match case {
            0 => generation = native.profile.generation,
            1 => {
                altered.minimum_confidence =
                    kinetra_core::WorldEntityConfidence::new(0.99).expect("changed limit");
            }
            2 => altered.verification_tolerances[0] += 0.1,
            3 => checked_clock = kinetra_core::ClockId::new(999).expect("foreign"),
            _ => {
                let mut spec = altered.visual.calibration.spec();
                match case {
                    4 => spec.version = spec.version.checked_next().expect("rewritten revision"),
                    5 => {
                        spec.valid_until = spec
                            .observed_at
                            .checked_add(Duration::from_secs(61))
                            .expect("rewritten validity");
                    }
                    _ => spec.camera_frame = kinetra_core::FrameId::from_u128(999),
                }
                altered.visual.calibration = kinetra_core::PlanarImageCalibration::new(spec)
                    .expect("standalone calibration valid");
            }
        }
        assert!(
            WorldPreparedEvidence::from_simulation_launch(
                native.profile,
                altered,
                checked_clock,
                generation,
                &source,
                &calibration
            )
            .is_err(),
            "independent template rejects {case}"
        );
    }
    eprintln!(
        "native_visual_parent_launch_preparation=true actual_run=true independent_template=true fresh_generation=true static_limits=true checked_clock=true exact_revision=true finite_calibration=true changed_geometry=true source_join=true physical_profile=not_evaluated"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one native pre-admission source/call/file transaction with independent policy substitutions"
)]
fn native_visual_pre_admission_file_binds_independent_call_and_never_overwrites() {
    use kinetra_platform::process::{WorldPreparedEvidence, WorldSessionCallExpectation};
    use kinetra_protocol::{WorldSessionPreparation, WorldSessionPreparationSpec};
    let Some((native, mut owner, root)) = local_execution_fixture() else {
        return;
    };
    let source = kinetra_protocol::WorldSourceArchive::<3>::read_from(
        &mut File::open(root.join("world-source.pb")).expect("source"),
    )
    .expect("source");
    let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
        &mut File::open(root.join("calibration-source.pb")).expect("calibration"),
        native.profile.owner,
    )
    .expect("calibration");
    let prepared = WorldPreparedEvidence::new(native.profile, native.clock, &source, &calibration)
        .expect("independent source");
    let at = crate::app::control_timestamp(native.origin, native.clock);
    let context = local_context(at);
    let selector = kinetra_protocol::WorldMoveToInvocationRequest::new(
        native.profile.visual.entity,
        4_000_000_000,
    )
    .expect("original request");
    let call = WorldSessionCallExpectation {
        request: selector,
        correlation: kinetra_core::CorrelationId::new(7).expect("call"),
        invocation: context.invocation,
        execution: context.execution,
        intent: context.intent,
        principal: context.principal,
        session: context.session,
        skill: kinetra_core::SkillId::from_u128(0xfd51),
        revision: kinetra_core::SkillRevision::new(1).expect("revision"),
        capability: kinetra_core::CapabilityId::from_u128(0xfd50),
        authority: kinetra_core::AuthorityId::from_u128(0xfd66),
        device: DeviceId::from_u128(0xfd01),
        body_frame: crate::motion::BODY,
        heartbeat_window: Duration::from_secs(1),
        permit_use_limit: kinetra_core::PermitUseLimit::new(402).expect("finite policy"),
    };
    let request = owner
        .propose_request(selector, context)
        .expect("pre-admission typed proposal");
    let authority = kinetra_core::AuthorityEvaluation::new(
        call.authority,
        call.principal,
        call.capability,
        call.device,
        at,
        prepared.publication().selection().record().valid_until(),
    )
    .expect("original bounded grant");
    let spec = WorldSessionPreparationSpec {
        runtime: native.profile.runtime,
        generation: native.profile.generation,
        correlation: call.correlation,
        proposal: request.proposal(),
        authority,
        heartbeat_at: at,
        lease_until: at
            .checked_add(call.heartbeat_window)
            .expect("original lease"),
        heartbeat_window: call.heartbeat_window,
    };
    let original = WorldSessionPreparation::new(spec).expect("bounded original metadata");
    super::preparation::publish(&root, &original)
        .expect("publish close reopen before any admission");
    let path = root.join("world-session-preparation.pb");
    let bytes = std::fs::read(&path).expect("durable file");
    let reopened = WorldSessionPreparation::read_from(&mut File::open(&path).expect("reopened"))
        .expect("independent typed decode");
    assert_eq!(reopened, original);
    let expected = prepared
        .bind_session(&reopened, &call)
        .expect("independent original call/grant/lease");
    assert_eq!(expected.world.proposal, request.proposal());
    assert_eq!(expected.authority, authority);
    assert_eq!(expected.heartbeat_at, at);
    assert_eq!(expected.lease_until, spec.lease_until);
    assert_public_world_call_binding(&prepared, &reopened, &call);
    assert!(super::preparation::publish(&root, &original).is_err());
    assert_eq!(std::fs::read(&path).expect("preserved"), bytes);
    for case in 0..12 {
        let mut changed = call;
        match case {
            0 => changed.correlation = kinetra_core::CorrelationId::new(999).expect("foreign"),
            1 => changed.invocation = kinetra_core::InvocationId::from_u128(999),
            2 => changed.execution = ExecutionId::from_u128(999),
            3 => changed.intent = kinetra_core::IntentId::from_u128(999),
            4 => changed.principal = kinetra_core::PrincipalId::from_u128(999),
            5 => changed.session = kinetra_core::SessionId::from_u128(999),
            6 => changed.skill = kinetra_core::SkillId::from_u128(999),
            7 => changed.authority = kinetra_core::AuthorityId::from_u128(999),
            8 => changed.device = DeviceId::from_u128(999),
            9 => changed.heartbeat_window = Duration::from_millis(900),
            10 => {
                changed.request = kinetra_protocol::WorldMoveToInvocationRequest::new(
                    selector.entity(),
                    3_000_000_000,
                )
                .expect("different budget");
            }
            _ => {
                changed.request = kinetra_protocol::WorldMoveToInvocationRequest::new(
                    kinetra_core::WorldEntityId::from_u128(999),
                    selector.max_duration_nanos(),
                )
                .expect("different selector");
            }
        }
        assert!(
            prepared.bind_session(&reopened, &changed).is_err(),
            "independent call mismatch {case}"
        );
    }
    for case in 0..3 {
        let mut changed = spec;
        match case {
            0 => changed.generation = kinetra_core::RuntimeGenerationId::new(999).expect("foreign"),
            1 => changed.runtime = kinetra_core::RuntimeId::new(999).expect("foreign"),
            _ => {
                changed.authority = kinetra_core::AuthorityEvaluation::new(
                    call.authority,
                    call.principal,
                    call.capability,
                    call.device,
                    at,
                    authority
                        .valid_until()
                        .checked_add(Duration::from_secs(1))
                        .expect("extended source grant"),
                )
                .expect("structurally finite foreign grant");
            }
        }
        let changed = WorldSessionPreparation::new(changed)
            .expect("structurally coherent metadata does not establish trusted policy");
        assert!(prepared.bind_session(&changed, &call).is_err());
    }
    assert_eq!(
        std::fs::read(&path).expect("immutable original file"),
        bytes
    );
    eprintln!(
        "native_visual_pre_admission_binding=true durable_original=true before_admission=true independent_source=true independent_call_rejections=12 foreign_metadata_rejections=3 exact_budget=true original_grant=true original_lease=true no_overwrite=true physical_execution=false"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "actual supervisor ownership, success, cancellation, startup and original-file failure are checked together"
)]
fn native_visual_worker_session_supervises_entity_success_and_truthful_failure() {
    use kinetra_platform::process::{
        CleanupStatus, DiagnosticMode, ExitClass, InvocationError, OsIdentitySource, ProcessConfig,
        Supervisor, VisualSimulationLaunch,
    };
    use kinetra_protocol::{HandshakeManifest, WorldMoveToInvocationRequest};
    let binary = std::env::current_exe()
        .expect("test executable")
        .parent()
        .expect("deps")
        .parent()
        .expect("debug")
        .join("kinetra-worker");
    for case in 0..7 {
        let Some((native, task, client)) = NativeFixture::start(0, false, false, None) else {
            return;
        };
        finish(task, client);
        let root = native.path.join("supervised-recording");
        let mut arguments = visual_file_arguments(&native, &root, "validation_00.rgb");
        if case == 3 {
            arguments[2] = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../kinetra-onnx/resources/visual_landmark_v1/reject_input_shape.onnx")
                .to_string_lossy()
                .into_owned();
        }
        let launch = VisualSimulationLaunch::new(
            std::path::Path::new(&arguments[0]),
            std::path::Path::new(&arguments[1]),
            std::path::Path::new(&arguments[2]),
            std::path::Path::new(&arguments[3]),
            &root,
        )
        .expect("independent literal launch");
        let runtime_root =
            PathBuf::from("/tmp").join(format!("kvsm-{}-{case}", std::process::id()));
        std::fs::create_dir(&runtime_root).expect("exclusive parent runtime root");
        let config = ProcessConfig {
            executable: binary.clone(),
            working_directory: native.path.clone(),
            runtime_root: runtime_root.clone(),
            runtime_id: native.profile.runtime,
            manifest: HandshakeManifest::new(
                "visual-sim-stream-worker",
                env!("CARGO_PKG_VERSION"),
                1,
                4096,
                4096,
            )
            .expect("pinned visual role"),
            expected_capability_digest: crate::vision_motion::capability_snapshot()
                .expect("independent capability")
                .digest(),
            handshake_timeout: Duration::from_secs(3),
            shutdown_timeout: Duration::from_secs(2),
            diagnostics: DiagnosticMode::Bounded {
                bytes_per_stream: 8192,
            },
        };
        if case == 4 {
            let mut substituted = native.profile;
            substituted.minimum_confidence =
                kinetra_core::WorldEntityConfidence::new(0.5).expect("different static policy");
            kinetra_protocol::write_visual_replay_trust(
                &substituted,
                &mut File::create(&arguments[0]).expect("substitute peer launch trust"),
            )
            .expect("valid standalone trust");
        }
        if case == 0 {
            let mut wrong_role = config.clone();
            wrong_role.manifest = HandshakeManifest::new(
                "deterministic-sim-worker",
                env!("CARGO_PKG_VERSION"),
                1,
                4096,
                4096,
            )
            .expect("other valid role");
            assert!(matches!(
                Supervisor::spawn_visual(wrong_role, &launch, &mut OsIdentitySource),
                Err(kinetra_platform::process::SpawnError::VisualConfiguration)
            ));
            let mut wrong_runtime = config.clone();
            wrong_runtime.runtime_id =
                kinetra_core::RuntimeId::new(native.profile.runtime.as_u128() + 1)
                    .expect("different runtime");
            assert!(matches!(
                Supervisor::spawn_visual(wrong_runtime, &launch, &mut OsIdentitySource),
                Err(kinetra_platform::process::SpawnError::VisualConfiguration)
            ));
            assert_eq!(
                std::fs::read_dir(&runtime_root)
                    .expect("no endpoint before rejection")
                    .count(),
                0
            );
            assert!(
                VisualSimulationLaunch::new(
                    std::path::Path::new("relative"),
                    std::path::Path::new(&arguments[1]),
                    std::path::Path::new(&arguments[2]),
                    std::path::Path::new(&arguments[3]),
                    &root
                )
                .is_err()
            );
            assert!(
                VisualSimulationLaunch::new(
                    std::path::Path::new(&arguments[0]),
                    std::path::Path::new(&arguments[1]),
                    std::path::Path::new(&arguments[2]),
                    std::path::Path::new(&arguments[3]),
                    &native.path
                )
                .is_err()
            );
        }
        let result = Supervisor::spawn_visual(config, &launch, &mut OsIdentitySource);
        if matches!(case, 3 | 4) {
            assert!(
                result.is_err(),
                "invalid model or substituted independent template cannot expose a session"
            );
            assert_eq!(
                std::fs::read_dir(&runtime_root)
                    .expect("endpoint cleaned")
                    .count(),
                0
            );
            std::fs::remove_dir(runtime_root).expect("empty owned root");
            continue;
        }
        let session = result.expect("production supervised visual readiness");
        assert_ne!(session.generation_id(), native.profile.generation);
        assert!(matches!(
            session.start_move(
                PlanarPose::new(native.profile.control_frame, 0.0, 0.0, 0.0).expect("pose"),
                4_000_000_000
            ),
            Err(InvocationError::InvalidRequest)
        ));
        assert!(matches!(
            session.start_gripper(kinetra_core::GripperIntent::Open, 4_000_000_000),
            Err(InvocationError::InvalidRequest)
        ));
        let request = WorldMoveToInvocationRequest::new(
            native.profile.visual.entity,
            if case == 6 {
                100_000_000
            } else {
                4_000_000_000
            },
        )
        .expect("entity-only request");
        if case == 2 {
            std::fs::write(
                root.join("world-session-preparation.pb"),
                b"existing-original",
            )
            .expect("retain original file");
        }
        let pending = session.start_world(request).expect("bounded original call");
        assert!(matches!(
            session.start_world(request),
            Err(InvocationError::Busy)
        ));
        if case == 5 {
            thread::sleep(Duration::from_millis(500));
            let shutdown = thread::spawn(move || session.shutdown());
            let outcome = pending.wait_outcome();
            if !matches!(
                outcome,
                Ok(kinetra_platform::process::SupervisedInvocationOutcome::Terminated(_))
            ) {
                eprintln!("shutdown_monitor_failure outcome={outcome:?}");
                let archive = execution_archive(&root, native.profile.owner);
                for event in archive
                    .world()
                    .execution()
                    .events()
                    .iter()
                    .rev()
                    .take(30)
                    .rev()
                {
                    eprintln!(
                        "shutdown_monitor_failure seq={} payload={:?}",
                        event.sequence().get(),
                        event.payload()
                    );
                }
            }
            let kinetra_platform::process::SupervisedInvocationOutcome::Terminated(terminal) =
                outcome.expect("trusted shutdown terminal outcome")
            else {
                panic!("actual shutdown cannot be called success")
            };
            let loss = shutdown
                .join()
                .expect("shutdown caller reaped")
                .expect("automatic scoped terminal drain");
            let archive = execution_archive(&root, native.profile.owner);
            let original: Vec<_> = archive
                .world()
                .execution()
                .events()
                .iter()
                .map(|event| kinetra_platform::process::RetainedExecutionEvent { event: *event })
                .collect();
            assert_eq!(terminal.events, original);
            assert_eq!(loss.retained_events, original);
            assert!(terminal.stream_complete && loss.event_stream_complete && loss.reaped);
            assert_eq!(
                loss.last_event_sequence,
                loss.last_acknowledged_event_sequence
            );
            assert_eq!(loss.exit_class, ExitClass::ExitCode(2));
            assert!(matches!(
                terminal.receipt.termination(),
                kinetra_core::ExecutionTermination::Cancelled {
                    reason: kinetra_core::CancellationReason::Shutdown,
                    ..
                }
            ));
            assert!(
                matches!(loss.cleanup, CleanupStatus::Complete(value) if !value.socket_remove_failed && !value.runtime_directory_remove_failed)
            );
            assert_eq!(
                std::fs::read_dir(&runtime_root)
                    .expect("empty owned root")
                    .count(),
                0
            );
            std::fs::remove_dir(runtime_root).expect("exact owned root cleanup");
            continue;
        }
        if case == 1 {
            thread::sleep(Duration::from_millis(200));
            pending
                .cancellation_handle()
                .cancel()
                .expect("bounded cancellation request");
        }
        let outcome = if case == 0 {
            let result = pending.wait_outcome();
            if let Err(error) = &result {
                // Collect the actual child report before assertion unwinds ownership.
                // Diagnostics never substitute for receipt or physical evidence.
                let report = session.shutdown().expect("failed session monitor reaped");
                let _ = retain_world_session_failure(&root, case, &report);
                panic!("full World outcome rejected: {error:?}");
            }
            match result.expect("full World outcome") {
                kinetra_platform::process::SupervisedInvocationOutcome::Verified(receipt) => {
                    Ok(*receipt)
                }
                _ => panic!("actual completion must remain verified"),
            }
        } else {
            pending.wait()
        };
        if case == 0 {
            let receipt = outcome.expect("full independent profile before final ACK");
            let archive = execution_archive(&root, native.profile.owner);
            assert_eq!(
                receipt.events.iter().map(|e| e.event).collect::<Vec<_>>(),
                archive.world().execution().events()
            );
            assert!(receipt.stream_complete);
            assert!(matches!(
                session.invoke_world_outcome(request),
                Err(InvocationError::BudgetExhausted)
            ));
            let loss = session
                .shutdown()
                .expect("actual successful drain and reap");
            assert_eq!(loss.exit_class, ExitClass::Clean);
            assert!(loss.event_stream_complete && loss.reaped);
            assert_eq!(loss.retained_events, receipt.events);
            assert_eq!(
                loss.last_event_sequence,
                loss.last_acknowledged_event_sequence
            );
            assert!(
                matches!(loss.cleanup, CleanupStatus::Complete(value) if !value.socket_remove_failed && !value.runtime_directory_remove_failed)
            );
        } else {
            assert!(
                outcome.is_err(),
                "non-success must not invent a terminal receipt"
            );
            let loss = session.shutdown().expect("failed generation still reaped");
            if case == 6 {
                let retained = retain_world_session_failure(&root, case, &loss)
                    .expect("independent bounded diagnostic copy");
                for name in [
                    "visual-episode.pb",
                    "world-source.pb",
                    "calibration-source.pb",
                    "simulation.pb",
                    "world-session-preparation.pb",
                ] {
                    assert_eq!(
                        std::fs::read(retained.join(name)).expect("retained original"),
                        std::fs::read(root.join(name)).expect("unchanged original")
                    );
                }
                assert!(loss.diagnostic_counts_complete);
                assert!(
                    retain_world_session_failure(&root, case, &loss).is_none(),
                    "retained failure directory cannot be overwritten"
                );
                std::fs::remove_dir_all(retained)
                    .expect("remove only this test-owned diagnostic copy");
                eprintln!(
                    "native_visual_failure_capture=true original_child_report=true exact_original_files=true bounded_copy=true no_overwrite=true task_success=false"
                );
            }
            assert_ne!(loss.exit_class, ExitClass::Clean);
            assert!(loss.reaped);
            if case == 1 || case == 6 {
                let archive = execution_archive(&root, native.profile.owner);
                let events = archive.world().execution().events();
                let Err(InvocationError::Terminated(terminal)) = outcome else {
                    eprintln!(
                        "terminal_monitor_failure outcome={outcome:?} exit={:?} retained={} stderr={}",
                        loss.exit_class,
                        loss.retained_events.len(),
                        String::from_utf8_lossy(&loss.stderr_tail)
                    );
                    for event in &events[events.len().saturating_sub(30)..] {
                        eprintln!(
                            "terminal_monitor_failure seq={} payload={:?}",
                            event.sequence().get(),
                            event.payload()
                        );
                    }
                    panic!("complete independently checked terminal, not a transport failure")
                };
                let original: Vec<_> = events
                    .iter()
                    .map(|event| kinetra_platform::process::RetainedExecutionEvent {
                        event: *event,
                    })
                    .collect();
                assert!(loss.event_stream_complete && terminal.stream_complete);
                assert_eq!(loss.retained_events, original);
                assert_eq!(terminal.events, original);
                assert_eq!(
                    loss.last_event_sequence,
                    loss.last_acknowledged_event_sequence
                );
                let kinetra_core::ExecutionEventPayload::Terminal { receipt } =
                    events.last().expect("final original event").payload()
                else {
                    panic!("actual terminal")
                };
                assert_eq!(terminal.receipt, receipt);
                assert_eq!(loss.exit_class, ExitClass::ExitCode(2));
                if case == 1 {
                    assert!(events.iter().any(|e| matches!(e.payload(), kinetra_core::ExecutionEventPayload::Terminal { receipt } if matches!(receipt.termination(), kinetra_core::ExecutionTermination::Cancelled { reason: kinetra_core::CancellationReason::CallerRequested, .. }))));
                } else {
                    let deadline = events
                        .iter()
                        .find_map(|e| match e.payload() {
                            ExecutionEventPayload::WorldIntentProposed { proposal } => {
                                Some(proposal.deadline())
                            }
                            _ => None,
                        })
                        .expect("original independent request deadline");
                    assert!(
                        matches!(receipt.termination(),kinetra_core::ExecutionTermination::Failed{stage:kinetra_core::ExecutionStage::Policy,reason:kinetra_core::ExecutionFailureReason::DeadlineExceeded,occurred_at} if occurred_at.checked_duration_since(deadline).is_ok())
                    );
                    assert!(!events.iter().any(|e| matches!(
                        e.payload(),
                        ExecutionEventPayload::CancellationRequested { .. }
                            | ExecutionEventPayload::WatchdogExpired { .. }
                    )));
                    let example = std::env::var_os("KINETRA_VISUAL_REPLAY_EXAMPLE").map_or_else(
                        || {
                            binary
                                .parent()
                                .expect("debug")
                                .join("examples/episode_archive")
                        },
                        PathBuf::from,
                    );
                    let replay = std::process::Command::new(example)
                        .arg("--visual")
                        .arg(root.join("visual-episode.pb"))
                        .arg("--trust")
                        .arg(root.join("simulation.pb"))
                        .output()
                        .expect("independent SDK executable");
                    assert!(
                        replay.status.success(),
                        "{}",
                        String::from_utf8_lossy(&replay.stderr)
                    );
                    let text = String::from_utf8(replay.stdout).expect("SDK text");
                    assert!(
                        text.contains("visual_replay=Terminal")
                            && text.contains("DeadlineExceeded"),
                        "{text}"
                    );
                    let original = replay_original_files(&root);
                    let rerun = std::process::Command::new(&binary)
                        .arg("--vision-sim-replay")
                        .arg(root.join("simulation.pb"))
                        .args([&arguments[1], &arguments[2]])
                        .arg(&root)
                        .output()
                        .expect("actual offline worker");
                    assert!(
                        rerun.status.success(),
                        "{}",
                        String::from_utf8_lossy(&rerun.stderr)
                    );
                    let text = String::from_utf8(rerun.stdout).expect("offline text");
                    assert!(
                        text.contains("archived_physical_phase=Terminal")
                            && text.contains("complete_probability_bits=4096")
                            && text.contains("new_execution=unavailable"),
                        "{text}"
                    );
                    assert_eq!(replay_original_files(&root), original);
                    eprintln!(
                        "native_visual_offline_terminal_replay=true original_deadline_failure=true actual_native_rerun=true probability_bits=4096 historical_phase_terminal=true source_unchanged=true task_success=false"
                    );
                }

                assert!(
                    events
                        .iter()
                        .rev()
                        .find_map(|e| match e.payload() {
                            kinetra_core::ExecutionEventPayload::Observed { observation } =>
                                Some(observation.velocity().is_stationary()),
                            _ => None,
                        })
                        .expect("original stationary feedback")
                );
            } else {
                assert!(loss.retained_events.is_empty() && !loss.event_stream_complete);
                assert_eq!(
                    std::fs::read(root.join("world-session-preparation.pb"))
                        .expect("original preserved"),
                    b"existing-original"
                );
                assert!(
                    !root.join("visual-episode.pb").exists(),
                    "no physical execution was admitted"
                );
            }
        }
        assert_eq!(
            std::fs::read_dir(&runtime_root)
                .expect("endpoint root")
                .count(),
            0
        );
        std::fs::remove_dir(runtime_root).expect("empty owned root");
    }
    eprintln!(
        "native_visual_task_deadline_monitor=true actual_supervisor=true original_request=true actual_monotonic=true no_cancellation=true live_session=true typed_failed_receipt=true complete_original_events=true exact_final_ack=true stationary_archive=true independent_sdk_terminal=true terminal_exit=non_success reaped=true"
    );
    eprintln!(
        "native_visual_terminal_monitor=true actual_supervisor=true independent_policy=true actual_shutdown=true complete_original_events=true exact_final_ack=true typed_terminal=true verified_only_error=true stationary_archive=true terminal_exit=non_success automatic_drain=true reaped=true"
    );
    eprintln!(
        "native_visual_worker_session=true actual_supervisor=true independent_launch=true checked_handshake=true wrong_launch_scope_rejected=true entity_only=true frozen_pre_admission=true final_profile_before_ack=true original_archive_equal=true continuous_heartbeat=true cancellation_error=true stationary_terminal_archive=true original_file_preserved=true startup_failure_reaped=true independent_template_substitution_rejected=true successful_drain=true exact_endpoint_cleanup=true"
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "independent policy and final mutation matrix keeps all original terminal witnesses"
)]
fn outcome_terminal_policy_matrix(
    events: &[kinetra_platform::process::RetainedExecutionEvent],
    expected: &kinetra_platform::process::WorldSessionEvidenceExpectation,
    cause: kinetra_platform::process::WorldSessionStopCause,
    receipt: kinetra_core::ExecutionTerminalReceipt,
) {
    use kinetra_platform::process::{
        WorldSessionOutcomeEvidenceReceiver as R, WorldSessionOutcomeReceipt as O,
        WorldSessionReceiverRejection as E, WorldSessionStopCause as C,
        WorldSessionStopPolicy as P,
    };
    use kinetra_protocol::{FrameReader, FrameWriter, MessageKind};
    let correlation = kinetra_core::CorrelationId::new(7).expect("independent call");
    for policy in [
        P::WatchdogOnly,
        P::CallerCancellation,
        P::Shutdown,
        P::CallerCancellationAndShutdown,
    ] {
        let allowed = match cause {
            C::WatchdogExpired | C::TaskDeadlineExceeded => true,
            C::Cancellation(CancellationReason::CallerRequested) => matches!(
                policy,
                P::CallerCancellation | P::CallerCancellationAndShutdown
            ),
            C::Cancellation(CancellationReason::Shutdown) => {
                matches!(policy, P::Shutdown | P::CallerCancellationAndShutdown)
            }
            C::Cancellation(_) => false,
        };
        for mutation in 0..4 {
            let mut bytes = Vec::new();
            let mut writer = FrameWriter::new(
                expected.world.trust.runtime,
                expected.world.trust.generation,
            );
            for (index, chunk) in events.chunks(13).enumerate() {
                let mut batch = world_batch(chunk);
                if (index + 1) * 13 >= events.len() {
                    batch.non_success_receipt =
                        Some(kinetra_protocol::encode_terminal_receipt(receipt));
                    match mutation {
                        1 => batch.non_success_receipt = None,
                        2 => {
                            batch.terminal_receipt =
                                Some(kinetra_protocol::wire::VerifiedMotionReceipt::default());
                        }
                        3 => {
                            batch
                                .non_success_receipt
                                .as_mut()
                                .expect("original receipt")
                                .execution_id = 999_u128.to_be_bytes().to_vec();
                        }
                        _ => {}
                    }
                }
                writer
                    .write(
                        &mut bytes,
                        MessageKind::ExecutionEventBatch,
                        correlation,
                        &batch,
                    )
                    .expect("bounded original frame");
            }
            let mut reader = FrameReader::new(
                expected.world.trust.runtime,
                expected.world.trust.generation,
            );
            let mut input = std::io::Cursor::new(bytes);
            let mut receiver =
                R::new(*expected, correlation, policy).expect("frozen independent policy");
            for (index, _) in events.chunks(13).enumerate() {
                let prefix = receiver.retained().to_vec();
                let frame = reader
                    .read(&mut input, MessageKind::ExecutionEventBatch)
                    .expect("validated original frame");
                let result = receiver.retain_frame(frame);
                if (index + 1) * 13 >= events.len() {
                    if mutation == 0 && allowed {
                        let result = result.expect("original permitted complete Stop");
                        assert!(
                            matches!(result.receipt, Some(O::Terminated(actual)) if actual == receipt)
                        );
                        assert_eq!(receiver.retained(), events);
                        assert!(matches!(
                            receiver.retain_frame(world_received_frame(
                                expected.world.trust.runtime,
                                expected.world.trust.generation,
                                correlation,
                                MessageKind::ExecutionEventBatch,
                                &world_batch(&events[..1])
                            )),
                            Err(E::Completed)
                        ));
                    } else {
                        assert!(matches!(result, Err(E::Evidence(_))));
                        assert_eq!(receiver.retained(), prefix);
                        assert!(matches!(
                            receiver.retain_frame(world_received_frame(
                                expected.world.trust.runtime,
                                expected.world.trust.generation,
                                correlation,
                                MessageKind::ExecutionEventBatch,
                                &world_batch(&events[..1])
                            )),
                            Err(E::Poisoned)
                        ));
                    }
                } else {
                    assert!(result.expect("original prefix").receipt.is_none());
                }
            }
        }
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "success under four independently frozen policies and reader-reset scope rejection are assessed together"
)]
fn native_visual_outcome_receiver_accepts_actual_success_after_authorized_stop_requests() {
    use kinetra_platform::process::{
        WorldSessionOutcomeEvidenceReceiver as R, WorldSessionOutcomeReceipt as O,
        WorldSessionReceiverRejection as E, WorldSessionStopPolicy as P,
    };
    use kinetra_protocol::{FrameReader, FrameWriter, MessageKind};
    let Some(fixture) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let expected = fixture.session.expect("original independent scope");
    let correlation = kinetra_core::CorrelationId::new(7).expect("original call");
    for policy in [
        P::WatchdogOnly,
        P::CallerCancellation,
        P::Shutdown,
        P::CallerCancellationAndShutdown,
    ] {
        let mut bytes = Vec::new();
        let mut writer = FrameWriter::new(
            expected.world.trust.runtime,
            expected.world.trust.generation,
        );
        for (index, chunk) in fixture.events.chunks(13).enumerate() {
            let mut batch = world_batch(chunk);
            if (index + 1) * 13 >= fixture.events.len() {
                batch.terminal_receipt = Some(kinetra_protocol::encode_verified_motion_receipt(
                    &fixture.receipt,
                ));
            }
            writer
                .write(
                    &mut bytes,
                    MessageKind::ExecutionEventBatch,
                    correlation,
                    &batch,
                )
                .expect("original success frame");
        }
        let mut receiver =
            R::new(expected, correlation, policy).expect("policy frozen before receipt");
        let mut reader = FrameReader::new(
            expected.world.trust.runtime,
            expected.world.trust.generation,
        );
        let mut input = std::io::Cursor::new(bytes);
        for (index, _) in fixture.events.chunks(13).enumerate() {
            let result = receiver
                .retain_frame(
                    reader
                        .read(&mut input, MessageKind::ExecutionEventBatch)
                        .expect("original frame"),
                )
                .expect("actual completion can win the race");
            if (index + 1) * 13 >= fixture.events.len() {
                assert!(
                    matches!(result.receipt, Some(O::Verified(receipt)) if *receipt == fixture.receipt)
                );
            } else {
                assert!(result.receipt.is_none());
            }
        }
        assert_eq!(receiver.retained(), fixture.events);
        assert!(matches!(
            receiver.retain_frame(world_received_frame(
                expected.world.trust.runtime,
                expected.world.trust.generation,
                correlation,
                MessageKind::ExecutionEventBatch,
                &world_batch(&fixture.events[..1])
            )),
            Err(E::Completed)
        ));
    }
    let mut changed = expected;
    changed.heartbeat_window = Duration::from_millis(99);
    assert!(matches!(
        R::new(changed, correlation, P::WatchdogOnly),
        Err(E::Configuration)
    ));
    for mutation in 0..5 {
        let mut receiver = R::new(expected, correlation, P::CallerCancellationAndShutdown)
            .expect("independent policy");
        let mut runtime = expected.world.trust.runtime;
        let mut generation = expected.world.trust.generation;
        let mut call = correlation;
        let mut kind = MessageKind::ExecutionEventBatch;
        if mutation == 4 {
            receiver
                .retain_frame(world_received_frame(
                    runtime,
                    generation,
                    call,
                    kind,
                    &world_batch(&fixture.events[..13]),
                ))
                .expect("original prefix");
        }
        match mutation {
            0 => runtime = kinetra_core::RuntimeId::new(999).expect("foreign"),
            1 => generation = kinetra_core::RuntimeGenerationId::new(999).expect("foreign"),
            2 => call = kinetra_core::CorrelationId::new(999).expect("foreign"),
            3 => kind = MessageKind::EvidenceAck,
            _ => {}
        }
        let prefix = receiver.retained().to_vec();
        assert_eq!(
            receiver
                .retain_frame(world_received_frame(
                    runtime,
                    generation,
                    call,
                    kind,
                    &world_batch(&fixture.events[..13])
                ))
                .expect_err("no ACK token"),
            if mutation == 4 {
                E::FrameOrder
            } else {
                E::FrameScope
            }
        );
        assert_eq!(receiver.retained(), prefix);
    }
    eprintln!(
        "native_visual_outcome_success=true actual_owner_success=true independent_four_policies=true completion_wins=true unchanged_original_events=true final_atomic=true sealed=true configuration=true header_scope=true reader_reset=true injected_control_time=true"
    );
}

fn assert_original_visual_event_inspection(
    replay_executable: &std::path::Path,
    root: &std::path::Path,
    archive: &kinetra_protocol::VisualEpisodeArchive<4096, 3, 4, 1>,
) {
    use std::process::Command;
    let details = Command::new(replay_executable)
        .arg("--visual")
        .arg(root.join("visual-episode.pb"))
        .arg("--trust")
        .arg(root.join("simulation.pb"))
        .arg("--events")
        .output()
        .expect("independent original event inspection");
    assert!(
        details.status.success(),
        "{}",
        String::from_utf8_lossy(&details.stderr)
    );
    let details = String::from_utf8(details.stdout).expect("event text");
    let streams = [
        ("World", archive.world().source().events()),
        ("Calibration", archive.calibration().events()),
        ("Physical", archive.world().execution().events()),
    ];
    let rows: Vec<_> = details
        .lines()
        .filter(|line| line.starts_with("event_stream="))
        .collect();
    let expected: Vec<_> = streams
        .iter()
        .flat_map(|(stream, events)| events.iter().map(move |event| (*stream, event)))
        .collect();
    assert_eq!(rows.len(), expected.len());
    for (row, (stream, event)) in rows.iter().zip(&expected) {
        assert_eq!(
            *row,
            format!(
                "event_stream={stream} sequence={} event_id={} episode={} execution={} recorded_clock={:?} recorded_nanos={} evidence_clock={:?} evidence_nanos={} kind={:?} payload={:?}",
                event.sequence().get(),
                event.event_id(),
                event.episode_id(),
                event.execution_id(),
                event.recorded_at().domain(),
                event.recorded_at().as_nanos(),
                event.evidence_at().domain(),
                event.evidence_at().as_nanos(),
                event.kind(),
                event.payload_ref()
            )
        );
    }
    assert!(details.ends_with(&format!(
        "events_complete=true original_events={}\n",
        expected.len()
    )));
    eprintln!(
        "native_visual_original_events=true actual_supervisor_recording=true independent_sdk=true every_original_event=true both_original_times=true original_clocks=true causal_ids=true original_stream_order=true complete_tail=true"
    );
}

#[test]
fn native_visual_supervisor_entry_executes_entity_archives_and_replays_without_overwrite() {
    use std::process::Command;
    let Some((native, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    finish(task, client);
    let debug = std::env::current_exe()
        .expect("test executable")
        .parent()
        .expect("deps")
        .parent()
        .expect("debug")
        .to_path_buf();
    let supervisor = debug.join("kinetra-supervisor");
    let worker = debug.join("kinetra-worker");
    let root = native.path.join("supervisor-entry-recording");
    let paths = visual_file_arguments(&native, &root, "validation_00.rgb");
    let invoke = |paths: &[String]| {
        Command::new(&supervisor)
            .arg("--vision-sim")
            .arg(&worker)
            .args(paths)
            .output()
            .expect("actual supervisor executable")
    };
    let result = invoke(&paths);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8(result.stdout).expect("supervisor text");
    for expected in [
        "visual_execution=Verified",
        "stationary=true",
        "exit=Clean",
        "reaped=true",
        "stream_complete=true",
        "final_ack=true",
    ] {
        assert!(stdout.contains(expected), "{stdout}");
    }
    let original = std::fs::read(root.join("visual-episode.pb")).expect("original archive");
    let archive = execution_archive(&root, native.profile.owner);
    assert!(!archive.world().execution().events().is_empty());
    let replay_executable = std::env::var_os("KINETRA_VISUAL_REPLAY_EXAMPLE")
        .map_or_else(|| debug.join("examples/episode_archive"), PathBuf::from);
    let replay = Command::new(&replay_executable)
        .arg("--visual")
        .arg(root.join("visual-episode.pb"))
        .arg("--trust")
        .arg(root.join("simulation.pb"))
        .output()
        .expect("independent SDK executable");
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
    assert_original_visual_event_inspection(&replay_executable, &root, &archive);
    let replay = String::from_utf8(replay.stdout).expect("SDK text");
    for expected in [
        "visual_replay=Completed",
        "world_events=3 calibration_events=1",
        "verification=Some(Verified)",
    ] {
        assert!(replay.contains(expected), "{replay}");
    }
    let rejected = invoke(&paths);
    assert_eq!(rejected.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&rejected.stdout).contains("visual_execution=Verified"));
    assert_eq!(
        std::fs::read(root.join("visual-episode.pb")).expect("preserved"),
        original
    );
    let mut bad_paths = paths;
    bad_paths[2] = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../kinetra-onnx/resources/visual_landmark_v1/reject_input_shape.onnx")
        .to_string_lossy()
        .into_owned();
    let failed_root = native.path.join("supervisor-entry-failed");
    bad_paths[4] = failed_root.to_string_lossy().into_owned();
    let rejected = invoke(&bad_paths);
    assert_eq!(rejected.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&rejected.stdout).contains("visual_execution=Verified"));
    assert!(!failed_root.join("visual-episode.pb").exists());
    eprintln!(
        "native_visual_supervisor_entry=true actual_executable=true independent_template=true entity_only=true verified=true stationary=true clean_reaped=true complete_original_ack=true three_stream_archive=true independent_sdk_completed=true no_overwrite=true invalid_model_no_success=true"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "original task-boundary, normal Stop, cause substitution and frozen four-policy evidence matrices form one native transaction"
)]
fn native_visual_task_deadline_session_preserves_actual_failed_stop() {
    use crate::vision_motion::WorldSessionScope;
    use kinetra_platform::process::{
        LaneCapacity, WorldPreparedEvidence, WorldSessionEvidenceExpectation,
        WorldSessionStopCause as Cause, bounded_lane,
        validate_terminal_world_session_evidence as validate,
    };
    let Some(success) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let stop_poll = success
        .events
        .iter()
        .filter(|e| e.event.kind() == kinetra_core::ExecutionEventKind::WorldCommandPrepared)
        .count()
        * 2;
    for case in 0..13 {
        let Some((native, mut owner, directory)) = local_execution_fixture() else {
            return;
        };
        let at = crate::app::control_timestamp(native.origin, native.clock);
        let context = local_context(at);
        let source = kinetra_protocol::WorldSourceArchive::<3>::read_from(
            &mut File::open(directory.join("world-source.pb")).expect("original source"),
        )
        .expect("source");
        let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
            &mut File::open(directory.join("calibration-source.pb")).expect("original calibration"),
            native.profile.owner,
        )
        .expect("calibration");
        let request = owner
            .propose_request(
                kinetra_protocol::WorldMoveToInvocationRequest::new(
                    native.profile.visual.entity,
                    if (2..5).contains(&case) {
                        4_000_000_000
                    } else {
                        100_000_000
                    },
                )
                .expect("original task"),
                context,
            )
            .expect("proposal");
        let authority = kinetra_core::AuthorityEvaluation::new(
            kinetra_core::AuthorityId::from_u128(0xfd66),
            context.principal,
            kinetra_core::CapabilityId::from_u128(0xfd50),
            DeviceId::from_u128(0xfd01),
            at,
            owner.selected(at).expect("source").record().valid_until(),
        )
        .expect("original grant");
        let heartbeat_window = Duration::from_secs(if (2..5).contains(&case) { 5 } else { 1 });
        let lease_until = at.checked_add(heartbeat_window).expect("original lease");
        let scope = WorldSessionScope::new(
            authority,
            kinetra_runtime::SessionLease::new(context.session, at, lease_until).expect("lease"),
        )
        .expect("scope");
        let expected = WorldSessionEvidenceExpectation {
            world: WorldPreparedEvidence::new(native.profile, native.clock, &source, &calibration)
                .expect("independent source")
                .bind(
                    request.proposal(),
                    DeviceId::from_u128(0xfd01),
                    crate::motion::BODY,
                    kinetra_core::PermitUseLimit::new(402).expect("finite permit"),
                )
                .expect("scope"),
            authority,
            heartbeat_at: at,
            lease_until,
            heartbeat_window,
        };
        let (critical, critical_rx) = bounded_lane(LaneCapacity::new(1).expect("bounded critical"));
        let mut critical = Some(critical);
        let (mut heartbeat, heartbeat_rx) =
            bounded_lane(LaneCapacity::new(1).expect("bounded lease"));
        let inbox = crate::vision_motion::WorldControlInbox::new(
            critical_rx,
            heartbeat_rx,
            scope,
            heartbeat_window,
        )
        .expect("independent ingress");
        let tick = std::cell::Cell::new(at.as_nanos());
        let mut polls = 0;
        assert!(
            owner
                .run_ingress_controlled(
                    &request,
                    inbox,
                    || {
                        polls += 1;
                        if (2..5).contains(&case) && polls == stop_poll + 1 + usize::from(case >= 3)
                        {
                            tick.set(request.proposal().deadline().as_nanos());
                            if case == 4 {
                                let received = Timestamp::from_nanos(at.domain(), tick.get());
                                assert!(
                                    heartbeat
                                        .push(crate::transport::LeaseHeartbeat {
                                            session_id: context.session,
                                            received_at: received,
                                        })
                                        .is_ok()
                                );
                            }
                        }
                        let secondary_poll = match case {
                            5 | 7 | 8 | 9 => polls == 5,
                            6 | 10 => polls == 6,
                            11 | 12 => matches!(polls, 5 | 6),
                            _ => false,
                        };
                        if secondary_poll {
                            tick.set(tick.get() + 1);
                            if case >= 9 && !(case == 12 && polls == 6) {
                                assert!(
                                    heartbeat
                                        .push(crate::transport::LeaseHeartbeat {
                                            session_id: context.session,
                                            received_at: Timestamp::from_nanos(
                                                at.domain(),
                                                tick.get()
                                            ),
                                        })
                                        .is_ok()
                                );
                            } else if case == 8 {
                                drop(critical.take());
                            } else {
                                let command = if case == 7 {
                                    crate::transport::CriticalCommand::Shutdown {
                                        correlation: kinetra_core::CorrelationId::new(7)
                                            .expect("original management"),
                                    }
                                } else {
                                    crate::transport::CriticalCommand::Cancel {
                                        invocation_id: context.invocation,
                                    }
                                };
                                assert!(
                                    critical
                                        .as_mut()
                                        .expect("trusted ingress")
                                        .push(command)
                                        .is_ok()
                                );
                            }
                        }
                        Timestamp::from_nanos(at.domain(), tick.get())
                    },
                    || tick.set(
                        tick.get()
                            + if (2..5).contains(&case) {
                                10_000_000
                            } else {
                                100_000_000 + u64::from(case == 1)
                            }
                    ),
                )
                .is_err()
        );
        owner
            .persist_execution(&directory)
            .expect("original terminal three-stream replay");
        let archive = execution_archive(&directory, native.profile.owner);
        let events: Vec<_> = archive
            .world()
            .execution()
            .events()
            .iter()
            .map(|e| kinetra_platform::process::RetainedExecutionEvent { event: *e })
            .collect();
        assert_stationary_archive(&archive);
        let ExecutionEventPayload::Terminal { receipt } =
            events.last().expect("original final").event.payload()
        else {
            panic!("terminal")
        };
        assert_eq!(
            owner
                .terminal_delivery_receipt()
                .expect("complete original deadline Stop must be deliverable"),
            receipt
        );
        validate(&events, &expected, Cause::TaskDeadlineExceeded, receipt)
            .expect("independent task proof");
        assert!(
            matches!(receipt.termination(),kinetra_core::ExecutionTermination::Failed {stage,reason:kinetra_core::ExecutionFailureReason::DeadlineExceeded,occurred_at} if stage==if (2..5).contains(&case) {kinetra_core::ExecutionStage::Supervisor} else {kinetra_core::ExecutionStage::Policy} && occurred_at.checked_duration_since(request.proposal().deadline()).is_ok())
        );
        assert!(!events.iter().any(|e| matches!(
            e.event.payload(),
            ExecutionEventPayload::WatchdogExpired { .. }
        )));
        let secondary = events
            .iter()
            .filter(|e| e.event.kind() == kinetra_core::ExecutionEventKind::CancellationRequested)
            .count();
        assert_eq!(secondary, usize::from((5..9).contains(&case) || case == 12));
        if case >= 5 {
            assert_eq!(
                events
                    .iter()
                    .filter(|e| e.event.kind()
                        == kinetra_core::ExecutionEventKind::WorldCommandPrepared)
                    .count(),
                2
            );
            assert_eq!(
                events
                    .iter()
                    .filter(|e| e.event.kind() == kinetra_core::ExecutionEventKind::PermitUsed)
                    .count(),
                2
            );
        }
        if secondary > 0 {
            let index = events.len() - if matches!(case, 6 | 12) { 3 } else { 4 };
            assert!(
                matches!(events[index].event.payload(),ExecutionEventPayload::CancellationRequested{reason,disposition:kinetra_core::CancellationDisposition::AlreadyStopping,..} if reason==if case==7 {CancellationReason::Shutdown} else if case==8 {CancellationReason::SessionEnded} else {CancellationReason::CallerRequested})
            );
        }
        if (2..5).contains(&case) {
            let stops = events
                .iter()
                .filter(|e| {
                    matches!(
                        e.event.payload(),
                        ExecutionEventPayload::WorldCommandPrepared {
                            action: MotionAction::Stop,
                            ..
                        }
                    )
                })
                .count();
            assert_eq!(
                stops, 2,
                "normal Stop and independently permitted deadline Stop"
            );
            assert!(events.len() >= 32);
        }
        assert_eq!(
            events
                .iter()
                .filter(|e| e.event.kind() == kinetra_core::ExecutionEventKind::WatchdogHeartbeat)
                .count(),
            if case == 11 {
                2
            } else {
                usize::from(matches!(case, 4 | 9 | 10 | 12))
            }
        );
        terminal_receiver_socket(
            &events,
            &expected,
            Cause::TaskDeadlineExceeded,
            receipt,
            false,
        );
        outcome_terminal_policy_matrix(&events, &expected, Cause::TaskDeadlineExceeded, receipt);
        for end in 0..events.len() {
            assert!(
                validate(
                    &events[..end],
                    &expected,
                    Cause::TaskDeadlineExceeded,
                    receipt
                )
                .is_err()
            );
        }
        for cause in [
            Cause::WatchdogExpired,
            Cause::Cancellation(CancellationReason::CallerRequested),
            Cause::Cancellation(CancellationReason::Shutdown),
        ] {
            assert!(validate(&events, &expected, cause, receipt).is_err());
        }
        task_deadline_substitution_rejections(&events, &expected, receipt);
        if secondary > 0 {
            secondary_stop_substitution_rejections(
                &events,
                &expected,
                receipt,
                matches!(case, 6 | 12),
            );
        }
        if case >= 9 {
            deadline_stop_heartbeat_rejections(&events, &expected, receipt);
        }
    }
    eprintln!(
        "native_visual_deadline_stop_heartbeat=true bounded_ingress=true before_observation=true after_observation=true both_boundaries=true heartbeat_then_cancel=true original_deadline_failure=true original_lease_rules=true no_grant_extension=true exact_permits=true original_receipt=true sender_eligible=true original_socket_ack=true four_policies=true atomic_final=true three_stream_replay=true foreign_renewal_rejected=true injected_control_time=true"
    );
    eprintln!(
        "native_visual_secondary_stop=true bounded_ingress=true original_deadline_failure=true caller_before_observation=true caller_after_observation=true shutdown=true producer_loss=true one_reserved_stop=true exact_permits=true original_receipt=true sender_eligible=true original_socket_ack=true four_policies=true atomic_final=true three_stream_replay=true stale_feedback_rejected=true substituted_lifecycle_rejected=true injected_control_time=true"
    );
    eprintln!(
        "native_visual_task_deadline=true bounded_ingress=true original_task_boundary=true after_boundary=true live_lease=true policy_failure=true verification_failure=true normal_stop_before_observation=true normal_stop_after_observation=true valid_renewal=true independent_reserved_stop=true actual_stationary=true original_receipt=true sender_eligible=true original_socket_ack=true four_policies=true atomic_final=true three_stream_replay=true injected_control_time=true"
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "deadline, receipt, source and physical counterexamples preserve the independently retained original history"
)]
fn task_deadline_substitution_rejections(
    events: &[kinetra_platform::process::RetainedExecutionEvent],
    expected: &kinetra_platform::process::WorldSessionEvidenceExpectation,
    receipt: kinetra_core::ExecutionTerminalReceipt,
) {
    use kinetra_platform::process::{
        WorldSessionStopCause as Cause, validate_terminal_world_session_evidence as validate,
    };
    let cause = events
        .iter()
        .rposition(|event| event.event.kind() == kinetra_core::ExecutionEventKind::DeadlineExceeded)
        .expect("original task failure location");
    let ExecutionEventPayload::DeadlineExceeded {
        stage,
        deadline_at,
        detected_at,
    } = events[cause].event.payload()
    else {
        panic!("original task cause")
    };
    for case in 0..if stage == kinetra_core::ExecutionStage::Supervisor {
        12
    } else {
        9
    } {
        let mut changed = events.to_vec();
        let mut outcome = receipt;
        let mut checked = *expected;
        if case < 3 {
            let payload = ExecutionEventPayload::DeadlineExceeded {
                stage: if case == 0 {
                    kinetra_core::ExecutionStage::Permit
                } else {
                    stage
                },
                deadline_at: if case == 1 {
                    deadline_at
                        .checked_add(Duration::from_nanos(1))
                        .expect("substituted task")
                } else {
                    deadline_at
                },
                detected_at: if case == 2 {
                    Timestamp::from_nanos(detected_at.domain(), deadline_at.as_nanos() - 1)
                } else {
                    detected_at
                },
            };
            replace_world_event(&mut changed, cause, &payload);
        } else if case == 3 {
            outcome = kinetra_core::ExecutionTerminalReceipt::new(
                receipt.execution_id(),
                receipt.intent_id(),
                kinetra_core::ExecutionTermination::Cancelled {
                    reason: CancellationReason::CallerRequested,
                    occurred_at: detected_at,
                },
                receipt.recorded_at(),
            )
            .expect("false cancellation");
            let last = changed.len() - 1;
            replace_world_event(
                &mut changed,
                last,
                &ExecutionEventPayload::Terminal { receipt: outcome },
            );
        } else if case == 4 {
            let index = changed
                .iter()
                .rposition(|e| e.event.kind() == kinetra_core::ExecutionEventKind::Observed)
                .expect("actual feedback");
            let ExecutionEventPayload::Observed { observation } = changed[index].event.payload()
            else {
                panic!("actual final feedback")
            };
            let velocity = events
                .iter()
                .find_map(|e| match e.event.payload() {
                    ExecutionEventPayload::WorldCommandPrepared {
                        action: MotionAction::ApplyVelocity { velocity },
                        ..
                    } => Some(velocity),
                    _ => None,
                })
                .expect("moving command");
            replace_world_event(
                &mut changed,
                index,
                &ExecutionEventPayload::Observed {
                    observation: kinetra_core::MotionObservation::new(
                        observation.device_id(),
                        observation.observed_at(),
                        observation.pose(),
                        velocity,
                    ),
                },
            );
        } else if case == 5 {
            let index = changed
                .iter()
                .rposition(|e| {
                    e.event.kind() == kinetra_core::ExecutionEventKind::WorldCommandPrepared
                })
                .expect("actual Stop");
            let ExecutionEventPayload::WorldCommandPrepared {
                intent_id,
                action_id,
                target,
                action,
                prepared_at,
            } = changed[index].event.payload()
            else {
                panic!("actual Stop")
            };
            replace_world_event(
                &mut changed,
                index,
                &ExecutionEventPayload::WorldCommandPrepared {
                    intent_id,
                    action_id,
                    target: PlanarPose::new(target.frame(), 1.0, 1.0, 0.0).expect("foreign target"),
                    action,
                    prepared_at,
                },
            );
        } else if case == 6 {
            checked.lease_until = deadline_at;
        } else if case == 7 {
            outcome = kinetra_core::ExecutionTerminalReceipt::new(
                receipt.execution_id(),
                receipt.intent_id(),
                kinetra_core::ExecutionTermination::Failed {
                    stage,
                    reason: kinetra_core::ExecutionFailureReason::PolicyFailed,
                    occurred_at: detected_at,
                },
                receipt.recorded_at(),
            )
            .expect("foreign failure category");
            let last = changed.len() - 1;
            replace_world_event(
                &mut changed,
                last,
                &ExecutionEventPayload::Terminal { receipt: outcome },
            );
        } else if case == 8 {
            replace_world_event(
                &mut changed,
                cause + 1,
                &ExecutionEventPayload::FallbackStarted {
                    action_id: kinetra_core::ActionId::from_u128(999),
                    trigger: kinetra_core::FallbackTrigger::WatchdogExpired,
                    orphan_behavior: kinetra_core::OrphanBehavior::ControlledStop,
                    started_at: detected_at,
                },
            );
        }
        if case >= 9 {
            let index = if case == 9 {
                cause - 2
            } else if case == 10 {
                cause - 1
            } else {
                cause
                    - if events[cause - 3].event.kind()
                        == kinetra_core::ExecutionEventKind::WatchdogHeartbeat
                    {
                        7
                    } else {
                        6
                    }
            };
            let payload = match changed[index].event.payload() {
                ExecutionEventPayload::WorldMotionChecked { check, .. } => {
                    ExecutionEventPayload::WorldMotionChecked {
                        intent_id: kinetra_core::IntentId::from_u128(999),
                        check,
                    }
                }
                ExecutionEventPayload::VisualMotionChecked { check, .. } => {
                    ExecutionEventPayload::VisualMotionChecked {
                        intent_id: kinetra_core::IntentId::from_u128(999),
                        check,
                    }
                }
                ExecutionEventPayload::WorldCommandPrepared {
                    intent_id,
                    action_id,
                    target,
                    prepared_at,
                    ..
                } => ExecutionEventPayload::WorldCommandPrepared {
                    intent_id,
                    action_id,
                    target,
                    prepared_at,
                    action: MotionAction::ApplyVelocity {
                        velocity: kinetra_core::PlanarVelocity::new(
                            expected.world.body_frame,
                            0.0,
                            0.0,
                            0.0,
                        )
                        .expect("stationary moving-family substitution"),
                    },
                },
                _ => panic!("original final verification or ordinary Stop witness"),
            };
            replace_world_event(&mut changed, index, &payload);
        }
        assert!(
            validate(&changed, &checked, Cause::TaskDeadlineExceeded, outcome).is_err(),
            "deadline substitution {case}"
        );
    }
}

// Preserve the actual deadline receipt while falsifying only secondary evidence.
fn secondary_stop_substitution_rejections(
    events: &[kinetra_platform::process::RetainedExecutionEvent],
    expected: &kinetra_platform::process::WorldSessionEvidenceExpectation,
    receipt: kinetra_core::ExecutionTerminalReceipt,
    after_observation: bool,
) {
    use kinetra_core::CancellationDisposition as D;
    use kinetra_platform::process::{
        WorldSessionStopCause as Cause, validate_terminal_world_session_evidence as validate,
    };
    let index = events.len() - if after_observation { 3 } else { 4 };
    let ExecutionEventPayload::CancellationRequested {
        reason,
        requested_at,
        ..
    } = events[index].event.payload()
    else {
        panic!("original secondary lifecycle");
    };
    for case in 0..6 {
        let mut changed = events.to_vec();
        let disposition = match case {
            0 => D::ControlledStop,
            1 => D::AdoptedStop {
                action_id: kinetra_core::ActionId::from_u128(999),
            },
            _ => D::AlreadyStopping,
        };
        replace_world_event(
            &mut changed,
            index,
            &ExecutionEventPayload::CancellationRequested {
                reason: if case == 2 {
                    CancellationReason::Superseded
                } else {
                    reason
                },
                disposition,
                requested_at: if case == 3 {
                    Timestamp::from_nanos(requested_at.domain(), requested_at.as_nanos() - 1)
                } else {
                    requested_at
                },
            },
        );
        if case == 4 {
            // Sequence and causal identity remain original; a second lifecycle
            // event cannot substitute the actual stationary observation.
            let duplicate_index = events.len() - if after_observation { 4 } else { 3 };
            let duplicate_at = changed[duplicate_index].event.recorded_at();
            replace_world_event(
                &mut changed,
                duplicate_index,
                &ExecutionEventPayload::CancellationRequested {
                    reason,
                    disposition: D::AlreadyStopping,
                    requested_at: duplicate_at,
                },
            );
        } else if case == 5 {
            let observation_index = events.len() - if after_observation { 4 } else { 3 };
            let ExecutionEventPayload::Observed { observation } =
                events[observation_index].event.payload()
            else {
                panic!("actual feedback");
            };
            let sampled_at = Timestamp::from_nanos(
                requested_at.domain(),
                if after_observation {
                    requested_at.as_nanos() + 1
                } else {
                    requested_at.as_nanos() - 1
                },
            );
            let payload = ExecutionEventPayload::Observed {
                observation: kinetra_core::MotionObservation::new(
                    observation.device_id(),
                    sampled_at,
                    observation.pose(),
                    observation.velocity(),
                ),
            };
            if after_observation {
                // A future sample is already structurally impossible at the
                // original record time; prove that rejection at its actual gate.
                let original = events[observation_index].event;
                assert!(
                    kinetra_core::ExecutionEvent::new(
                        original.event_id(),
                        original.episode_id(),
                        original.execution_id(),
                        original.sequence(),
                        original.recorded_at(),
                        payload
                    )
                    .is_err()
                );
                continue;
            }
            replace_world_event(&mut changed, observation_index, &payload);
        }
        assert!(
            validate(&changed, expected, Cause::TaskDeadlineExceeded, receipt).is_err(),
            "secondary Stop substitution {case}, after_observation={after_observation}"
        );
    }
}

fn deadline_stop_heartbeat_rejections(
    events: &[kinetra_platform::process::RetainedExecutionEvent],
    expected: &kinetra_platform::process::WorldSessionEvidenceExpectation,
    receipt: kinetra_core::ExecutionTerminalReceipt,
) {
    use kinetra_platform::process::{
        WorldSessionStopCause as Cause, validate_terminal_world_session_evidence as validate,
    };
    let cause = events
        .iter()
        .rposition(|e| e.event.kind() == kinetra_core::ExecutionEventKind::DeadlineExceeded)
        .expect("original task");
    for index in cause + 1..events.len() {
        let ExecutionEventPayload::WatchdogHeartbeat {
            session_id,
            received_at,
            valid_until,
            applied_at,
        } = events[index].event.payload()
        else {
            continue;
        };
        for case in 0..5 {
            let mut changed = events.to_vec();
            let payload = if case == 4 {
                ExecutionEventPayload::CancellationRequested {
                    reason: CancellationReason::CallerRequested,
                    disposition: kinetra_core::CancellationDisposition::AlreadyStopping,
                    requested_at: applied_at,
                }
            } else {
                ExecutionEventPayload::WatchdogHeartbeat {
                    session_id: if case == 0 {
                        kinetra_core::SessionId::from_u128(999)
                    } else {
                        session_id
                    },
                    received_at: if case == 1 {
                        expected.heartbeat_at
                    } else {
                        received_at
                    },
                    valid_until: if case == 2 {
                        valid_until
                            .checked_add(Duration::from_nanos(1))
                            .expect("false renewal extension")
                    } else {
                        valid_until
                    },
                    applied_at: if case == 3 {
                        Timestamp::from_nanos(applied_at.domain(), applied_at.as_nanos() - 1)
                    } else {
                        applied_at
                    },
                }
            };
            if case == 4 {
                // Only the before-feedback heartbeat with another actual poll
                // can expose this impossible post-cancellation polling sequence.
                if index != events.len() - 5 {
                    continue;
                }
            }
            replace_world_event(&mut changed, index, &payload);
            assert!(
                validate(&changed, expected, Cause::TaskDeadlineExceeded, receipt).is_err(),
                "deadline Stop heartbeat substitution {case}, index={index}"
            );
        }
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "original receipt counterexamples and atomic prefix checks form one finite native transaction"
)]
fn native_visual_receipt_rejections_preserve_exact_cause_and_atomic_prefix() {
    use kinetra_platform::process::{
        WorldEvidenceAccumulator, WorldEvidenceRejection as E, WorldReceiptField as F,
        WorldReceiptRejection as R,
    };
    use std::error::Error;
    let Some(fixture) = parent_world_fixture_profile(false, true) else {
        return;
    };
    let expected = fixture.session.expect("independent original scope");
    let final_start = fixture.events.len() - 3;
    let slices = fixture.events[..final_start].chunks(13).collect::<Vec<_>>();
    let final_slice = &fixture.events[final_start..];
    for case in 0..14 {
        let mut store = WorldEvidenceAccumulator::new();
        for slice in &slices {
            store
                .retain_verified_session_batch(world_batch(slice), &expected)
                .expect("original complete prefix");
        }
        let prefix = store.retained().to_vec();
        let mut batch = world_batch(final_slice);
        let mut receipt = kinetra_protocol::encode_verified_motion_receipt(&fixture.receipt);
        let mut scope = expected;
        let rejection = match case {
            0 => {
                receipt.observation = None;
                R::Decode(kinetra_protocol::EvidenceError::Invalid("observation"))
            }
            1 => {
                receipt.position_error_meters += 1.0;
                R::Decode(kinetra_protocol::EvidenceError::Invalid(
                    "verification metric",
                ))
            }
            2 | 3 => {
                let terminal = kinetra_core::ExecutionTerminalReceipt::new(
                    expected.world.proposal.execution_id(),
                    expected.world.proposal.intent_id(),
                    kinetra_core::ExecutionTermination::Cancelled {
                        reason: CancellationReason::CallerRequested,
                        occurred_at: fixture.receipt.recorded_at(),
                    },
                    fixture.receipt.recorded_at(),
                )
                .expect("coherent but wrong outcome kind");
                batch.non_success_receipt =
                    Some(kinetra_protocol::encode_terminal_receipt(terminal));
                if case == 2 {
                    R::UnexpectedKind
                } else {
                    R::MixedOutcomes
                }
            }
            4 | 5 => R::Presence,
            6 => {
                let action = kinetra_core::ActionId::from_u128(999)
                    .as_u128()
                    .to_be_bytes()
                    .to_vec();
                receipt
                    .action_evidence
                    .as_mut()
                    .expect("original permitted action")
                    .action_id = action.clone();
                receipt
                    .acknowledgement
                    .as_mut()
                    .expect("original acknowledgement")
                    .action_id = action;
                R::Witness(F::ActionEvidence)
            }
            7 => {
                let target = receipt.target.as_mut().expect("original target");
                target.x_meters += 1.0;
                let observed = fixture.receipt.observation().pose();
                receipt.position_error_meters = (target.x_meters - observed.x_meters())
                    .hypot(target.y_meters - observed.y_meters());
                R::Witness(F::Target)
            }
            8 => {
                let pose = receipt
                    .observation
                    .as_mut()
                    .expect("original feedback")
                    .pose
                    .as_mut()
                    .expect("original measured pose");
                pose.x_meters += 0.001;
                receipt.verified_observation = Some(pose.clone());
                let target = fixture.receipt.verification().target();
                receipt.position_error_meters =
                    (target.x_meters() - pose.x_meters).hypot(target.y_meters() - pose.y_meters);
                R::Witness(F::Observation)
            }
            9 | 10 => {
                let last = final_slice.last().expect("original verification").event;
                let ExecutionEventPayload::VerificationCompleted { verified_at, .. } =
                    last.payload()
                else {
                    panic!("original verification event");
                };
                let event = kinetra_core::ExecutionEvent::new(
                    last.event_id(),
                    last.episode_id(),
                    last.execution_id(),
                    last.sequence(),
                    last.recorded_at(),
                    ExecutionEventPayload::VerificationCompleted {
                        conclusion: if case == 9 {
                            kinetra_core::VerificationConclusion::OutcomeMismatch
                        } else {
                            kinetra_core::VerificationConclusion::Verified
                        },
                        verified_at: if case == 10 {
                            Timestamp::from_nanos(verified_at.domain(), verified_at.as_nanos() - 1)
                        } else {
                            verified_at
                        },
                    },
                )
                .expect("structural but false final witness");
                *batch.events.last_mut().expect("original final event") =
                    kinetra_protocol::encode_execution_event(&event).expect("typed event");
                R::Witness(if case == 9 {
                    F::Conclusion
                } else {
                    F::VerificationTime
                })
            }
            11 => {
                assert!(fixture.receipt.verification().position_error_meters() > 0.0);
                scope.world.trust.verification_tolerances[0] = 0.0;
                R::Witness(F::PositionTolerance)
            }
            12 => {
                // A successful final batch cannot be replayed after sealing.
                let mut original = batch.clone();
                original.terminal_receipt = Some(receipt.clone());
                store
                    .retain_verified_session_batch(original, &scope)
                    .expect("original final success");
                R::Sealed
            }
            _ => {
                // A decode error keeps its typed cause across both parent layers.
                receipt
                    .acknowledgement
                    .as_mut()
                    .expect("original acknowledgement")
                    .action_id = kinetra_core::ActionId::from_u128(999)
                    .as_u128()
                    .to_be_bytes()
                    .to_vec();
                R::Decode(kinetra_protocol::EvidenceError::Invalid(
                    "verified motion receipt",
                ))
            }
        };
        if case != 2 && case != 4 {
            batch.terminal_receipt = Some(receipt);
        }
        if case == 5 {
            // Coherent receipt with the final event missing, preserving this batch's prefix.
            batch.events.pop();
        }
        let prior = if case == 12 {
            store.retained().to_vec()
        } else {
            prefix
        };
        let error = store
            .retain_verified_session_batch(batch.clone(), &scope)
            .expect_err("a failed final gate cannot expose an ACK sequence");
        assert_eq!(
            error,
            E::Receipt(rejection),
            "exact first failed receipt gate {case}"
        );
        let parent = kinetra_platform::process::WorldSessionReceiverRejection::Evidence(error);
        assert!(parent.source().is_some());
        assert_eq!(error.source().is_some(), matches!(rejection, R::Decode(_)));
        assert_eq!(store.retained(), prior);
        assert_eq!(
            store
                .retain_verified_session_batch(batch, &scope)
                .expect_err("poisoned retry"),
            E::Poisoned
        );
        assert_eq!(store.retained(), prior);
    }
    eprintln!(
        "native_visual_receipt_diagnostics=true original_scope=true decode_cause=true error_chain=true unexpected_kind=true mixed_outcomes=true missing_receipt=true premature_receipt=true action_join=true target_join=true feedback_join=true conclusion_join=true verification_time=true independent_tolerance=true sealed=true atomic_prefix=true no_final_ack=true poisoned_retry=true injected_control_time=true"
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "nine grant/phase boundaries retain real native commands, verified Stop or uncertainty, and atomic outcome refusal"
)]
fn native_visual_source_grant_boundary_preserves_verified_stop_or_physical_uncertainty() {
    use kinetra_platform::process::{
        LaneCapacity, WorldEvidenceAccumulator, WorldEvidenceRejection, WorldPreparedEvidence,
        WorldReceiptRejection, WorldSessionEvidenceExpectation, WorldSessionStopCause,
        WorldSessionStopPolicy as Policy, bounded_lane, validate_terminal_world_session_evidence,
    };
    for case in 0..9 {
        let phase = case / 3;
        let boundary = case % 3;
        let Some((native, mut owner, directory)) = local_execution_fixture() else {
            return;
        };
        let at = crate::app::control_timestamp(native.origin, native.clock);
        let context = local_context(at);
        let until = owner
            .selected(at)
            .expect("original source selection")
            .record()
            .valid_until();
        let authority = kinetra_core::AuthorityEvaluation::new(
            kinetra_core::AuthorityId::from_u128(0xfd66),
            context.principal,
            kinetra_core::CapabilityId::from_u128(0xfd50),
            DeviceId::from_u128(0xfd01),
            at,
            until,
        )
        .expect("independent source-bounded startup grant");
        let scope = crate::vision_motion::WorldSessionScope::new(
            authority,
            kinetra_runtime::SessionLease::new(context.session, at, until)
                .expect("original source-bounded lease"),
        )
        .expect("independent startup scope");
        let request = owner
            .propose_request(
                kinetra_protocol::WorldMoveToInvocationRequest::new(
                    native.profile.visual.entity,
                    4_000_000_000,
                )
                .expect("original task budget"),
                context,
            )
            .expect("original entity proposal");
        let source = kinetra_protocol::WorldSourceArchive::<3>::read_from(
            &mut File::open(directory.join("world-source.pb")).expect("original source"),
        )
        .expect("complete source before motion");
        let calibration = kinetra_protocol::CalibrationSourceArchive::<4>::read_from(
            &mut File::open(directory.join("calibration-source.pb")).expect("original calibration"),
            native.profile.owner,
        )
        .expect("original calibration before motion");
        let prepared =
            WorldPreparedEvidence::new(native.profile, native.clock, &source, &calibration)
                .expect("independent original source preparation");
        let expected = WorldSessionEvidenceExpectation {
            world: prepared
                .bind(
                    request.proposal(),
                    DeviceId::from_u128(0xfd01),
                    crate::motion::BODY,
                    kinetra_core::PermitUseLimit::new(402).expect("original finite permit horizon"),
                )
                .expect("original proposal and independent source"),
            authority,
            heartbeat_at: at,
            lease_until: until,
            heartbeat_window: Duration::from_secs(5),
        };
        let (_critical_producer, critical) =
            bounded_lane(LaneCapacity::new(1).expect("bounded critical lane"));
        let (_heartbeat_producer, heartbeat) =
            bounded_lane(LaneCapacity::new(1).expect("bounded lease lane"));
        let inbox = crate::vision_motion::WorldControlInbox::new(
            critical,
            heartbeat,
            scope,
            expected.heartbeat_window,
        )
        .expect("original live ingress");
        let fault_at = Timestamp::from_nanos(until.domain(), until.as_nanos() + boundary - 1);
        let mut polls = 0;
        let outcome = owner.run_ingress_controlled(
            &request,
            inbox,
            || {
                polls += 1;
                // Explicitly inject a delayed control decision; this is not an
                // assertion that the host scheduler or camera actually stalled.
                if polls >= 2 + phase {
                    fault_at
                } else {
                    at.checked_add(Duration::from_millis(10 * (polls - 1)))
                        .expect("original live transition")
                }
            },
            || {},
        );
        assert!(outcome.is_err(), "a delayed task cannot become success");
        owner
            .persist_execution(&directory)
            .expect("original three-stream non-success replay");
        let archive = execution_archive(&directory, native.profile.owner);
        let events = archive.world().execution().events();
        assert_eq!(archive.world().source().events().len(), 3);
        assert_eq!(archive.calibration().events().len(), 1);
        assert!(!events.iter().any(|e| matches!(
            e.payload(),
            ExecutionEventPayload::VerificationCompleted { .. }
                | ExecutionEventPayload::WatchdogHeartbeat { .. }
        )));
        let cause_index = events.iter().position(|e| if boundary == 0 {
            matches!(e.payload(), ExecutionEventPayload::DeadlineExceeded { detected_at, .. } if detected_at == fault_at)
        } else {
            matches!(e.payload(), ExecutionEventPayload::WatchdogExpired { valid_until, handled_at, .. }
                if valid_until == until && handled_at == fault_at)
        }).expect("actual original task or exclusive lease cause");
        assert_eq!(
            events[..cause_index]
                .iter()
                .filter(|e| matches!(
                    e.payload(),
                    ExecutionEventPayload::WorldCommandPrepared {
                        action: MotionAction::ApplyVelocity { .. },
                        ..
                    }
                ))
                .count(),
            usize::from(phase > 0)
        );
        let receipt = events
            .last()
            .and_then(|e| match e.payload() {
                ExecutionEventPayload::Terminal { receipt } => Some(receipt),
                _ => None,
            })
            .expect("original complete terminal receipt");
        let retained: Vec<_> = events
            .iter()
            .map(|event| kinetra_platform::process::RetainedExecutionEvent { event: *event })
            .collect();
        if boundary == 0 {
            assert_stationary_archive(&archive);
            assert!(
                matches!(receipt.termination(), kinetra_core::ExecutionTermination::Failed {
                stage: kinetra_core::ExecutionStage::Policy,
                reason: kinetra_core::ExecutionFailureReason::DeadlineExceeded, occurred_at,
            } if occurred_at == fault_at)
            );
            let cause = WorldSessionStopCause::TaskDeadlineExceeded;
            validate_terminal_world_session_evidence(&retained, &expected, cause, receipt)
                .expect("actual permitted stationary Stop before original grant expiry");
            assert_eq!(
                owner
                    .terminal_delivery_receipt()
                    .expect("strict original Stop proof"),
                receipt
            );
            terminal_receiver_socket(&retained, &expected, cause, receipt, false);
            outcome_terminal_policy_matrix(&retained, &expected, cause, receipt);
            for end in 0..retained.len() {
                assert!(
                    validate_terminal_world_session_evidence(
                        &retained[..end],
                        &expected,
                        cause,
                        receipt
                    )
                    .is_err()
                );
            }
        } else {
            assert!(
                matches!(receipt.termination(), kinetra_core::ExecutionTermination::Failed {
                stage: kinetra_core::ExecutionStage::Permit,
                reason: kinetra_core::ExecutionFailureReason::FallbackUnavailable, occurred_at,
            } if occurred_at == fault_at)
            );
            assert_eq!(
                events[..cause_index]
                    .iter()
                    .filter(|e| matches!(e.payload(), ExecutionEventPayload::Observed { .. }))
                    .count(),
                usize::from(phase == 2)
            );
            assert!(!events[cause_index..].iter().any(|e| matches!(
                e.payload(),
                ExecutionEventPayload::PermitUsed { .. }
                    | ExecutionEventPayload::WorldCommandPrepared { .. }
                    | ExecutionEventPayload::Dispatched { .. }
                    | ExecutionEventPayload::Acknowledged { .. }
                    | ExecutionEventPayload::Observed { .. }
                    | ExecutionEventPayload::FallbackVerified { .. }
            )));
            assert!(
                owner.terminal_delivery_receipt().is_err(),
                "unconfirmed Stop cannot be delivered as stationary"
            );
            let (eligible, rejected) = super::endpoint::terminal_delivery_outcome(
                outcome,
                super::endpoint::EvidenceDelivery::Acknowledged,
                || owner.terminal_delivery_receipt(),
            );
            assert!(!eligible);
            assert!(matches!(
                rejected,
                Err(BootstrapError::TerminalEvidence { .. })
            ));
            for policy in [
                Policy::WatchdogOnly,
                Policy::CallerCancellation,
                Policy::Shutdown,
                Policy::CallerCancellationAndShutdown,
            ] {
                let mut store = WorldEvidenceAccumulator::new();
                let chunks: Vec<_> = retained.chunks(13).collect();
                for chunk in &chunks[..chunks.len() - 1] {
                    store
                        .retain_outcome_session_batch(world_batch(chunk), &expected, policy)
                        .expect("original finite prefix only");
                }
                let before = store.retained().to_vec();
                let mut final_batch = world_batch(chunks.last().expect("actual final batch"));
                final_batch.non_success_receipt =
                    Some(kinetra_protocol::encode_terminal_receipt(receipt));
                assert!(matches!(
                    store.retain_outcome_session_batch(final_batch, &expected, policy),
                    Err(WorldEvidenceRejection::Receipt(
                        WorldReceiptRejection::UnprovenTermination
                    ))
                ));
                assert_eq!(store.retained(), before);
                assert!(matches!(
                    store.retain_outcome_session_batch(
                        world_batch(chunks.last().expect("retry")),
                        &expected,
                        policy
                    ),
                    Err(WorldEvidenceRejection::Poisoned)
                ));
            }
        }
    }
    eprintln!(
        "native_visual_source_grant_boundary=true original_native_source=true independent_scope=true before_grant=true exact_grant=true after_grant=true before_motion=true before_feedback=true after_feedback=true actual_permitted_stop=true expired_stop_refused=true no_synthetic_feedback=true original_failure=true terminal_only=true strict_sender=true atomic_refusal=true no_final_ack=true poisoned_retry=true four_policies=true three_stream_replay=true injected_control_time=true"
    );
}

#[test]
fn native_visual_managed_lifecycle_records_durable_load_and_closed_unload_without_promoting_prefixes()
 {
    use kinetra_protocol::{DeploymentStreamRecovery, DeploymentStreamStatus};
    let Some((fixture, task, mut client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    let path = fixture.path.join("attempts/deployment.stream");
    let live = DeploymentStreamRecovery::<4>::read_from(
        &mut File::open(&path).expect("durable load before readiness"),
    )
    .expect("original load prefix");
    assert_ne!(live.status(), DeploymentStreamStatus::Complete);
    assert_eq!(live.generation(), fixture.profile.generation);
    assert_eq!(live.episode_id(), EpisodeId::from_u128(0xfb12));
    assert_eq!(live.history().receipts().len(), 1);
    assert_eq!(
        live.history().receipts()[0].outcome(),
        ModelDeploymentOutcome::Committed
    );
    assert_eq!(
        live.history().snapshot().active(),
        Some(fixture.profile.visual.model.revision())
    );
    assert!(live.into_journal().is_err());
    client
        .try_submit(&fixture.request(0xfb19, Duration::from_secs(1)))
        .expect("original request");
    let returned = response(&mut client).1;
    assert!(returned.outcome.is_ok());
    let journal = finish(task, client);
    assert!(journal.records()[0].raw.is_some());
    assert!(journal.records()[0].probabilities.is_some());
    let bytes = std::fs::read(&path).expect("closed stream");
    let recovered = DeploymentStreamRecovery::<4>::read_from(&mut bytes.as_slice())
        .expect("independent re-open");
    assert_eq!(recovered.status(), DeploymentStreamStatus::Complete);
    assert_eq!(recovered.history().receipts().len(), 2);
    assert!(
        recovered
            .history()
            .receipts()
            .iter()
            .all(|receipt| receipt.outcome() == ModelDeploymentOutcome::Committed)
    );
    assert_eq!(recovered.history().snapshot().active(), None);
    assert_eq!(
        recovered.history().receipts()[0].action(),
        ModelDeploymentAction::InitialLoad {
            target: fixture.profile.visual.model.revision()
        }
    );
    assert_eq!(
        recovered.history().receipts()[1].action(),
        ModelDeploymentAction::UnloadActive {
            target: fixture.profile.visual.model.revision()
        }
    );
    assert!(recovered.into_journal().is_ok());
    for cut in 0..bytes.len() {
        if let Ok(prefix) = DeploymentStreamRecovery::<4>::read_from(&mut &bytes[..cut]) {
            assert_ne!(prefix.status(), DeploymentStreamStatus::Complete);
            assert!(prefix.into_journal().is_err());
        }
    }
    eprintln!(
        "native_visual_managed_lifecycle=true original_native=true original_reader=true durable_load_before_ready=true exact_generation=true original_raw_output=true closed_unload=true bounded_coordinator=true every_prefix_incomplete=true physical_scope=not_evaluated"
    );
}

#[test]
fn native_visual_managed_failed_load_preserves_native_error_and_closed_rejected_history() {
    use kinetra_protocol::{DeploymentStreamRecovery, DeploymentStreamStatus};
    struct NeverRead;
    impl OnnxVisionReader for NeverRead {
        fn read_into(
            &mut self,
            _: BulkDataTransportReference,
            _: &mut [u8],
        ) -> Result<usize, ModelBackendFailure> {
            panic!("rejected model must not read inference inputs");
        }
    }
    let Some((fixture, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    finish(task, client);
    let library =
        std::env::var("KINETRA_ONNXRUNTIME_LIBRARY").expect("fixture required native library");
    let recording = fixture.path.join("rejected");
    let result = VisionTask::start(
        Configuration {
            trust: fixture.path.join("trust.pb"),
            library: PathBuf::from(library),
            artifact: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../kinetra-onnx/resources/visual_landmark_v1/reject_input_shape.onnx"),
            recording: Some(recording.clone()),
        },
        NeverRead,
        fixture.origin,
        fixture.clock,
    );
    assert!(
        matches!(result, Err(BootstrapError::Native(error)) if error.code() == ModelBackendFailureCode::ArtifactDigestMismatch)
    );
    let stream = DeploymentStreamRecovery::<4>::read_from(
        &mut File::open(recording.join("deployment.stream")).expect("original rejected stream"),
    )
    .expect("reopened rejection");
    assert_eq!(stream.status(), DeploymentStreamStatus::Complete);
    assert_eq!(stream.history().receipts().len(), 1);
    assert_eq!(
        stream.history().receipts()[0].outcome(),
        ModelDeploymentOutcome::Rejected(ModelDeploymentFailureReason::CandidateBackend(
            ModelBackendFailureCode::ArtifactDigestMismatch
        ))
    );
    assert_eq!(stream.history().snapshot().active(), None);
    eprintln!(
        "native_visual_managed_rejection=true original_native_error=true artifact_digest=true before_reader=true closed_rejection=true no_active_revision=true no_publication=true physical_execution=false"
    );
}

#[test]
fn native_visual_deployment_replay_joins_original_interval_and_rejects_missing_evidence() {
    use kinetra_protocol::VisualAttemptArchive;
    let Some((fixture, mut owner, directory)) = local_execution_fixture() else {
        return;
    };
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let request = kinetra_protocol::WorldMoveToInvocationRequest::new(
        fixture.profile.visual.entity,
        4_000_000_000,
    )
    .expect("finite task");
    let proposal = owner
        .propose_request(request, local_context(now()))
        .expect("original intent");
    owner
        .run_local(&proposal, now, || {
            std::thread::sleep(Duration::from_millis(10));
        })
        .expect("actual sole-owner arrival and Stop");
    owner
        .persist_execution(&directory)
        .expect("closed physical evidence");
    assert_stationary_archive(&execution_archive(&directory, fixture.profile.owner));
    let example = std::env::var_os("KINETRA_VISUAL_REPLAY_EXAMPLE").map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/debug/examples/episode_archive")
        },
        PathBuf::from,
    );
    let deployment = fixture.path.join("attempts/deployment.stream");
    let attempt_path = fixture.path.join("attempts/attempt-0/result.pb");
    let run = |stream: &std::path::Path, attempt: &std::path::Path| {
        std::process::Command::new(&example)
            .arg("--visual")
            .arg(directory.join("visual-episode.pb"))
            .arg("--trust")
            .arg(fixture.path.join("trust.pb"))
            .arg("--deployment")
            .arg(stream)
            .arg("--attempt")
            .arg(attempt)
            .output()
            .expect("independent SDK executable")
    };
    let replay = run(&deployment, &attempt_path);
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
    assert!(
        String::from_utf8_lossy(&replay.stdout)
            .contains("model_deployment=verified_original_interval")
    );
    let mut changed =
        VisualAttemptArchive::read_from(&mut File::open(&attempt_path).expect("original attempt"))
            .expect("original candidate")
            .spec()
            .clone();
    changed.outcome = kinetra_protocol::VisualAttemptOutcome::Rejected(
        kinetra_protocol::VisualAttemptRejection::Backend,
    );
    let rejected_path = fixture.path.join("rejected-attempt.pb");
    VisualAttemptArchive::new(changed)
        .expect("valid rejection")
        .write_to(&mut File::create(&rejected_path).expect("separate rejection file"))
        .expect("write original structured rejection");
    let rejected = run(&deployment, &rejected_path);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("Attempt"));
    let bytes = std::fs::read(&deployment).expect("complete original history");
    let torn = fixture.path.join("torn-deployment.stream");
    std::fs::write(&torn, &bytes[..bytes.len() - 1]).expect("separate torn history");
    assert!(!run(&torn, &attempt_path).status.success());
    assert!(
        !run(&fixture.path.join("missing.stream"), &attempt_path)
            .status
            .success()
    );
    eprintln!(
        "native_visual_deployment_replay=true original_interval=true independent_scope=true closed_lifecycle=true actual_stationary=true torn_history_rejected=true missing_history_rejected=true rejected_attempt_rejected=true native_rerun=false"
    );
}

// Test-only evidence preservation before fixture destruction. It cannot authorize an action.
fn retain_world_session_failure(
    root: &std::path::Path,
    case: usize,
    report: &kinetra_platform::process::WorkerLossReceipt,
) -> Option<PathBuf> {
    eprintln!(
        "world_success_monitor_failure case={case} exit={:?} reaped={} stream_complete={} last_event={:?} last_ack={:?} diagnostic_counts_complete={} stdout_error={:?} stderr_error={:?} stdout={} stderr={}",
        report.exit_class,
        report.reaped,
        report.event_stream_complete,
        report.last_event_sequence,
        report.last_acknowledged_event_sequence,
        report.diagnostic_counts_complete,
        report.stdout_read_error,
        report.stderr_read_error,
        String::from_utf8_lossy(&report.stdout_tail),
        String::from_utf8_lossy(&report.stderr_tail),
    );
    for retained in report.retained_events.iter().rev().take(20).rev() {
        eprintln!(
            "world_success_monitor_failure original_event={:?}",
            retained.event
        );
    }
    let retained = PathBuf::from("/tmp").join(format!(
        "kinetra-visual-session-failure-{}-{case}",
        std::process::id()
    ));
    std::fs::create_dir(&retained).ok()?;
    for name in [
        "visual-episode.pb",
        "world-source.pb",
        "calibration-source.pb",
        "simulation.pb",
        "world-session-preparation.pb",
    ] {
        let source = root.join(name);
        if std::fs::metadata(&source)
            .is_ok_and(|meta| meta.is_file() && meta.len() <= 16 * 1024 * 1024)
        {
            if let Err(error) = std::fs::copy(source, retained.join(name)) {
                eprintln!("world_success_monitor_failure retention_error={error}");
            }
        }
    }
    eprintln!(
        "world_success_monitor_failure retained={}",
        retained.display()
    );
    Some(retained)
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "three native owner cases compare original ordering, corrected dequeue ordering and genuinely future receipt"
)]
fn native_visual_ingress_decision_clock_follows_dequeue_and_still_rejects_future_receipts() {
    use crate::vision_motion::{WorldControlInbox, WorldSessionScope};
    use kinetra_core::{AuthorityEvaluation, AuthorityId};
    use kinetra_platform::process::{LaneCapacity, bounded_lane};
    for case in 0..3 {
        let Some((native, mut owner, directory)) = local_execution_fixture() else {
            return;
        };
        let base = crate::app::control_timestamp(native.origin, native.clock);
        let context = local_context(base);
        let until = owner
            .selected(base)
            .expect("original source")
            .record()
            .valid_until();
        let proposal = owner
            .propose_request(
                kinetra_protocol::WorldMoveToInvocationRequest::new(
                    native.profile.visual.entity,
                    4_000_000_000,
                )
                .expect("finite original task"),
                context,
            )
            .expect("original World intent");
        let scope = WorldSessionScope::new(
            AuthorityEvaluation::new(
                AuthorityId::from_u128(0xfd66),
                context.principal,
                kinetra_core::CapabilityId::from_u128(0xfd50),
                DeviceId::from_u128(0xfd01),
                base,
                until,
            )
            .expect("independent original grant"),
            kinetra_runtime::SessionLease::new(
                context.session,
                base,
                base.checked_add(Duration::from_millis(150))
                    .expect("initial lease"),
            )
            .expect("finite original lease"),
        )
        .expect("scope");
        let (mut critical, critical_rx) =
            bounded_lane(LaneCapacity::new(1).expect("one critical slot"));
        let (mut lease, lease_rx) =
            bounded_lane(LaneCapacity::new(1).expect("one original heartbeat"));
        let mut inbox =
            WorldControlInbox::new(critical_rx, lease_rx, scope, Duration::from_secs(1))
                .expect("independent renewal window");
        let received = base
            .checked_add(if case == 2 {
                Duration::from_secs(1)
            } else {
                Duration::from_nanos(10_000_001)
            })
            .expect("original receipt stamp");
        let mut reads = 0_u64;
        let clock = || {
            let at = base
                .checked_add(Duration::from_millis(reads * 10))
                .expect("injected control clock");
            if reads == 1 {
                // Producer commits after this read's sampled instant. Original
                // ordering consumes it immediately; dequeue-first sees it next cycle.
                assert!(
                    lease
                        .push(crate::transport::LeaseHeartbeat {
                            session_id: context.session,
                            received_at: received,
                        })
                        .is_ok(),
                    "original local receipt queued once"
                );
            }
            if reads == 3 {
                assert!(
                    critical
                        .push(crate::transport::CriticalCommand::Cancel {
                            invocation_id: context.invocation,
                        })
                        .is_ok(),
                    "one explicit cancellation"
                );
            }
            reads += 1;
            at
        };
        let result = if case == 0 {
            owner.run_controlled(&proposal, scope, clock, || {}, |_| inbox.poll())
        } else {
            owner.run_ingress_accepted(&proposal, &mut inbox, clock, || {}, || true)
        };
        let error = result.expect_err("finite cancellation or scope rejection, never task success");
        if case != 1 {
            assert!(error.to_string().contains("Scope"), "{error}");
        }
        owner
            .persist_execution(&directory)
            .expect("actual Stop and original three-stream causal replay");
        let archive = execution_archive(&directory, native.profile.owner);
        assert_stationary_archive(&archive);
        let events = archive.world().execution().events();
        let heartbeat = events.iter().find_map(|event| match event.payload() {
            ExecutionEventPayload::WatchdogHeartbeat {
                received_at,
                applied_at,
                ..
            } => Some((received_at, applied_at)),
            _ => None,
        });
        if case == 1 {
            let (original, applied) = heartbeat.expect("legitimate receipt accepted after dequeue");
            assert_eq!(original, received);
            assert!(applied.checked_duration_since(original).is_ok());
            assert!(events.iter().any(|event| matches!(
                event.payload(),
                ExecutionEventPayload::CancellationRequested {
                    reason: kinetra_core::CancellationReason::CallerRequested,
                    ..
                }
            )));
        } else {
            assert!(
                heartbeat.is_none(),
                "old ordering or genuinely future receipt must not renew"
            );
            assert!(!events.iter().any(|event| matches!(
                event.payload(),
                ExecutionEventPayload::CancellationRequested {
                    reason: kinetra_core::CancellationReason::CallerRequested,
                    ..
                }
            )));
        }
    }
    eprintln!(
        "native_visual_ingress_clock=true original_order_reproduced=true receipt_time_preserved=true dequeue_before_decision=true true_future_rejected=true actual_stop=true three_stream_replay=true injected_control_time=true original_eof_root_cause=unproven"
    );
}

#[test]
fn visual_offline_replay_validates_arguments_and_trust_before_recording_or_native_io() {
    for args in [
        vec![],
        vec!["relative".to_owned(); 4],
        vec!["/abs".to_owned(); 3],
        vec!["/abs".to_owned(); 5],
    ] {
        let error = super::replay_files(args.into_iter()).expect_err("invalid arguments");
        assert!(error.to_string().contains("Arguments"), "{error}");
    }
    let error = super::replay_files(
        [
            "/missing-replay-trust",
            "/missing-library",
            "/missing-model",
            "/missing-recording",
        ]
        .map(str::to_owned)
        .into_iter(),
    )
    .expect_err("independent trust must be read first");
    assert!(matches!(error, BootstrapError::Io(ref e) if e.kind() == std::io::ErrorKind::NotFound));
}

// Capture only this finite worker's two known directory levels, including every
// original file. Exact byte equality also proves replay neither appends nor writes.
fn replay_original_files(root: &std::path::Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    for directory in [
        root.to_path_buf(),
        root.join("attempts"),
        root.join("attempts/attempt-0"),
    ] {
        for entry in std::fs::read_dir(directory).expect("finite recording") {
            let path = entry.expect("recording entry").path();
            if path.is_file() {
                files.push((
                    path.strip_prefix(root).expect("owned root").to_path_buf(),
                    std::fs::read(path).expect("original bytes"),
                ));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

fn mutate_replay_copy(root: &std::path::Path, files: &[(PathBuf, Vec<u8>)], case: usize) {
    let relative = match case {
        0 | 1 => files
            .iter()
            .find(|(p, _)| p.extension().is_some_and(|e| e == "rgb"))
            .expect("RGB")
            .0
            .clone(),
        2 | 3 => files
            .iter()
            .find(|(p, _)| p.extension().is_some_and(|e| e == "f32"))
            .expect("tensor")
            .0
            .clone(),
        4..=6 => PathBuf::from("attempts/attempt-0/output.f32le"),
        7 | 8 => PathBuf::from("attempts/attempt-0/result.pb"),
        9 => PathBuf::from("attempts/attempt-0/input.pb"),
        10 => PathBuf::from("visual-episode.pb"),
        11 => PathBuf::from("attempts/attempt-0/request.pb"),
        _ => unreachable!("twelve bounded replay mutations"),
    };
    let path = root.join(relative);
    if [0, 2, 4, 7, 9, 10, 11].contains(&case) {
        std::fs::remove_file(path).expect("remove only test copy");
    } else if case == 6 {
        let mut bytes = std::fs::read(&path).expect("copied output");
        let old = f32::from_le_bytes(bytes[..4].try_into().expect("one float"));
        bytes[..4].copy_from_slice(&(if old < 0.5 { 0.75_f32 } else { 0.25_f32 }).to_le_bytes());
        std::fs::write(&path, &bytes).expect("test output mutation");
        let probabilities = OnnxVisionProbabilities::new(std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("four bytes"))
        }))
        .expect("valid probabilities with different full output");
        let result_path = root.join("attempts/attempt-0/result.pb");
        let result = kinetra_protocol::VisualAttemptArchive::read_from(
            &mut File::open(&result_path).expect("copied result"),
        )
        .expect("valid copied result");
        let mut spec = result.spec().clone();
        spec.output_digest = Some(probabilities.digest());
        kinetra_protocol::VisualAttemptArchive::new(spec)
            .expect("consistent changed digest")
            .write_to(&mut File::create(result_path).expect("test result mutation"))
            .expect("write changed result");
    } else if case == 8 {
        let result = kinetra_protocol::VisualAttemptArchive::read_from(
            &mut File::open(&path).expect("copied result"),
        )
        .expect("valid result");
        let mut spec = result.spec().clone();
        spec.outcome = kinetra_protocol::VisualAttemptOutcome::Pending;
        spec.native_completed_at = None;
        spec.output_digest = None;
        kinetra_protocol::VisualAttemptArchive::new(spec)
            .expect("pending archive")
            .write_to(&mut File::create(path).expect("test pending mutation"))
            .expect("write pending result");
    } else {
        let mut bytes = std::fs::read(&path).expect("copied raw file");
        bytes[0] ^= 1;
        std::fs::write(path, bytes).expect("test raw corruption");
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "actual supervisor recording, full-output rerun and independent copied-file refusal matrix are one transaction"
)]
fn native_visual_offline_replay_reproduces_actual_subprocess_recording_and_rejects_corrupt_files() {
    use std::process::Command;
    let Some((native, task, client)) = NativeFixture::start(0, false, false, None) else {
        return;
    };
    finish(task, client);
    let debug = std::env::current_exe()
        .expect("test executable")
        .parent()
        .expect("deps")
        .parent()
        .expect("debug")
        .to_path_buf();
    let root = native.path.join("offline-replay-original");
    let paths = visual_file_arguments(&native, &root, "validation_00.rgb");
    let worker = debug.join("kinetra-worker");
    let executed = Command::new(debug.join("kinetra-supervisor"))
        .arg("--vision-sim")
        .arg(&worker)
        .args(&paths)
        .output()
        .expect("actual supervisor");
    assert!(
        executed.status.success(),
        "{}",
        String::from_utf8_lossy(&executed.stderr)
    );
    let original = replay_original_files(&root);
    let args = [
        root.join("simulation.pb"),
        PathBuf::from(&paths[1]),
        PathBuf::from(&paths[2]),
        root.clone(),
    ];
    let invoke = |args: &[PathBuf]| {
        Command::new(&worker)
            .arg("--vision-sim-replay")
            .args(args)
            .output()
            .expect("actual offline executable")
    };
    let result = invoke(&args);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let stdout = String::from_utf8(result.stdout).expect("replay text");
    for expected in [
        "native_replay=verified",
        "complete_probability_bits=4096",
        "projection=verified",
        "historical_time=preserved",
        "archived_physical_phase=Completed",
        "model_deployment=not_evaluated",
        "native_unload=confirmed",
        "new_execution=unavailable",
    ] {
        assert!(stdout.contains(expected), "{stdout}");
    }
    for case in 0..12 {
        let copied = native.path.join(format!("offline-replay-refusal-{case}"));
        std::fs::create_dir_all(copied.join("attempts/attempt-0")).expect("test-owned copy");
        for (path, bytes) in &original {
            std::fs::write(copied.join(path), bytes).expect("copy original bytes");
        }
        mutate_replay_copy(&copied, &original, case);
        let before = replay_original_files(&copied);
        let mut changed = args.clone();
        changed[3] = copied.clone();
        let result = invoke(&changed);
        assert_eq!(
            result.status.code(),
            Some(2),
            "case {case}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(result.stdout.is_empty(), "no false replay success");
        if case == 6 {
            assert!(
                String::from_utf8_lossy(&result.stderr).contains(
                    "visual replay output: visual output rerun differs from retained probabilities"
                ),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
        assert_eq!(
            replay_original_files(&copied),
            before,
            "no writes even on refusal"
        );
    }
    for case in 0..3 {
        let mut changed = args.clone();
        changed[case] = native.path.join("missing-replay-file");
        let rejected = invoke(&changed);
        assert_eq!(
            rejected.status.code(),
            Some(2),
            "missing file case {case}: {}",
            String::from_utf8_lossy(&rejected.stderr)
        );
        assert!(rejected.stdout.is_empty());
    }
    let mut foreign = args.clone();
    foreign[0] = native.path.join("trust.pb");
    let rejected = invoke(&foreign);
    assert_eq!(
        rejected.status.code(),
        Some(2),
        "historical template generation cannot replace original trust"
    );
    assert!(rejected.stdout.is_empty());
    assert_eq!(replay_original_files(&root), original);
    eprintln!(
        "native_visual_offline_replay=true actual_supervisor_recording=true original_raw_files=true exact_probability_bits=4096 complete_projection=true original_time=true rehashed_wrong_output_rejected=true missing_corrupt_files_rejected=true foreign_generation_rejected=true source_unchanged=true new_execution=false"
    );
}

fn assert_public_world_call_binding(
    prepared: &kinetra_platform::process::WorldPreparedEvidence,
    preparation: &kinetra_protocol::WorldSessionPreparation,
    call: &kinetra_platform::process::WorldSessionCallExpectation,
) {
    use kinetra_protocol::{
        AgentInvocationAccepted, AgentInvocationArguments, AgentInvocationRequest,
    };
    let proposal = preparation.spec().proposal;
    let original = AgentInvocationRequest::new(
        call.session,
        call.invocation,
        call.correlation,
        call.skill,
        call.revision,
        proposal.invoked_at(),
        proposal.deadline(),
        AgentInvocationArguments::WorldMoveTo(proposal.intent().selection()),
    )
    .expect("original complete public selection");
    let accepted = AgentInvocationAccepted::new(
        call.session,
        call.invocation,
        call.execution,
        original.requested_at(),
    )
    .expect("original bounded acceptance");
    let bound = prepared
        .bind_agent_session(preparation, call, &original, accepted)
        .expect("public request joins original durable preparation");
    let expected = prepared
        .bind_session(preparation, call)
        .expect("same original physical profile");
    assert_eq!(bound.world.proposal, expected.world.proposal);
    assert_eq!(bound.authority, expected.authority);
    assert_eq!(bound.heartbeat_at, expected.heartbeat_at);
    assert_eq!(bound.lease_until, expected.lease_until);
    assert_eq!(bound.heartbeat_window, expected.heartbeat_window);
    assert_public_request_substitutions(prepared, preparation, call, &original, accepted);
    for case in 0..4 {
        let changed = AgentInvocationAccepted::new(
            if case == 0 {
                kinetra_core::SessionId::from_u128(999)
            } else {
                call.session
            },
            if case == 1 {
                kinetra_core::InvocationId::from_u128(999)
            } else {
                call.invocation
            },
            if case == 2 {
                ExecutionId::from_u128(999)
            } else {
                call.execution
            },
            if case == 3 {
                original
                    .requested_at()
                    .checked_add(Duration::from_nanos(1))
                    .expect("later acceptance")
            } else {
                original.requested_at()
            },
        )
        .expect("valid foreign acceptance");
        assert!(
            prepared
                .bind_agent_session(preparation, call, &original, changed)
                .is_err()
        );
    }
    eprintln!(
        "native_visual_public_call_binding=true original_preparation=true exact_selection=true exact_identity=true exact_request_time=true exact_deadline=true request_substitutions=10 acceptance_substitutions=4 coordinate_downgrade_rejected=true physical_success=false"
    );
}

fn public_call_changed_selection(
    selection: kinetra_core::WorldEntitySelection,
    change_source: bool,
) -> kinetra_core::WorldEntitySelection {
    let record = selection.record();
    if change_source {
        let changed = kinetra_core::WorldEntityRecord::new(
            record.entity_id(),
            record.class(),
            record.geometry(),
            record.confidence(),
            record.version(),
            kinetra_core::StateSourceId::from_u128(999),
            record.observed_at(),
            record.valid_until(),
        )
        .expect("same entity and coordinates but foreign source");
        kinetra_core::WorldEntitySelection::new(changed, selection.scene_revision())
    } else {
        kinetra_core::WorldEntitySelection::new(
            record,
            selection
                .scene_revision()
                .checked_next()
                .expect("changed scene revision"),
        )
    }
}

fn assert_public_request_substitutions(
    prepared: &kinetra_platform::process::WorldPreparedEvidence,
    preparation: &kinetra_protocol::WorldSessionPreparation,
    call: &kinetra_platform::process::WorldSessionCallExpectation,
    original: &kinetra_protocol::AgentInvocationRequest,
    accepted: kinetra_protocol::AgentInvocationAccepted,
) {
    use kinetra_protocol::{AgentInvocationArguments, AgentInvocationRequest};
    let proposal = preparation.spec().proposal;
    for case in 0..10 {
        let mut session = original.session_id();
        let mut invocation = original.invocation_id();
        let mut correlation = original.correlation_id();
        let mut skill = original.skill_id();
        let mut revision = original.revision();
        let mut at = original.requested_at();
        let mut deadline = original.deadline();
        let mut arguments = original.arguments();
        match case {
            0 => session = kinetra_core::SessionId::from_u128(999),
            1 => invocation = kinetra_core::InvocationId::from_u128(999),
            2 => correlation = kinetra_core::CorrelationId::new(999).expect("other correlation"),
            3 => skill = kinetra_core::SkillId::from_u128(999),
            4 => revision = kinetra_core::SkillRevision::new(2).expect("other revision"),
            5 => {
                at = at
                    .checked_add(Duration::from_nanos(1))
                    .expect("later declared request");
            }
            6 => {
                deadline = deadline
                    .checked_add(Duration::from_nanos(1))
                    .expect("changed budget");
            }
            7 => {
                arguments = AgentInvocationArguments::MotionMoveTo(
                    proposal.intent().selection().record().geometry().pose(),
                );
            }
            8 => {
                arguments = AgentInvocationArguments::WorldMoveTo(public_call_changed_selection(
                    proposal.intent().selection(),
                    false,
                ));
            }
            _ => {
                arguments = AgentInvocationArguments::WorldMoveTo(public_call_changed_selection(
                    proposal.intent().selection(),
                    true,
                ));
            }
        }
        let changed = AgentInvocationRequest::new(
            session,
            invocation,
            correlation,
            skill,
            revision,
            at,
            deadline,
            arguments,
        )
        .expect("structurally valid substitution");
        assert!(
            prepared
                .bind_agent_session(preparation, call, &changed, accepted)
                .is_err(),
            "public request substitution {case}"
        );
    }
}

#[path = "vision_agent_endpoint_tests.rs"]
mod public_agent_endpoint_tests;

// Actual native/Sim owner evidence is reopened before task-settlement derivation.
fn assert_visual_child_settlement(
    archive: &kinetra_protocol::VisualEpisodeArchive<4096, 3, 4, 1>,
    trust: &VisualReplayTrustData,
    request: &kinetra_runtime::WorldMotionSkillRequest,
) {
    use kinetra_runtime::*;
    use std::error::Error;
    let physical = archive.world().execution().events();
    let world = archive.world().source().events();
    let [position, heading, linear, yaw] = trust.verification_tolerances;
    let config = WorldReplayConfig::new(
        WorldMotionProfile::new(trust.control_frame, trust.minimum_confidence),
        MotionVerifier::new(
            MotionVerificationConfig::new(position, heading, linear, yaw).expect("trusted limits"),
        ),
    )
    .with_visual_publication(trust.visual);
    let calibration = CalibrationSourceHistory::new(
        archive.calibration().events(),
        archive.calibration().events().len() as u64,
        None,
        trust.owner,
    )
    .expect("original owner calibration");
    let derive = |execution, source: &[ExecutionEvent]| {
        WorldChildSettlementAdapter::from_visual_sources::<1>(
            execution,
            physical,
            None,
            WorldSourceHistory::new(source, source.len() as u64, None).expect("bounded source"),
            &calibration,
            config,
        )
    };
    let execution = request.proposal().execution_id();
    let settlement = derive(execution, world).expect("original three streams settle");
    assert_original_world_outcome(archive, request, &config, &calibration, settlement);

    assert_eq!(settlement.execution_id(), execution);
    assert_eq!(settlement.intent_id(), request.proposal().intent_id());
    assert_eq!(settlement.kind(), ChildSettlementKind::VerifiedSuccess);
    assert_eq!(
        settlement.settled_at(),
        physical.last().expect("completed tail").evidence_at()
    );
    let partial =
        derive(execution, &world[..world.len() - 1]).expect_err("missing original source commit");
    assert!(matches!(partial, ChildSettlementError::VisualReplay(_)));
    assert!(partial.source().is_some());
    assert!(derive(ExecutionId::from_u128(execution.as_u128() + 1), world).is_err());
    assert!(matches!(
        WorldChildSettlementAdapter::from_world_sources::<1>(
            execution,
            physical,
            None,
            WorldSourceHistory::new(world, world.len() as u64, None).expect("world"),
            config
        ),
        Err(ChildSettlementError::CalibrationRequired)
    ));
    let plain_config = WorldReplayConfig::new(
        WorldMotionProfile::new(trust.control_frame, trust.minimum_confidence),
        MotionVerifier::new(
            MotionVerificationConfig::new(position, heading, linear, yaw).expect("limits"),
        ),
    );
    assert!(
        WorldChildSettlementAdapter::from_visual_sources::<1>(
            execution,
            physical,
            None,
            WorldSourceHistory::new(world, world.len() as u64, None).expect("world"),
            &calibration,
            plain_config
        )
        .is_err()
    );
    assert!(
        WorldChildSettlementAdapter::from_world_sources::<1>(
            execution,
            physical,
            None,
            WorldSourceHistory::new(world, world.len() as u64, None).expect("world"),
            plain_config
        )
        .is_err()
    );
    assert_eq!(
        derive(execution, world).expect("rejections leave originals unchanged"),
        settlement
    );
    assert!(
        WorldChildSettlementAdapter::from_visual_sources::<1>(
            execution,
            &physical[..physical.len() - 1],
            None,
            WorldSourceHistory::new(world, world.len() as u64, None).expect("world"),
            &calibration,
            config
        )
        .is_err()
    );
    eprintln!(
        "native_visual_child_settlement=true actual_sim_owner=true original_archive_reopened=true independent_three_stream_join=true original_child_identity=true missing_source_refused=true missing_calibration_route_refused=true nonterminal_refused=true wrong_execution_refused=true success=true"
    );
}

fn assert_original_world_outcome(
    archive: &kinetra_protocol::VisualEpisodeArchive<4096, 3, 4, 1>,
    request: &kinetra_runtime::WorldMotionSkillRequest,
    config: &kinetra_runtime::WorldReplayConfig,
    calibration: &kinetra_runtime::CalibrationSourceHistory<'_>,
    settlement: kinetra_runtime::ChildSettlement,
) {
    use kinetra_runtime::*;
    let physical = archive.world().execution().events();
    let world = archive.world().source().events();
    let execution = request.proposal().execution_id();
    let outcome = WorldChildSettlementAdapter::visual_outcome::<1>(
        execution,
        physical,
        None,
        WorldSourceHistory::new(world, world.len() as u64, None).expect("world"),
        calibration,
        *config,
    )
    .expect("original typed World outcome");
    assert_eq!(outcome.settlement(), settlement);
    assert_eq!(outcome.intent(), *request.proposal().intent());
    assert_eq!(*outcome.proposal(), request.proposal());
    let last_observation = physical
        .iter()
        .rev()
        .find_map(|e| match e.payload() {
            ExecutionEventPayload::Observed { observation } => Some(observation),
            _ => None,
        })
        .expect("actual observation");
    let last_ack = physical
        .iter()
        .rev()
        .find_map(|e| match e.payload() {
            ExecutionEventPayload::Acknowledged { acknowledgement } => Some(acknowledgement),
            _ => None,
        })
        .expect("actual acknowledgement");
    assert_eq!(outcome.observation(), Some(last_observation));
    assert_eq!(outcome.acknowledgement(), Some(last_ack));
    eprintln!(
        "native_visual_world_outcome=true actual_sim_owner=true original_three_streams=true original_proposal=true original_intent=true original_ack=true original_observation=true original_clock=true task_completion=false"
    );
}

#[test]
fn native_visual_latency_failure_preserves_exact_stage_and_original_output_without_publication() {
    use super::recording::VisionDeadlineStage;
    let (started, observed) = mpsc::sync_channel(1);
    let (release, held) = mpsc::sync_channel(1);
    let Some((fixture, task, mut client)) =
        NativeFixture::start(0, false, false, Some((3, started, held)))
    else {
        return;
    };
    let request = fixture.request(62, Duration::from_secs(2));
    client
        .try_submit(&request)
        .expect("original native request");
    observed
        .recv_timeout(STARTUP_TIMEOUT)
        .expect("raw retained, native entered");
    let limit = fixture
        .profile
        .visual
        .model
        .latency()
        .maximum_inference_duration();
    assert_eq!(limit, Duration::from_millis(20));
    thread::sleep(limit + Duration::from_millis(10));
    release.send(()).expect("release controlled backend delay");
    let (paired, result) = response(&mut client);
    assert_eq!(paired, request);
    assert_eq!(result.outcome, Err(VisionRunFailure::Deadline));
    let now = || crate::app::control_timestamp(fixture.origin, fixture.clock);
    let mut owner =
        crate::vision_motion::VisionWorldOwner::new(&fixture.profile, now()).expect("owner");
    assert!(matches!(
        owner.publish(&paired, &result, now()),
        Err(BootstrapError::WorldCandidate(VisionRunFailure::Deadline))
    ));
    assert!(owner.selected(now()).is_err());
    let journal = finish(task, client);
    let record = &journal.records()[0];
    let evidence = record.deadline_evidence.expect("original failure location");
    assert_eq!(evidence.stage, VisionDeadlineStage::NativeLatency);
    let entered = record.native_started_at.expect("original native entry");
    let returned = record.native_returned_at.expect("original native return");
    assert_eq!(evidence.checked_at, returned);
    assert!(returned.checked_duration_since(entered).expect("monotonic") > limit);
    assert!(
        returned.as_nanos()
            < request
                .bound()
                .expect("request")
                .input()
                .deadline()
                .as_nanos()
    );
    assert_eq!(record.request, request);
    let directory = fixture.path.join("attempts/attempt-0");
    let archived = kinetra_protocol::VisualAttemptArchive::read_from(
        &mut File::open(directory.join("result.pb")).expect("original result"),
    )
    .expect("cold read");
    let spec = archived.spec();
    assert_eq!(spec.request, request.metadata().expect("original scope"));
    assert_eq!(spec.native_completed_at, record.native_completed_at);
    assert_eq!(
        spec.outcome,
        kinetra_protocol::VisualAttemptOutcome::Rejected(
            kinetra_protocol::VisualAttemptRejection::Deadline
        )
    );
    assert!(
        spec.diagnostic
            .contains("deadline-stage-v1 stage=NativeLatency")
    );
    assert!(spec.diagnostic.contains(&format!(
        "native_started_at_nanos=Some({})",
        entered.as_nanos()
    )));
    assert!(spec.diagnostic.contains(&format!(
        "native_returned_at_nanos=Some({})",
        returned.as_nanos()
    )));
    assert!(
        spec.diagnostic
            .contains("native_latency_limit_nanos=20000000")
    );
    assert!(spec.diagnostic.len() <= 512);
    let saved = OnnxVisionProbabilities::read_from(
        &mut File::open(directory.join("output.f32le")).expect("original output"),
        spec.output_digest.expect("original digest"),
    )
    .expect("cold full output");
    record
        .probabilities
        .as_ref()
        .expect("original output")
        .verify_exact(&saved)
        .expect("all bits");
    export_native_deadline_evidence(&fixture.path, entered, returned);
    eprintln!(
        "native_latency_stage=true actual_native=true controlled_backend_delay=true original_latency_limit_ns=20000000 original_request_deadline=true full_output_retained=true publication=false motion=false provider=none"
    );
}
fn export_native_deadline_evidence(
    source: &std::path::Path,
    entered: Timestamp,
    returned: Timestamp,
) {
    fn copy(source: &std::path::Path, destination: &std::path::Path) {
        std::fs::create_dir(destination).expect("exclusive evidence directory");
        for entry in std::fs::read_dir(source).expect("retained native evidence") {
            let entry = entry.expect("entry");
            if entry.file_type().expect("kind").is_dir() {
                copy(&entry.path(), &destination.join(entry.file_name()));
            } else {
                std::fs::copy(entry.path(), destination.join(entry.file_name()))
                    .expect("exact evidence copy");
            }
        }
    }
    let Some(path) = std::env::var_os("KINETRA_NATIVE_DEADLINE_EVIDENCE") else {
        return;
    };
    let path = PathBuf::from(path);
    copy(source, &path);
    std::fs::write(path.join("observed-native-interval.json"),serde_json::json!({"native_started_at_nanos":entered.as_nanos(),"native_returned_at_nanos":returned.as_nanos(),"controlled_delay":true,"diagnostic_is_not_authority":true}).to_string()).expect("test observed interval");
}
