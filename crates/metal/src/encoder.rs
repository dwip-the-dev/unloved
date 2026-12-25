//! Metal command queues, command buffers and the render / blit command
//! encoders.
//!
//! Encoding is recorded (state snapshots are captured at each draw call) and
//! executed when the command buffer is committed, matching Metal's semantics.
//! The render passes are executed by the CPU rasterizer in [`crate::raster`].

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use unloved_objc::{register_native_class, Id, ObjcObject, Sel};

use crate::alloc_instance_of;
use crate::descriptors::{snapshot_pass, PassSnapshot};
use crate::image::Image;
use crate::pipeline::{FragmentKind, PipelineState, PIPELINES};
use crate::raster::{
    fill_primitives, fill_shaded_triangle, fill_solid_rect, full_viewport, ndc_to_pixel, BlendMode,
    RRectClip, ShaderVertex, TextureMode,
};
use crate::resources::{buffer_bytes, BUFFERS, TEXTURES};
use crate::store::Store;
use crate::types::{load_action, primitive_type, MTLScissorRect, MTLViewport};

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub(crate) struct CommandQueueState {
    pub(crate) device: usize,
    pub(crate) label: String,
}

#[derive(Clone, Debug)]
pub(crate) struct DrawRecord {
    pub(crate) pipeline: usize,
    pub(crate) viewport: Option<MTLViewport>,
    pub(crate) scissor: Option<MTLScissorRect>,
    pub(crate) vertex_buffers: Vec<(usize, usize, usize)>,
    pub(crate) vertex_inline: Vec<(usize, Vec<u8>)>,
    pub(crate) fragment_buffers: Vec<(usize, usize, usize)>,
    pub(crate) fragment_inline: Vec<(usize, Vec<u8>)>,
    pub(crate) fragment_texture: usize,
    pub(crate) blend_color: [f32; 4],
    pub(crate) primitive: usize,
    pub(crate) vertex_start: usize,
    pub(crate) vertex_count: usize,
    pub(crate) index: Option<IndexDraw>,
}

impl Default for DrawRecord {
    fn default() -> Self {
        Self {
            pipeline: 0,
            viewport: None,
            scissor: None,
            vertex_buffers: Vec::new(),
            vertex_inline: Vec::new(),
            fragment_buffers: Vec::new(),
            fragment_inline: Vec::new(),
            fragment_texture: 0,
            blend_color: [0.0, 0.0, 0.0, 1.0],
            primitive: primitive_type::TRIANGLE,
            vertex_start: 0,
            vertex_count: 0,
            index: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct IndexDraw {
    pub(crate) count: usize,
    pub(crate) index_type: usize,
    pub(crate) buffer: usize,
    pub(crate) offset: usize,
}

/// A recorded render pass: attachment snapshot and the draws that target it.
#[derive(Clone, Debug)]
pub(crate) struct RecordedPass {
    pub(crate) pass: PassSnapshot,
    pub(crate) draws: Vec<DrawRecord>,
}

#[derive(Clone, Debug)]
pub(crate) enum BlitOp {
    CopyTextureToTexture {
        src: usize,
        src_origin: (usize, usize),
        size: (usize, usize),
        dst: usize,
        dst_origin: (usize, usize),
    },
    CopyBufferToBuffer {
        src: usize,
        src_offset: usize,
        dst: usize,
        dst_offset: usize,
        size: usize,
    },
    CopyTextureToBuffer {
        src: usize,
        origin: (usize, usize),
        size: (usize, usize),
        dst: usize,
        dst_offset: usize,
        dst_bytes_per_row: usize,
    },
    CopyBufferToTexture {
        src: usize,
        src_offset: usize,
        src_bytes_per_row: usize,
        origin: (usize, usize),
        size: (usize, usize),
        dst: usize,
    },
    FillBuffer {
        buffer: usize,
        location: usize,
        length: usize,
        value: u8,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum RecordedCommand {
    Pass(RecordedPass),
    Blit(BlitOp),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CommandBufferState {
    pub(crate) device: usize,
    pub(crate) label: String,
    pub(crate) commands: Vec<RecordedCommand>,
    pub(crate) presented_drawables: Vec<usize>,
    pub(crate) completed_handlers: Vec<usize>,
    pub(crate) status: usize,
    pub(crate) committed: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct RenderEncoderState {
    pub(crate) command_buffer: usize,
    pub(crate) pass: PassSnapshot,
    pub(crate) current: DrawRecord,
    pub(crate) draws: Vec<DrawRecord>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BlitEncoderState {
    pub(crate) command_buffer: usize,
}

pub(crate) static COMMAND_QUEUES: Store<CommandQueueState> = Store::new();
pub(crate) static COMMAND_BUFFERS: Store<CommandBufferState> = Store::new();
pub(crate) static RENDER_ENCODERS: Store<RenderEncoderState> = Store::new();
pub(crate) static BLIT_ENCODERS: Store<BlitEncoderState> = Store::new();

#[repr(C)]
struct CompletionBlock {
    isa: *mut c_void,
    flags: i32,
    reserved: i32,
    invoke: Option<unsafe extern "C" fn(*mut c_void, Id)>,
}

// ---- command buffer execution ----

fn clear_targets(pass: &PassSnapshot) {
    for &(texture, level, action, _store, clear) in &pass.color {
        if level == 0 && action == load_action::CLEAR {
            let rgba = clear.to_rgba8();
            TEXTURES.with_mut(texture as Id, |t| {
                std::sync::Arc::make_mut(&mut t.image).clear(rgba)
            });
        }
    }
}

fn fetch_vertex_points(
    draw: &DrawRecord,
    stride: usize,
    target_w: usize,
    target_h: usize,
) -> Vec<(f64, f64)> {
    // Resolve the vertex byte source: inline `setVertexBytes` at index 0
    // takes precedence over a bound buffer.
    let (bytes, base_offset) = {
        if let Some((_, inline)) = draw.vertex_inline.iter().find(|(idx, _)| *idx == 0) {
            (Some(inline.clone()), 0usize)
        } else if let Some(&(_, buffer, offset)) =
            draw.vertex_buffers.iter().find(|(idx, _, _)| *idx == 0)
        {
            (buffer_bytes(buffer as Id), offset)
        } else {
            (None, 0)
        }
    };
    let Some(bytes) = bytes else {
        return Vec::new();
    };
    let stride = stride.max(8);

    let read_position = |index: usize| -> Option<(f64, f64)> {
        let base = base_offset + index * stride;
        if base + 8 > bytes.len() {
            return None;
        }
        let xy: [f32; 2] =
            unsafe { ptr::read_unaligned(bytes.as_ptr().add(base).cast::<[f32; 2]>()) };
        if xy[0].is_finite() && xy[1].is_finite() {
            Some((f64::from(xy[0]), f64::from(xy[1])))
        } else {
            None
        }
    };

    let mut indices: Vec<usize> = Vec::new();
    if let Some(idx) = draw.index {
        let ibytes = buffer_bytes(idx.buffer as Id).unwrap_or_default();
        for i in 0..idx.count {
            let pos = idx.offset + i * if idx.index_type == 1 { 4 } else { 2 };
            let value = match idx.index_type {
                1 => {
                    if pos + 4 > ibytes.len() {
                        break;
                    }
                    u32::from_le_bytes(ibytes[pos..pos + 4].try_into().unwrap()) as usize
                }
                _ => {
                    if pos + 2 > ibytes.len() {
                        break;
                    }
                    u16::from_le_bytes(ibytes[pos..pos + 2].try_into().unwrap()) as usize
                }
            };
            indices.push(value);
        }
    } else {
        indices.extend(draw.vertex_start..draw.vertex_start + draw.vertex_count);
    }

    let viewport = draw.viewport.unwrap_or(MTLViewport {
        origin_x: 0.0,
        origin_y: 0.0,
        width: target_w as f64,
        height: target_h as f64,
        znear: 0.0,
        zfar: 1.0,
    });
    let viewport = if viewport.width <= 0.0 || viewport.height <= 0.0 {
        full_viewport(&Image::new(target_w, target_h, 0))
    } else {
        viewport
    };

    let mut points = Vec::with_capacity(indices.len());
    for index in indices {
        if let Some((x, y)) = read_position(index) {
            points.push(ndc_to_pixel(&viewport, x, y));
        }
    }
    points
}

/// Derives a flat RGBA color for a draw from the fragment uniform buffer.
///
/// Skia's solid-color pipelines pass the paint color as the first `float4` of
/// the fragment buffer at index 0.  Until real shader execution exists this
/// heuristic is what paints solid geometry.
fn fragment_color(draw: &DrawRecord) -> [u8; 4] {
    let candidates: Vec<&[u8]> = draw
        .fragment_inline
        .iter()
        .filter(|(idx, _)| *idx == 0)
        .map(|(_, b)| b.as_slice())
        .collect();
    for bytes in candidates {
        if bytes.len() >= 16 {
            let vals: [f32; 4] = unsafe { ptr::read_unaligned(bytes.as_ptr().cast()) };
            if vals.iter().all(|v| v.is_finite()) {
                let a = vals[3].clamp(0.0, 1.0);
                if (0.0..=1.0).contains(&vals[0])
                    && (0.0..=1.0).contains(&vals[1])
                    && (0.0..=1.0).contains(&vals[2])
                    && a > 0.0
                {
                    return [
                        (vals[0] * 255.0).round() as u8,
                        (vals[1] * 255.0).round() as u8,
                        (vals[2] * 255.0).round() as u8,
                        (a * 255.0).round() as u8,
                    ];
                }
            }
        }
    }
    for &(_, buffer, offset) in &draw.fragment_buffers {
        if let Some(bytes) = BUFFERS.with(buffer as Id, |b| b.bytes.clone()) {
            if bytes.len() >= offset + 16 {
                let vals: [f32; 4] =
                    unsafe { ptr::read_unaligned(bytes[offset..].as_ptr().cast()) };
                if vals.iter().all(|v| v.is_finite()) {
                    let a = vals[3].clamp(0.0, 1.0);
                    if (0.0..=1.0).contains(&vals[0])
                        && (0.0..=1.0).contains(&vals[1])
                        && (0.0..=1.0).contains(&vals[2])
                        && a > 0.0
                    {
                        return [
                            (vals[0] * 255.0).round() as u8,
                            (vals[1] * 255.0).round() as u8,
                            (vals[2] * 255.0).round() as u8,
                            (a * 255.0).round() as u8,
                        ];
                    }
                }
            }
        }
    }
    [30, 30, 34, 255]
}

fn sample_bilinear(src: &Image, u: f64, v: f64) -> [u8; 4] {
    if src.width == 0 || src.height == 0 {
        return [0, 0, 0, 0];
    }
    let max_x = src.width.saturating_sub(1) as f64;
    let max_y = src.height.saturating_sub(1) as f64;
    let fx = (u * max_x).clamp(0.0, max_x);
    let fy = (v * max_y).clamp(0.0, max_y);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(src.width - 1);
    let y1 = (y0 + 1).min(src.height - 1);
    let tx = fx - x0 as f64;
    let ty = fy - y0 as f64;
    let p00 = src.pixel(x0, y0);
    let p10 = src.pixel(x1, y0);
    let p01 = src.pixel(x0, y1);
    let p11 = src.pixel(x1, y1);
    let mut out = [0u8; 4];
    for c in 0..4 {
        let top = f64::from(p00[c]) * (1.0 - tx) + f64::from(p10[c]) * tx;
        let bot = f64::from(p01[c]) * (1.0 - tx) + f64::from(p11[c]) * tx;
        out[c] = (top * (1.0 - ty) + bot * ty).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn draw_textured_bbox(
    dst: &mut Image,
    src: &Image,
    points: &[(f64, f64)],
    blend: BlendMode,
    scissor: Option<MTLScissorRect>,
) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &(px, py) in points {
        if px.is_finite() && py.is_finite() {
            min_x = min_x.min(px);
            max_x = max_x.max(px);
            min_y = min_y.min(py);
            max_y = max_y.max(py);
        }
    }
    if !min_x.is_finite() || !min_y.is_finite() || max_x <= min_x || max_y <= min_y {
        return;
    }
    let mut clip_x0 = 0usize;
    let mut clip_y0 = 0usize;
    let mut clip_x1 = dst.width;
    let mut clip_y1 = dst.height;
    if let Some(s) = scissor {
        clip_x0 = clip_x0.max(s.x.min(dst.width));
        clip_y0 = clip_y0.max(s.y.min(dst.height));
        clip_x1 = clip_x1.min(s.x.saturating_add(s.width));
        clip_y1 = clip_y1.min(s.y.saturating_add(s.height));
    }
    let x0 = (min_x.floor().max(clip_x0 as f64)) as usize;
    let y0 = (min_y.floor().max(clip_y0 as f64)) as usize;
    let x1 = (max_x.ceil().min(clip_x1 as f64)).max(0.0) as usize;
    let y1 = (max_y.ceil().min(clip_y1 as f64)).max(0.0) as usize;
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let span_x = (max_x - min_x).max(1.0);
    let span_y = (max_y - min_y).max(1.0);
    for y in y0..y1 {
        let v = ((y as f64 + 0.5 - min_y) / span_y).clamp(0.0, 1.0);
        for x in x0..x1 {
            let u = ((x as f64 + 0.5 - min_x) / span_x).clamp(0.0, 1.0);
            let color = sample_bilinear(src, u, v);
            if blend == BlendMode::SourceOver {
                dst.blend_pixel(x, y, color);
            } else if x < dst.width && y < dst.height {
                let i = (y * dst.width + x) * 4;
                dst.rgba[i..i + 4].copy_from_slice(&color);
            }
        }
    }
}

fn resolve_vertex_source(draw: &DrawRecord, buffer_index: usize) -> Option<(Vec<u8>, usize)> {
    if let Some(&(_, buffer, offset)) = draw
        .vertex_buffers
        .iter()
        .find(|(idx, _, _)| *idx == buffer_index)
    {
        return buffer_bytes(buffer as Id).map(|b| (b, offset));
    }
    if let Some((_, inline)) = draw
        .vertex_inline
        .iter()
        .find(|(idx, _)| *idx == buffer_index)
    {
        return Some((inline.clone(), 0));
    }
    None
}

fn read_f32_le(bytes: &[u8], off: usize) -> Option<f32> {
    let slice = bytes.get(off..off + 4)?;
    Some(f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_attr_vec4(bytes: &[u8], off: usize, format: usize) -> Option<[f32; 4]> {
    match format {
        // MTLVertexFormatUChar4Normalized
        9 => {
            let s = bytes.get(off..off + 4)?;
            Some([
                f32::from(s[0]) / 255.0,
                f32::from(s[1]) / 255.0,
                f32::from(s[2]) / 255.0,
                f32::from(s[3]) / 255.0,
            ])
        }
        // MTLVertexFormatUChar4
        46 => {
            let s = bytes.get(off..off + 4)?;
            Some([
                f32::from(s[0]),
                f32::from(s[1]),
                f32::from(s[2]),
                f32::from(s[3]),
            ])
        }
        // MTLVertexFormatUShort2
        13 => {
            let s = bytes.get(off..off + 4)?;
            let x = u16::from_le_bytes([s[0], s[1]]);
            let y = u16::from_le_bytes([s[2], s[3]]);
            Some([f32::from(x), f32::from(y), 0.0, 1.0])
        }
        // MTLVertexFormatUShort2Normalized
        14 => {
            let s = bytes.get(off..off + 4)?;
            let x = u16::from_le_bytes([s[0], s[1]]);
            let y = u16::from_le_bytes([s[2], s[3]]);
            Some([f32::from(x) / 65535.0, f32::from(y) / 65535.0, 0.0, 1.0])
        }
        // MTLVertexFormatUShort4
        15 => {
            let s = bytes.get(off..off + 8)?;
            Some([
                f32::from(u16::from_le_bytes([s[0], s[1]])),
                f32::from(u16::from_le_bytes([s[2], s[3]])),
                f32::from(u16::from_le_bytes([s[4], s[5]])),
                f32::from(u16::from_le_bytes([s[6], s[7]])),
            ])
        }
        // MTLVertexFormatUShort4Normalized
        16 => {
            let s = bytes.get(off..off + 8)?;
            Some([
                f32::from(u16::from_le_bytes([s[0], s[1]])) / 65535.0,
                f32::from(u16::from_le_bytes([s[2], s[3]])) / 65535.0,
                f32::from(u16::from_le_bytes([s[4], s[5]])) / 65535.0,
                f32::from(u16::from_le_bytes([s[6], s[7]])) / 65535.0,
            ])
        }
        // MTLVertexFormatHalf2
        25 => {
            let s = bytes.get(off..off + 4)?;
            Some([
                crate::image::f16_to_f32(u16::from_le_bytes([s[0], s[1]])),
                crate::image::f16_to_f32(u16::from_le_bytes([s[2], s[3]])),
                0.0,
                1.0,
            ])
        }
        // MTLVertexFormatHalf4
        27 => {
            let s = bytes.get(off..off + 8)?;
            Some([
                crate::image::f16_to_f32(u16::from_le_bytes([s[0], s[1]])),
                crate::image::f16_to_f32(u16::from_le_bytes([s[2], s[3]])),
                crate::image::f16_to_f32(u16::from_le_bytes([s[4], s[5]])),
                crate::image::f16_to_f32(u16::from_le_bytes([s[6], s[7]])),
            ])
        }
        // MTLVertexFormatFloat
        28 => Some([read_f32_le(bytes, off)?, 0.0, 0.0, 1.0]),
        // MTLVertexFormatFloat2
        29 => Some([
            read_f32_le(bytes, off)?,
            read_f32_le(bytes, off + 4)?,
            0.0,
            1.0,
        ]),
        // MTLVertexFormatFloat3
        30 => Some([
            read_f32_le(bytes, off)?,
            read_f32_le(bytes, off + 4)?,
            read_f32_le(bytes, off + 8)?,
            1.0,
        ]),
        // MTLVertexFormatFloat4
        31 => Some([
            read_f32_le(bytes, off)?,
            read_f32_le(bytes, off + 4)?,
            read_f32_le(bytes, off + 8)?,
            read_f32_le(bytes, off + 12)?,
        ]),
        _ => None,
    }
}

fn read_f16_le(bytes: &[u8], off: usize) -> Option<f32> {
    let slice = bytes.get(off..off + 2)?;
    Some(crate::image::f16_to_f32(u16::from_le_bytes([
        slice[0], slice[1],
    ])))
}

fn read_half4_le(bytes: &[u8], off: usize) -> Option<[f32; 4]> {
    Some([
        read_f16_le(bytes, off)?,
        read_f16_le(bytes, off + 2)?,
        read_f16_le(bytes, off + 4)?,
        read_f16_le(bytes, off + 6)?,
    ])
}

fn read_mat3x3_xy(bytes: &[u8], off: usize) -> Option<[f32; 6]> {
    // MSL `float3x3` stores three 16-byte-aligned columns (`c0.xy`, `c1.xy`, `c2.xy`).
    Some([
        read_f32_le(bytes, off)?,
        read_f32_le(bytes, off + 4)?,
        read_f32_le(bytes, off + 16)?,
        read_f32_le(bytes, off + 20)?,
        read_f32_le(bytes, off + 32)?,
        read_f32_le(bytes, off + 36)?,
    ])
}

fn read_uniform_bytes(draw: &DrawRecord, buffer_index: usize) -> Option<Vec<u8>> {
    read_vertex_uniform_bytes(draw, buffer_index)
        .or_else(|| read_fragment_uniform_bytes(draw, buffer_index))
}

fn read_vertex_uniform_bytes(draw: &DrawRecord, buffer_index: usize) -> Option<Vec<u8>> {
    if let Some((_, inline)) = draw
        .vertex_inline
        .iter()
        .find(|(idx, _)| *idx == buffer_index)
    {
        return Some(inline.clone());
    }
    if let Some(&(_, buffer, offset)) = draw
        .vertex_buffers
        .iter()
        .find(|(idx, _, _)| *idx == buffer_index)
    {
        if let Some(bytes) = buffer_bytes(buffer as Id) {
            return bytes.get(offset..).map(<[u8]>::to_vec);
        }
    }
    None
}

fn read_fragment_uniform_bytes(draw: &DrawRecord, buffer_index: usize) -> Option<Vec<u8>> {
    if let Some((_, inline)) = draw
        .fragment_inline
        .iter()
        .find(|(idx, _)| *idx == buffer_index)
    {
        return Some(inline.clone());
    }
    if let Some(&(_, buffer, offset)) = draw
        .fragment_buffers
        .iter()
        .find(|(idx, _, _)| *idx == buffer_index)
    {
        if let Some(bytes) = buffer_bytes(buffer as Id) {
            return bytes.get(offset..).map(<[u8]>::to_vec);
        }
    }
    None
}

fn collect_draw_indices(draw: &DrawRecord) -> Vec<usize> {
    let mut indices: Vec<usize> = Vec::new();
    if let Some(idx) = draw.index {
        let ibytes = buffer_bytes(idx.buffer as Id).unwrap_or_default();
        let elem = if idx.index_type == 1 { 4 } else { 2 };
        indices.reserve(idx.count);
        for i in 0..idx.count {
            let pos = idx.offset + i * elem;
            let value = match idx.index_type {
                1 => {
                    if pos + 4 > ibytes.len() {
                        break;
                    }
                    u32::from_le_bytes(ibytes[pos..pos + 4].try_into().unwrap()) as usize
                }
                _ => {
                    if pos + 2 > ibytes.len() {
                        break;
                    }
                    u16::from_le_bytes(ibytes[pos..pos + 2].try_into().unwrap()) as usize
                }
            };
            indices.push(value);
        }
    } else {
        indices.extend(draw.vertex_start..draw.vertex_start + draw.vertex_count);
    }
    indices
}

fn fetch_shader_vertices(
    draw: &DrawRecord,
    pipe: &PipelineState,
    target_w: usize,
    target_h: usize,
) -> Vec<ShaderVertex> {
    let Some(pos_attr) = pipe.vertex_attributes.first().filter(|a| a.format != 0) else {
        return Vec::new();
    };
    let pos_buf_idx = pos_attr.buffer_index;
    let pos_stride = pipe
        .vertex_layouts
        .get(pos_buf_idx)
        .map_or(pipe.vertex_stride, |l| l.stride)
        .max(8);
    let Some((pos_bytes, pos_base)) = resolve_vertex_source(draw, pos_buf_idx) else {
        return Vec::new();
    };
    let uniform0 = read_uniform_bytes(draw, 0);
    let rt_adjust = if pipe.has_rt_adjust {
        uniform0.as_ref().and_then(|u| {
            Some([
                read_f32_le(u, 0)?,
                read_f32_le(u, 4)?,
                read_f32_le(u, 8)?,
                read_f32_le(u, 12)?,
            ])
        })
    } else {
        None
    };
    let atlas_inv = pipe.atlas_inv_offset.and_then(|off| {
        uniform0
            .as_ref()
            .and_then(|u| Some([read_f32_le(u, off)?, read_f32_le(u, off + 4)?]))
    });
    let umatrix = pipe
        .uniforms
        .umatrix_offset
        .and_then(|off| uniform0.as_ref().and_then(|u| read_mat3x3_xy(u, off)));

    let color_attr = if pipe.attr1_is_uv {
        None
    } else {
        pipe.vertex_attributes.get(1).filter(|a| a.format != 0)
    };
    let uv_attr = if pipe.attr1_is_uv {
        pipe.vertex_attributes.get(1).filter(|a| a.format != 0)
    } else {
        pipe.vertex_attributes.get(2).filter(|a| a.format != 0)
    };
    let default_color = if pipe.attr1_is_uv {
        [1.0, 1.0, 1.0, 1.0]
    } else {
        fragment_color(draw).map(|c| f32::from(c) / 255.0)
    };
    let viewport = draw.viewport.unwrap_or(MTLViewport {
        origin_x: 0.0,
        origin_y: 0.0,
        width: target_w as f64,
        height: target_h as f64,
        znear: 0.0,
        zfar: 1.0,
    });
    let viewport = if viewport.width <= 0.0 || viewport.height <= 0.0 {
        full_viewport(&Image::new(target_w, target_h, 0))
    } else {
        viewport
    };

    let indices = collect_draw_indices(draw);
    let mut out = Vec::with_capacity(indices.len());
    for index in indices {
        let p_off = pos_base + index.saturating_mul(pos_stride) + pos_attr.offset;
        let Some(p) = read_attr_vec4(&pos_bytes, p_off, pos_attr.format) else {
            continue;
        };
        if !p[0].is_finite() || !p[1].is_finite() {
            continue;
        }
        let (ndc_x, ndc_y) = if let Some(rt) = rt_adjust {
            (
                f64::from(p[0] * rt[0] + rt[1]),
                f64::from(p[1] * rt[2] + rt[3]),
            )
        } else {
            (f64::from(p[0]), f64::from(p[1]))
        };
        let pos = ndc_to_pixel(&viewport, ndc_x, ndc_y);
        let color = color_attr
            .and_then(|ca| {
                let off = pos_base + index.saturating_mul(pos_stride) + ca.offset;
                if ca.buffer_index == pos_buf_idx {
                    read_attr_vec4(&pos_bytes, off, ca.format)
                } else {
                    None
                }
            })
            .unwrap_or(default_color);
        let mut uv = [0.0f32; 2];
        let mut circle_edge = [0.0f32; 4];
        if let Some(a2) = uv_attr {
            if a2.buffer_index == pos_buf_idx {
                let off = pos_base + index.saturating_mul(pos_stride) + a2.offset;
                if let Some(val) = read_attr_vec4(&pos_bytes, off, a2.format) {
                    if pipe.fragment_kind == FragmentKind::CircleEdge || pipe.is_shadow_lut {
                        circle_edge = val;
                    } else if let Some(inv) = atlas_inv {
                        uv = [val[0] * inv[0], val[1] * inv[1]];
                    } else if let Some(m) = umatrix {
                        uv = [
                            m[0] * val[0] + m[2] * val[1] + m[4],
                            m[1] * val[0] + m[3] * val[1] + m[5],
                        ];
                    } else {
                        uv = [val[0], val[1]];
                    }
                }
            }
        }
        out.push(ShaderVertex {
            pos,
            color,
            uv,
            circle_edge,
        });
    }
    out
}

fn execute_draw(target: usize, draw: &DrawRecord) {
    if target == 0 {
        return;
    }
    let pipe = PIPELINES.with(draw.pipeline as Id, Clone::clone);
    let (width, height) = TEXTURES
        .with(target as Id, |t| (t.image.width, t.image.height))
        .unwrap_or((0, 0));
    if width == 0 || height == 0 {
        return;
    }
    if let Some(pipe) = pipe {
        if pipe.vertex_attributes.iter().any(|a| a.format != 0) {
            let verts = fetch_shader_vertices(draw, &pipe, width, height);
            if verts.is_empty() {
                return;
            }
            let is_circle_edge = pipe.fragment_kind == FragmentKind::CircleEdge;
            let frag_u0 =
                read_fragment_uniform_bytes(draw, 0).or_else(|| read_vertex_uniform_bytes(draw, 0));
            let tex_mode = match pipe.fragment_kind {
                FragmentKind::AlphaMaskTexture => TextureMode::AlphaMask,
                FragmentKind::ColorTexture => TextureMode::ColorDirect {
                    mul_vertex_color: pipe.color_tex_mul_vertex,
                },
                FragmentKind::ShadowTexture => TextureMode::Shadow {
                    use_lut: pipe.is_shadow_lut
                        && pipe
                            .vertex_attributes
                            .get(2)
                            .is_some_and(|a| a.format == 30),
                },
                FragmentKind::ColorTextureBlend => {
                    let ucolor = pipe
                        .fragment_uniforms
                        .ucolor_offset
                        .or(pipe.uniforms.ucolor_offset)
                        .and_then(|off| frag_u0.as_ref().and_then(|u| read_half4_le(u, off)))
                        .unwrap_or([1.0, 1.0, 1.0, 1.0]);
                    let ublend = pipe
                        .fragment_uniforms
                        .ublend_offset
                        .or(pipe.uniforms.ublend_offset)
                        .and_then(|off| frag_u0.as_ref().and_then(|u| read_half4_le(u, off)))
                        .unwrap_or([0.0, 1.0, 0.0, 0.0]);
                    TextureMode::ColorBlend {
                        ucolor,
                        ublend,
                        mul_vertex_alpha: pipe.color_blend_mul_alpha,
                    }
                }
                _ => TextureMode::None,
            };
            // Only bind `fragment_texture` when the pipeline's shader actually
            // samples a texture; stale bindings on `SolidVertexColor` draws
            // previously skipped the translucent premultiplied blend fallback.
            let src_img = if !matches!(tex_mode, TextureMode::None) && draw.fragment_texture != 0 {
                TEXTURES.with(draw.fragment_texture as Id, |t| {
                    std::sync::Arc::clone(&t.image)
                })
            } else {
                None
            };
            let bs = pipe.blend_state;
            let ir_off = pipe
                .fragment_uniforms
                .inner_rect_offset
                .or(pipe.uniforms.inner_rect_offset);
            let rrect_clip = ir_off.and_then(|ir_off| {
                let u0 = frag_u0.as_ref()?;
                let inner_rect = [
                    read_f32_le(u0, ir_off)?,
                    read_f32_le(u0, ir_off + 4)?,
                    read_f32_le(u0, ir_off + 8)?,
                    read_f32_le(u0, ir_off + 12)?,
                ];
                let radius_plus_half = pipe
                    .fragment_uniforms
                    .radius_plus_half_offset
                    .or(pipe.uniforms.radius_plus_half_offset)
                    .and_then(|off| read_f16_le(u0, off))
                    .unwrap_or(0.5);
                let rt_flip = pipe
                    .fragment_uniforms
                    .rt_flip_offset
                    .or(pipe.uniforms.rt_flip_offset)
                    .and_then(|off| Some([read_f32_le(u0, off)?, read_f32_le(u0, off + 4)?]))
                    .unwrap_or([0.0, 1.0]);
                Some(RRectClip {
                    inner_rect,
                    radius_plus_half,
                    rt_flip,
                })
            });
            // Fast path: axis-aligned solid-color quad (TRIANGLE_STRIP of 4 vertices).
            if !is_circle_edge
                && rrect_clip.is_none()
                && matches!(tex_mode, TextureMode::None)
                && draw.primitive == primitive_type::TRIANGLE_STRIP
                && verts.len() == 4
            {
                let c0 = verts[0].color;
                if verts[1].color == c0 && verts[2].color == c0 && verts[3].color == c0 {
                    let mut min_x = f64::INFINITY;
                    let mut max_x = f64::NEG_INFINITY;
                    let mut min_y = f64::INFINITY;
                    let mut max_y = f64::NEG_INFINITY;
                    for v in &verts {
                        min_x = min_x.min(v.pos.0);
                        max_x = max_x.max(v.pos.0);
                        min_y = min_y.min(v.pos.1);
                        max_y = max_y.max(v.pos.1);
                    }
                    let eps = 0.01;
                    let axis_aligned = verts.iter().all(|v| {
                        ((v.pos.0 - min_x).abs() < eps || (v.pos.0 - max_x).abs() < eps)
                            && ((v.pos.1 - min_y).abs() < eps || (v.pos.1 - max_y).abs() < eps)
                    });
                    if axis_aligned {
                        TEXTURES.with_mut(target as Id, |t| {
                            let dst = std::sync::Arc::make_mut(&mut t.image);
                            fill_solid_rect(
                                dst,
                                min_x,
                                min_y,
                                max_x,
                                max_y,
                                c0,
                                bs.enabled,
                                bs.src_rgb,
                                bs.dst_rgb,
                                bs.src_alpha,
                                bs.dst_alpha,
                                draw.scissor,
                            );
                        });
                        return;
                    }
                }
            }
            TEXTURES.with_mut(target as Id, |t| {
                let dst = std::sync::Arc::make_mut(&mut t.image);
                match draw.primitive {
                    primitive_type::TRIANGLE => {
                        for tri in verts.chunks_exact(3) {
                            fill_shaded_triangle(
                                dst,
                                [tri[0], tri[1], tri[2]],
                                src_img.as_deref(),
                                tex_mode,
                                is_circle_edge,
                                rrect_clip,
                                bs.enabled,
                                bs.src_rgb,
                                bs.dst_rgb,
                                bs.src_alpha,
                                bs.dst_alpha,
                                draw.scissor,
                            );
                        }
                    }
                    primitive_type::TRIANGLE_STRIP => {
                        for i in 0..verts.len().saturating_sub(2) {
                            let tri = if i % 2 == 0 {
                                [verts[i], verts[i + 1], verts[i + 2]]
                            } else {
                                [verts[i + 1], verts[i], verts[i + 2]]
                            };
                            fill_shaded_triangle(
                                dst,
                                tri,
                                src_img.as_deref(),
                                tex_mode,
                                is_circle_edge,
                                rrect_clip,
                                bs.enabled,
                                bs.src_rgb,
                                bs.dst_rgb,
                                bs.src_alpha,
                                bs.dst_alpha,
                                draw.scissor,
                            );
                        }
                    }
                    _ => {
                        for tri in verts.chunks_exact(3) {
                            fill_shaded_triangle(
                                dst,
                                [tri[0], tri[1], tri[2]],
                                src_img.as_deref(),
                                tex_mode,
                                is_circle_edge,
                                rrect_clip,
                                bs.enabled,
                                bs.src_rgb,
                                bs.dst_rgb,
                                bs.src_alpha,
                                bs.dst_alpha,
                                draw.scissor,
                            );
                        }
                    }
                }
            });
            return;
        }
    }
    let (stride, blend) = PIPELINES
        .with(draw.pipeline as Id, |p| (p.vertex_stride, p.blend))
        .unwrap_or((16, BlendMode::Replace));
    let points = fetch_vertex_points(draw, stride, width, height);
    let color = fragment_color(draw);
    if points.is_empty() {
        return;
    }
    if draw.fragment_texture != 0 {
        if let Some(src_img) = TEXTURES.with(draw.fragment_texture as Id, |t| {
            std::sync::Arc::clone(&t.image)
        }) {
            TEXTURES.with_mut(target as Id, |t| {
                draw_textured_bbox(
                    std::sync::Arc::make_mut(&mut t.image),
                    &src_img,
                    &points,
                    blend,
                    draw.scissor,
                );
            });
            return;
        }
    }
    TEXTURES.with_mut(target as Id, |t| {
        fill_primitives(
            std::sync::Arc::make_mut(&mut t.image),
            draw.primitive,
            &points,
            color,
            blend,
            draw.scissor,
        );
    });
}

fn execute_blit(op: &BlitOp) {
    match op {
        BlitOp::CopyTextureToTexture {
            src,
            src_origin,
            size,
            dst,
            dst_origin,
        } => {
            let Some(source) = TEXTURES.with(*src as Id, |t| std::sync::Arc::clone(&t.image))
            else {
                return;
            };
            TEXTURES.with_mut(*dst as Id, |t| {
                let img = std::sync::Arc::make_mut(&mut t.image);
                for row in 0..size.1 {
                    for col in 0..size.0 {
                        let px = source.pixel(src_origin.0 + col, src_origin.1 + row);
                        let (dx, dy) = (dst_origin.0 + col, dst_origin.1 + row);
                        if dx < img.width && dy < img.height {
                            let i = (dy * img.width + dx) * 4;
                            img.rgba[i..i + 4].copy_from_slice(&px);
                        }
                    }
                }
            });
        }
        BlitOp::CopyBufferToBuffer {
            src,
            src_offset,
            dst,
            dst_offset,
            size,
        } => {
            let Some(source) = BUFFERS.with(*src as Id, |b| b.bytes.clone()) else {
                return;
            };
            BUFFERS.with_mut(*dst as Id, |b| {
                for i in 0..*size {
                    if let (Some(&v), Some(slot)) =
                        (source.get(src_offset + i), b.bytes.get_mut(dst_offset + i))
                    {
                        *slot = v;
                    }
                }
            });
        }
        BlitOp::CopyTextureToBuffer {
            src,
            origin,
            size,
            dst,
            dst_offset,
            dst_bytes_per_row,
        } => {
            let Some(source) = TEXTURES.with(*src as Id, |t| std::sync::Arc::clone(&t.image))
            else {
                return;
            };
            BUFFERS.with_mut(*dst as Id, |b| {
                for row in 0..size.1 {
                    for col in 0..size.0 {
                        let px = source.pixel(origin.0 + col, origin.1 + row);
                        let di = dst_offset + row * dst_bytes_per_row + col * 4;
                        if di + 4 <= b.bytes.len() {
                            b.bytes[di..di + 4].copy_from_slice(&px);
                        }
                    }
                }
            });
        }
        BlitOp::CopyBufferToTexture {
            src,
            src_offset,
            src_bytes_per_row,
            origin,
            size,
            dst,
        } => {
            let Some(source) = BUFFERS.with(*src as Id, |b| b.bytes.clone()) else {
                return;
            };
            TEXTURES.with_mut(*dst as Id, |t| {
                let _ = std::sync::Arc::make_mut(&mut t.image).replace_region(
                    origin.0,
                    origin.1,
                    size.0,
                    size.1,
                    &source[(*src_offset).min(source.len())..],
                    *src_bytes_per_row,
                );
            });
        }
        BlitOp::FillBuffer {
            buffer,
            location,
            length,
            value,
        } => {
            BUFFERS.with_mut(*buffer as Id, |b| {
                for i in 0..*length {
                    if let Some(slot) = b.bytes.get_mut(location + i) {
                        *slot = *value;
                    }
                }
            });
        }
    }
}

/// Executes every recorded command and signals completion.
pub(crate) fn commit_command_buffer(cb: Id) {
    let Some(state) = COMMAND_BUFFERS.with_mut(cb, |s| {
        if s.committed {
            return None;
        }
        s.committed = true;
        s.status = 2;
        Some((
            s.commands.clone(),
            s.presented_drawables.clone(),
            s.completed_handlers.clone(),
        ))
    }) else {
        return;
    };
    let Some((commands, presented, handlers)) = state else {
        return;
    };

    let mut touched_textures: Vec<usize> = Vec::new();
    for cmd in &commands {
        match cmd {
            RecordedCommand::Pass(pass) => {
                clear_targets(&pass.pass);
                let Some(&(target, level, _, _, _)) = pass.pass.color.first() else {
                    continue;
                };
                if level > 0 || target == 0 {
                    continue;
                }
                touched_textures.push(target);
                for draw in &pass.draws {
                    execute_draw(target, draw);
                }
            }
            RecordedCommand::Blit(op) => {
                execute_blit(op);
                match op {
                    BlitOp::CopyTextureToTexture { dst, .. }
                    | BlitOp::CopyBufferToTexture { dst, .. } => touched_textures.push(*dst),
                    _ => {}
                }
            }
        }
    }
    // Sync only textures backed by an IOSurface that were actually rendered or
    // blitted in this command buffer, avoiding mid-frame republishes of stale
    // or clear-only surfaces.
    let mut updated_surfaces: Vec<usize> = Vec::new();
    for tex_id in touched_textures {
        if let Some((surface, w, h, rgba)) = TEXTURES
            .with(tex_id as Id, |tex| {
                if tex.iosurface != 0 {
                    Some((
                        tex.iosurface,
                        tex.image.width,
                        tex.image.height,
                        tex.image.rgba.clone(),
                    ))
                } else {
                    None
                }
            })
            .flatten()
        {
            if !updated_surfaces.contains(&surface) {
                crate::surface::write_image_to_surface(surface as Id, w, h, &rgba);
                updated_surfaces.push(surface);
            }
        }
    }
    for surface in updated_surfaces {
        let _ = crate::surface::publish_iosurface(surface);
    }
    for drawable in presented {
        crate::layer::present_drawable(drawable as Id);
    }
    COMMAND_BUFFERS.with_mut(cb, |s| s.status = 4);
    for handler in handlers {
        if handler == 0 {
            continue;
        }
        // SAFETY: `handler` is a block copied by `addCompletedHandler:`.
        let block = unsafe { &*(handler as *const CompletionBlock) };
        if let Some(invoke) = block.invoke {
            unsafe { invoke(handler as *mut c_void, cb) };
        }
        // SAFETY: `handler` was returned by `darwin_block_copy`.
        unsafe { unloved_darwin::dispatch::darwin_block_release(handler as *mut c_void) };
    }
}

// ---- MTLCommandQueue ----

extern "C" fn command_queue_new(_this: Id, _cmd: Sel) -> Id {
    let cls = crate::class_named("MTLCommandQueue");
    unloved_objc::objc_alloc_instance(cls)
}

extern "C" fn command_queue_command_buffer(_this: Id, _cmd: Sel) -> Id {
    let device = crate::mtl_create_system_default_device() as usize;
    create_command_buffer(device)
}

extern "C" fn command_queue_device(_this: Id, _cmd: Sel) -> Id {
    crate::mtl_create_system_default_device()
}

extern "C" fn command_queue_set_label(this: Id, _cmd: Sel, label: Id) {
    let text = crate::cfstring_to_string(label);
    COMMAND_QUEUES.with_or_default(this, |q| q.label = text);
}

extern "C" fn command_queue_label(this: Id, _cmd: Sel) -> Id {
    COMMAND_QUEUES
        .with(this, |q| crate::cfstring_ref(&q.label))
        .unwrap_or(ptr::null_mut())
}

/// Creates a fresh, uncommitted `MTLCommandBuffer`.
pub(crate) fn create_command_buffer(device: usize) -> Id {
    let cb = alloc_instance_of("MTLCommandBuffer");
    COMMAND_BUFFERS.insert(
        cb,
        CommandBufferState {
            device,
            ..CommandBufferState::default()
        },
    );
    cb
}

// ---- MTLCommandBuffer ----

extern "C" fn cb_set_label(this: Id, _cmd: Sel, label: Id) {
    let text = crate::cfstring_to_string(label);
    COMMAND_BUFFERS.with_or_default(this, |s| s.label = text);
}
extern "C" fn cb_label(this: Id, _cmd: Sel) -> Id {
    COMMAND_BUFFERS
        .with(this, |s| crate::cfstring_ref(&s.label))
        .unwrap_or(ptr::null_mut())
}
extern "C" fn cb_enqueue(this: Id, _cmd: Sel) {
    COMMAND_BUFFERS.with_or_default(this, |s| s.status = 1);
}
extern "C" fn cb_commit(this: Id, _cmd: Sel) {
    static LOGGED_COMMIT: AtomicBool = AtomicBool::new(false);
    if !LOGGED_COMMIT.swap(true, Ordering::Relaxed) {
        let info = COMMAND_BUFFERS.with(this, |s| {
            let passes = s
                .commands
                .iter()
                .filter(|c| matches!(c, RecordedCommand::Pass(_)))
                .count();
            let blits = s.commands.len() - passes;
            (
                passes,
                blits,
                s.presented_drawables.len(),
                s.completed_handlers.len(),
            )
        });
        tracing::info!(
            target: "unloved_metal::encoder",
            cb = this as usize,
            ?info,
            "first MTLCommandBuffer commit"
        );
    }
    commit_command_buffer(this);
}
extern "C" fn cb_wait_until_completed(this: Id, _cmd: Sel) {
    commit_command_buffer(this);
}
extern "C" fn cb_wait_until_scheduled(this: Id, _cmd: Sel) {
    commit_command_buffer(this);
}
extern "C" fn cb_status(this: Id, _cmd: Sel) -> usize {
    COMMAND_BUFFERS.with(this, |s| s.status).unwrap_or(0)
}
extern "C" fn cb_error(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}
extern "C" fn cb_device(this: Id, _cmd: Sel) -> Id {
    match COMMAND_BUFFERS
        .with(this, |s| s.device as Id)
        .filter(|p| !p.is_null())
    {
        Some(dev) => dev,
        None => crate::mtl_create_system_default_device(),
    }
}
extern "C" fn cb_add_completed_handler(this: Id, _cmd: Sel, block: *mut c_void) {
    if block.is_null() {
        return;
    }
    // SAFETY: `block` is a valid Objective-C Block; copy it so it outlives the call.
    let copied = unsafe { unloved_darwin::dispatch::darwin_block_copy(block) };
    if copied.is_null() {
        return;
    }
    let pushed = COMMAND_BUFFERS
        .with_mut(this, |s| {
            if s.committed {
                false
            } else {
                s.completed_handlers.push(copied as usize);
                true
            }
        })
        .unwrap_or(false);
    if !pushed {
        // SAFETY: `copied` is a live block with a `void (^)(id)` invoke.
        let blk = unsafe { &*(copied as *const CompletionBlock) };
        if let Some(invoke) = blk.invoke {
            unsafe { invoke(copied, this) };
        }
        // SAFETY: `copied` was returned by `darwin_block_copy`.
        unsafe { unloved_darwin::dispatch::darwin_block_release(copied) };
    }
}

extern "C" fn cb_render_encoder(this: Id, _cmd: Sel, descriptor: Id) -> Id {
    let pass = snapshot_pass(descriptor);
    static LOGGED_ENCODER: AtomicBool = AtomicBool::new(false);
    if !LOGGED_ENCODER.swap(true, Ordering::Relaxed) {
        let first_color = pass.color.first().copied();
        tracing::info!(
            target: "unloved_metal::encoder",
            cb = this as usize,
            width = pass.width,
            height = pass.height,
            color_attachments = pass.color.len(),
            ?first_color,
            "first renderCommandEncoderWithDescriptor:"
        );
    }
    let encoder = alloc_instance_of("MTLRenderCommandEncoder");
    RENDER_ENCODERS.insert(
        encoder,
        RenderEncoderState {
            command_buffer: this as usize,
            pass,
            current: DrawRecord::default(),
            draws: Vec::new(),
        },
    );
    encoder
}

extern "C" fn cb_blit_encoder(this: Id, _cmd: Sel) -> Id {
    let encoder = alloc_instance_of("MTLBlitCommandEncoder");
    BLIT_ENCODERS.insert(
        encoder,
        BlitEncoderState {
            command_buffer: this as usize,
        },
    );
    encoder
}

extern "C" fn cb_compute_encoder(this: Id, _cmd: Sel) -> Id {
    let _ = this;
    alloc_instance_of("MTLComputeCommandEncoder")
}

extern "C" fn cb_present_drawable(this: Id, _cmd: Sel, drawable: Id) {
    static LOGGED_PRESENT: AtomicBool = AtomicBool::new(false);
    if !LOGGED_PRESENT.swap(true, Ordering::Relaxed) {
        tracing::info!(
            target: "unloved_metal::encoder",
            cb = this as usize,
            drawable = drawable as usize,
            "first MTLCommandBuffer presentDrawable:"
        );
    }
    COMMAND_BUFFERS.with_or_default(this, |s| s.presented_drawables.push(drawable as usize));
}
extern "C" fn cb_present_drawable_at_time(this: Id, _cmd: Sel, drawable: Id, _t: f64) {
    cb_present_drawable(this, ptr::null_mut(), drawable);
}

// ---- MTLRenderCommandEncoder ----

extern "C" fn enc_end_encoding(this: Id, _cmd: Sel) {
    let Some(state) = RENDER_ENCODERS.remove(this) else {
        return;
    };
    COMMAND_BUFFERS.with_mut(state.command_buffer as Id, |cb| {
        cb.commands.push(RecordedCommand::Pass(RecordedPass {
            pass: state.pass,
            draws: state.draws,
        }));
    });
}

extern "C" fn enc_set_pipeline(this: Id, _cmd: Sel, state: Id) {
    RENDER_ENCODERS.with_mut(this, |e| e.current.pipeline = state as usize);
}
extern "C" fn enc_set_viewport(this: Id, _cmd: Sel, viewport: MTLViewport) {
    RENDER_ENCODERS.with_mut(this, |e| e.current.viewport = Some(viewport));
}
extern "C" fn enc_set_scissor(this: Id, _cmd: Sel, rect: MTLScissorRect) {
    RENDER_ENCODERS.with_mut(this, |e| e.current.scissor = Some(rect));
}
extern "C" fn enc_set_vertex_buffer(this: Id, _cmd: Sel, buffer: Id, offset: usize, index: usize) {
    RENDER_ENCODERS.with_mut(this, |e| {
        e.current.vertex_buffers.retain(|&(i, _, _)| i != index);
        e.current
            .vertex_buffers
            .push((index, buffer as usize, offset));
    });
}
extern "C" fn enc_set_vertex_buffer_offset(this: Id, _cmd: Sel, offset: usize, index: usize) {
    RENDER_ENCODERS.with_mut(this, |e| {
        if let Some(entry) = e
            .current
            .vertex_buffers
            .iter_mut()
            .find(|(i, _, _)| *i == index)
        {
            entry.2 = offset;
        }
    });
}
extern "C" fn enc_set_fragment_buffer(
    this: Id,
    _cmd: Sel,
    buffer: Id,
    offset: usize,
    index: usize,
) {
    RENDER_ENCODERS.with_mut(this, |e| {
        e.current.fragment_buffers.retain(|&(i, _, _)| i != index);
        e.current
            .fragment_buffers
            .push((index, buffer as usize, offset));
    });
}
extern "C" fn enc_set_fragment_buffer_offset(this: Id, _cmd: Sel, offset: usize, index: usize) {
    RENDER_ENCODERS.with_mut(this, |e| {
        if let Some(entry) = e
            .current
            .fragment_buffers
            .iter_mut()
            .find(|(i, _, _)| *i == index)
        {
            entry.2 = offset;
        }
    });
}
extern "C" fn enc_set_vertex_buffers(
    this: Id,
    _cmd: Sel,
    buffers: *const Id,
    offsets: *const usize,
    range: NSRange,
) {
    if buffers.is_null() || offsets.is_null() || range.length == 0 {
        return;
    }
    let count = range.length.min(32);
    // SAFETY: caller provides `range.length` buffer pointers and offsets.
    let bufs = unsafe { std::slice::from_raw_parts(buffers, count) };
    let offs = unsafe { std::slice::from_raw_parts(offsets, count) };
    RENDER_ENCODERS.with_mut(this, |e| {
        for i in 0..count {
            let index = range.location + i;
            e.current.vertex_buffers.retain(|&(idx, _, _)| idx != index);
            e.current
                .vertex_buffers
                .push((index, bufs[i] as usize, offs[i]));
        }
    });
}
extern "C" fn enc_set_fragment_buffers(
    this: Id,
    _cmd: Sel,
    buffers: *const Id,
    offsets: *const usize,
    range: NSRange,
) {
    if buffers.is_null() || offsets.is_null() || range.length == 0 {
        return;
    }
    let count = range.length.min(32);
    // SAFETY: caller provides `range.length` buffer pointers and offsets.
    let bufs = unsafe { std::slice::from_raw_parts(buffers, count) };
    let offs = unsafe { std::slice::from_raw_parts(offsets, count) };
    RENDER_ENCODERS.with_mut(this, |e| {
        for i in 0..count {
            let index = range.location + i;
            e.current
                .fragment_buffers
                .retain(|&(idx, _, _)| idx != index);
            e.current
                .fragment_buffers
                .push((index, bufs[i] as usize, offs[i]));
        }
    });
}
extern "C" fn enc_set_vertex_bytes(
    this: Id,
    _cmd: Sel,
    bytes: *const c_void,
    len: usize,
    index: usize,
) {
    if bytes.is_null() || len == 0 {
        return;
    }
    let data = unsafe { crate::image::bytes_from_ptr(bytes, len.min(1024 * 1024)) }.to_vec();
    RENDER_ENCODERS.with_mut(this, |e| {
        e.current.vertex_inline.retain(|(i, _)| *i != index);
        e.current.vertex_inline.push((index, data));
    });
}
extern "C" fn enc_set_fragment_bytes(
    this: Id,
    _cmd: Sel,
    bytes: *const c_void,
    len: usize,
    index: usize,
) {
    if bytes.is_null() || len == 0 {
        return;
    }
    let data = unsafe { crate::image::bytes_from_ptr(bytes, len.min(1024 * 1024)) }.to_vec();
    RENDER_ENCODERS.with_mut(this, |e| {
        e.current.fragment_inline.retain(|(i, _)| *i != index);
        e.current.fragment_inline.push((index, data));
    });
}
extern "C" fn enc_set_fragment_texture(this: Id, _cmd: Sel, texture: Id, _index: usize) {
    RENDER_ENCODERS.with_mut(this, |e| e.current.fragment_texture = texture as usize);
}
extern "C" fn enc_set_fragment_textures(this: Id, _cmd: Sel, textures: *const Id, range: NSRange) {
    if textures.is_null() || range.length == 0 {
        return;
    }
    let count = range.length.min(32);
    // SAFETY: caller provides `range.length` texture pointers.
    let slice = unsafe { std::slice::from_raw_parts(textures, count) };
    RENDER_ENCODERS.with_mut(this, |e| {
        for (i, &tex) in slice.iter().enumerate() {
            if range.location + i == 0 || (!tex.is_null() && e.current.fragment_texture == 0) {
                e.current.fragment_texture = tex as usize;
            }
        }
    });
}
extern "C" fn enc_set_vertex_texture(_this: Id, _cmd: Sel, _texture: Id, _index: usize) {}
extern "C" fn enc_set_blend_color(this: Id, _cmd: Sel, r: f32, g: f32, b: f32, a: f32) {
    RENDER_ENCODERS.with_mut(this, |e| e.current.blend_color = [r, g, b, a]);
}
extern "C" fn enc_noop(_this: Id, _cmd: Sel) {}
extern "C" fn enc_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}
extern "C" fn enc_noop_uint(_this: Id, _cmd: Sel, _arg: usize) {}

extern "C" fn enc_draw_primitives(
    this: Id,
    _cmd: Sel,
    primitive: usize,
    vertex_start: usize,
    vertex_count: usize,
) {
    static LOGGED_DRAW: AtomicBool = AtomicBool::new(false);
    RENDER_ENCODERS.with_mut(this, |e| {
        if !LOGGED_DRAW.swap(true, Ordering::Relaxed) {
            tracing::info!(
                target: "unloved_metal::encoder",
                primitive,
                vertex_start,
                vertex_count,
                pipeline = e.current.pipeline,
                fragment_texture = e.current.fragment_texture,
                "first drawPrimitives:"
            );
        }
        let mut record = e.current.clone();
        record.primitive = primitive;
        record.vertex_start = vertex_start;
        record.vertex_count = vertex_count;
        e.draws.push(record);
    });
}
extern "C" fn enc_draw_primitives_instanced(
    this: Id,
    _cmd: Sel,
    primitive: usize,
    vertex_start: usize,
    vertex_count: usize,
    _instance_count: usize,
) {
    enc_draw_primitives(this, ptr::null_mut(), primitive, vertex_start, vertex_count);
}
extern "C" fn enc_draw_primitives_instanced_base(
    this: Id,
    _cmd: Sel,
    primitive: usize,
    vertex_start: usize,
    vertex_count: usize,
    _instance_count: usize,
    _base_instance: usize,
) {
    enc_draw_primitives(this, ptr::null_mut(), primitive, vertex_start, vertex_count);
}
extern "C" fn enc_draw_indexed(
    this: Id,
    _cmd: Sel,
    primitive: usize,
    index_count: usize,
    index_type: usize,
    index_buffer: Id,
    index_buffer_offset: usize,
) {
    static LOGGED_DRAW_INDEXED: AtomicBool = AtomicBool::new(false);
    RENDER_ENCODERS.with_mut(this, |e| {
        if !LOGGED_DRAW_INDEXED.swap(true, Ordering::Relaxed) {
            tracing::info!(
                target: "unloved_metal::encoder",
                primitive,
                index_count,
                index_type,
                index_buffer = index_buffer as usize,
                index_buffer_offset,
                pipeline = e.current.pipeline,
                fragment_texture = e.current.fragment_texture,
                "first drawIndexedPrimitives:"
            );
        }
        let mut record = e.current.clone();
        record.primitive = primitive;
        record.index = Some(IndexDraw {
            count: index_count,
            index_type,
            buffer: index_buffer as usize,
            offset: index_buffer_offset,
        });
        e.draws.push(record);
    });
}
extern "C" fn enc_draw_indexed_instanced(
    this: Id,
    _cmd: Sel,
    primitive: usize,
    index_count: usize,
    index_type: usize,
    index_buffer: Id,
    index_buffer_offset: usize,
    _instance_count: usize,
) {
    enc_draw_indexed(
        this,
        ptr::null_mut(),
        primitive,
        index_count,
        index_type,
        index_buffer,
        index_buffer_offset,
    );
}
extern "C" fn enc_draw_indexed_instanced_base(
    this: Id,
    _cmd: Sel,
    primitive: usize,
    index_count: usize,
    index_type: usize,
    index_buffer: Id,
    index_buffer_offset: usize,
    _instance_count: usize,
    _base_vertex: isize,
    _base_instance: usize,
) {
    enc_draw_indexed(
        this,
        ptr::null_mut(),
        primitive,
        index_count,
        index_type,
        index_buffer,
        index_buffer_offset,
    );
}

// ---- MTLBlitCommandEncoder ----

extern "C" fn blit_end_encoding(this: Id, _cmd: Sel) {
    BLIT_ENCODERS.remove(this);
}
extern "C" fn blit_copy_texture_to_texture(
    this: Id,
    _cmd: Sel,
    src: Id,
    _src_slice: usize,
    src_level: usize,
    src_origin: crate::types::MTLOrigin,
    src_size: crate::types::MTLSize,
    dst: Id,
    _dst_slice: usize,
    dst_level: usize,
    dst_origin: crate::types::MTLOrigin,
) {
    if src_level > 0 || dst_level > 0 {
        return;
    }
    let Some(cb) = BLIT_ENCODERS.with(this, |b| b.command_buffer) else {
        return;
    };
    COMMAND_BUFFERS.with_mut(cb as Id, |s| {
        s.commands
            .push(RecordedCommand::Blit(BlitOp::CopyTextureToTexture {
                src: src as usize,
                src_origin: (src_origin.x, src_origin.y),
                size: (src_size.width, src_size.height),
                dst: dst as usize,
                dst_origin: (dst_origin.x, dst_origin.y),
            }));
    });
}
extern "C" fn blit_copy_buffer_to_buffer(
    this: Id,
    _cmd: Sel,
    src: Id,
    src_offset: usize,
    dst: Id,
    dst_offset: usize,
    size: usize,
) {
    let Some(cb) = BLIT_ENCODERS.with(this, |b| b.command_buffer) else {
        return;
    };
    COMMAND_BUFFERS.with_mut(cb as Id, |s| {
        s.commands
            .push(RecordedCommand::Blit(BlitOp::CopyBufferToBuffer {
                src: src as usize,
                src_offset,
                dst: dst as usize,
                dst_offset,
                size,
            }));
    });
}
extern "C" fn blit_copy_texture_to_buffer(
    this: Id,
    _cmd: Sel,
    src: Id,
    _src_slice: usize,
    _src_level: usize,
    src_origin: crate::types::MTLOrigin,
    src_size: crate::types::MTLSize,
    dst: Id,
    dst_offset: usize,
    dst_bytes_per_row: usize,
    _dst_bytes_per_image: usize,
) {
    let Some(cb) = BLIT_ENCODERS.with(this, |b| b.command_buffer) else {
        return;
    };
    COMMAND_BUFFERS.with_mut(cb as Id, |s| {
        s.commands
            .push(RecordedCommand::Blit(BlitOp::CopyTextureToBuffer {
                src: src as usize,
                origin: (src_origin.x, src_origin.y),
                size: (src_size.width, src_size.height),
                dst: dst as usize,
                dst_offset,
                dst_bytes_per_row,
            }));
    });
}
extern "C" fn blit_copy_buffer_to_texture(
    this: Id,
    _cmd: Sel,
    src: Id,
    src_offset: usize,
    src_bytes_per_row: usize,
    _src_bytes_per_image: usize,
    src_size: crate::types::MTLSize,
    dst: Id,
    _dst_slice: usize,
    dst_level: usize,
    dst_origin: crate::types::MTLOrigin,
) {
    if dst_level > 0 {
        return;
    }
    let Some(cb) = BLIT_ENCODERS.with(this, |b| b.command_buffer) else {
        return;
    };
    COMMAND_BUFFERS.with_mut(cb as Id, |s| {
        s.commands
            .push(RecordedCommand::Blit(BlitOp::CopyBufferToTexture {
                src: src as usize,
                src_offset,
                src_bytes_per_row,
                origin: (dst_origin.x, dst_origin.y),
                size: (src_size.width, src_size.height),
                dst: dst as usize,
            }));
    });
}
extern "C" fn blit_fill_buffer(this: Id, _cmd: Sel, buffer: Id, range: NSRange, value: u8) {
    let Some(cb) = BLIT_ENCODERS.with(this, |b| b.command_buffer) else {
        return;
    };
    COMMAND_BUFFERS.with_mut(cb as Id, |s| {
        s.commands.push(RecordedCommand::Blit(BlitOp::FillBuffer {
            buffer: buffer as usize,
            location: range.location,
            length: range.length,
            value,
        }));
    });
}
extern "C" fn blit_noop(_this: Id, _cmd: Sel) {}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NSRange {
    pub(crate) location: usize,
    pub(crate) length: usize,
}

/// Registers all encoder and command buffer classes.
pub(crate) fn register_encoder_classes() {
    let size = std::mem::size_of::<ObjcObject>();
    register_native_class(
        "MTLCommandQueue",
        Some("NSObject"),
        size,
        &[
            ("init", command_queue_new as *const () as usize),
            (
                "commandBuffer",
                command_queue_command_buffer as *const () as usize,
            ),
            (
                "commandBufferWithDescriptor:",
                command_queue_command_buffer as *const () as usize,
            ),
            (
                "commandBufferWithUnretainedReferences",
                command_queue_command_buffer as *const () as usize,
            ),
            ("device", command_queue_device as *const () as usize),
            ("label", command_queue_label as *const () as usize),
            ("setLabel:", command_queue_set_label as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLCommandBuffer",
        Some("NSObject"),
        size,
        &[
            ("setLabel:", cb_set_label as *const () as usize),
            ("label", cb_label as *const () as usize),
            ("enqueue", cb_enqueue as *const () as usize),
            ("commit", cb_commit as *const () as usize),
            (
                "waitUntilCompleted",
                cb_wait_until_completed as *const () as usize,
            ),
            (
                "waitUntilScheduled",
                cb_wait_until_scheduled as *const () as usize,
            ),
            ("status", cb_status as *const () as usize),
            ("error", cb_error as *const () as usize),
            ("device", cb_device as *const () as usize),
            (
                "addCompletedHandler:",
                cb_add_completed_handler as *const () as usize,
            ),
            (
                "addScheduledHandler:",
                cb_add_completed_handler as *const () as usize,
            ),
            (
                "renderCommandEncoderWithDescriptor:",
                cb_render_encoder as *const () as usize,
            ),
            ("blitCommandEncoder", cb_blit_encoder as *const () as usize),
            (
                "computeCommandEncoder",
                cb_compute_encoder as *const () as usize,
            ),
            (
                "presentDrawable:",
                cb_present_drawable as *const () as usize,
            ),
            (
                "presentDrawable:atTime:",
                cb_present_drawable_at_time as *const () as usize,
            ),
            (
                "presentDrawable:afterMinimumDuration:",
                cb_present_drawable_at_time as *const () as usize,
            ),
            (
                "setRetainedReferences:",
                enc_noop_uint as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "MTLRenderCommandEncoder",
        Some("NSObject"),
        size,
        &[
            ("endEncoding", enc_end_encoding as *const () as usize),
            ("setRenderPipelineState:", enc_set_pipeline as *const () as usize),
            ("setViewport:", enc_set_viewport as *const () as usize),
            ("setScissorRect:", enc_set_scissor as *const () as usize),
            ("setVertexBuffer:offset:atIndex:", enc_set_vertex_buffer as *const () as usize),
            ("setVertexBufferOffset:atIndex:", enc_set_vertex_buffer_offset as *const () as usize),
            ("setVertexBuffers:offsets:withRange:", enc_set_vertex_buffers as *const () as usize),
            ("setFragmentBuffer:offset:atIndex:", enc_set_fragment_buffer as *const () as usize),
            ("setFragmentBufferOffset:atIndex:", enc_set_fragment_buffer_offset as *const () as usize),
            ("setFragmentBuffers:offsets:withRange:", enc_set_fragment_buffers as *const () as usize),
            ("setVertexBytes:length:atIndex:", enc_set_vertex_bytes as *const () as usize),
            ("setFragmentBytes:length:atIndex:", enc_set_fragment_bytes as *const () as usize),
            ("setFragmentTexture:atIndex:", enc_set_fragment_texture as *const () as usize),
            ("setFragmentTextures:withRange:", enc_set_fragment_textures as *const () as usize),
            ("setVertexTexture:atIndex:", enc_set_vertex_texture as *const () as usize),
            ("setFragmentSamplerState:atIndex:", enc_noop_uint as *const () as usize),
            ("setFragmentSamplerState:lodMinClamp:lodMaxClamp:atIndex:", enc_noop_uint as *const () as usize),
            ("setBlendColorRed:green:blue:alpha:", enc_set_blend_color as *const () as usize),
            ("setTriangleFillMode:", enc_noop_uint as *const () as usize),
            ("setCullMode:", enc_noop_uint as *const () as usize),
            ("setFrontFacingWinding:", enc_noop_uint as *const () as usize),
            ("setDepthClipMode:", enc_noop_uint as *const () as usize),
            ("setDepthStencilState:", enc_noop_id as *const () as usize),
            ("setDepthBias:slopeScale:clamp:", enc_noop_id as *const () as usize),
            ("pushDebugGroup:", enc_noop_id as *const () as usize),
            ("popDebugGroup", enc_noop as *const () as usize),
            ("drawPrimitives:vertexStart:vertexCount:", enc_draw_primitives as *const () as usize),
            (
                "drawPrimitives:vertexStart:vertexCount:instanceCount:",
                enc_draw_primitives_instanced as *const () as usize,
            ),
            (
                "drawPrimitives:vertexStart:vertexCount:instanceCount:baseInstance:",
                enc_draw_primitives_instanced_base as *const () as usize,
            ),
            (
                "drawIndexedPrimitives:indexCount:indexType:indexBuffer:indexBufferOffset:",
                enc_draw_indexed as *const () as usize,
            ),
            (
                "drawIndexedPrimitives:indexCount:indexType:indexBuffer:indexBufferOffset:instanceCount:",
                enc_draw_indexed_instanced as *const () as usize,
            ),
            (
                "drawIndexedPrimitives:indexCount:indexType:indexBuffer:indexBufferOffset:instanceCount:baseVertex:baseInstance:",
                enc_draw_indexed_instanced_base as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "MTLBlitCommandEncoder",
        Some("NSObject"),
        size,
        &[
            ("endEncoding", blit_end_encoding as *const () as usize),
            ("synchronizeResource:", blit_noop as *const () as usize),
            ("synchronizeTexture:slice:level:", blit_noop as *const () as usize),
            (
                "copyFromTexture:sourceSlice:sourceLevel:sourceOrigin:sourceSize:toTexture:destinationSlice:destinationLevel:destinationOrigin:",
                blit_copy_texture_to_texture as *const () as usize,
            ),
            (
                "copyFromBuffer:sourceOffset:toBuffer:destinationOffset:size:",
                blit_copy_buffer_to_buffer as *const () as usize,
            ),
            (
                "copyFromTexture:sourceSlice:sourceLevel:sourceOrigin:sourceSize:toBuffer:destinationOffset:destinationBytesPerRow:destinationBytesPerImage:",
                blit_copy_texture_to_buffer as *const () as usize,
            ),
            (
                "copyFromBuffer:sourceOffset:sourceBytesPerRow:sourceBytesPerImage:sourceSize:toTexture:destinationSlice:destinationLevel:destinationOrigin:",
                blit_copy_buffer_to_texture as *const () as usize,
            ),
            ("fillBuffer:range:value:", blit_fill_buffer as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLComputeCommandEncoder",
        Some("NSObject"),
        size,
        &[
            ("endEncoding", blit_noop as *const () as usize),
            (
                "setComputePipelineState:",
                blit_noop_id as *const () as usize,
            ),
            (
                "setBuffer:offset:atIndex:",
                blit_noop_uint as *const () as usize,
            ),
            ("setTexture:atIndex:", blit_noop_uint as *const () as usize),
            (
                "setBytes:length:atIndex:",
                blit_noop_uint as *const () as usize,
            ),
            (
                "dispatchThreadgroups:threadsPerThreadgroup:",
                blit_noop_uint as *const () as usize,
            ),
            (
                "dispatchThreads:threadsPerThreadgroup:",
                blit_noop_uint as *const () as usize,
            ),
            ("setLabel:", blit_noop_id as *const () as usize),
        ],
        &[],
    );
}
extern "C" fn blit_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}
extern "C" fn blit_noop_uint(_this: Id, _cmd: Sel, _a: usize, _b: usize) {}
