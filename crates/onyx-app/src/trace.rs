//! What the app says of its frames on the standard error, for a probe to
//! read (`docs/probing.md`, `ONYX_TRACE`).

use std::time::Instant;

/// `ONYX_TRACE=1` prints what each layout and paint costs, for a probe.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ONYX_TRACE").is_some())
}

/// What something cost, since `since`.
#[cfg(any(target_os = "ios", test))]
pub(crate) fn cost(what: &str, since: Instant) {
    if on() {
        eprintln!("trace {what} {:.2}ms", since.elapsed().as_secs_f64() * 1000.);
    }
}

/// A stamp on the app's own clock, for the gap between an event and the paint after it.
pub(crate) fn stamp(what: &str) {
    if on() {
        static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let t = EPOCH.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.;
        eprintln!("stamp {t:.1} {what}");
    }
}
