use super::*;

static INIT_APPKIT: Once = Once::new();

#[unsafe(no_mangle)]
pub static mut NS_APP: usize = 0;

/// Errors produced by AppKit compatibility APIs.
#[derive(Debug, Error)]
pub enum AppKitError {
    #[error("AppKit API is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

#[derive(Clone)]
pub(crate) struct WindowState {
    pub title: String,
    pub frame: CGRect,
    pub content_view: usize,
    pub content_view_controller: usize,
    pub first_responder: usize,
    pub visible: bool,
}

#[derive(Clone)]
pub(crate) struct ViewState {
    pub frame: CGRect,
    pub bounds: Option<CGRect>,
    pub superview: usize,
    pub subviews: Vec<usize>,
    pub layer: usize,
    pub wants_layer: bool,
    pub autoresizing_mask: usize,
    pub identifier: Option<String>,
    pub flipped: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct ColorState {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

pub(crate) struct AppKitState {
    pub ns_app: usize,
    pub delegate: usize,
    pub windows: Vec<usize>,
    pub window_data: HashMap<usize, WindowState>,
    pub view_data: HashMap<usize, ViewState>,
    pub color_data: HashMap<usize, ColorState>,
    pub auto_close_frames: Option<u32>,
    pub bundle_title: Option<String>,
    pub host_size: Option<(f64, f64)>,
}

pub(crate) fn state() -> &'static Mutex<AppKitState> {
    static STATE: OnceLock<Mutex<AppKitState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(AppKitState {
            ns_app: 0,
            delegate: 0,
            windows: Vec::new(),
            window_data: HashMap::new(),
            view_data: HashMap::new(),
            color_data: HashMap::new(),
            auto_close_frames: None,
            bundle_title: None,
            host_size: None,
        })
    })
}

/// Optional test hook: exit the AppKit event loop cleanly after presenting `N` frames.
pub fn set_auto_close_after_frames(frames: Option<u32>) {
    if let Ok(mut st) = state().lock() {
        st.auto_close_frames = frames;
    }
}

/// Returns the active app bundle display name (e.g. from `Info.plist`), if set.
#[must_use]
pub fn bundle_title() -> Option<String> {
    state().lock().ok().and_then(|st| st.bundle_title.clone())
}

pub fn ensure_appkit_initialized() {
    ensure_foundation_initialized();
    INIT_APPKIT.call_once(|| {
        crate::application::register_nsapplication();
        crate::window::register_nswindow();
        crate::view::register_nsview();
        crate::color::register_nscolor();
        crate::color::register_nsbezierpath();
        crate::color::register_nsscreen();
        crate::quartzcore::register_quartzcore_and_extended_appkit();
        crate::file_panel::register_file_panel_classes();
    });
}
