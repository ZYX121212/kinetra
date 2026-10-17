# V0.4.1 fixed MuJoCo fixture qualification record

Record date: 2026-09-03

## Scope

This record freezes the first MuJoCo device fixture used by the excluded
`kinetra-mujoco-worker` workspace. It is a headless differential-drive test
device, not a generic simulator API, robot-description loader, renderer, or
hardware-safety claim.

The complete embedded MJCF is
`crates/kinetra-mujoco-worker/resources/differential_drive.xml`. Its SHA-256 is:

```text
0cd97622ac45c42966a1b7df9baa6793e29a97920c0f44726574eaf8d6012294
```

The fixture has no mesh, texture, camera, external asset, or plugin. Runtime
code accepts no model path or model bytes.

## Frozen compiled shape

Pre-ready validation checks all of the following against MuJoCo 3.12.0:

| Property | Frozen value |
|---|---:|
| `nq`, `nv`, `nu`, `na` | `5`, `5`, `2`, `0` |
| bodies, joints, geoms, sites | `4`, `5`, `4`, `1` |
| sensors, sensor values | `4`, `13` |
| meshes, textures, cameras, plugins | `0`, `0`, `0`, `0` |
| arena | `1,048,576` bytes |
| timestep | `0.001 s` |
| integrator / solver / iterations | `implicitfast` / `Newton` / `50` |
| actuator control range | two times `[-20, 20] rad/s` |

Joint IDs and both `qpos` and `dof` addresses are fixed in this order:
`base_x`, `base_y`, `base_yaw`, `left_wheel_joint`,
`right_wheel_joint`. Actuator IDs are left `0`, right `1`. Sensor IDs are
`base_position`, `base_orientation`, `base_linear_velocity`, and
`base_angular_velocity`, with addresses `[0, 3, 7, 10]` and widths
`[3, 4, 3, 3]`.

Initial simulation time, generalized position, velocity, and controls are zero.
The base height is `0.15 m`; quaternion orientation is the identity. Initial
sensor values must be finite and match that state.

## Frame and command mapping

Kinetra map `+x` is forward, map `+y` is left, and positive yaw is
counter-clockwise. Body velocity accepts forward `x` and yaw only. Lateral
velocity is rejected above `1e-12 m/s`; it is never silently projected away.

The reviewed wheel axes are both `0 1 0`. An earlier probe using `0 -1 0`
produced motion with the opposite sign and was rejected before the fixture was
committed.

For wheel radius `r = 0.10 m`, track width `w = 0.36 m`, forward velocity `v`,
and yaw rate `omega`, the only mapping is:

```text
left  = (v - omega * w / 2) / r
right = (v + omega * w / 2) / r
```

The qualified envelope is `|v| <= 0.25 m/s`, `|omega| <= 0.25 rad/s`, and
`|wheel| <= 20 rad/s`. Frame mismatch, non-finite data, lateral motion, and
out-of-range values are typed failures before controls are written.

## Time, settling, and observations

The device advances only to integer multiples of the fixed one-millisecond
timestep. Kinetra tracks completed steps as an integer and cross-checks native
floating-point simulation time after every batch. Regression, off-grid time,
step-count mismatch, warnings, and non-finite state all fail closed.

One worker control cycle advances exactly 50 steps (`50 ms`) after a movement,
Stop, or fallback dispatch. The `50 ms` Stop window is device-specific and
bounded; the control thread does not wait on wall-clock time. Raw residual body
linear/yaw velocity at the end of the reviewed Stop probe remained below
`1e-4`, so only values at or below that fixed observation deadband are
canonicalized to zero. The runtime verifier remains looser at `0.01` for
linear and yaw speed.

The external model probe measured, after 2,000 fixed steps:

- equal `5 rad/s` wheel controls: `x = 0.992785 m`, forward velocity
  `0.498751 m/s`, with negligible lateral/yaw residual;
- opposite `1.8 rad/s` wheel controls: yaw `1.16311 rad`, yaw rate
  `0.943446 rad/s`;
- zero controls after the turn: stationary residuals after the bounded settling
  interval and no MuJoCo warning.

Repository tests repeat those direction and Stop checks, exercise the exact
trusted execution contracts, and run a 20,000-step nominal soak while checking
fixed vector widths, exact integer time, finite planar observations, and zero
native warnings.

## Ownership and limitations

Preflight creates the model and its one `MjData` on the eventual control-owner
thread before readiness. That thread retains the unique mutable instance for
the generation. Kinetra installs no callback, calls no raw FFI, uses no unsafe
Rust, and exports no MuJoCo type.

The framework can still terminate or crash the child. Process isolation and
the parent supervisor contain and report that loss; they do not prove the last
physical state and do not replace certified hardware safety.

