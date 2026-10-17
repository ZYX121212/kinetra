// The two workers intentionally compile the same bounded endpoint/control-owner
// implementation. Their only behavioral substitution is `motion_support`.
include!("../../kinetra-worker/src/app.rs");
