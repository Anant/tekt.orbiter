//! Gated assist: Guide and Drive (Phase 1B, R10). Placeholder for #209 so the module boundary
//! exists before any code depends on it.
//!
//! What it may rely on, decided now so Phase 1B does not have to invent it: screen frames through
//! `crate::os::Capture`, model calls only through the opt-in recipients of principle 1, and every
//! session started, cancelled and focus-checked through `crate::session::Controller`, the same one
//! voice and dictation use. Like `voice/`, it names no desktop-shell type and no platform.
//!
//! Ruled out here, as in principles 5, 8 and 9: requesting screen-capture permission in Phase 1A,
//! acting without a request, submitting a composer, and resuming after a stop.
