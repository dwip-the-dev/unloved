use super::*;

pub(crate) fn register_nsautoreleasepool() {
    register_native_class(
        "NSAutoreleasePool",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("init", nsautoreleasepool_init as *const () as usize),
            ("drain", nsautoreleasepool_drain as *const () as usize),
            ("release", nsautoreleasepool_drain as *const () as usize),
        ],
        &[],
    );
}

/// Basic `NSLog(NSString *format, ...)` implementation printing the format string
/// (or formatted value) to stderr.
pub extern "C" fn foundation_nslog(format: Id) {
    let msg = cfstring_to_rust(format.cast()).unwrap_or_else(|| "<nil>".to_string());
    eprintln!("[NSLog] {msg}");
}

