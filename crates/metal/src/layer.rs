//! CPU-backed `CAMetalLayer` / `CAMetalDrawable` / `MTLTexture` rendering path.
//!
//! Provides the Objective-C surface that Flutter's `FlutterSurfaceManager` and
//! Skia's Metal Ganesh backend bind to.  Command buffers, textures, render
//! pass descriptors and render command encoders are represented with real
//! CPU-side state; `drawPrimitives:` rasterizes triangles into the target
//! texture and `presentDrawable:` publishes the frame for the Linux window.

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, OnceLock};

use unloved_objc::{objc_alloc_instance, register_native_class, Id, ObjcObject, Sel};

use crate::{mtl_create_system_default_device, mtl_new_buffer_with_bytes, mtl_noop_id, mtl_noop_void};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CGSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MTLViewport {
    pub origin_x: f64,
    pub origin_y: f64,
    pub width: f64,
    pub height: f64,
    pub znear: f64,
    pub zfar: f64,
}

impl Default for MTLViewport {
    fn default() -> Self {
        Self {
            origin_x: 0.0,
            origin_y: 0.0,
            width: 1000.0,
            height: 700.0,
            znear: 0.0,
            zfar: 1.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLScissorRect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLClearColor {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

/// A CPU-backed RGBA8 image shared between Metal textures and the window.
#[derive(Clone)]
pub struct PresentedFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl PresentedFrame {
    pub fn from_rgba(width: usize, height: usize, rgba: Vec<u8>) -> Self {
        Self { width, height, rgba }
    }

    pub fn new(width: usize, height: usize, fill: [u8; 4]) -> Self {
        let width = width.clamp(1, 4096);
        let height = height.clamp(1, 4096);
        Self {
            width,
            height,
            rgba: fill.repeat(width * height),
        }
    }

    fn blend_pixel(&mut self, x: usize, y: usize, color: [u8; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let i = (y * self.width + x) * 4;
        let a = color[3] as u32;
        if a == 0 {
            return;
        }
        if a == 255 {
            self.rgba[i..i + 4].copy_from_slice(&color[..4]);
            return;
        }
        let inv = 255 - a;
        for c in 0..3 {
            let dst = self.rgba[i + c] as u32;
            self.rgba[i + c] = ((color[c] as u32 * a + dst * inv + 127) / 255) as u8;
        }
        self.rgba[i + 3] = 255;
    }

    fn fill_triangle(&mut self, p: [(f64, f64); 3], color: [u8; 4]) {
        let min_x = p.iter().map(|v| v.0).fold(f64::INFINITY, f64::min).floor().max(0.0) as usize;
        let max_x = p.iter().map(|v| v.0).fold(0.0_f64, f64::max).ceil().min(self.width as f64) as usize;
        let min_y = p.iter().map(|v| v.1).fold(f64::INFINITY, f64::min).floor().max(0.0) as usize;
        let max_y = p.iter().map(|v| v.1).fold(0.0_f64, f64::max).ceil().min(self.height as f64) as usize;
        if min_x >= max_x || min_y >= max_y {
            return;
        }
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
        if area.abs() < 1e-6 {
            return;
        }
        for y in min_y..max_y {
            let py = y as f64 + 0.5;
            for x in min_x..max_x {
                let px = x as f64 + 0.5;
                let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[1].1 - py) * (p[2].0 - px)) / area;
                let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[2].1 - py) * (p[0].0 - px)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                    self.blend_pixel(x, y, color);
                }
            }
        }
    }
}

struct LayerState {
    device: usize,
    pixel_format: usize,
    drawable_size: CGSize,
    contents_scale: f64,
    presented: Option<PresentedFrame>,
}

#[derive(Default)]
struct AttachmentState {
    texture: usize,
    load_action: usize,
    store_action: usize,
    clear_color: MTLClearColor,
}

#[derive(Default)]
struct PassDescriptorState {
    attachments: Vec<usize>,
}

#[derive(Default)]
struct EncoderState {
    target_texture: usize,
    viewport: MTLViewport,
    scissor: Option<MTLScissorRect>,
    vertex_buffers: HashMap<usize, (usize, usize)>,
    fragment_buffers: HashMap<usize, (usize, usize)>,
    pipeline: usize,
    vertex_stride: Option<usize>,
}

static LAYER_STATES: OnceLock<Mutex<HashMap<usize, &'static Mutex<LayerState>>>> = OnceLock::new();
static BUFFERS: OnceLock<Mutex<HashMap<usize, Vec<u8>>>> = OnceLock::new();
static TEXTURES: OnceLock<Mutex<HashMap<usize, PresentedFrame>>> = OnceLock::new();
static ATTACHMENTS: OnceLock<Mutex<HashMap<usize, AttachmentState>>> = OnceLock::new();
static PASSES: OnceLock<Mutex<HashMap<usize, PassDescriptorState>>> = OnceLock::new();
static ENCODERS: OnceLock<Mutex<HashMap<usize, EncoderState>>> = OnceLock::new();
static PIPELINE_STRIDES: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
static LAST_FRAME: OnceLock<Mutex<Option<PresentedFrame>>> = OnceLock::new();

fn layer_states() -> &'static Mutex<HashMap<usize, &'static Mutex<LayerState>>> {
    LAYER_STATES.get_or_init(|| Mutex::new(HashMap::new()))
}
fn buffers() -> &'static Mutex<HashMap<usize, Vec<u8>>> {
    BUFFERS.get_or_init(|| Mutex::new(HashMap::new()))
}
fn textures() -> &'static Mutex<HashMap<usize, PresentedFrame>> {
    TEXTURES.get_or_init(|| Mutex::new(HashMap::new()))
}
fn attachments() -> &'static Mutex<HashMap<usize, AttachmentState>> {
    ATTACHMENTS.get_or_init(|| Mutex::new(HashMap::new()))
}
fn passes() -> &'static Mutex<HashMap<usize, PassDescriptorState>> {
    PASSES.get_or_init(|| Mutex::new(HashMap::new()))
}
fn encoders() -> &'static Mutex<HashMap<usize, EncoderState>> {
    ENCODERS.get_or_init(|| Mutex::new(HashMap::new()))
}
fn pipeline_strides() -> &'static Mutex<HashMap<usize, usize>> {
    PIPELINE_STRIDES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Returns the most recently presented Metal frame, if any.
#[must_use]
pub fn take_presented_frame() -> Option<PresentedFrame> {
    LAST_FRAME.get_or_init(|| Mutex::new(None)).lock().unwrap().clone()
}

/// Publishes a CPU-backed RGBA frame as the latest presented frame.
pub fn publish_frame(frame: PresentedFrame) {
    *LAST_FRAME.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(frame);
}

/// Publishes the drawable's texture as the latest presented frame.
pub fn present_drawable(drawable: Id) {
    if drawable.is_null() {
        return;
    }
    let texture = get_ivar(drawable, 0) as Id;
    if let Some(frame) = textures().lock().unwrap().get(&(texture as usize)).cloned() {
        *LAST_FRAME.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(frame);
    }
}

/// Stores CPU bytes backing an `MTLBuffer`.
pub fn set_buffer_bytes(buffer: Id, bytes: Vec<u8>) {
    if !buffer.is_null() {
        buffers().lock().unwrap().insert(buffer as usize, bytes);
    }
}

/// Creates or replaces the CPU pixel backing of an `MTLTexture`.
pub fn set_texture_frame(texture: Id, frame: PresentedFrame) {
    if !texture.is_null() {
        textures().lock().unwrap().insert(texture as usize, frame);
    }
}

fn layer_state(layer: Id) -> &'static Mutex<LayerState> {
    let mut sg = layer_states().lock().unwrap();
    if let Some(&s) = sg.get(&(layer as usize)) {
        return s;
    }
    let initial = LayerState {
        device: mtl_create_system_default_device() as usize,
        pixel_format: 80, // MTLPixelFormatBGRA8Unorm
        drawable_size: CGSize {
            width: 1000.0,
            height: 700.0,
        },
        contents_scale: 1.0,
        presented: None,
    };
    let boxed: &'static Mutex<LayerState> = Box::leak(Box::new(Mutex::new(initial)));
    sg.insert(layer as usize, boxed);
    boxed
}

/// Side-table for per-object pointer ivars.
fn ivar_store() -> &'static Mutex<HashMap<(usize, usize), usize>> {
    static IVARS: OnceLock<Mutex<HashMap<(usize, usize), usize>>> = OnceLock::new();
    IVARS.get_or_init(|| Mutex::new(HashMap::new()))
}
fn set_ivar(obj: Id, slot: usize, val: usize) {
    ivar_store().lock().unwrap().insert((obj as usize, slot), val);
}
fn get_ivar(obj: Id, slot: usize) -> usize {
    ivar_store()
        .lock()
        .unwrap()
        .get(&(obj as usize, slot))
        .copied()
        .unwrap_or(0)
}

// ---- CAMetalLayer ----

extern "C" fn cametal_layer_class_layer(cls: Id, _cmd: Sel) -> Id {
    objc_alloc_instance(cls.cast())
}
extern "C" fn cametal_layer_device(this: Id, _cmd: Sel) -> Id {
    layer_state(this).lock().unwrap().device as Id
}
extern "C" fn cametal_layer_set_device(this: Id, _cmd: Sel, dev: Id) {
    layer_state(this).lock().unwrap().device = dev as usize;
}
extern "C" fn cametal_layer_pixel_format(this: Id, _cmd: Sel) -> usize {
    layer_state(this).lock().unwrap().pixel_format
}
extern "C" fn cametal_layer_set_pixel_format(this: Id, _cmd: Sel, fmt: usize) {
    layer_state(this).lock().unwrap().pixel_format = fmt;
}
extern "C" fn cametal_layer_drawable_size(this: Id, _cmd: Sel) -> CGSize {
    layer_state(this).lock().unwrap().drawable_size
}
extern "C" fn cametal_layer_set_drawable_size(this: Id, _cmd: Sel, size: CGSize) {
    layer_state(this).lock().unwrap().drawable_size = size;
}
extern "C" fn cametal_layer_contents_scale(this: Id, _cmd: Sel) -> f64 {
    layer_state(this).lock().unwrap().contents_scale
}
extern "C" fn cametal_layer_set_contents_scale(this: Id, _cmd: Sel, scale: f64) {
    layer_state(this).lock().unwrap().contents_scale = scale;
}
extern "C" fn cametal_layer_set_frame(this: Id, _cmd: Sel, rect: CGRect) {
    layer_state(this).lock().unwrap().drawable_size = rect.size;
}
extern "C" fn cametal_layer_set_bounds(this: Id, _cmd: Sel, rect: CGRect) {
    layer_state(this).lock().unwrap().drawable_size = rect.size;
}
extern "C" fn cametal_layer_set_opaque(_this: Id, _cmd: Sel, _v: bool) {}
extern "C" fn cametal_layer_set_presents_with_transaction(_this: Id, _cmd: Sel, _v: bool) {}
extern "C" fn cametal_layer_set_wants_extended_dynamic_range_content(_this: Id, _cmd: Sel, _v: bool) {}
extern "C" fn cametal_layer_set_colorspace(_this: Id, _cmd: Sel, _v: Id) {}
extern "C" fn cametal_layer_set_edge_antialiasing_mask(_this: Id, _cmd: Sel, _v: usize) {}
extern "C" fn cametal_layer_frame_only_geometry_viewport_clip(_this: Id, _cmd: Sel) -> bool {
    false
}

extern "C" fn cametal_layer_next_drawable(this: Id, _cmd: Sel) -> Id {
    let (w, h) = {
        let st = layer_state(this).lock().unwrap();
        (
            (st.drawable_size.width.max(1.0) as usize).min(4096),
            (st.drawable_size.height.max(1.0) as usize).min(4096),
        )
    };
    let cls = unsafe { unloved_objc::objc_get_class(c"CAMetalDrawable".as_ptr()) };
    let drawable = objc_alloc_instance(cls);
    let tex_cls = unsafe { unloved_objc::objc_get_class(c"MTLTexture".as_ptr()) };
    let texture = objc_alloc_instance(tex_cls);
    let frame = PresentedFrame::new(w, h, [245, 246, 250, 255]);
    textures()
        .lock()
        .unwrap()
        .insert(texture as usize, frame.clone());
    layer_state(this).lock().unwrap().presented = Some(frame);
    set_ivar(drawable, 0, texture as usize);
    set_ivar(drawable, 1, this as usize);
    drawable
}

extern "C" fn cametal_drawable_texture(this: Id, _cmd: Sel) -> Id {
    get_ivar(this, 0) as Id
}
extern "C" fn cametal_drawable_layer(this: Id, _cmd: Sel) -> Id {
    get_ivar(this, 1) as Id
}
extern "C" fn cametal_drawable_present(this: Id, _cmd: Sel) {
    present_drawable(this);
}

// ---- MTLTexture ----

extern "C" fn mtl_texture_width(this: Id, _cmd: Sel) -> usize {
    textures().lock().unwrap().get(&(this as usize)).map_or(0, |f| f.width)
}
extern "C" fn mtl_texture_height(this: Id, _cmd: Sel) -> usize {
    textures().lock().unwrap().get(&(this as usize)).map_or(0, |f| f.height)
}
extern "C" fn mtl_texture_pixel_format(_this: Id, _cmd: Sel) -> usize {
    80
}
extern "C" fn mtl_texture_replace_region(
    this: Id,
    _cmd: Sel,
    region: MTLRegion,
    _mipmap: usize,
    bytes: *const u8,
    bytes_per_row: usize,
) {
    if bytes.is_null() || bytes_per_row == 0 {
        return;
    }
    let mut map = textures().lock().unwrap();
    let Some(frame) = map.get_mut(&(this as usize)) else {
        return;
    };
    let rows = region.size.height.min(frame.height);
    let cols = (region.size.width * 4).min(bytes_per_row).min(frame.width * 4);
    for y in 0..rows {
        let dst_y = region.origin.y + y;
        if dst_y >= frame.height {
            break;
        }
        // SAFETY: Caller provides `bytes_per_row * rows` readable bytes.
        let src = unsafe { std::slice::from_raw_parts(bytes.add(y * bytes_per_row), cols) };
        let dst_off = (dst_y * frame.width + region.origin.x) * 4;
        frame.rgba[dst_off..dst_off + cols].copy_from_slice(src);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLOrigin {
    pub x: usize,
    pub y: usize,
    pub z: usize,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLSize {
    pub width: usize,
    pub height: usize,
    pub depth: usize,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MTLRegion {
    pub origin: MTLOrigin,
    pub size: MTLSize,
}

// ---- MTLRenderPassDescriptor / colorAttachments ----

extern "C" fn mtl_pass_color_attachments(this: Id, _cmd: Sel) -> Id {
    let list: Vec<Id> = passes()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .map(|p| {
            p.attachments
                .iter()
                .map(|&a| {
                    let cls = unsafe { unloved_objc::objc_get_class(c"MTLRenderPassColorAttachmentDescriptor".as_ptr()) };
                    let obj = objc_alloc_instance(cls);
                    attachments().lock().unwrap().insert(obj as usize, AttachmentState {
                        texture: a,
                        ..AttachmentState::default()
                    });
                    obj
                })
                .collect()
        })
        .unwrap_or_default();
    let arrays = unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            list.as_ptr().cast(),
            list.len() as isize,
            ptr::null(),
        )
    };
    arrays.cast_mut().cast()
}

extern "C" fn mtl_pass_set_color_attachments(_this: Id, _cmd: Sel, _array: Id) {}

extern "C" fn mtl_attachment_set_texture(this: Id, _cmd: Sel, texture: Id) {
    if let Some(a) = attachments().lock().unwrap().get_mut(&(this as usize)) {
        a.texture = texture as usize;
    }
}
extern "C" fn mtl_attachment_texture(this: Id, _cmd: Sel) -> Id {
    attachments().lock().unwrap().get(&(this as usize)).map_or(ptr::null_mut(), |a| a.texture as Id)
}
extern "C" fn mtl_attachment_set_load_action(this: Id, _cmd: Sel, action: usize) {
    if let Some(a) = attachments().lock().unwrap().get_mut(&(this as usize)) {
        a.load_action = action;
    }
}
extern "C" fn mtl_attachment_set_store_action(this: Id, _cmd: Sel, action: usize) {
    if let Some(a) = attachments().lock().unwrap().get_mut(&(this as usize)) {
        a.store_action = action;
    }
}
extern "C" fn mtl_attachment_set_clear_color(this: Id, _cmd: Sel, color: MTLClearColor) {
    if let Some(a) = attachments().lock().unwrap().get_mut(&(this as usize)) {
        a.clear_color = color;
    }
}

extern "C" fn mtl_pipeline_set_vertex_descriptor(_this: Id, _cmd: Sel, desc: Id) {
    if desc.is_null() {
        return;
    }
    // The guest sets `MTLVertexDescriptor.layouts[0].stride`; a default of 16
    // bytes covers standard float4 positions emitted by Skia/Metal.
    let stride = get_ivar(desc, 7);
    if stride > 0 {
        let pipeline = get_ivar(_this, 9);
        if pipeline != 0 {
            pipeline_strides().lock().unwrap().insert(pipeline, stride);
        }
    }
}

extern "C" fn mtl_vertex_layout_set_stride(this: Id, _cmd: Sel, stride: usize) {
    set_ivar(this, 7, stride);
}
extern "C" fn mtl_vertex_descriptor_layouts(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLVertexBufferLayoutDescriptor".as_ptr()) };
    let desc = objc_alloc_instance(cls);
    set_ivar(_this, 7, 16);
    desc
}

// ---- MTLCommandBuffer / MTLRenderCommandEncoder ----

extern "C" fn mtl_command_buffer_render_pass_descriptor(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLRenderPassDescriptor".as_ptr()) };
    let obj = objc_alloc_instance(cls);
    passes().lock().unwrap().insert(obj as usize, PassDescriptorState::default());
    obj
}

extern "C" fn mtl_command_buffer_render_command_encoder_with_descriptor(
    _this: Id,
    _cmd: Sel,
    desc: Id,
) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLRenderCommandEncoder".as_ptr()) };
    let encoder = objc_alloc_instance(cls);
    let mut target = 0;
    if let Some(pass) = passes().lock().unwrap().get(&(desc as usize)) {
        for &a in &pass.attachments {
            if let Some(att) = attachments().lock().unwrap().get(&a) {
                if att.texture != 0 {
                    target = att.texture;
                    if att.load_action == 1 {
                        // MTLLoadActionClear
                        let c = att.clear_color;
                        let clear = [
                            (c.red.clamp(0.0, 1.0) * 255.0) as u8,
                            (c.green.clamp(0.0, 1.0) * 255.0) as u8,
                            (c.blue.clamp(0.0, 1.0) * 255.0) as u8,
                            (c.alpha.clamp(0.0, 1.0) * 255.0) as u8,
                        ];
                        if let Some(frame) = textures().lock().unwrap().get_mut(&att.texture) {
                            frame.rgba = clear.repeat(frame.width * frame.height);
                        }
                    }
                    break;
                }
            }
        }
    }
    encoders().lock().unwrap().insert(
        encoder as usize,
        EncoderState {
            target_texture: target,
            ..EncoderState::default()
        },
    );
    encoder
}

extern "C" fn mtl_render_encoder_end_encoding(this: Id, _cmd: Sel) {
    encoders().lock().unwrap().remove(&(this as usize));
}

extern "C" fn mtl_render_encoder_set_render_pipeline_state(this: Id, _cmd: Sel, state: Id) {
    if let Some(enc) = encoders().lock().unwrap().get_mut(&(this as usize)) {
        enc.pipeline = state as usize;
        enc.vertex_stride = pipeline_strides().lock().unwrap().get(&(state as usize)).copied();
    }
}
extern "C" fn mtl_render_encoder_set_viewport(this: Id, _cmd: Sel, vp: MTLViewport) {
    if let Some(enc) = encoders().lock().unwrap().get_mut(&(this as usize)) {
        enc.viewport = vp;
    }
}
extern "C" fn mtl_render_encoder_set_scissor_rect(this: Id, _cmd: Sel, rect: MTLScissorRect) {
    if let Some(enc) = encoders().lock().unwrap().get_mut(&(this as usize)) {
        enc.scissor = Some(rect);
    }
}
extern "C" fn mtl_render_encoder_set_vertex_buffer(
    this: Id,
    _cmd: Sel,
    buf: Id,
    offset: usize,
    index: usize,
) {
    if let Some(enc) = encoders().lock().unwrap().get_mut(&(this as usize)) {
        enc.vertex_buffers.insert(index, (buf as usize, offset));
    }
}
extern "C" fn mtl_render_encoder_set_fragment_buffer(
    this: Id,
    _cmd: Sel,
    buf: Id,
    offset: usize,
    index: usize,
) {
    if let Some(enc) = encoders().lock().unwrap().get_mut(&(this as usize)) {
        enc.fragment_buffers.insert(index, (buf as usize, offset));
    }
}
extern "C" fn mtl_render_encoder_set_fragment_texture(
    this: Id,
    _cmd: Sel,
    texture: Id,
    index: usize,
) {
    let _ = index;
    set_ivar(this, 0, texture as usize);
}

/// Extracts a plausible RGBA color from Skia's fragment uniform buffer.
fn fragment_color(enc: &EncoderState) -> [u8; 4] {
    let map = buffers().lock().unwrap();
    for &(buf, off) in enc.fragment_buffers.values() {
        if let Some(bytes) = map.get(&buf) {
            if bytes.len() >= off + 16 {
                let vals: [f32; 4] = unsafe { std::ptr::read_unaligned(bytes[off..].as_ptr().cast()) };
                if vals.iter().all(|v| v.is_finite()) {
                    let a = vals[3].clamp(0.0, 1.0);
                    if (0.0..=1.0).contains(&vals[0])
                        && (0.0..=1.0).contains(&vals[1])
                        && (0.0..=1.0).contains(&vals[2])
                        && a > 0.0
                    {
                        return [
                            (vals[0] * 255.0) as u8,
                            (vals[1] * 255.0) as u8,
                            (vals[2] * 255.0) as u8,
                            (a * 255.0) as u8,
                        ];
                    }
                }
            }
        }
    }
    [30, 30, 34, 255]
}

fn read_vertex(bytes: &[u8], base: usize) -> Option<(f64, f64)> {
    if base + 8 > bytes.len() {
        return None;
    }
    // SAFETY: bounds checked above.
    let xy = unsafe { std::ptr::read_unaligned(bytes[base..].as_ptr().cast::<[f32; 2]>()) };
    let (x, y) = (xy[0], xy[1]);
    if x.is_finite() && y.is_finite() {
        Some((x as f64, y as f64))
    } else {
        None
    }
}

fn rasterize_draw(this: Id, vertex_start: usize, vertex_count: usize, indexed: Option<(usize, Id, usize)>) {
    let enc_map = encoders();
    let enc = {
        let g = enc_map.lock().unwrap();
        let Some(e) = g.get(&(this as usize)) else { return };
        EncoderState {
            target_texture: e.target_texture,
            viewport: e.viewport,
            scissor: e.scissor,
            vertex_buffers: e.vertex_buffers.clone(),
            fragment_buffers: e.fragment_buffers.clone(),
            pipeline: e.pipeline,
            vertex_stride: e.vertex_stride,
        }
    };
    let (vbuf, voff) = match enc.vertex_buffers.get(&0) {
        Some(&v) => v,
        None => return,
    };
    let buf_map = buffers().lock().unwrap();
    let vbytes = match buf_map.get(&vbuf) {
        Some(b) => b.clone(),
        None => return,
    };
    let color = fragment_color(&enc);
    let mut tex_map = textures().lock().unwrap();
    let Some(frame) = tex_map.get_mut(&enc.target_texture) else {
        return;
    };
    let stride = enc.vertex_stride.unwrap_or(16).max(8);
    let vp = enc.viewport;
    let to_px = |(x, y): (f64, f64)| -> (f64, f64) {
        // Metal NDC (-1..1, y up) -> framebuffer (y down)
        let sx = ((x + 1.0) * 0.5 * vp.width.max(frame.width as f64)) + vp.origin_x;
        let sy = ((1.0 - y) * 0.5 * vp.height.max(frame.height as f64)) + vp.origin_y;
        (sx, sy)
    };
    let mut vertices: Vec<(f64, f64)> = Vec::new();
    if let Some((index_count, ibuf, ioff)) = indexed {
        if let Some(ibytes) = buf_map.get(&(ibuf as usize)) {
            for i in 0..index_count {
                let pos = ioff + i * 4;
                if pos + 4 <= ibytes.len() {
                    let idx = u32::from_le_bytes(ibytes[pos..pos + 4].try_into().unwrap()) as usize;
                    if let Some(v) = read_vertex(&vbytes, voff + idx * stride) {
                        vertices.push(to_px(v));
                    }
                }
            }
        }
    } else {
        for i in 0..vertex_count {
            if let Some(v) = read_vertex(&vbytes, voff + (vertex_start + i) * stride) {
                vertices.push(to_px(v));
            }
        }
    }
    for tri in vertices.chunks_exact(3) {
        frame.fill_triangle([tri[0], tri[1], tri[2]], color);
    }
}

extern "C" fn mtl_render_encoder_draw_primitives(
    this: Id,
    _cmd: Sel,
    primitive_type: usize,
    vertex_start: usize,
    vertex_count: usize,
) {
    if primitive_type == 1 {
        rasterize_draw(this, vertex_start, vertex_count, None);
    }
}

extern "C" fn mtl_render_encoder_draw_indexed_primitives(
    this: Id,
    _cmd: Sel,
    primitive_type: usize,
    index_count: usize,
    _index_type: usize,
    index_buffer: Id,
    index_buffer_offset: usize,
) {
    if primitive_type == 1 {
        rasterize_draw(this, 0, 0, Some((index_count, index_buffer, index_buffer_offset)));
    }
}

/// Registers the Metal surface classes on top of `ensure_metal_initialized`.
pub fn register_metal_surface_classes() {
    let obj_sz = std::mem::size_of::<ObjcObject>();
    register_native_class(
        "CAMetalLayer",
        Some("CALayer"),
        obj_sz,
        &[
            ("device", cametal_layer_device as *const () as usize),
            ("setDevice:", cametal_layer_set_device as *const () as usize),
            ("pixelFormat", cametal_layer_pixel_format as *const () as usize),
            ("setPixelFormat:", cametal_layer_set_pixel_format as *const () as usize),
            ("drawableSize", cametal_layer_drawable_size as *const () as usize),
            ("setDrawableSize:", cametal_layer_set_drawable_size as *const () as usize),
            ("contentsScale", cametal_layer_contents_scale as *const () as usize),
            ("setContentsScale:", cametal_layer_set_contents_scale as *const () as usize),
            ("setFrame:", cametal_layer_set_frame as *const () as usize),
            ("setBounds:", cametal_layer_set_bounds as *const () as usize),
            ("setOpaque:", cametal_layer_set_opaque as *const () as usize),
            ("setPresentsWithTransaction:", cametal_layer_set_presents_with_transaction as *const () as usize),
            ("setWantsExtendedDynamicRangeContent:", cametal_layer_set_wants_extended_dynamic_range_content as *const () as usize),
            ("setColorspace:", cametal_layer_set_colorspace as *const () as usize),
            ("setEdgeAntialiasingMask:", cametal_layer_set_edge_antialiasing_mask as *const () as usize),
            ("frameOnlyGeometryViewportClip", cametal_layer_frame_only_geometry_viewport_clip as *const () as usize),
            ("nextDrawable", cametal_layer_next_drawable as *const () as usize),
        ],
        &[("layer", cametal_layer_class_layer as *const () as usize)],
    );
    register_native_class(
        "CAMetalDrawable",
        Some("NSObject"),
        obj_sz,
        &[
            ("texture", cametal_drawable_texture as *const () as usize),
            ("layer", cametal_drawable_layer as *const () as usize),
            ("present", cametal_drawable_present as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLTexture",
        Some("NSObject"),
        obj_sz,
        &[
            ("width", mtl_texture_width as *const () as usize),
            ("height", mtl_texture_height as *const () as usize),
            ("pixelFormat", mtl_texture_pixel_format as *const () as usize),
            ("replaceRegion:mipmapLevel:withBytes:bytesPerRow:", mtl_texture_replace_region as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLRenderPassDescriptor",
        Some("NSObject"),
        obj_sz,
        &[
            ("colorAttachments", mtl_pass_color_attachments as *const () as usize),
            ("setColorAttachments:", mtl_pass_set_color_attachments as *const () as usize),
        ],
        &[("renderPassDescriptor", crate::mtl_desc_new as *const () as usize)],
    );
    register_native_class(
        "MTLRenderPassColorAttachmentDescriptor",
        Some("NSObject"),
        obj_sz,
        &[
            ("texture", mtl_attachment_texture as *const () as usize),
            ("setTexture:", mtl_attachment_set_texture as *const () as usize),
            ("setLoadAction:", mtl_attachment_set_load_action as *const () as usize),
            ("setStoreAction:", mtl_attachment_set_store_action as *const () as usize),
            ("setClearColor:", mtl_attachment_set_clear_color as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLRenderPipelineDescriptor",
        Some("NSObject"),
        obj_sz,
        &[("setVertexDescriptor:", mtl_pipeline_set_vertex_descriptor as *const () as usize)],
        &[],
    );
    register_native_class(
        "MTLVertexDescriptor",
        Some("NSObject"),
        obj_sz,
        &[("layouts", mtl_vertex_descriptor_layouts as *const () as usize)],
        &[],
    );
    register_native_class(
        "MTLVertexBufferLayoutDescriptor",
        Some("NSObject"),
        obj_sz,
        &[("setStride:", mtl_vertex_layout_set_stride as *const () as usize)],
        &[],
    );
    register_native_class(
        "MTLCommandBuffer",
        Some("NSObject"),
        obj_sz,
        &[
            ("renderPassDescriptor", mtl_command_buffer_render_pass_descriptor as *const () as usize),
            ("renderCommandEncoderWithDescriptor:", mtl_command_buffer_render_command_encoder_with_descriptor as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLRenderCommandEncoder",
        Some("NSObject"),
        obj_sz,
        &[
            ("endEncoding", mtl_render_encoder_end_encoding as *const () as usize),
            ("setRenderPipelineState:", mtl_render_encoder_set_render_pipeline_state as *const () as usize),
            ("setViewport:", mtl_render_encoder_set_viewport as *const () as usize),
            ("setScissorRect:", mtl_render_encoder_set_scissor_rect as *const () as usize),
            ("setVertexBuffer:offset:atIndex:", mtl_render_encoder_set_vertex_buffer as *const () as usize),
            ("setFragmentBuffer:offset:atIndex:", mtl_render_encoder_set_fragment_buffer as *const () as usize),
            ("setFragmentTexture:atIndex:", mtl_render_encoder_set_fragment_texture as *const () as usize),
            ("drawPrimitives:vertexStart:vertexCount:", mtl_render_encoder_draw_primitives as *const () as usize),
            ("drawIndexedPrimitives:indexCount:indexType:indexBuffer:indexBufferOffset:", mtl_render_encoder_draw_indexed_primitives as *const () as usize),
        ],
        &[],
    );
    register_extended_metal_classes();
}

// ---- Extended Metal API (buffers, libraries, pipeline states, inline bytes) ----

extern "C" fn mtl_buffer_contents(this: Id, _cmd: Sel) -> *mut c_void {
    let map = buffers().lock().unwrap();
    map.get(&(this as usize))
        .map_or(ptr::null_mut(), |b| b.as_ptr() as *mut c_void)
}

extern "C" fn mtl_buffer_did_modify_range(_this: Id, _cmd: Sel, _range: MTLRegion) {}

extern "C" fn mtl_device_new_buffer_with_bytes_no_copy(
    this: Id,
    _cmd: Sel,
    bytes: *const c_void,
    len: usize,
    _opts: usize,
    _dealloc: *mut c_void,
) -> Id {
    mtl_new_buffer_with_bytes(this, ptr::null(), bytes, len, _opts)
}

extern "C" fn mtl_device_new_library_with_source(
    _this: Id,
    _cmd: Sel,
    _source: Id,
    _opts: Id,
    _error: *mut Id,
) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLLibrary".as_ptr()) };
    objc_alloc_instance(cls)
}

extern "C" fn mtl_device_new_library_with_data(
    _this: Id,
    _cmd: Sel,
    _data: Id,
    _error: *mut Id,
) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLLibrary".as_ptr()) };
    objc_alloc_instance(cls)
}

extern "C" fn mtl_device_new_default_library(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLLibrary".as_ptr()) };
    objc_alloc_instance(cls)
}

extern "C" fn mtl_library_new_function_with_name(_this: Id, _cmd: Sel, _name: Id) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLFunction".as_ptr()) };
    objc_alloc_instance(cls)
}

extern "C" fn mtl_pipeline_set_vertex_function(this: Id, _cmd: Sel, func: Id) {
    set_ivar(this, 10, func as usize);
}
extern "C" fn mtl_pipeline_set_fragment_function(this: Id, _cmd: Sel, func: Id) {
    set_ivar(this, 11, func as usize);
}

extern "C" fn mtl_device_new_render_pipeline_state_with_descriptor(
    _this: Id,
    _cmd: Sel,
    desc: Id,
    _error: *mut Id,
) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLRenderPipelineState".as_ptr()) };
    let state = objc_alloc_instance(cls);
    let stride = desc_vertex_stride(desc);
    pipeline_strides().lock().unwrap().insert(state as usize, stride);
    state
}

fn desc_vertex_stride(desc: Id) -> usize {
    let vd = get_ivar(desc, 12);
    if vd != 0 {
        get_ivar(vd as Id, 7).max(16)
    } else {
        16
    }
}

extern "C" fn mtl_pipeline_descriptor_set_vertex_descriptor(this: Id, _cmd: Sel, vd: Id) {
    set_ivar(this, 12, vd as usize);
    if !vd.is_null() {
        let stride = get_ivar(vd, 7);
        if stride == 0 {
            set_ivar(vd, 7, 16);
        }
    }
}

extern "C" fn mtl_encoder_set_vertex_bytes(
    this: Id,
    _cmd: Sel,
    bytes: *const c_void,
    len: usize,
    index: usize,
) {
    if bytes.is_null() || len == 0 {
        return;
    }
    let synthetic = 0x0000_0700_0000_0000usize.wrapping_add(this as usize ^ (index + 1));
    // SAFETY: caller provides `len` readable bytes.
    let data = unsafe { std::slice::from_raw_parts(bytes.cast::<u8>(), len.min(1024 * 1024)) }.to_vec();
    buffers().lock().unwrap().insert(synthetic, data);
    if let Some(enc) = encoders().lock().unwrap().get_mut(&(this as usize)) {
        enc.vertex_buffers.insert(index, (synthetic, 0));
    }
}

extern "C" fn mtl_encoder_set_fragment_bytes(
    this: Id,
    _cmd: Sel,
    bytes: *const c_void,
    len: usize,
    index: usize,
) {
    if bytes.is_null() || len == 0 {
        return;
    }
    let synthetic = 0x0000_0800_0000_0000usize.wrapping_add(this as usize ^ (index + 1));
    // SAFETY: caller provides `len` readable bytes.
    let data = unsafe { std::slice::from_raw_parts(bytes.cast::<u8>(), len.min(1024 * 1024)) }.to_vec();
    buffers().lock().unwrap().insert(synthetic, data);
    if let Some(enc) = encoders().lock().unwrap().get_mut(&(this as usize)) {
        enc.fragment_buffers.insert(index, (synthetic, 0));
    }
}

extern "C" fn mtl_texture_get_bytes(
    this: Id,
    _cmd: Sel,
    bytes: *mut c_void,
    bytes_per_row: usize,
    region: MTLRegion,
) {
    if bytes.is_null() || bytes_per_row == 0 {
        return;
    }
    let map = textures().lock().unwrap();
    let Some(frame) = map.get(&(this as usize)) else {
        return;
    };
    let copy_w = (region.size.width * 4).min(bytes_per_row).min(frame.width * 4);
    for y in 0..region.size.height {
        let src_y = region.origin.y + y;
        if src_y >= frame.height {
            break;
        }
        let src = &frame.rgba[(src_y * frame.width + region.origin.x) * 4..];
        // SAFETY: caller provides `bytes_per_row * region.size.height` writable bytes.
        let dst = unsafe { std::slice::from_raw_parts_mut(bytes.cast::<u8>().add(y * bytes_per_row), copy_w) };
        dst.copy_from_slice(&src[..copy_w]);
    }
}

extern "C" fn mtl_noop_bool(_this: Id, _cmd: Sel) -> bool {
    false
}
extern "C" fn mtl_noop_usize(_this: Id, _cmd: Sel) -> usize {
    0
}
extern "C" fn mtl_set_uint(_this: Id, _cmd: Sel, _v: usize) {}
extern "C" fn mtl_set_bool(_this: Id, _cmd: Sel, _v: bool) {}
extern "C" fn mtl_set_float(_this: Id, _cmd: Sel, _v: f32) {}
extern "C" fn mtl_set_id(_this: Id, _cmd: Sel, _v: Id) {}

fn register_extended_metal_classes() {
    let obj_sz = std::mem::size_of::<ObjcObject>();
    register_native_class(
        "MTLBuffer",
        Some("NSObject"),
        obj_sz,
        &[
            ("contents", mtl_buffer_contents as *const () as usize),
            ("didModifyRange:", mtl_buffer_did_modify_range as *const () as usize),
            ("length", mtl_noop_usize as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLDevice",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "newBufferWithBytesNoCopy:length:options:deallocator:",
                mtl_device_new_buffer_with_bytes_no_copy as *const () as usize,
            ),
            (
                "newLibraryWithSource:options:error:",
                mtl_device_new_library_with_source as *const () as usize,
            ),
            (
                "newLibraryWithData:error:",
                mtl_device_new_library_with_data as *const () as usize,
            ),
            ("newDefaultLibrary", mtl_device_new_default_library as *const () as usize),
            (
                "newRenderPipelineStateWithDescriptor:error:",
                mtl_device_new_render_pipeline_state_with_descriptor as *const () as usize,
            ),
            (
                "newRenderPipelineStateWithDescriptor:options:reflection:error:",
                mtl_device_new_render_pipeline_state_with_descriptor as *const () as usize,
            ),
            (
                "newComputePipelineStateWithFunction:error:",
                mtl_device_new_render_pipeline_state_with_descriptor as *const () as usize,
            ),
            ("isLowPower", mtl_noop_bool as *const () as usize),
            ("isRemovable", mtl_noop_bool as *const () as usize),
            ("hasUnifiedMemory", mtl_noop_bool as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLLibrary",
        Some("NSObject"),
        obj_sz,
        &[
            ("newFunctionWithName:", mtl_library_new_function_with_name as *const () as usize),
            ("functionNames", mtl_noop_id as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLFunction",
        Some("NSObject"),
        obj_sz,
        &[("name", mtl_noop_id as *const () as usize)],
        &[],
    );
    register_native_class(
        "MTLRenderPipelineState",
        Some("NSObject"),
        obj_sz,
        &[("label", mtl_noop_id as *const () as usize)],
        &[],
    );
    register_native_class(
        "MTLRenderPipelineDescriptor",
        Some("NSObject"),
        obj_sz,
        &[
            ("setVertexDescriptor:", mtl_pipeline_descriptor_set_vertex_descriptor as *const () as usize),
            ("setVertexFunction:", mtl_pipeline_set_vertex_function as *const () as usize),
            ("setFragmentFunction:", mtl_pipeline_set_fragment_function as *const () as usize),
            ("setLabel:", mtl_set_id as *const () as usize),
            ("setSampleCount:", mtl_set_uint as *const () as usize),
            ("setAlphaToCoverageEnabled:", mtl_set_bool as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLTexture",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "getBytes:bytesPerRow:region:",
                mtl_texture_get_bytes as *const () as usize,
            ),
            ("mipmapLevelCount", mtl_noop_usize as *const () as usize),
            ("sampleCount", mtl_noop_usize as *const () as usize),
            ("usage", mtl_noop_usize as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLRenderCommandEncoder",
        Some("NSObject"),
        obj_sz,
        &[
            ("setVertexBytes:length:atIndex:", mtl_encoder_set_vertex_bytes as *const () as usize),
            ("setFragmentBytes:length:atIndex:", mtl_encoder_set_fragment_bytes as *const () as usize),
            ("setBlendColorRed:green:blue:alpha:", mtl_set_float as *const () as usize),
            ("setTriangleFillMode:", mtl_set_uint as *const () as usize),
            ("setCullMode:", mtl_set_uint as *const () as usize),
            ("setFrontFacingWinding:", mtl_set_uint as *const () as usize),
            ("setDepthClipMode:", mtl_set_uint as *const () as usize),
            ("setRenderPipelineState:", mtl_render_encoder_set_render_pipeline_state as *const () as usize),
            ("pushDebugGroup:", mtl_set_id as *const () as usize),
            ("popDebugGroup", mtl_noop_void as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "CAMetalLayer",
        Some("CALayer"),
        obj_sz,
        &[
            ("setContentsGravity:", mtl_set_id as *const () as usize),
            ("setMagnificationFilter:", mtl_set_uint as *const () as usize),
            ("setMinificationFilter:", mtl_set_uint as *const () as usize),
            ("setRasterizationScale:", mtl_set_float as *const () as usize),
            ("setDisplaySyncEnabled:", mtl_set_bool as *const () as usize),
            ("setValidatesDrawables:", mtl_set_bool as *const () as usize),
            ("setAllowsNextDrawableTimeout:", mtl_set_bool as *const () as usize),
            ("setFrameOnlyGeometryViewportClip:", mtl_set_bool as *const () as usize),
        ],
        &[],
    );
}
