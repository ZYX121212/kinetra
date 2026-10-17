// Shared byte-for-byte trusted execution spine; the local `motion_support`
// module supplies the process-owned MuJoCo device implementation.
include!("../../kinetra-worker/src/motion.rs");
