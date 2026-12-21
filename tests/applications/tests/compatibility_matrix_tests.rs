use unloved_diagnostics::ApplicationCompatibilityStatus;
use unloved_macho::Architecture;

#[test]
fn application_compatibility_statuses_are_explicit() {
    assert_eq!(
        ApplicationCompatibilityStatus::NotTested.to_string(),
        "Not tested"
    );
    assert_eq!(Architecture::X86_64.as_str(), "x86_64");
}
