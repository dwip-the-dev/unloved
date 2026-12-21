use unloved_darwin::DarwinError;

#[test]
fn darwin_reports_not_implemented_explicitly() {
    let err = DarwinError::NotImplemented("open");
    assert!(err.to_string().contains("open"));
}
