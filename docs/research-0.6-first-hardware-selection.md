# First hardware candidate: a single instrumented rotary joint

Date: 2026-09-08. Status: engineering recommendation, not a purchase or hardware qualification.

The user has no selected hardware. Recommend one ROBOTIS XL330-M288-T on a
fixed unloaded bench, connected to the host through U2D2, with separately
regulated 5 V power, compatible power distribution/cabling and a physical
power-disconnect switch. This small single-joint fixture can exercise real
command acceptance, encoder feedback, cancellation and communication-loss
behavior before a robot or gripper mechanism is purchased.

## Manufacturer evidence

The [XL330-M288-T manual](https://emanual.robotis.com/docs/en/dxl/x/xl330-m288/)
documents a 3.7–6.0 V supply range (5 V recommended), half-duplex TTL serial,
and position, velocity, current, temperature and voltage feedback. Its bus
watchdog uses 20 ms units and monitors all instruction packets while torque
is enabled. On timeout it stops and locks goal writes until the watchdog error
is cleared. This does not establish certified emergency-stop behavior or a
measured stop time for our installation.

[U2D2](https://emanual.robotis.com/docs/en/parts/interface/u2d2/) provides the
USB/serial interface but does not power the actuator. Use a separately verified
5 V supply and compatible distribution; a generic 12 V actuator starter supply
must not be connected to this model. The
[Power Hub documentation](https://emanual.robotis.com/docs/en/parts/interface/u2d2_power_hub/)
provides connector and distribution details.

Indicative US storefront prices checked on this date: the
[actuator listing](https://www.robotis.us/x-series/) showed $27.49;
[U2D2 and hub listings](https://www.robotis.us/row-l-u2d2/) showed $36.92 and
$21.85 respectively. These three items total $86.26, excluding power, mounting,
cables not included in the selected package, tax and delivery. This is not a
China-local quote or a confirmed stock/fulfilment commitment.

## Why this is a joint, not an uncalibrated gripper

The existing planar-motion HAL describes pose and planar velocity; the gripper
HAL describes jaw width, force and jaw speed. Neither directly describes a
rotary servo. Current feedback is not measured jaw force, and encoder angle is
not jaw width without a characterized mechanism. Do not fabricate either
mapping to reuse the current demo.

The hardware-adapter boundary is already approved. A concrete joint contract
and its runtime/simulation/receipt integration must be designed within the
existing core/runtime/sim architecture before exposing this candidate as a
trusted-path skill. It needs angular position and speed units, current as its
own measured quantity, configured position/speed/current bounds, causal
observations, independent safety checks and a stop contract qualified for the
selected control mode. No new core crate per concept is warranted.

Vendor packet parsing and offline fixtures can be qualified before purchase;
physical movement must remain gated until complete trusted-path integration.
Startup should discover exact model/firmware/configuration while torque is off,
validate limits, and explicitly configure and read back the watchdog. Do not
quietly clear a fault or restore torque after reconnect.

Because watchdog traffic includes reads, an independent polling service could
keep the bus watchdog fed after the command producer dies. The actuator-owning
process must control all bus traffic and decide when failed-session behavior
requires a verified stop or cessation of traffic. A USB disconnect test alone
does not qualify Agent/session loss. Avoid background retries or heartbeat
traffic that masks loss of execution authority.

The first bench sequence is read-only identity/feedback, a limited low-speed
angle change, measured arrival, explicit cancellation, communication loss,
owner-process loss and deliberate restart. Record physical results separately
from protocol-emulator tests. A software fault receipt is not proof of a stop.

No hardware, dependency, joint module, raw movement CLI or vendor driver was
introduced during this selection review. The project goal remains incomplete.

Follow-up: the [read-only codec and Unix commissioning probe](audit-0.6-dynamixel-readonly.md)
are now implemented and software-qualified. The separate
[single-joint execution proposal](proposal-0.6-single-joint.md) specifies the
remaining core/runtime/simulator module boundary; it awaits explicit approval.
