//! General hosting-view adapter hook allowing declarative UI frameworks
//! (such as `unloved-swiftui`'s `NSHostingView`) to paint into an `NSView`
//! framebuffer and receive host keyboard, pointer, and scroll events.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use unloved_graphics::Framebuffer;

/// Adapter implemented by declarative hosting views (e.g. `NSHostingView`).
pub trait HostingViewAdapter: Send + Sync {
    /// Returns `true` when the view's scene graph needs a repaint.
    fn needs_redraw(&self) -> bool;
    /// Renders the hosting view into `fb` (`fb.width()` x `fb.height()`).
    fn paint(&self, fb: &mut Framebuffer);
    /// Handles a mouse click in top-left window coordinates.
    fn on_click(&self, _x: f64, _y: f64) -> bool {
        false
    }
    /// Handles pointer motion in top-left window coordinates.
    fn on_pointer_move(&self, _x: f64, _y: f64) -> bool {
        false
    }
    /// Handles vertical scroll delta (positive = scroll down/content up).
    fn on_scroll(&self, _delta_y: f64) -> bool {
        false
    }
    /// Handles a key press with macOS virtual key code, text, and Cocoa modifiers.
    fn on_key_down(&self, _key_code: u16, _chars: &str, _modifier_flags: u64) -> bool {
        false
    }
}

fn adapters() -> &'static Mutex<HashMap<usize, Arc<dyn HostingViewAdapter>>> {
    static MAP: OnceLock<Mutex<HashMap<usize, Arc<dyn HostingViewAdapter>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Registers a [`HostingViewAdapter`] for an `NSView` instance pointer.
pub fn register_hosting_view_adapter(view_id: usize, adapter: Arc<dyn HostingViewAdapter>) {
    if view_id != 0 {
        if let Ok(mut map) = adapters().lock() {
            map.insert(view_id, adapter);
        }
    }
}

/// Looks up the [`HostingViewAdapter`] attached to `view_id`, if any.
#[must_use]
pub fn get_hosting_view_adapter(view_id: usize) -> Option<Arc<dyn HostingViewAdapter>> {
    adapters()
        .lock()
        .ok()
        .and_then(|map| map.get(&view_id).cloned())
}

/// Removes a registered adapter when its host view is torn down.
pub fn unregister_hosting_view_adapter(view_id: usize) {
    if let Ok(mut map) = adapters().lock() {
        map.remove(&view_id);
    }
}
