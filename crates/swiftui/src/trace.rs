//! Optional runtime tracer (`UNLOVED_TRACE_SWIFTUI=1`) that logs fallback
//! SwiftUI symbol calls so unimplemented ABI entry points can be identified
//! from real guest executions instead of guessing.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("UNLOVED_TRACE_SWIFTUI").is_some())
}

fn seen_fallbacks() -> &'static Mutex<HashSet<String>> {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SEEN.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Logs a SwiftUI symbol that fell through to a generic stub (once per name)
/// when `UNLOVED_TRACE_SWIFTUI` is set.
pub fn record_fallback(symbol: &str) {
    if !enabled() {
        return;
    }
    let is_new = seen_fallbacks()
        .lock()
        .ok()
        .is_some_and(|mut set| set.insert(symbol.to_string()));
    if is_new {
        tracing::info!("SwiftUI fallback stub bound: {symbol}");
    }
}
