//! Local accelerated learning session. Only this process owns the formal device.
use super::{OwnerError, dance_trial, setup::build};
use dance_trial::{
    ANGULAR_MILLIRADIANS_PER_SECOND, LINEAR_MM_PER_SECOND, RADIUS_MM as BODY_RADIUS_MM,
};
use kinetra_core::{
    ClockDomain, ClockId, ClockKind, DanceCandidate, DanceCandidateScope, DanceCue,
    DanceTaskDeclaration, DeviceId, FrameId, LearningReference, MotionDevice, PlanarPose,
    PrincipalId, SessionId, SkillRevision, StateSnapshot, StateSourceId, StateVersion,
    TaskBudgetContract, TaskId, TaskIdentity, TaskLimits, Timestamp,
};
use kinetra_protocol::{DanceCandidateInput, FetchedLearningReference, LearningSimCommand};
use kinetra_runtime::{DanceEvidenceStage, PlanarDanceBody, TaskWorkBudget, TaskWorkKind};
use kinetra_sim::SimMobileBase;
use serde_json::{Value, json};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Reference,
    Candidate,
    Trial,
    Execute,
    Completed,
    Stopped,
}
#[path = "learning_archive.rs"]
mod archive;
#[path = "learning_continuation.rs"]
mod continuation;
#[path = "learning_ingress.rs"]
mod input;
use input::{emit, ingress};
#[path = "learning_context.rs"]
mod context;
#[path = "learning_memory.rs"]
mod memory;
#[path = "learning_reference.rs"]
mod reference;
#[path = "learning_research_read.rs"]
mod research_read;

struct LearningOwner {
    archive: archive::LearningArchive,
    budget: TaskWorkBudget<DanceTaskDeclaration>,
    device: SimMobileBase,
    body: PlanarDanceBody,
    at: Timestamp,
    synchronized: Instant,
    host_deadline: Instant,
    version: u64,
    revision: u64,
    phase: Phase,
    continuation_stop: Option<continuation::Blocked>,
    reference: Option<reference::Reference>,
    research_reservation: Option<reference::Reservation>,
    reference_at: Option<Timestamp>,
    candidate: Option<DanceCandidate>,
    trial: Option<dance_trial::IsolatedTrial>,
    formal: Option<dance_trial::IsolatedTrial>,
}
impl LearningOwner {
    fn new() -> Result<Self, OwnerError> {
        let nonce = build(
            "learning epoch",
            SystemTime::now().duration_since(UNIX_EPOCH),
        )?
        .as_nanos()
        .checked_mul(65_536)
        .and_then(|value| value.checked_add(u128::from(std::process::id())))
        .ok_or(OwnerError::Scope)?;
        let clock = ClockId::new(nonce).ok_or(OwnerError::Scope)?;
        let at = Timestamp::from_nanos(ClockDomain::new(ClockKind::Simulation, clock), 0);
        let identity = build(
            "dance task identity",
            TaskIdentity::new(
                TaskId::from_u128((nonce & u128::from(u64::MAX)).max(1)),
                SessionId::from_u128(nonce),
                PrincipalId::from_u128(3),
                at,
                build(
                    "original simulation deadline",
                    at.checked_add(Duration::from_secs(180)),
                )?,
            ),
        )?;
        let limits = build(
            "learning budgets",
            build("motion budgets", TaskLimits::new(32, 2, 24, 48))?.with_learning(3, 4, 3),
        )?;
        let declaration = build(
            "original dance goal",
            DanceTaskDeclaration::new(identity, limits, Duration::from_secs(8), 3),
        )?;
        let device_id = DeviceId::from_u128(nonce);
        let map = FrameId::from_u128(nonce + 1);
        let body = FrameId::from_u128(nonce + 2);
        let device = build(
            "persistent dance device",
            SimMobileBase::new(
                device_id,
                map,
                body,
                build("original home", PlanarPose::new(map, 0.0, 0.0, 0.0))?,
                at,
            ),
        )?;
        let mut archive = archive::LearningArchive::new(identity)?;
        archive.origin(
            build("original observed home", device.observe())?,
            &declaration,
        )?;
        Ok(Self {
            archive,
            budget: TaskWorkBudget::new(declaration),
            device,
            body: build(
                "independent dance limits",
                PlanarDanceBody::new(
                    device_id,
                    StateVersion::new(1),
                    body,
                    f64::from(BODY_RADIUS_MM) / 1000.0,
                    f64::from(LINEAR_MM_PER_SECOND) / 1000.0,
                    f64::from(ANGULAR_MILLIRADIANS_PER_SECOND) / 1000.0,
                ),
            )?,
            at,
            synchronized: Instant::now(),
            host_deadline: Instant::now() + Duration::from_secs(150),
            version: 1,
            revision: 0,
            phase: Phase::Reference,
            continuation_stop: None,
            reference: None,
            research_reservation: None,
            reference_at: None,
            candidate: None,
            trial: None,
            formal: None,
        })
    }
    fn synchronize(&mut self) -> Result<(), OwnerError> {
        self.at = build(
            "simulation and host elapsed mapping",
            self.at.checked_add(self.synchronized.elapsed()),
        )?;
        self.synchronized = Instant::now();
        build(
            "original task window",
            self.budget
                .declaration()
                .identity()
                .require_live_at(self.at),
        )?;
        build(
            "stationary idle integration",
            self.device.advance_to(self.at),
        )
    }
    fn observation(
        &mut self,
    ) -> Result<StateSnapshot<kinetra_core::MotionObservation>, OwnerError> {
        self.version += 1;
        let observation = build("formal actual state", self.device.observe())?;
        build(
            "formal fresh lineage",
            StateSnapshot::with_ttl(
                observation,
                StateVersion::new(self.version),
                StateSourceId::from_u128(kinetra_core::Device::id(&self.device).as_u128() + 3),
                observation.observed_at(),
                Duration::from_millis(100),
            ),
        )
    }
    fn status(&self) -> Value {
        json!({"phase":format!("{:?}",self.phase),"candidate_revision":self.revision,
            "task_completed":self.phase==Phase::Completed,"continuation_blocked_by":self.continuation_stop.map(continuation::Blocked::name),"model_calls":self.budget.used(TaskWorkKind::ModelCall),
            "candidates":self.budget.used(TaskWorkKind::CandidateSubmission),"trials":self.budget.used(TaskWorkKind::SimulationTrial),
            "queries":self.budget.used(TaskWorkKind::StateQuery),"motions":self.budget.used(TaskWorkKind::MotionAttempt),"simulation_time_nanos":self.at.as_nanos()})
    }
    #[expect(
        clippy::too_many_lines,
        reason = "candidate admission binds source, scope, goal and body before any motion"
    )]
    fn submit(&mut self, proposal: &DanceCandidateInput) -> Result<Value, OwnerError> {
        build(
            "original candidate attempt",
            self.budget
                .reserve(TaskWorkKind::CandidateSubmission, self.at),
        )?;
        self.trial = None;
        self.candidate = None;
        self.phase = Phase::Candidate;
        build("bounded model proposal", proposal.validate())?;
        let reference = self.reference.as_ref().ok_or(OwnerError::Scope)?;
        if proposal.reference_id != reference.digest() {
            return Err(OwnerError::Scope);
        }
        let mut digest = [0_u8; 32];
        for (index, byte) in digest.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&reference.digest()[index * 2..index * 2 + 2], 16)
                .map_err(|_| OwnerError::Scope)?;
        }
        let task = self.budget.declaration().identity();
        let source = build(
            "retrieved source lineage",
            LearningReference::new(
                task,
                reference.source_url(),
                digest,
                u32::try_from(reference.content_bytes()).map_err(|_| OwnerError::Scope)?,
                self.reference_at.ok_or(OwnerError::Scope)?,
            ),
        )?;
        self.revision += 1;
        let scope = build(
            "task-bound candidate",
            DanceCandidateScope::new(
                task,
                kinetra_core::Device::id(&self.device),
                StateVersion::new(1),
                build("immutable revision", SkillRevision::new(self.revision))?,
                self.at,
            ),
        )?;
        let body_frame = build("actual body frame", self.device.observe())?
            .velocity()
            .frame();
        let cues = proposal
            .cues
            .iter()
            .map(|cue| {
                build(
                    "typed dance cue",
                    DanceCue::new(
                        build(
                            "body-relative target",
                            PlanarPose::new(
                                body_frame,
                                f64::from(cue.x_mm) / 1000.0,
                                f64::from(cue.y_mm) / 1000.0,
                                f64::from(cue.heading_milliradians) / 1000.0,
                            ),
                        )?,
                        Duration::from_millis(u64::from(cue.arrive_ms)),
                        Duration::from_millis(u64::from(cue.hold_ms)),
                    ),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let candidate = build(
            "candidate schedule",
            DanceCandidate::new(scope, source, &cues),
        )?;
        let last = proposal.cues.last().ok_or(OwnerError::Scope)?;
        let nonhome: Vec<_> = proposal
            .cues
            .iter()
            .filter(|cue| cue.x_mm != 0 || cue.y_mm != 0 || cue.heading_milliradians != 0)
            .collect();
        if candidate.duration() != self.budget.declaration().duration()
            || cues.len() < self.budget.declaration().minimum_cues()
            || last.x_mm != 0
            || last.y_mm != 0
            || last.heading_milliradians != 0
            || nonhome.len() < 2
            || nonhome.iter().all(|cue| {
                (cue.x_mm, cue.y_mm, cue.heading_milliradians)
                    == (
                        nonhome[0].x_mm,
                        nonhome[0].y_mm,
                        nonhome[0].heading_milliradians,
                    )
            })
        {
            return Err(OwnerError::Scope);
        }
        let origin = self.observation()?;
        build(
            "body candidate validation",
            self.body.compile(&candidate, task, &origin, self.at),
        )?;
        self.archive.candidate(self.revision, proposal, self.at)?;
        self.candidate = Some(candidate);
        self.phase = Phase::Trial;
        Ok(json!({"candidate_accepted":true,"candidate_revision":self.revision,"executed":false}))
    }
    fn record_completion(
        &mut self,
        evidence: &dance_trial::IsolatedTrial,
        formal: bool,
        before: kinetra_core::MotionObservation,
    ) -> Result<Value, OwnerError> {
        let now = build("original device feedback", self.device.observe())?;
        if (!formal && (now.pose() != before.pose() || !now.velocity().is_stationary()))
            || (formal
                && (evidence.report.stage() != DanceEvidenceStage::Formal
                    || !now.velocity().is_stationary()
                    || now.pose().x_meters().hypot(now.pose().y_meters()) > 0.01
                    || now.pose().heading_radians().abs() > 0.01))
        {
            return Err(OwnerError::Scope);
        }
        self.archive.evidence(evidence, formal)
    }
    fn record_failure(
        &mut self,
        error: &OwnerError,
        cancelled: bool,
    ) -> Result<Option<Value>, OwnerError> {
        let Some(attempt) = dance_trial::failed_attempt(error) else {
            return Ok(None);
        };
        let result = self.archive.failure(attempt, &self.budget, cancelled)?;
        let observed = attempt.observation.ok_or(OwnerError::Scope)?;
        if observed.observed_at().domain() != self.at.domain() {
            return Err(OwnerError::Scope);
        }
        if observed.observed_at().as_nanos() > self.at.as_nanos() {
            self.at = observed.observed_at();
        }
        Ok(Some(result))
    }
    fn failed(
        &mut self,
        error: &OwnerError,
        formal: bool,
        stopped: bool,
    ) -> Result<Value, OwnerError> {
        let failed_evidence = match self.record_failure(error, stopped) {
            Ok(evidence) => evidence,
            Err(recording_error) => {
                self.phase = Phase::Stopped;
                self.trial = None;
                return Ok(
                    json!({"trial_passed":false,"task_completed":false,"formal_execution":formal,
                            "failure_recording_unavailable":true,"retry_allowed":false,"must_submit_new_candidate":false,
                            "reason":recording_error.to_string().chars().take(256).collect::<String>()}),
                );
            }
        };
        let observed = build("failed formal feedback time", self.device.observe())?;
        if observed.observed_at().as_nanos() > self.at.as_nanos() {
            self.at = observed.observed_at();
        }
        build(
            "idle clock after failed trial",
            self.device.advance_to(self.at),
        )?;
        let unavailable = continuation::blocked(self, Phase::Candidate);
        self.continuation_stop = unavailable;
        let can_retry = unavailable.is_none()
            && !formal
            && !stopped
            && self
                .budget
                .declaration()
                .identity()
                .require_live_at(self.at)
                .is_ok();
        self.phase = if can_retry {
            Phase::Candidate
        } else {
            Phase::Stopped
        };
        self.trial = None;
        Ok(
            json!({"trial_passed":false,"task_completed":false,"formal_execution":formal,
                    "reason":error.to_string().chars().take(256).collect::<String>(),"must_submit_new_candidate":can_retry,"retry_allowed":can_retry,
                    "stationary":build("failed execution feedback", self.device.observe())?.velocity().is_stationary(),
                    "failed_evidence":failed_evidence}),
        )
    }
    fn perform(
        &mut self,
        revision: u64,
        formal: bool,
        rx: &mpsc::Receiver<Result<LearningSimCommand, OwnerError>>,
    ) -> Result<Value, OwnerError> {
        if revision != self.revision
            || self.phase != if formal { Phase::Execute } else { Phase::Trial }
        {
            return Err(OwnerError::Scope);
        }
        let origin = self.observation()?;
        let candidate = self.candidate.as_ref().ok_or(OwnerError::Scope)?;
        let compiled = build(
            "current body and origin revalidation",
            self.body.compile(
                candidate,
                self.budget.declaration().identity(),
                &origin,
                self.at,
            ),
        )?;
        let before = *origin.state();
        let mut last = self.at;
        let mut stopped = false;
        let deadline = self.host_deadline;
        let mut cancelled = |at: Timestamp| {
            last = at;
            if !stopped {
                stopped = Instant::now() >= deadline
                    || match rx.try_recv() {
                        Err(mpsc::TryRecvError::Empty) => false,
                        _ => true, // Stop, lost parent or invalid in-flight work.
                    };
            }
            stopped
        };
        let result = if formal {
            let proof = &self.trial.as_ref().ok_or(OwnerError::Scope)?.report;
            dance_trial::execute(
                &compiled,
                proof,
                &mut self.budget,
                &mut self.device,
                &mut cancelled,
            )
        } else {
            dance_trial::run(&compiled, &mut self.budget, &mut cancelled)
        };
        self.at = last;
        self.synchronized = Instant::now();
        if stopped {
            self.phase = Phase::Stopped;
        }
        match result {
            Ok(evidence) => {
                self.at = evidence.report.final_feedback().observed_at();
                build("formal idle clock mapping", self.device.advance_to(self.at))?;
                let feedback = match self.record_completion(&evidence, formal, before) {
                    Ok(feedback) => feedback,
                    Err(error) => {
                        self.phase = Phase::Stopped;
                        let observed =
                            build("post-motion failure actual feedback", self.device.observe())?;
                        return Ok(
                            json!({"task_completed":false,"trial_passed":false,"formal_execution":formal,
                            "motion_executed":true,"stationary":observed.velocity().is_stationary(),
                            "evidence_or_goal_failed":true,"retry_allowed":false,
                            "reason":error.to_string().chars().take(256).collect::<String>()}),
                        );
                    }
                };
                if formal {
                    self.formal = Some(evidence);
                    self.phase = Phase::Completed;
                } else {
                    self.trial = Some(evidence);
                    self.phase = Phase::Execute;
                }
                Ok(feedback)
            }
            Err(error) => self.failed(&error, formal, stopped),
        }
    }
}
/// Local simulation only; independent host timeout and bounded original virtual task.
pub(crate) fn run() -> Result<(), OwnerError> {
    let config = memory::Config::parse(std::env::args_os().skip(2))?;
    let mut owner = LearningOwner::new()?;
    let mut memory = memory::Reader::bind(config, &owner)?;
    let mut context = context::Reader::new()?;
    announce(&owner, &memory)?;
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || ingress(&tx));
    loop {
        if Instant::now() >= owner.host_deadline {
            return Err(OwnerError::Scope);
        }
        poll_queries(&mut owner, &mut memory, &mut context)?;
        let command = match rx.recv_timeout(Duration::from_millis(1)) {
            Ok(command) => command?,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return finish_lost_parent(&mut owner, &mut memory, &mut context);
            }
        };
        owner.synchronize()?;
        if (memory.pending() || context.pending()) && !matches!(command, LearningSimCommand::Stop) {
            return Err(OwnerError::Scope);
        }
        if begin_read(&mut owner, &mut memory, &mut context, &command)? {
            continue;
        }
        let check_continuation = matches!(
            &command,
            LearningSimCommand::Reference { .. }
                | LearningSimCommand::SelectedReference { .. }
                | LearningSimCommand::ReviewedReference { .. }
                | LearningSimCommand::Candidate { .. }
                | LearningSimCommand::RejectedCandidate
                | LearningSimCommand::Trial { .. }
                | LearningSimCommand::Execute { .. }
        );
        let result = match command {
            LearningSimCommand::Stop => {
                return stop_all(&mut owner, &mut memory, &mut context, emit);
            }
            LearningSimCommand::Memory { .. }
            | LearningSimCommand::Context
            | LearningSimCommand::Evidence { .. } => Err(OwnerError::Scope),
            LearningSimCommand::Model => build(
                "original model budget",
                owner.budget.reserve(TaskWorkKind::ModelCall, owner.at),
            )
            .map(|_| json!({"reserved":"model"})),
            LearningSimCommand::Search => build(
                "original research budget",
                owner
                    .budget
                    .reserve(TaskWorkKind::ReferenceSearch, owner.at),
            )
            .map(|_| json!({"reserved":"search"})),
            LearningSimCommand::Body => Ok(owner.read_body()?),
            LearningSimCommand::ResearchRead { request } => owner.reserve_research_read(&request),
            LearningSimCommand::Reference { document } => Ok(owner.retain_reference(document)?),
            LearningSimCommand::SelectedReference {
                document,
                query_ordinal,
            } => owner.retain_selected_reference(document, query_ordinal),
            LearningSimCommand::ReviewedReference {
                document,
                review,
                query_ordinal,
            } => owner.retain_reviewed_reference(document, review, query_ordinal),
            LearningSimCommand::Candidate { proposal } => match owner.submit(&proposal) {
                Ok(value) => Ok(value),
                Err(error) => Ok(candidate_rejection(
                    &error,
                    &proposal,
                    owner.budget.declaration(),
                )),
            },
            LearningSimCommand::RejectedCandidate => build(
                "original rejected candidate budget",
                owner
                    .budget
                    .reserve(TaskWorkKind::CandidateSubmission, owner.at),
            )
            .map(|_| json!({"candidate_accepted":false,"executed":false})),
            LearningSimCommand::Trial { revision } => owner.perform(revision, false, &rx),
            LearningSimCommand::Execute { revision } => owner.perform(revision, true, &rx),
        };
        let mut response = match result {
            Ok(value) => value,
            Err(error) => rejection(&error),
        };
        continuation::finish(&mut owner, check_continuation, &mut response);
        response["status"] = owner.status();
        emit(&response)?;
        if owner.phase == Phase::Stopped {
            return Ok(());
        }
        if owner.phase == Phase::Completed {
            return Ok(());
        }
    }
}

/// Admit non-control reads through their original shared ledger and bounded workers.
fn begin_read(
    owner: &mut LearningOwner,
    memory: &mut memory::Reader,
    context: &mut context::Reader,
    command: &LearningSimCommand,
) -> Result<bool, OwnerError> {
    let response = match command {
        LearningSimCommand::Context => context.begin(owner, memory)?,
        LearningSimCommand::Evidence { request } => {
            context.begin_evidence(owner, memory, request.clone())?
        }
        LearningSimCommand::Memory { query } => {
            let response = memory.begin(owner, query)?;
            if let Some(mut response) = response {
                response["status"] = owner.status();
                owner.archive.memory_wire(&response)?;
                emit(&response)?;
            }
            return Ok(true);
        }
        _ => return Ok(false),
    };
    if let Some(response) = response {
        emit(&response)?;
    }
    Ok(true)
}

impl LearningOwner {
    fn read_body(&mut self) -> Result<Value, OwnerError> {
        build(
            "original body query budget",
            self.budget.reserve(TaskWorkKind::StateQuery, self.at),
        )?;
        self.archive
            .body_admitted(self.budget.used(TaskWorkKind::StateQuery), &self.status())?;
        let response = json!({"body":"SimMobileBase","radius_mm":BODY_RADIUS_MM,"linear_mm_per_second":LINEAR_MM_PER_SECOND,"angular_milliradians_per_second":ANGULAR_MILLIRADIANS_PER_SECOND,
                    "duration_ms":8000,"minimum_cues":3,"maximum_cues":6,"must_return_home":true,"maximum_hold_ms":10000,
                    "execution_profile":dance_trial::ExecutionProfile::description(),
                    "profile_source":self.archive.profile_source(self.at)?,
                    "proposal_fields":["x_mm","y_mm","heading_milliradians","arrive_ms","hold_ms"],"status":self.status()});
        self.archive
            .body_wire(self.budget.used(TaskWorkKind::StateQuery), &response)?;
        Ok(response)
    }
    fn retain_reference(
        &mut self,
        document: FetchedLearningReference,
    ) -> Result<Value, OwnerError> {
        build("actual retained reference digest", document.validate())?;
        if self.phase != Phase::Reference {
            return Err(OwnerError::Scope);
        }
        let digest = document.digest.clone();
        self.archive.reference(&document, self.at)?;
        self.reference = Some(reference::Reference::Fetched(document));
        self.reference_at = Some(self.at);
        self.phase = Phase::Candidate;
        Ok(json!({"reference_retained":true,"reference_id":digest}))
    }
}

fn rejection(error: &OwnerError) -> Value {
    json!({"proposal_rejected":true,"executed":false,"task_completed":false,
        "reason":error.to_string().chars().take(256).collect::<String>()})
}
fn candidate_rejection(
    error: &OwnerError,
    proposal: &DanceCandidateInput,
    original: &DanceTaskDeclaration,
) -> Value {
    let mut value = rejection(error);
    if proposal.validate().is_ok() {
        value["candidate_timing"] = timing_guidance(proposal);
        value["candidate_feasibility"] = feasibility_guidance(proposal, original);
    }
    value
}
// Only a bounded, wire-validated rejected proposal reaches this ordinary phase.
// These necessary kinematic bounds never replace the compiler or an actual trial.
fn timing_guidance(proposal: &DanceCandidateInput) -> Value {
    let mut previous = (0.0_f64, 0.0_f64, 0.0_f64, 0_u32);
    let segments: Vec<_> = proposal
        .cues
        .iter()
        .enumerate()
        .map(|(index, cue)| {
            let (x, y, heading) = (
                f64::from(cue.x_mm),
                f64::from(cue.y_mm),
                f64::from(cue.heading_milliradians),
            );
            let linear_ms =
                (x - previous.0).hypot(y - previous.1) / f64::from(LINEAR_MM_PER_SECOND) * 1000.0;
            // Wire headings are bounded to +/-500 mrad; their difference is within pi.
            let angular_ms =
                (heading - previous.2).abs() / f64::from(ANGULAR_MILLIRADIANS_PER_SECOND) * 1000.0;
            let available = cue.arrive_ms.checked_sub(previous.3);
            let value = json!({"cue_index":index,"previous_release_ms":previous.3,
            "available_transit_ms":available,"minimum_linear_ms":linear_ms,
            "minimum_angular_ms":angular_ms,"necessary_transit_ms":linear_ms.max(angular_ms),
            "strictly_after_previous_release":available.is_some_and(|ms| ms > 0)});
            previous = (x, y, heading, cue.arrive_ms + cue.hold_ms);
            value
        })
        .collect();
    json!({"profile":"planar-necessary-timing-v1","body_version":1,
        "linear_mm_per_second":LINEAR_MM_PER_SECOND,
        "angular_milliradians_per_second":ANGULAR_MILLIRADIANS_PER_SECOND,
        "rule":"arrive_ms must be strictly after previous arrive_ms + hold_ms; transit must cover both speed bounds; final arrive_ms + hold_ms must equal duration_ms",
        "necessary_not_sufficient":true,"trial_required":true,"execution_authority":false,
        "segments":segments})
}

// Mathematical diagnostics only, outside motion/control. No targets or times are
// repaired, and the original compiler, binding, budgets and trial still decide.
fn feasibility_guidance(proposal: &DanceCandidateInput, original: &DanceTaskDeclaration) -> Value {
    let mut previous = (0.0_f64, 0.0_f64, 0.0_f64, 0_u32);
    let mut geometry = Vec::with_capacity(proposal.cues.len());
    let mut outside = Vec::with_capacity(proposal.cues.len());
    let mut shortfall = Vec::with_capacity(proposal.cues.len());
    let mut distinct = Vec::with_capacity(proposal.cues.len());
    let mut lower_bound_ms = 0.0;
    for (index, cue) in proposal.cues.iter().enumerate() {
        let (x, y, heading) = (
            f64::from(cue.x_mm),
            f64::from(cue.y_mm),
            f64::from(cue.heading_milliradians),
        );
        let radius = x.hypot(y);
        let in_range = radius <= f64::from(BODY_RADIUS_MM);
        geometry.push(json!([index, radius, in_range]));
        if !in_range {
            outside.push(index);
        }
        let linear_ms =
            (x - previous.0).hypot(y - previous.1) / f64::from(LINEAR_MM_PER_SECOND) * 1000.0;
        // Valid wire headings differ by at most 1 radian, so no wrap is required.
        let angular_ms =
            (heading - previous.2).abs() / f64::from(ANGULAR_MILLIRADIANS_PER_SECOND) * 1000.0;
        let necessary_ms = linear_ms.max(angular_ms);
        if cue
            .arrive_ms
            .checked_sub(previous.3)
            .is_none_or(|ms| ms == 0 || f64::from(ms) < necessary_ms)
        {
            shortfall.push(index);
        }
        lower_bound_ms += necessary_ms + f64::from(cue.hold_ms);
        let target = (cue.x_mm, cue.y_mm, cue.heading_milliradians);
        if target != (0, 0, 0) && !distinct.contains(&target) {
            distinct.push(target);
        }
        // Wire validation bounds arrival+hold to 70,000ms before this phase.
        previous = (x, y, heading, cue.arrive_ms + cue.hold_ms);
    }
    let declared_ms = original.duration().as_millis();
    let final_release = proposal.cues.last().map(|c| c.arrive_ms + c.hold_ms);
    let home = proposal
        .cues
        .last()
        .is_some_and(|c| (c.x_mm, c.y_mm, c.heading_milliradians) == (0, 0, 0));
    json!({"profile":"planar-necessary-feasibility-v1","body_version":1,"necessary_not_sufficient":true,"trial_required":true,"execution_authority":false,
        "radius_mm":BODY_RADIUS_MM,"radius_rule":"x_mm^2 + y_mm^2 <= radius_mm^2, relative to original start",
        "geometry_columns":["cue_index","radius_mm","within_radius"],"geometry":geometry,"out_of_radius_cues":outside,"transit_shortfall_cues":shortfall,
        "duration_lower_bound_ms":lower_bound_ms,"declared_duration_ms":declared_ms,
        "lower_bound_exceeds_task":lower_bound_ms > original.duration().as_secs_f64()*1000.0,
        "final_release_ms":final_release,"duration_matches_task":final_release.is_some_and(|ms| u128::from(ms)==declared_ms),
        "cue_count":proposal.cues.len(),"minimum_cues":original.minimum_cues(),"minimum_cues_met":proposal.cues.len()>=original.minimum_cues(),
        "distinct_nonhome_targets":distinct.len(),"minimum_distinct_nonhome_targets":2,"ends_at_home":home,
        "rule":"Lower bound sums max(linear, angular) transit plus holds, excluding settling and verification. If it exceeds the task duration, change targets/headings/holds, not the original duration or limits. Passing these checks is not reference binding, authorization, trial success or task completion."})
}

fn announce(owner: &LearningOwner, memory: &memory::Reader) -> Result<(), OwnerError> {
    let task = owner.budget.declaration().identity();
    emit(
        &json!({"session":"learning_simulation_v1","task_id":format!("{:032x}",task.id().as_u128()),
        "evidence_directory":owner.archive.directory(),"session_id":format!("{:032x}",task.session().as_u128()),"principal_id":format!("{:032x}",task.principal().as_u128()),"clock_kind":"simulation","clock_id":format!("{:032x}",task.declared_at().domain().id().get()),"declared_at_nanos":task.declared_at().as_nanos(),"deadline_nanos":task.deadline().as_nanos(),"learning_memory_profile":"learning-memory-v1","goal":"reference-driven planar dance, then return to original home and stop",
        "duration_ms":8000,"minimum_cues":3,"memory_enabled":memory.enabled(),"memory_maximum_queries":48,"original_limits":memory::limits_json(owner.budget.declaration().limits()),"host_deadline_seconds":150,"simulation_deadline_seconds":180,"video_learning":false}),
    )
}

// Stop confirmation precedes best-effort end-stage evidence IO; no pending source join.
fn stop_session(
    owner: &mut LearningOwner,
    memory: &mut memory::Reader,
    output: impl FnOnce(&Value) -> Result<(), OwnerError>,
) -> Result<(), OwnerError> {
    let cancelled = memory.cancel(owner);
    owner.phase = Phase::Stopped;
    output(
        &json!({"stopped":true,"stationary":build("stop feedback",owner.device.observe())?.velocity().is_stationary(),"task_completed":false}),
    )?;
    if let Some(cancelled) = cancelled {
        owner
            .archive
            .memory_record(cancelled.ordinal, "cancelled", &cancelled.receipt)?;
    }
    Ok(())
}

fn stop_all(
    owner: &mut LearningOwner,
    memory: &mut memory::Reader,
    context: &mut context::Reader,
    output: impl FnOnce(&Value) -> Result<(), OwnerError>,
) -> Result<(), OwnerError> {
    let cancelled = context.cancel(owner);
    let stopped = stop_session(owner, memory, output);
    let recorded = cancelled.map_or(Ok(()), |(ordinal, receipt)| {
        owner.archive.context_record(ordinal, "cancelled", &receipt)
    });
    stopped?;
    recorded
}

fn poll_queries(
    owner: &mut LearningOwner,
    memory: &mut memory::Reader,
    context: &mut context::Reader,
) -> Result<(), OwnerError> {
    if memory.pending() || context.pending() {
        owner.synchronize()?;
        if let Some(response) = context.poll(owner)? {
            emit(&response)?;
        }
        if let Some(mut response) = memory.poll(owner)? {
            response["status"] = owner.status();
            owner.archive.memory_wire(&response)?;
            emit(&response)?;
        }
    }
    Ok(())
}

fn finish_lost_parent(
    owner: &mut LearningOwner,
    memory: &mut memory::Reader,
    context: &mut context::Reader,
) -> Result<(), OwnerError> {
    if context.pending() {
        stop_all(owner, memory, context, |_| Ok(()))
    } else {
        Ok(())
    }
}
