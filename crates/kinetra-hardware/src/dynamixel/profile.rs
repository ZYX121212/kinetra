//! Fixed-storage, read-only XL330-M288-T preflight under exclusive bus custody.
use super::{DynamixelId, DynamixelReadRequest, DynamixelStatus, Xl330JointFeedback};
use kinetra_core::{ClockKind, JointLimits, TimeError, Timestamp};
use std::{error::Error, fmt, time::Duration};

/// Installation-specific reviewed expectations, not automatically discovered defaults.
/// The preset requires normal-direction velocity mode, no shadow ID/homing offset,
/// disabled startup torque, shutdown mask 53, 70 C limit and 3.7..6.0 V bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330Profile {
    firmware: u8,
    baud: u8,
    current: u16,
    speed: u32,
    watchdog: u8,
    physical: JointLimits,
}
impl Xl330Profile {
    /// Returns the exact commissioned bus rate in bits per second.
    /// This is an installation expectation, not measured USB throughput.
    #[must_use]
    pub const fn baud_rate(self) -> u32 {
        // Construction admits only these seven immutable register encodings.
        [
            9_600, 57_600, 115_200, 1_000_000, 2_000_000, 3_000_000, 4_000_000,
        ][self.baud as usize]
    }
    pub(super) const fn physical(self) -> JointLimits {
        self.physical
    }
    pub(super) const fn speed_units(self) -> u32 {
        self.speed
    }
    /// Validates exact firmware/baud, positive vendor limits and watchdog duration.
    /// Firmware must be independently reviewed for this installation; no default
    /// or wildcard version is accepted. Raw speed uses 0.229 rpm, current uses mA.
    /// Vendor ceilings must not exceed the independent physical envelope.
    /// # Errors
    /// Rejects zero/unrepresentable limits, unsupported baud, watchdog durations
    /// not exactly 1..=127 multiples of 20 ms, or ceilings beyond physical limits.
    pub fn new(
        firmware: u8,
        baud_rate: u32,
        current_milliamperes: u16,
        speed_units: u32,
        watchdog: Duration,
        physical: JointLimits,
    ) -> Result<Self, Xl330PreflightError> {
        let baud = match baud_rate {
            9_600 => 0,
            57_600 => 1,
            115_200 => 2,
            1_000_000 => 3,
            2_000_000 => 4,
            3_000_000 => 5,
            4_000_000 => 6,
            _ => return Err(Xl330PreflightError::Profile),
        };
        let units = watchdog.as_nanos() / 20_000_000;
        if firmware == 0
            || current_milliamperes == 0
            || current_milliamperes > 1750
            || speed_units == 0
            || speed_units > 2047
            || !(1..=127).contains(&units)
            || watchdog.as_nanos() % 20_000_000 != 0
            || f64::from(current_milliamperes) / 1000.0 > physical.maximum_current().amperes()
            || f64::from(speed_units) * 0.229 * std::f64::consts::TAU / 60.0
                > physical.maximum_speed().radians_per_second()
        {
            return Err(Xl330PreflightError::Profile);
        }
        Ok(Self {
            firmware,
            baud,
            current: current_milliamperes,
            speed: speed_units,
            watchdog: u8::try_from(units).map_err(|_| Xl330PreflightError::Profile)?,
            physical,
        })
    }
}

/// Ordered read-only preflight step. No step authorizes configuration or motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330PreflightStep {
    /// Refuse an already torque-enabled device before additional probing.
    InitialTorque,
    /// Confirm exact candidate model and pinned firmware.
    Identity,
    /// Read back fixed EEPROM preset, identity and independent native ceilings.
    Eeprom,
    /// Read back torque, ACK policy, pending instruction, errors and watchdog.
    Ram,
    /// Refuse a retained nonzero velocity goal before any future torque enable.
    Goal,
    /// Require Moving=0 and inspect position, velocity/current, voltage and temperature.
    Feedback,
    /// Recheck torque remains disabled at the end of the bounded window.
    FinalTorque,
}
impl Xl330PreflightStep {
    fn next(self) -> Option<Self> {
        match self {
            Self::InitialTorque => Some(Self::Identity),
            Self::Identity => Some(Self::Eeprom),
            Self::Eeprom => Some(Self::Ram),
            Self::Ram => Some(Self::Goal),
            Self::Goal => Some(Self::Feedback),
            Self::Feedback => Some(Self::FinalTorque),
            Self::FinalTorque => None,
        }
    }
    fn request(self, id: DynamixelId) -> Result<DynamixelReadRequest, Xl330PreflightError> {
        let (address, count) = match self {
            Self::InitialTorque | Self::FinalTorque => (64, 1),
            Self::Identity => return Ok(DynamixelReadRequest::ping(id)),
            Self::Eeprom => (0, 64),
            Self::Ram => (64, 35),
            Self::Goal => (104, 4),
            Self::Feedback => (120, 27),
        };
        DynamixelReadRequest::registers(id, address, count)
            .map_err(|_| Xl330PreflightError::Sequence)
    }
}

/// Completed readback window, not readiness, an actuator capability or a receipt.
/// Neither bus-response causality nor acquisition timestamp is proven here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Xl330PreflightEvidence {
    id: DynamixelId,
    profile: Xl330Profile,
    started_at: Timestamp,
    completed_at: Timestamp,
    feedback: Xl330JointFeedback,
    feedback_received_at: Timestamp,
}
impl Xl330PreflightEvidence {
    /// Returns the expected/responding unicast address.
    #[must_use]
    pub const fn id(self) -> DynamixelId {
        self.id
    }
    /// Returns the exact reviewed profile checked by this window.
    #[must_use]
    pub const fn profile(self) -> Xl330Profile {
        self.profile
    }
    /// Returns the actual local start sample.
    #[must_use]
    pub const fn started_at(self) -> Timestamp {
        self.started_at
    }
    /// Returns the actual local final readback sample.
    #[must_use]
    pub const fn completed_at(self) -> Timestamp {
        self.completed_at
    }
    /// Returns raw inspected feedback and its local reception sample.
    /// Reception is not a certified sensor acquisition instant or a state snapshot.
    #[must_use]
    pub const fn feedback(self) -> (Xl330JointFeedback, Timestamp) {
        (self.feedback, self.feedback_received_at)
    }
}

/// Seven-step, single-pending-read preflight with one half-open total deadline.
/// Caller must own the bus, qualify stale-buffer/response causality, and route
/// all native I/O/parser failures to `abort`. No I/O, allocation or retry occurs
/// here. Reads may feed the drive watchdog and must not bypass session custody.
/// Passing requires independent commissioning and a subsequent explicit trusted
/// torque/zero-goal/readback transition before an execution owner becomes ready.
pub struct Xl330Preflight {
    id: DynamixelId,
    profile: Xl330Profile,
    started_at: Timestamp,
    last_at: Timestamp,
    deadline: Timestamp,
    step: Option<Xl330PreflightStep>,
    waiting: bool,
    fault: Option<Xl330PreflightError>,
    feedback: Option<(Xl330JointFeedback, Timestamp)>,
}
impl Xl330Preflight {
    /// Starts a bounded check of an independently reviewed installed profile.
    /// # Errors
    /// Rejects non-monotonic startup time, zero budget or deadline overflow.
    pub fn new(
        id: DynamixelId,
        profile: Xl330Profile,
        started_at: Timestamp,
        budget: Duration,
    ) -> Result<Self, Xl330PreflightError> {
        if started_at.domain().kind() != ClockKind::Monotonic || budget.is_zero() {
            return Err(Xl330PreflightError::Profile);
        }
        let deadline = started_at
            .checked_add(budget)
            .map_err(Xl330PreflightError::Clock)?;
        Ok(Self {
            id,
            profile,
            started_at,
            last_at: started_at,
            deadline,
            step: Some(Xl330PreflightStep::InitialTorque),
            waiting: false,
            fault: None,
            feedback: None,
        })
    }
    /// Returns the immutable first rejection, if any.
    #[must_use]
    pub const fn fault(&self) -> Option<Xl330PreflightError> {
        self.fault
    }
    /// Returns the last verified local sample, frozen on closure.
    /// After a clock fault this is an anchor, not the fault's occurrence time.
    #[must_use]
    pub const fn last_verified_at(&self) -> Timestamp {
        self.last_at
    }
    /// Returns the next/current step; None means completed or aborted, not ready.
    #[must_use]
    pub const fn step(&self) -> Option<Xl330PreflightStep> {
        self.step
    }
    fn close(&mut self, error: Xl330PreflightError) -> Xl330PreflightError {
        let first = *self.fault.get_or_insert(error);
        self.step = None;
        self.waiting = false;
        first
    }
    fn check_time(&mut self, at: Timestamp) -> Result<(), Xl330PreflightError> {
        if let Some(error) = self.fault {
            return Err(error);
        }
        if self.step.is_none() {
            return Err(Xl330PreflightError::Closed);
        }
        if let Err(error) = at.checked_duration_since(self.last_at) {
            return Err(self.close(Xl330PreflightError::Clock(error)));
        }
        self.last_at = at;
        if !self
            .deadline
            .checked_duration_since(at)
            .is_ok_and(|remaining| !remaining.is_zero())
        {
            return Err(self.close(Xl330PreflightError::Timeout));
        }
        Ok(())
    }
    /// Issues exactly one expected read; another issuance before response closes.
    /// # Errors
    /// Rejects expiry, clock regression, closed sessions or a duplicate pending read.
    pub fn next_request(
        &mut self,
        at: Timestamp,
    ) -> Result<DynamixelReadRequest, Xl330PreflightError> {
        self.check_time(at)?;
        if self.waiting {
            return Err(self.close(Xl330PreflightError::Sequence));
        }
        let request = self
            .step
            .ok_or(Xl330PreflightError::Closed)?
            .request(self.id)?;
        self.waiting = true;
        Ok(request)
    }
    /// Validates one decoded response, preserving its actual local reception time.
    /// Returns evidence once, after the final torque-off read. Every rejection
    /// closes permanently; no later good response can resume this session.
    /// # Errors
    /// Rejects unexpected ID/window/order, mismatched fields, unsafe measured
    /// feedback, expiry or foreign/regressed clocks.
    pub fn accept(
        &mut self,
        status: &DynamixelStatus,
        received_at: Timestamp,
    ) -> Result<Option<Xl330PreflightEvidence>, Xl330PreflightError> {
        self.check_time(received_at)?;
        let step = self.step.ok_or(Xl330PreflightError::Closed)?;
        if !self.waiting || status.id != self.id {
            return Err(self.close(Xl330PreflightError::Sequence));
        }
        let expected = step.request(self.id)?;
        if status.address != expected.address || status.length != expected.response_parameters {
            return Err(self.close(Xl330PreflightError::Sequence));
        }
        if let Err(error) = self.inspect(step, status) {
            return Err(self.close(error));
        }
        if step == Xl330PreflightStep::Feedback {
            let raw = status
                .xl330_feedback()
                .map_err(|_| self.close(Xl330PreflightError::Sequence))?;
            self.feedback = Some((raw, received_at));
        }
        self.waiting = false;
        self.step = step.next();
        if self.step.is_some() {
            return Ok(None);
        }
        let (feedback, feedback_received_at) =
            self.feedback.ok_or(Xl330PreflightError::Sequence)?;
        Ok(Some(Xl330PreflightEvidence {
            id: self.id,
            profile: self.profile,
            started_at: self.started_at,
            completed_at: received_at,
            feedback,
            feedback_received_at,
        }))
    }
    /// Permanently closes after an I/O, framing or custody failure, without retry.
    /// Returns the original first fault if already closed by a rejection.
    pub fn abort(&mut self) -> Xl330PreflightError {
        self.close(Xl330PreflightError::Aborted)
    }
    fn inspect(
        &self,
        step: Xl330PreflightStep,
        status: &DynamixelStatus,
    ) -> Result<(), Xl330PreflightError> {
        let p = status.parameters();
        match step {
            Xl330PreflightStep::InitialTorque | Xl330PreflightStep::FinalTorque => {
                field(step, 64, u32::from(p[0]), 0)?;
            }
            Xl330PreflightStep::Identity => {
                field(step, 0, u32::from(u16::from_le_bytes([p[0], p[1]])), 1200)?;
                field(step, 6, u32::from(p[2]), u32::from(self.profile.firmware))?;
            }
            Xl330PreflightStep::Eeprom => {
                for (address, actual, expected) in [
                    (0, u32::from(u16::from_le_bytes([p[0], p[1]])), 1200),
                    (6, u32::from(p[6]), u32::from(self.profile.firmware)),
                    (7, u32::from(p[7]), u32::from(self.id.get())),
                    (8, u32::from(p[8]), u32::from(self.profile.baud)),
                    (10, u32::from(p[10]), 0),
                    (11, u32::from(p[11]), 1),
                    (12, u32::from(p[12]), 255),
                    (13, u32::from(p[13]), 2),
                    (20, word(p, 20), 0),
                    (31, u32::from(p[31]), 70),
                    (32, u32::from(u16::from_le_bytes([p[32], p[33]])), 60),
                    (34, u32::from(u16::from_le_bytes([p[34], p[35]])), 37),
                    (
                        38,
                        u32::from(u16::from_le_bytes([p[38], p[39]])),
                        u32::from(self.profile.current),
                    ),
                    (44, word(p, 44), self.profile.speed),
                    (60, u32::from(p[60]), 0),
                    (63, u32::from(p[63]), 53),
                ] {
                    field(step, address, actual, expected)?;
                }
            }
            Xl330PreflightStep::Ram => {
                for (offset, expected) in
                    [(0, 0), (4, 2), (5, 0), (6, 0), (34, self.profile.watchdog)]
                {
                    field(
                        step,
                        64 + u16::try_from(offset).map_err(|_| Xl330PreflightError::Sequence)?,
                        u32::from(p[offset]),
                        u32::from(expected),
                    )?;
                }
            }
            Xl330PreflightStep::Goal => {
                field(step, 104, word(p, 0), 0)?;
            }
            Xl330PreflightStep::Feedback => {
                // Moving can remain asserted during a profile even if the
                // sampled velocity is zero. Never promote that contradiction
                // to stationary inspection; retain the exact register value.
                field(step, 122, u32::from(p[2]), 0)?;
                let raw = status
                    .xl330_feedback()
                    .map_err(|_| Xl330PreflightError::Sequence)?;
                let position = f64::from(raw.position_ticks()) * std::f64::consts::TAU / 4096.0;
                let limits = self.profile.physical;
                let volts = u16::from_le_bytes([p[24], p[25]]);
                if raw.velocity_raw() != 0
                    || f64::from(raw.current_milliamperes()).abs() / 1000.0
                        > limits.maximum_current().amperes()
                    || position < limits.minimum().radians()
                    || position > limits.maximum().radians()
                    || !(37..=60).contains(&volts)
                    || p[26] >= 70
                {
                    return Err(Xl330PreflightError::Feedback);
                }
            }
        }
        Ok(())
    }
}
fn word(p: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([p[offset], p[offset + 1], p[offset + 2], p[offset + 3]])
}
fn field(
    step: Xl330PreflightStep,
    address: u16,
    actual: u32,
    expected: u32,
) -> Result<(), Xl330PreflightError> {
    if actual == expected {
        Ok(())
    } else {
        Err(Xl330PreflightError::Readback {
            step,
            address,
            actual,
            expected,
        })
    }
}
/// Immutable first preflight failure; contains no inferred physical stopping claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xl330PreflightError {
    /// Reviewed profile, clock kind or time budget is invalid.
    Profile,
    /// Local inspection time cannot be trusted.
    Clock(TimeError),
    /// Total bounded readback window reached its exclusive deadline.
    Timeout,
    /// Wrong response identity/window/order or duplicate request issuance.
    Sequence,
    /// Exact field differs from the reviewed preset; raw values are retained.
    Readback {
        /// Rejected check step.
        step: Xl330PreflightStep,
        /// Vendor register address.
        address: u16,
        /// Actual unsigned bits read back.
        actual: u32,
        /// Required preset bits.
        expected: u32,
    },
    /// Feedback is moving, outside physical limits or outside environment bounds.
    Feedback,
    /// Exclusive owner reported an I/O/framing/custody failure.
    Aborted,
    /// Completed session cannot be reused to issue another read or evidence.
    Closed,
}
impl fmt::Display for Xl330PreflightError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "XL330 preflight rejected: {self:?}")
    }
}
impl Error for Xl330PreflightError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        if let Self::Clock(error) = self {
            Some(error)
        } else {
            None
        }
    }
}
