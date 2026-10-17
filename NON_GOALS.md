# Non-goals

Kinetra needs explicit non-goals so that a long-lived implementation does not
drift into a general-purpose operating system or a Rust rewrite of existing
robotics infrastructure.

## Not in scope

- A Linux, RTOS, bootloader, filesystem, or network-stack replacement.
- A ROS 2, DDS, Zenoh, or generic pub/sub replacement.
- A new AI training framework.
- A universal tensor format or model serialization format.
- A visualization IDE or RViz replacement.
- A fleet manager or distributed compute cluster in early releases.
- A general GPU scheduler in early releases.
- Support for hundreds of hardware devices before the core contracts stabilize.
- A humanoid-specific application framework.
- A requirement that models, training, drivers, and applications all use Rust.
- A claim of functional-safety certification from memory safety or architecture
  alone.

## V0.1 exclusions

V0.1 will not include ROS 2, Zenoh, shared memory, ONNX, a Python SDK,
multi-process daemons, OTA, resource scheduling, or real hardware drivers.
Those features remain part of the long-term vision and will be added only after
the first trusted execution loop is proven.

