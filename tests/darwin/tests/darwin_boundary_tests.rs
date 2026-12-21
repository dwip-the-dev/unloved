use unloved_darwin::{resolve_libsystem_symbol, DarwinError};

#[test]
fn darwin_resolves_core_symbols_and_keeps_unimplemented_explicit() {
    assert!(resolve_libsystem_symbol("_printf").is_some());
    assert!(resolve_libsystem_symbol("_puts").is_some());
    assert!(resolve_libsystem_symbol("_write").is_some());
    assert!(resolve_libsystem_symbol("_exit").is_some());
    let err = DarwinError::NotImplemented("kqueue");
    assert!(err.to_string().contains("kqueue"));
}
