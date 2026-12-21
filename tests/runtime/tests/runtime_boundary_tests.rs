use unloved_runtime::RuntimeError;

#[test]
fn runtime_reports_not_implemented_explicitly() {
    let err = RuntimeError::NotImplemented;
    assert!(err.to_string().contains("not yet implemented"));
}
