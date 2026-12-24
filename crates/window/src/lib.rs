//! Linux windowing backend for Unloved (`winit` + `softbuffer` on Wayland/X11).

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use softbuffer::{Context, Surface};
use thiserror::Error;
use tracing::{debug, info, warn};
use unloved_graphics::gpu::GpuPresenter;
use unloved_graphics::Framebuffer;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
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

/// Callback invoked whenever a window needs to render into its [`Framebuffer`].
pub type RenderCallback = Box<dyn FnMut(&mut Framebuffer)>;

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
    on_render: RenderCallback,
}

struct DesktopApp {
    pending: Option<(WindowSpec, RenderCallback)>,
    managed: Option<ManagedWindow>,
    auto_close_after_frames: Option<u32>,
    presented_frames: u32,
    last_error: Option<WindowError>,
    next_frame: Option<std::time::Instant>,
}

impl ApplicationHandler for DesktopApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.managed.is_some() {
            return;
        }
        let Some((spec, on_render)) = self.pending.take() else {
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
                managed.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let size = managed.window.inner_size();
                let w = size.width.max(1);
                let h = size.height.max(1);
                managed.framebuffer.resize(w as usize, h as usize);
                (managed.on_render)(&mut managed.framebuffer);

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
                                return;
                            }
                        }
                        // Keep repainting in interactive mode so guest frames
                        // and animation reach the Linux surface.
                        managed.window.request_redraw();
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

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(managed) = self.managed.as_ref() {
            if let Some(next) = self.next_frame {
                let now = std::time::Instant::now();
                if now < next {
                    std::thread::sleep(next - now);
                }
            }
            self.next_frame = Some(std::time::Instant::now() + Duration::from_millis(16));
            managed.window.request_redraw();
        }
    }
}

/// Detects the active Linux display backend from environment variables.
#[must_use]
pub fn detect_display_backend() -> Option<DisplayBackend> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        Some(DisplayBackend::Wayland)
    } else if std::env::var_os("DISPLAY").is_some() {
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
    on_render: RenderCallback,
) -> Result<u32, WindowError> {
    let event_loop = EventLoop::new().map_err(|e| WindowError::EventLoop(e.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = DesktopApp {
        pending: Some((spec, on_render)),
        managed: None,
        auto_close_after_frames,
        presented_frames: 0,
        last_error: None,
        next_frame: None,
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
}
