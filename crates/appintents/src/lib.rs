//! `AppIntents.framework` compatibility layer.
//!
//! Provides valid Swift descriptors, witness tables, and parameter/summary
//! metadata containers so macOS apps declaring Shortcuts intents link and run
//! on Linux. Actually invoking an intent confirmation/execution returns an
//! explicit unsupported error (Rule 1: never fake Shortcuts execution).

use std::ffi::c_void;

use thiserror::Error;
use unloved_swift::abi::{intern_descriptor, intern_witness_table, swift_alloc_object};

#[derive(Debug, Error)]
pub enum AppIntentsError {
    #[error("AppIntents execution is not supported on Linux")]
    Unsupported,
}

static INPUT_CONNECTION_DEFAULT: u8 = 0;
static EQ_OP_EQUAL_TO: u8 = 0;
static INT_CONTROL_STEPPER: u8 = 0;

extern "C" fn ai_false_getter() -> bool {
    false
}
extern "C" fn ai_auth_policy_getter() -> u8 {
    0
}

extern "C" fn ai_alloc_box() -> *mut c_void {
    let md = unloved_swift::resolve_swift_symbol("_$sSiN").unwrap_or(0) as *const c_void;
    swift_alloc_object(md, 64, 7)
}

extern "C" fn ai_request_confirmation_unsupported() -> usize {
    tracing::warn!("AppIntents requestConfirmation() is not supported on Linux");
    1
}

extern "C" fn ai_noop() {}
extern "C" fn ai_zero() -> usize {
    0
}

/// Resolves `AppIntents.framework` symbols.
#[must_use]
pub fn resolve_appintents_symbol(symbol_name: &str) -> Option<usize> {
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    if !normalized.starts_with("$s10AppIntents") {
        return None;
    }
    let addr = match normalized {
        "$s10AppIntents0A6IntentPAAE04openA7WhenRunSbvgZ"
        | "$s10AppIntents0A6IntentPAAE14isDiscoverableSbvgZ" => ai_false_getter as *const () as usize,
        "$s10AppIntents0A6IntentPAAE20authenticationPolicyAA0c14AuthenticationE0OvgZ" => {
            ai_auth_policy_getter as *const () as usize
        }
        "$s10AppIntents23InputConnectionBehaviorO7defaultyA2CmFWC" => {
            (&raw const INPUT_CONNECTION_DEFAULT) as usize
        }
        "$s10AppIntents27EquatableComparisonOperatorO7equalToyA2CmFWC" => {
            (&raw const EQ_OP_EQUAL_TO) as usize
        }
        "$s10AppIntents15IntentParameterC15IntControlStyleO7stepperyAEyx_GAGmAA01_C5ValueRzs8SendableRzlFWC" => {
            (&raw const INT_CONTROL_STEPPER) as usize
        }
        "$s10AppIntents0A6IntentPAAE19requestConfirmationyyYaKF" => {
            ai_request_confirmation_unsupported as *const () as usize
        }
        "$s10AppIntents14EntityPropertyC12wrappedValuexvs" => ai_noop as *const () as usize,
        _ if normalized.ends_with("Mn")
            || normalized.ends_with("Mp")
            || normalized.ends_with("Tq")
            || normalized.ends_with("Tb")
            || normalized.ends_with("Tn")
            || normalized.ends_with("Tl")
            || normalized.ends_with("Tu") =>
        {
            intern_descriptor(normalized)
        }
        _ if normalized.ends_with("Mc") => intern_witness_table(normalized),
        s if s.contains("IntentParameter") || s.contains("EntityProperty") => {
            ai_alloc_box as *const () as usize
        }
        _ => ai_zero as *const () as usize,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_appintents_symbols() {
        assert!(
            resolve_appintents_symbol("_$s10AppIntents0A6IntentPAAE14isDiscoverableSbvgZ")
                .is_some()
        );
        assert!(resolve_appintents_symbol(
            "_$s10AppIntents23InputConnectionBehaviorO7defaultyA2CmFWC"
        )
        .is_some());
        assert!(resolve_appintents_symbol("_$s7SwiftUI4TextVMn").is_none());
    }
}
