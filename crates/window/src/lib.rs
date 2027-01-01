//! Linux windowing backend for Unloved (`winit` + `wgpu`/`softbuffer` on Wayland/X11).

use std::num::NonZeroU32;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static PENDING_TITLE: OnceLock<Mutex<Option<String>>> = OnceLock::new();

/// Queues a live window title update to be applied on the winit UI thread.
pub fn set_pending_window_title(title: String) {
    if let Ok(mut slot) = PENDING_TITLE.get_or_init(|| Mutex::new(None)).lock() {
        *slot = Some(title);
    }
}

fn take_pending_window_title() -> Option<String> {
    PENDING_TITLE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|mut s| s.take())
}

use softbuffer::{Context, Surface};
use thiserror::Error;
use tracing::{debug, info, warn};
use unloved_graphics::gpu::GpuPresenter;
use unloved_graphics::Framebuffer;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, ModifiersState, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{Window, WindowAttributes, WindowId};

/// Supported Linux display server targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayBackend {
    Wayland,
    X11,
}

/// Errors produced by the windowing subsystem.
#[derive(Debug, Error)]
pub enum WindowError {
    #[error("failed to create Linux event loop: {0}")]
    EventLoop(String),

    #[error("failed to create native Linux window: {0}")]
    WindowCreation(String),

    #[error("graphics surface presentation error: {0}")]
    Surface(String),
}

/// Configuration for creating a desktop window.
#[derive(Debug, Clone)]
pub struct WindowSpec {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub resizable: bool,
}

impl Default for WindowSpec {
    fn default() -> Self {
        Self {
            title: "Unloved Application".to_string(),
            width: 800,
            height: 600,
            resizable: true,
        }
    }
}

/// Normalized pointer button identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButtonKind {
    Left,
    Right,
    Middle,
    Other(u16),
}

/// Normalized desktop input event delivered to the guest compatibility layer.
#[derive(Debug, Clone)]
pub enum InputEvent {
    CursorMoved {
        x: f64,
        y: f64,
    },
    CursorEntered,
    CursorLeft,
    MouseButton {
        button: MouseButtonKind,
        pressed: bool,
        click_count: i64,
    },
    MouseWheel {
        dx: f64,
        dy: f64,
        precise: bool,
    },
    Key {
        key_code: u16,
        chars: String,
        chars_no_mods: String,
        pressed: bool,
        repeat: bool,
    },
    ModifiersChanged {
        flags: u64,
    },
}

/// Callback invoked whenever a window needs to render into its [`Framebuffer`].
pub type RenderCallback = Box<dyn FnMut(&mut Framebuffer)>;

/// Interactive render callback returning `true` when the framebuffer changed
/// and should be re-uploaded/presented to the Linux window surface.
pub type InteractiveRenderCallback = Box<dyn FnMut(&mut Framebuffer, bool) -> bool>;

/// Callback invoked for each desktop mouse/keyboard event.
pub type InputCallback = Box<dyn FnMut(InputEvent)>;

/// macOS `NSEventModifierFlags` bit values.
pub mod mac_modifiers {
    pub const SHIFT: u64 = 1 << 17;
    pub const CONTROL: u64 = 1 << 18;
    pub const OPTION: u64 = 1 << 19;
    pub const COMMAND: u64 = 1 << 20;
}

fn modifiers_to_mac_flags(mods: ModifiersState) -> u64 {
    let mut flags = 0u64;
    if mods.shift_key() {
        flags |= mac_modifiers::SHIFT;
    }
    if mods.control_key() {
        flags |= mac_modifiers::CONTROL;
    }
    if mods.alt_key() {
        flags |= mac_modifiers::OPTION;
    }
    if mods.super_key() {
        flags |= mac_modifiers::COMMAND;
    }
    flags
}

/// Maps a `winit` physical key code to the macOS virtual key code (`kVK_*`).
fn key_code_to_mac(physical: PhysicalKey) -> u16 {
    let PhysicalKey::Code(code) = physical else {
        return 0;
    };
    match code {
        KeyCode::KeyA => 0x00,
        KeyCode::KeyS => 0x01,
        KeyCode::KeyD => 0x02,
        KeyCode::KeyF => 0x03,
        KeyCode::KeyH => 0x04,
        KeyCode::KeyG => 0x05,
        KeyCode::KeyZ => 0x06,
        KeyCode::KeyX => 0x07,
        KeyCode::KeyC => 0x08,
        KeyCode::KeyV => 0x09,
        KeyCode::KeyB => 0x0B,
        KeyCode::KeyQ => 0x0C,
        KeyCode::KeyW => 0x0D,
        KeyCode::KeyE => 0x0E,
        KeyCode::KeyR => 0x0F,
        KeyCode::KeyY => 0x10,
        KeyCode::KeyT => 0x11,
        KeyCode::Digit1 => 0x12,
        KeyCode::Digit2 => 0x13,
        KeyCode::Digit3 => 0x14,
        KeyCode::Digit4 => 0x15,
        KeyCode::Digit6 => 0x16,
        KeyCode::Digit5 => 0x17,
        KeyCode::Equal => 0x18,
        KeyCode::Digit9 => 0x19,
        KeyCode::Digit7 => 0x1A,
        KeyCode::Minus => 0x1B,
        KeyCode::Digit8 => 0x1C,
        KeyCode::Digit0 => 0x1D,
        KeyCode::BracketRight => 0x1E,
        KeyCode::KeyO => 0x1F,
        KeyCode::KeyU => 0x20,
        KeyCode::BracketLeft => 0x21,
        KeyCode::KeyI => 0x22,
        KeyCode::KeyP => 0x23,
        KeyCode::Enter => 0x24,
        KeyCode::KeyL => 0x25,
        KeyCode::KeyJ => 0x26,
        KeyCode::Quote => 0x27,
        KeyCode::KeyK => 0x28,
        KeyCode::Semicolon => 0x29,
        KeyCode::Backslash => 0x2A,
        KeyCode::Comma => 0x2B,
        KeyCode::Slash => 0x2C,
        KeyCode::KeyN => 0x2D,
        KeyCode::KeyM => 0x2E,
        KeyCode::Period => 0x2F,
        KeyCode::Tab => 0x30,
        KeyCode::Space => 0x31,
        KeyCode::Backquote => 0x32,
        KeyCode::Backspace => 0x33,
        KeyCode::Escape => 0x35,
        KeyCode::SuperRight => 0x36,
        KeyCode::SuperLeft => 0x37,
        KeyCode::ShiftLeft => 0x38,
        KeyCode::CapsLock => 0x39,
        KeyCode::AltLeft => 0x3A,
        KeyCode::ControlLeft => 0x3B,
        KeyCode::ShiftRight => 0x3C,
        KeyCode::AltRight => 0x3D,
        KeyCode::ControlRight => 0x3E,
        KeyCode::NumpadDecimal => 0x41,
        KeyCode::NumpadMultiply => 0x43,
        KeyCode::NumpadAdd => 0x45,
        KeyCode::NumLock => 0x47,
        KeyCode::NumpadDivide => 0x4B,
        KeyCode::NumpadEnter => 0x4C,
        KeyCode::NumpadSubtract => 0x4E,
        KeyCode::NumpadEqual => 0x51,
        KeyCode::Numpad0 => 0x52,
        KeyCode::Numpad1 => 0x53,
        KeyCode::Numpad2 => 0x54,
        KeyCode::Numpad3 => 0x55,
        KeyCode::Numpad4 => 0x56,
        KeyCode::Numpad5 => 0x57,
        KeyCode::Numpad6 => 0x58,
        KeyCode::Numpad7 => 0x59,
        KeyCode::Numpad8 => 0x5B,
        KeyCode::Numpad9 => 0x5C,
        KeyCode::F5 => 0x60,
        KeyCode::F6 => 0x61,
        KeyCode::F7 => 0x62,
        KeyCode::F3 => 0x63,
        KeyCode::F8 => 0x64,
        KeyCode::F9 => 0x65,
        KeyCode::F11 => 0x67,
        KeyCode::F10 => 0x6D,
        KeyCode::F12 => 0x6F,
        KeyCode::Home => 0x73,
        KeyCode::PageUp => 0x74,
        KeyCode::Delete => 0x75,
        KeyCode::F4 => 0x76,
        KeyCode::End => 0x77,
        KeyCode::F2 => 0x78,
        KeyCode::PageDown => 0x79,
        KeyCode::F1 => 0x7A,
        KeyCode::ArrowLeft => 0x7B,
        KeyCode::ArrowRight => 0x7C,
        KeyCode::ArrowDown => 0x7D,
        KeyCode::ArrowUp => 0x7E,
        _ => 0,
    }
}

fn logical_key_to_chars(key: &Key, text: Option<&str>) -> String {
    if let Some(t) = text {
        if !t.is_empty() {
            return t.to_string();
        }
    }
    match key {
        Key::Character(s) => s.to_string(),
        Key::Named(named) => match named {
            winit::keyboard::NamedKey::Enter => "\r".to_string(),
            winit::keyboard::NamedKey::Tab => "\t".to_string(),
            winit::keyboard::NamedKey::Space => " ".to_string(),
            winit::keyboard::NamedKey::Backspace => "\u{007f}".to_string(),
            winit::keyboard::NamedKey::Delete => "\u{f728}".to_string(),
            winit::keyboard::NamedKey::Escape => "\u{001b}".to_string(),
            winit::keyboard::NamedKey::ArrowUp => "\u{f700}".to_string(),
            winit::keyboard::NamedKey::ArrowDown => "\u{f701}".to_string(),
            winit::keyboard::NamedKey::ArrowLeft => "\u{f702}".to_string(),
            winit::keyboard::NamedKey::ArrowRight => "\u{f703}".to_string(),
            winit::keyboard::NamedKey::Home => "\u{f729}".to_string(),
            winit::keyboard::NamedKey::End => "\u{f72b}".to_string(),
            winit::keyboard::NamedKey::PageUp => "\u{f72c}".to_string(),
            winit::keyboard::NamedKey::PageDown => "\u{f72d}".to_string(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

struct ManagedWindow {
    spec: WindowSpec,
    window: Arc<Window>,
    /// GPU presenter (wgpu) used when available.
    gpu: Option<GpuPresenter>,
    /// Software fallback surface.
    surface: Option<Surface<Arc<Window>, Arc<Window>>>,
    framebuffer: Framebuffer,
    /// Reusable RGBA8 upload buffer for the GPU path.
    rgba: Vec<u8>,
    on_render: InteractiveRenderCallback,
    on_input: Option<InputCallback>,
    needs_present: bool,
    last_click_time: Option<Instant>,
    last_click_button: Option<MouseButtonKind>,
    click_count: i64,
}

struct ScheduledEvent {
    at: Duration,
    action: ScheduledAction,
}

enum ScheduledAction {
    Click { x: f64, y: f64 },
    Move { x: f64, y: f64 },
    Scroll { dx: f64, dy: f64 },
}

fn parse_test_events() -> Vec<ScheduledEvent> {
    let Ok(spec) = std::env::var("UNLOVED_TEST_EVENTS") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in spec.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let Some((cmd, ms_str)) = item.split_once('@') else {
            continue;
        };
        let Ok(ms) = ms_str.trim().parse::<u64>() else {
            continue;
        };
        let (kind, coords) = if let Some((k, c)) = cmd.split_once(':') {
            (k.trim(), c.trim())
        } else {
            ("click", cmd.trim())
        };
        let Some((xs, ys)) = coords.split_once(',') else {
            continue;
        };
        let (Ok(x), Ok(y)) = (xs.trim().parse::<f64>(), ys.trim().parse::<f64>()) else {
            continue;
        };
        let action = match kind {
            "move" => ScheduledAction::Move { x, y },
            "scroll" => ScheduledAction::Scroll { dx: x, dy: y },
            _ => ScheduledAction::Click { x, y },
        };
        out.push(ScheduledEvent {
            at: Duration::from_millis(ms),
            action,
        });
    }
    out.sort_by_key(|e| e.at);
    out
}

struct DesktopApp {
    pending: Option<(WindowSpec, InteractiveRenderCallback, Option<InputCallback>)>,
    managed: Option<ManagedWindow>,
    auto_close_after_frames: Option<u32>,
    presented_frames: u32,
    last_error: Option<WindowError>,
    next_frame: Option<Instant>,
    started_at: Instant,
    test_events: Vec<ScheduledEvent>,
    next_test_event: usize,
}

const FRAME_INTERVAL: Duration = Duration::from_millis(16);

impl ApplicationHandler for DesktopApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.managed.is_some() {
            return;
        }
        let Some((spec, on_render, on_input)) = self.pending.take() else {
            return;
        };

        let attrs = WindowAttributes::default()
            .with_title(spec.title.clone())
            .with_inner_size(LogicalSize::new(
                f64::from(spec.width),
                f64::from(spec.height),
            ))
            .with_resizable(spec.resizable);

        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                self.last_error = Some(WindowError::WindowCreation(err.to_string()));
                event_loop.exit();
                return;
            }
        };

        let phys = window.inner_size();
        let w = phys.width.max(1);
        let h = phys.height.max(1);

        // Prefer the wgpu path; fall back to the CPU softbuffer presenter when
        // no GPU adapter or surface is available.
        let gpu = match GpuPresenter::new(Arc::clone(&window), w, h) {
            Ok(presenter) => Some(presenter),
            Err(err) => {
                warn!("GPU presenter unavailable ({err}); falling back to software presentation");
                None
            }
        };
        let surface = if gpu.is_some() {
            None
        } else {
            let context = match Context::new(Arc::clone(&window)) {
                Ok(c) => c,
                Err(err) => {
                    self.last_error = Some(WindowError::Surface(err.to_string()));
                    event_loop.exit();
                    return;
                }
            };
            match Surface::new(&context, Arc::clone(&window)) {
                Ok(s) => Some(s),
                Err(err) => {
                    self.last_error = Some(WindowError::Surface(err.to_string()));
                    event_loop.exit();
                    return;
                }
            }
        };

        info!(
            "Opened Linux window '{}' ({}x{}, scale={}, {})",
            spec.title,
            w,
            h,
            window.scale_factor(),
            if gpu.is_some() { "wgpu" } else { "software" }
        );
        window.request_redraw();

        self.managed = Some(ManagedWindow {
            spec,
            window,
            gpu,
            surface,
            framebuffer: Framebuffer::new(w as usize, h as usize),
            rgba: Vec::new(),
            on_render,
            on_input,
            needs_present: true,
            last_click_time: None,
            last_click_button: None,
            click_count: 1,
        });
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(managed) = self.managed.as_mut() else {
            return;
        };

        match event {
            WindowEvent::CloseRequested => {
                debug!("Window '{}' close requested", managed.spec.title);
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                let w = new_size.width.max(1);
                let h = new_size.height.max(1);
                managed.framebuffer.resize(w as usize, h as usize);
                if let Some(gpu) = managed.gpu.as_mut() {
                    gpu.resize(w, h);
                }
                managed.needs_present = true;
                managed.window.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let x = position.x;
                let y = position.y;
                if let Some(cb) = managed.on_input.as_mut() {
                    cb(InputEvent::CursorMoved { x, y });
                }
                managed.window.request_redraw();
            }
            WindowEvent::CursorEntered { .. } => {
                if let Some(cb) = managed.on_input.as_mut() {
                    cb(InputEvent::CursorEntered);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(cb) = managed.on_input.as_mut() {
                    cb(InputEvent::CursorLeft);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let kind = match button {
                    MouseButton::Left => MouseButtonKind::Left,
                    MouseButton::Right => MouseButtonKind::Right,
                    MouseButton::Middle => MouseButtonKind::Middle,
                    MouseButton::Back => MouseButtonKind::Other(3),
                    MouseButton::Forward => MouseButtonKind::Other(4),
                    MouseButton::Other(n) => MouseButtonKind::Other(n),
                };
                let pressed = state == ElementState::Pressed;
                let click_count = if pressed {
                    let now = Instant::now();
                    let is_double = managed.last_click_button == Some(kind)
                        && managed
                            .last_click_time
                            .is_some_and(|t| now.duration_since(t) <= Duration::from_millis(450));
                    let next = if is_double {
                        (managed.click_count + 1).min(3)
                    } else {
                        1
                    };
                    managed.last_click_time = Some(now);
                    managed.last_click_button = Some(kind);
                    managed.click_count = next;
                    next
                } else {
                    managed.click_count
                };
                if let Some(cb) = managed.on_input.as_mut() {
                    cb(InputEvent::MouseButton {
                        button: kind,
                        pressed,
                        click_count,
                    });
                }
                managed.window.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy, precise) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        (f64::from(x) * 24.0, f64::from(y) * 24.0, false)
                    }
                    MouseScrollDelta::PixelDelta(pos) => (pos.x, pos.y, true),
                };
                if let Some(cb) = managed.on_input.as_mut() {
                    cb(InputEvent::MouseWheel { dx, dy, precise });
                }
                managed.window.request_redraw();
            }
            WindowEvent::ModifiersChanged(mods) => {
                let flags = modifiers_to_mac_flags(mods.state());
                if let Some(cb) = managed.on_input.as_mut() {
                    cb(InputEvent::ModifiersChanged { flags });
                }
            }
            WindowEvent::KeyboardInput { event: key_ev, .. } => {
                let key_code = key_code_to_mac(key_ev.physical_key);
                let chars = logical_key_to_chars(&key_ev.logical_key, key_ev.text.as_deref());
                let chars_no_mods = logical_key_to_chars(&key_ev.key_without_modifiers(), None);
                let pressed = key_ev.state == ElementState::Pressed;
                if let Some(cb) = managed.on_input.as_mut() {
                    cb(InputEvent::Key {
                        key_code,
                        chars,
                        chars_no_mods,
                        pressed,
                        repeat: key_ev.repeat,
                    });
                }
                managed.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let size = managed.window.inner_size();
                let w = size.width.max(1);
                let h = size.height.max(1);
                let resized = managed.framebuffer.width() != w as usize
                    || managed.framebuffer.height() != h as usize;
                if resized {
                    managed.framebuffer.resize(w as usize, h as usize);
                }
                let force_present = managed.needs_present || resized;
                let dirty = (managed.on_render)(&mut managed.framebuffer, force_present);
                if let Some(new_title) = take_pending_window_title() {
                    managed.window.set_title(&new_title);
                    managed.spec.title = new_title;
                }
                if !dirty && !force_present {
                    unloved_graphics::vsync::notify_frame_presented();
                    return;
                }
                managed.needs_present = false;

                let presented = if let Some(gpu) = managed.gpu.as_mut() {
                    managed.framebuffer.copy_rgba8_into(&mut managed.rgba);
                    match gpu.present_rgba(w, h, &managed.rgba) {
                        Ok(()) => Ok(()),
                        Err(err) => Err(err.to_string()),
                    }
                } else if let (Some(nzw), Some(nzh)) = (NonZeroU32::new(w), NonZeroU32::new(h)) {
                    match managed.surface.as_mut() {
                        Some(surface) => {
                            if let Err(err) = surface.resize(nzw, nzh) {
                                self.last_error = Some(WindowError::Surface(err.to_string()));
                                event_loop.exit();
                                return;
                            }
                            match surface.buffer_mut() {
                                Ok(mut buf) => {
                                    managed.framebuffer.copy_into_slice(&mut buf);
                                    buf.present().map_err(|e| e.to_string())
                                }
                                Err(err) => Err(err.to_string()),
                            }
                        }
                        None => Err("no window surface".to_string()),
                    }
                } else {
                    Ok(())
                };

                match presented {
                    Ok(()) => {
                        unloved_graphics::vsync::notify_frame_presented();
                        self.presented_frames += 1;
                        if let Some(limit) = self.auto_close_after_frames {
                            if self.presented_frames >= limit {
                                event_loop.exit();
                            }
                        }
                    }
                    Err(err) => {
                        self.last_error = Some(WindowError::Surface(err));
                        event_loop.exit();
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(managed) = self.managed.as_mut() else {
            return;
        };
        let elapsed = self.started_at.elapsed();
        while let Some(ev) = self.test_events.get(self.next_test_event) {
            if elapsed < ev.at {
                break;
            }
            if let Some(cb) = managed.on_input.as_mut() {
                match ev.action {
                    ScheduledAction::Move { x, y } => {
                        cb(InputEvent::CursorMoved { x, y });
                    }
                    ScheduledAction::Click { x, y } => {
                        cb(InputEvent::CursorMoved { x, y });
                        cb(InputEvent::MouseButton {
                            button: MouseButtonKind::Left,
                            pressed: true,
                            click_count: 1,
                        });
                        cb(InputEvent::MouseButton {
                            button: MouseButtonKind::Left,
                            pressed: false,
                            click_count: 1,
                        });
                    }
                    ScheduledAction::Scroll { dx, dy } => {
                        cb(InputEvent::MouseWheel {
                            dx,
                            dy,
                            precise: false,
                        });
                    }
                }
            }
            self.next_test_event += 1;
            managed.window.request_redraw();
        }
        let now = Instant::now();
        let next = self.next_frame.unwrap_or(now);
        if now >= next {
            self.next_frame = Some(now + FRAME_INTERVAL);
            managed.window.request_redraw();
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + FRAME_INTERVAL));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(next));
        }
    }
}

/// Detects the active Linux display backend from environment variables.
#[must_use]
pub fn detect_display_backend() -> Option<DisplayBackend> {
    if let Some(wayland) = std::env::var_os("WAYLAND_DISPLAY") {
        let socket = std::path::PathBuf::from(&wayland);
        let socket = if socket.is_absolute() {
            socket
        } else {
            std::env::var_os("XDG_RUNTIME_DIR")
                .map(|dir| std::path::PathBuf::from(dir).join(&wayland))
                .unwrap_or(socket)
        };
        if socket.exists() {
            return Some(DisplayBackend::Wayland);
        }
        // Fall back to X11 when the Wayland socket is unavailable.
        if std::env::var_os("DISPLAY").is_some() {
            return Some(DisplayBackend::X11);
        }
        return None;
    }
    if std::env::var_os("DISPLAY").is_some() {
        Some(DisplayBackend::X11)
    } else {
        None
    }
}

/// Opens a native Linux window via `winit` and runs the event loop until closed
/// (or until `auto_close_after_frames` frames have been presented, useful for tests).
pub fn run_window(
    spec: WindowSpec,
    auto_close_after_frames: Option<u32>,
    mut on_render: RenderCallback,
) -> Result<u32, WindowError> {
    run_window_interactive(
        spec,
        auto_close_after_frames,
        Box::new(move |fb, _force| {
            on_render(fb);
            true
        }),
        None,
    )
}

/// Opens a native Linux window with dirty-frame skipping and desktop input
/// event forwarding.
pub fn run_window_interactive(
    spec: WindowSpec,
    auto_close_after_frames: Option<u32>,
    on_render: InteractiveRenderCallback,
    on_input: Option<InputCallback>,
) -> Result<u32, WindowError> {
    let event_loop = EventLoop::new().map_err(|e| WindowError::EventLoop(e.to_string()))?;

    let mut app = DesktopApp {
        pending: Some((spec, on_render, on_input)),
        managed: None,
        auto_close_after_frames,
        presented_frames: 0,
        last_error: None,
        next_frame: None,
        started_at: Instant::now(),
        test_events: parse_test_events(),
        next_test_event: 0,
    };
    event_loop
        .run_app(&mut app)
        .map_err(|e| WindowError::EventLoop(e.to_string()))?;

    if let Some(err) = app.last_error {
        return Err(err);
    }
    Ok(app.presented_frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_spec_defaults_are_sane() {
        let spec = WindowSpec::default();
        assert_eq!(spec.width, 800);
        assert_eq!(spec.height, 600);
        assert!(spec.resizable);
    }

    #[test]
    fn maps_common_mac_key_codes() {
        assert_eq!(key_code_to_mac(PhysicalKey::Code(KeyCode::KeyA)), 0x00);
        assert_eq!(key_code_to_mac(PhysicalKey::Code(KeyCode::Enter)), 0x24);
        assert_eq!(key_code_to_mac(PhysicalKey::Code(KeyCode::Escape)), 0x35);
        assert_eq!(key_code_to_mac(PhysicalKey::Code(KeyCode::Backspace)), 0x33);
        assert_eq!(key_code_to_mac(PhysicalKey::Code(KeyCode::ArrowLeft)), 0x7B);
    }
}
