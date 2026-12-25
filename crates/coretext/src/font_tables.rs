//! CoreText sfnt table inspection, system font discovery, `CTFont*` extended
//! metrics, `ImageIO` data-provider image creation, and Carbon HIToolbox input
//! source compatibility.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};

use unloved_corefoundation::{
    cf_array_create, cf_character_set_bitmap_rep, cf_data_create, cf_data_get_byte_ptr,
    cf_data_get_length, cf_dictionary_create_mutable, cfstring_from_str, cfstring_to_rust,
    CFArrayRef, CFDataRef, CFDictionaryRef, CFIndex, CFStringRef, CFTypeRef,
};
use unloved_coregraphics::path_image::{CGDataProvider, CGImageObj};
use unloved_coregraphics::{CGFloat, CGPoint, CGRect, CGSize};

use crate::{
    ct_font_copy_family_name, ct_font_create_with_name, ct_font_get_size, register_font_handle,
};

fn system_font_cache() -> &'static Arc<Vec<u8>> {
    static FONT_BYTES: OnceLock<Arc<Vec<u8>>> = OnceLock::new();
    FONT_BYTES.get_or_init(|| {
        const CANDIDATES: &[&str] = &[
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/TTF/LiberationSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        ];
        for path in CANDIDATES {
            if Path::new(path).exists() {
                if let Ok(bytes) = std::fs::read(path) {
                    return Arc::new(bytes);
                }
            }
        }
        Arc::new(minimal_sfnt_font())
    })
}

fn minimal_sfnt_font() -> Vec<u8> {
    // Valid minimal SFNT container with `head` (54B) and `maxp` (6B) so SFNT queries stay coherent.
    let mut out = Vec::with_capacity(12 + 32 + 64);
    // sfnt version 0x00010000, 2 tables
    out.extend_from_slice(&[
        0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x00, 0x20, 0x00, 0x01, 0x00, 0x00,
    ]);
    // table record 'head' at offset 44, len 54
    out.extend_from_slice(b"head");
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&44u32.to_be_bytes());
    out.extend_from_slice(&54u32.to_be_bytes());
    // table record 'maxp' at offset 98, len 6
    out.extend_from_slice(b"maxp");
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&98u32.to_be_bytes());
    out.extend_from_slice(&6u32.to_be_bytes());
    // 'head' table (unitsPerEm = 1000 at +18)
    let mut head = [0u8; 54];
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[36..38].copy_from_slice(&0i16.to_be_bytes());
    head[38..40].copy_from_slice(&(-200i16).to_be_bytes());
    head[40..42].copy_from_slice(&1000i16.to_be_bytes());
    head[42..44].copy_from_slice(&900i16.to_be_bytes());
    out.extend_from_slice(&head);
    // 'maxp' table (version 0.5, 256 glyphs)
    out.extend_from_slice(&[0x00, 0x00, 0x50, 0x00, 0x01, 0x00]);
    out
}

fn font_sfnt_map() -> &'static Mutex<HashMap<usize, Arc<Vec<u8>>>> {
    static MAP: OnceLock<Mutex<HashMap<usize, Arc<Vec<u8>>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn descriptor_font_data() -> &'static Mutex<HashMap<usize, Arc<Vec<u8>>>> {
    static MAP: OnceLock<Mutex<HashMap<usize, Arc<Vec<u8>>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn get_sfnt_bytes(font: *const c_void) -> Arc<Vec<u8>> {
    if let Ok(guard) = font_sfnt_map().lock() {
        if let Some(bytes) = guard.get(&(font as usize)) {
            return Arc::clone(bytes);
        }
    }
    Arc::clone(system_font_cache())
}

pub(crate) fn glyph_id_for_char(font: *const c_void, ch: char) -> u16 {
    let bytes = get_sfnt_bytes(font);
    if let Ok(face) = ttf_parser::Face::parse(&bytes, 0) {
        if let Some(gid) = face.glyph_index(ch) {
            return gid.0;
        }
    }
    0
}

pub(crate) fn glyph_advance(font: *const c_void, glyph: u16) -> CGFloat {
    let sz = ct_font_get_size(font);
    let bytes = get_sfnt_bytes(font);
    if let Ok(face) = ttf_parser::Face::parse(&bytes, 0) {
        let upem = f64::from(face.units_per_em().max(1));
        if let Some(adv) = face.glyph_hor_advance(ttf_parser::GlyphId(glyph)) {
            return f64::from(adv) * sz / upem;
        }
    }
    sz * 0.55
}

pub(crate) fn font_metrics_scaled(font: *const c_void) -> (CGFloat, CGFloat, CGFloat, u32) {
    let sz = ct_font_get_size(font);
    let bytes = get_sfnt_bytes(font);
    if let Ok(face) = ttf_parser::Face::parse(&bytes, 0) {
        let upem = u32::from(face.units_per_em().max(1));
        let scale = sz / f64::from(upem);
        let ascent = f64::from(face.ascender()) * scale;
        let descent = (-f64::from(face.descender())).max(0.0) * scale;
        let leading = f64::from(face.line_gap()).max(0.0) * scale;
        return (ascent, descent, leading, upem);
    }
    (sz * 0.8, sz * 0.2, 0.0, 1000)
}

fn parse_sfnt_tables(data: &[u8]) -> Vec<(u32, &[u8])> {
    if data.len() < 12 {
        return Vec::new();
    }
    let num_tables = u16::from_be_bytes([data[4], data[5]]) as usize;
    let mut tables = Vec::with_capacity(num_tables.min(64));
    for i in 0..num_tables {
        let rec = 12 + i * 16;
        if rec + 16 > data.len() {
            break;
        }
        let tag = u32::from_be_bytes([data[rec], data[rec + 1], data[rec + 2], data[rec + 3]]);
        let off = u32::from_be_bytes([data[rec + 8], data[rec + 9], data[rec + 10], data[rec + 11]])
            as usize;
        let len = u32::from_be_bytes([
            data[rec + 12],
            data[rec + 13],
            data[rec + 14],
            data[rec + 15],
        ]) as usize;
        if off.saturating_add(len) <= data.len() {
            tables.push((tag, &data[off..off + len]));
        }
    }
    tables
}

pub fn copy_sfnt_table_cfdata(font: *const c_void, tag: u32) -> CFDataRef {
    let bytes = get_sfnt_bytes(font);
    for (t, slice) in parse_sfnt_tables(&bytes) {
        if t == tag {
            return unsafe { cf_data_create(ptr::null(), slice.as_ptr(), slice.len() as CFIndex) };
        }
    }
    ptr::null()
}

pub extern "C" fn ct_font_copy_available_tables(font: *const c_void, _options: u32) -> CFArrayRef {
    let bytes = get_sfnt_bytes(font);
    let tags: Vec<*const c_void> = parse_sfnt_tables(&bytes)
        .into_iter()
        .map(|(t, _)| t as usize as *const c_void)
        .collect();
    if tags.is_empty() {
        return unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) };
    }
    unsafe {
        cf_array_create(
            ptr::null(),
            tags.as_ptr(),
            tags.len() as CFIndex,
            ptr::null(),
        )
    }
}

pub extern "C" fn ct_font_copy_table(font: *const c_void, table: u32, _opts: u32) -> CFDataRef {
    copy_sfnt_table_cfdata(font, table)
}

pub extern "C" fn ct_font_copy_graphics_font(
    font: *const c_void,
    attrs: *mut CFDictionaryRef,
) -> *const c_void {
    if !attrs.is_null() {
        unsafe { *attrs = ptr::null() };
    }
    font
}

pub extern "C" fn ct_font_copy_font_descriptor(font: *const c_void) -> CFTypeRef {
    let bytes = get_sfnt_bytes(font);
    let desc = cfstring_from_str("CTFontDescriptor");
    if let Ok(mut guard) = descriptor_font_data().lock() {
        guard.insert(desc as usize, bytes);
    }
    desc
}

pub extern "C" fn ct_font_copy_full_name(font: *const c_void) -> CFStringRef {
    ct_font_copy_family_name(font)
}

pub extern "C" fn ct_font_copy_localized_name(
    font: *const c_void,
    _name_key: CFStringRef,
    actual_lang: *mut CFStringRef,
) -> CFStringRef {
    if !actual_lang.is_null() {
        unsafe { *actual_lang = cfstring_from_str("en") };
    }
    ct_font_copy_family_name(font)
}

pub extern "C" fn ct_font_copy_attribute(font: *const c_void, attr: CFStringRef) -> CFTypeRef {
    let attr_name = cfstring_to_rust(attr).unwrap_or_default();
    if attr_name.contains("Family") || attr_name.contains("Name") {
        return ct_font_copy_family_name(font);
    }
    ptr::null()
}

pub extern "C" fn ct_font_copy_character_set(_font: *const c_void) -> CFTypeRef {
    cf_character_set_bitmap_rep(ptr::null(), ptr::null())
}

pub extern "C" fn ct_font_copy_variation(_font: *const c_void) -> CFDictionaryRef {
    ptr::null()
}

pub extern "C" fn ct_font_copy_variation_axes(_font: *const c_void) -> CFArrayRef {
    unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
}

pub extern "C" fn ct_font_create_copy_with_attributes(
    font: *const c_void,
    size: CGFloat,
    matrix: *const c_void,
    _attrs: CFTypeRef,
) -> *const c_void {
    let sz = if size > 0.0 {
        size
    } else {
        ct_font_get_size(font)
    };
    let new_font = ct_font_create_with_name(ct_font_copy_family_name(font), sz, matrix);
    let sfnt = get_sfnt_bytes(font);
    font_sfnt_map()
        .lock()
        .unwrap()
        .insert(new_font as usize, sfnt);
    new_font
}

pub extern "C" fn ct_font_create_copy_with_symbolic_traits(
    font: *const c_void,
    size: CGFloat,
    matrix: *const c_void,
    _sym_value: u32,
    _sym_mask: u32,
) -> *const c_void {
    ct_font_create_copy_with_attributes(font, size, matrix, ptr::null())
}

pub extern "C" fn ct_font_create_for_string_with_language(
    current_font: *const c_void,
    _string: CFStringRef,
    _range_loc: CFIndex,
    _range_len: CFIndex,
    _language: CFStringRef,
) -> *const c_void {
    let sz = ct_font_get_size(current_font);
    let sfnt = get_sfnt_bytes(current_font);
    let new_font = ct_font_create_with_name(cfstring_from_str("DejaVu Sans"), sz, ptr::null());
    font_sfnt_map()
        .lock()
        .unwrap()
        .insert(new_font as usize, sfnt);
    new_font
}

pub extern "C" fn ct_font_create_ui_font_for_language(
    _ui_type: u32,
    size: CGFloat,
    _language: CFStringRef,
) -> *const c_void {
    ct_font_create_with_name(cfstring_from_str("DejaVu Sans"), size, ptr::null())
}

struct PathSink {
    path: *mut unloved_coregraphics::path_image::CGPath,
    matrix: *const unloved_coregraphics::CGAffineTransform,
    scale: f64,
    last: (f64, f64),
}

impl ttf_parser::OutlineBuilder for PathSink {
    fn move_to(&mut self, x: f32, y: f32) {
        let (sx, sy) = (f64::from(x) * self.scale, f64::from(y) * self.scale);
        unloved_coregraphics::path_image::cg_path_move_to_point(self.path, self.matrix, sx, sy);
        self.last = (sx, sy);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (sx, sy) = (f64::from(x) * self.scale, f64::from(y) * self.scale);
        unloved_coregraphics::path_image::cg_path_add_line_to_point(
            self.path,
            self.matrix,
            sx,
            sy,
        );
        self.last = (sx, sy);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (qx, qy) = (f64::from(x1) * self.scale, f64::from(y1) * self.scale);
        let (sx, sy) = (f64::from(x) * self.scale, f64::from(y) * self.scale);
        let c1x = self.last.0 + (2.0 / 3.0) * (qx - self.last.0);
        let c1y = self.last.1 + (2.0 / 3.0) * (qy - self.last.1);
        let c2x = sx + (2.0 / 3.0) * (qx - sx);
        let c2y = sy + (2.0 / 3.0) * (qy - sy);
        unloved_coregraphics::path_image::cg_path_add_curve_to_point(
            self.path,
            self.matrix,
            c1x,
            c1y,
            c2x,
            c2y,
            sx,
            sy,
        );
        self.last = (sx, sy);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (sx, sy) = (f64::from(x) * self.scale, f64::from(y) * self.scale);
        unloved_coregraphics::path_image::cg_path_add_curve_to_point(
            self.path,
            self.matrix,
            f64::from(x1) * self.scale,
            f64::from(y1) * self.scale,
            f64::from(x2) * self.scale,
            f64::from(y2) * self.scale,
            sx,
            sy,
        );
        self.last = (sx, sy);
    }

    fn close(&mut self) {
        unloved_coregraphics::path_image::cg_path_close_subpath(self.path);
    }
}

pub extern "C" fn ct_font_create_path_for_glyph(
    font: *const c_void,
    glyph: u16,
    matrix: *const c_void,
) -> *const c_void {
    let sz = ct_font_get_size(font);
    let bytes = get_sfnt_bytes(font);
    let path = unloved_coregraphics::path_image::cg_path_create_mutable();
    if let Ok(face) = ttf_parser::Face::parse(&bytes, 0) {
        let upem = f64::from(face.units_per_em().max(1));
        let mut sink = PathSink {
            path,
            matrix: matrix.cast(),
            scale: sz / upem,
            last: (0.0, 0.0),
        };
        let _ = face.outline_glyph(ttf_parser::GlyphId(glyph), &mut sink);
    }
    path.cast()
}

pub extern "C" fn ct_font_draw_glyphs(
    font: *const c_void,
    glyphs: *const u16,
    positions: *const CGPoint,
    count: usize,
    context: *const c_void,
) {
    if glyphs.is_null() || positions.is_null() || context.is_null() || count == 0 {
        return;
    }
    let bytes = get_sfnt_bytes(font);
    let Ok(ab) = ab_glyph::FontRef::try_from_slice(&bytes) else {
        return;
    };
    let sz = ct_font_get_size(font) as f32;
    if !sz.is_finite() || sz <= 0.0 {
        return;
    }
    use ab_glyph::Font;
    let ctx = unsafe { &mut *context.cast_mut().cast::<unloved_coregraphics::CGContext>() };
    let (_, ctx_h) = ctx.target_size();
    let ctm = ctx.ctm();
    let sx = if ctm.a.abs() > 1e-4 { ctm.a.abs() } else { 1.0 };
    let sy = if ctm.d.abs() > 1e-4 { ctm.d.abs() } else { 1.0 };
    let px_scale = ab_glyph::PxScale {
        x: sz * (sx as f32),
        y: sz * (sy as f32),
    };
    let scaled_font = ab_glyph::Font::as_scaled(&ab, px_scale);
    for i in 0..count {
        let gid = unsafe { *glyphs.add(i) };
        let pos = unsafe { *positions.add(i) };
        let glyph = ab_glyph::GlyphId(gid).with_scale_and_position(
            px_scale,
            ab_glyph::point(0.0, 0.0),
        );
        if let Some(outlined) = ab.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            let gx = pos.x * ctm.a + pos.y * ctm.c + ctm.tx;
            let gy_cg = pos.x * ctm.b + pos.y * ctm.d + ctm.ty;
            // CoreGraphics Y points up; bitmap rows go top-down.
            let base_y = (ctx_h as f64) - gy_cg;
            let _ = scaled_font;
            outlined.draw(|dx, dy, cov| {
                let x = (gx + f64::from(bounds.min.x) + f64::from(dx)).round() as i32;
                let y = (base_y + f64::from(bounds.min.y) + f64::from(dy)).round() as i32;
                ctx.blend_glyph_pixel(x, y, cov);
            });
        }
    }
}

pub extern "C" fn ct_font_get_bounding_box(font: *const c_void) -> CGRect {
    let sz = ct_font_get_size(font);
    CGRect {
        origin: CGPoint {
            x: 0.0,
            y: -sz * 0.2,
        },
        size: CGSize {
            width: sz,
            height: sz * 1.1,
        },
    }
}

pub extern "C" fn ct_font_get_bounding_rects_for_glyphs(
    font: *const c_void,
    _orientation: u32,
    glyphs: *const u16,
    rects: *mut CGRect,
    count: CFIndex,
) -> CGRect {
    let sz = ct_font_get_size(font);
    let bytes = get_sfnt_bytes(font);
    let face = ttf_parser::Face::parse(&bytes, 0).ok();
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    if count > 0 {
        for i in 0..(count as usize) {
            let gid = if !glyphs.is_null() {
                unsafe { *glyphs.add(i) }
            } else {
                0
            };
            let r = face
                .as_ref()
                .and_then(|f| {
                    let upem = f64::from(f.units_per_em().max(1));
                    let scale = sz / upem;
                    f.glyph_bounding_box(ttf_parser::GlyphId(gid)).map(|bb| CGRect {
                        origin: CGPoint {
                            x: f64::from(bb.x_min) * scale,
                            y: f64::from(bb.y_min) * scale,
                        },
                        size: CGSize {
                            width: f64::from(bb.x_max - bb.x_min) * scale,
                            height: f64::from(bb.y_max - bb.y_min) * scale,
                        },
                    })
                })
                .unwrap_or(CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: CGSize {
                        width: 0.0,
                        height: 0.0,
                    },
                });
            if !rects.is_null() {
                unsafe { *rects.add(i) = r };
            }
            min_x = min_x.min(r.origin.x);
            min_y = min_y.min(r.origin.y);
            max_x = max_x.max(r.origin.x + r.size.width);
            max_y = max_y.max(r.origin.y + r.size.height);
        }
    }
    if min_x.is_finite() {
        CGRect {
            origin: CGPoint { x: min_x, y: min_y },
            size: CGSize {
                width: (max_x - min_x).max(0.0),
                height: (max_y - min_y).max(0.0),
            },
        }
    } else {
        CGRect::default()
    }
}

pub extern "C" fn ct_font_get_cap_height(font: *const c_void) -> CGFloat {
    ct_font_get_size(font) * 0.72
}

pub extern "C" fn ct_font_get_x_height(font: *const c_void) -> CGFloat {
    ct_font_get_size(font) * 0.52
}

pub extern "C" fn ct_font_get_slant_angle(_font: *const c_void) -> CGFloat {
    0.0
}

pub extern "C" fn ct_font_get_symbolic_traits(_font: *const c_void) -> u32 {
    0
}

pub extern "C" fn ct_font_get_underline_position(font: *const c_void) -> CGFloat {
    -ct_font_get_size(font) * 0.1
}

pub extern "C" fn ct_font_get_underline_thickness(font: *const c_void) -> CGFloat {
    (ct_font_get_size(font) * 0.06).max(1.0)
}

pub extern "C" fn ct_font_get_glyph_count(font: *const c_void) -> CFIndex {
    let bytes = get_sfnt_bytes(font);
    let maxp_tag = u32::from_be_bytes(*b"maxp");
    for (t, slice) in parse_sfnt_tables(&bytes) {
        if t == maxp_tag && slice.len() >= 6 {
            return u16::from_be_bytes([slice[4], slice[5]]) as CFIndex;
        }
    }
    256
}

pub extern "C" fn ct_font_collection_create_from_available_fonts(
    _options: CFDictionaryRef,
) -> CFTypeRef {
    cfstring_from_str("CTFontCollection")
}

pub extern "C" fn ct_font_collection_create_matching_font_descriptors(
    _collection: CFTypeRef,
) -> CFArrayRef {
    let desc = cfstring_from_str("DejaVu Sans");
    unsafe { cf_array_create(ptr::null(), &raw const desc, 1, ptr::null()) }
}

pub extern "C" fn ct_font_descriptor_copy_attribute(
    desc: CFTypeRef,
    attr: CFStringRef,
) -> CFTypeRef {
    let attr_str = cfstring_to_rust(attr).unwrap_or_default();
    if attr_str.contains("Name") || attr_str.contains("Family") {
        let name = cfstring_to_rust(desc).unwrap_or_else(|| "DejaVu Sans".to_string());
        return cfstring_from_str(&name);
    }
    ptr::null()
}

pub extern "C" fn ct_font_descriptor_create_matching_font_descriptor(
    desc: CFTypeRef,
    _mandatory: CFTypeRef,
) -> CFTypeRef {
    desc
}

pub extern "C" fn ct_font_descriptor_create_matching_font_descriptors(
    desc: CFTypeRef,
    _mandatory: CFTypeRef,
) -> CFArrayRef {
    let d = if desc.is_null() {
        cfstring_from_str("DejaVu Sans")
    } else {
        desc
    };
    unsafe { cf_array_create(ptr::null(), &raw const d, 1, ptr::null()) }
}

pub extern "C" fn ct_font_manager_create_font_descriptor_from_data(data: CFDataRef) -> CFTypeRef {
    let desc = cfstring_from_str("RegisteredFont");
    if !data.is_null() {
        let len = cf_data_get_length(data).max(0) as usize;
        let ptr_b = cf_data_get_byte_ptr(data);
        if !ptr_b.is_null() && len > 0 {
            let bytes = Arc::new(unsafe { std::slice::from_raw_parts(ptr_b, len) }.to_vec());
            descriptor_font_data()
                .lock()
                .unwrap()
                .insert(desc as usize, bytes);
        }
    }
    desc
}

/// Ensures descriptor-attached SFNT data is transferred when creating from a descriptor.
pub fn attach_descriptor_sfnt_to_font(desc: CFTypeRef, font: *const c_void) {
    if let Ok(guard) = descriptor_font_data().lock() {
        if let Some(bytes) = guard.get(&(desc as usize)) {
            font_sfnt_map()
                .lock()
                .unwrap()
                .insert(font as usize, Arc::clone(bytes));
            return;
        }
    }
    let _ = register_font_handle;
}

// ---------------------------------------------------------------------------
// ImageIO (`CGImageSourceCreateWithDataProvider`, `CGImageSourceCreateImageAtIndex`)
// ---------------------------------------------------------------------------

pub extern "C" fn cg_image_source_create_with_data_provider(
    provider: *const c_void,
    _options: CFDictionaryRef,
) -> *const c_void {
    provider
}

pub extern "C" fn cg_image_source_create_image_at_index(
    isrc: *const c_void,
    _index: usize,
    _options: CFDictionaryRef,
) -> *const c_void {
    if isrc.is_null() {
        return ptr::null();
    }
    // Accept either `CFDataRef` or `CGDataProvider*`
    let (w, h, data) = {
        let len = cf_data_get_length(isrc);
        let bytes = if len > 0 {
            let p = cf_data_get_byte_ptr(isrc);
            if p.is_null() {
                &[][..]
            } else {
                unsafe { std::slice::from_raw_parts(p, len as usize) }
            }
        } else {
            let dp = unsafe { &*isrc.cast::<CGDataProvider>() };
            dp.bytes.as_slice()
        };
        // Parse PNG IHDR width/height if PNG signature present, else fall back cleanly to raw/1x1
        if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
            let w =
                u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]).max(1) as usize;
            let h =
                u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]).max(1) as usize;
            (
                w.min(4096),
                h.min(4096),
                vec![0u8; w.min(4096) * h.min(4096) * 4],
            )
        } else {
            (1usize, 1usize, vec![0u8; 4])
        }
    };
    Box::into_raw(Box::new(CGImageObj {
        width: w,
        height: h,
        bytes_per_row: w * 4,
        data,
    }))
    .cast()
}

// ---------------------------------------------------------------------------
// Carbon HIToolbox (`LMGetKbdLast`, `TIS*`)
// ---------------------------------------------------------------------------

pub extern "C" fn lm_get_kbd_last() -> u8 {
    0
}

pub extern "C" fn tis_copy_current_keyboard_input_source() -> CFTypeRef {
    cfstring_from_str("com.apple.keylayout.US")
}

pub extern "C" fn tis_get_input_source_property(
    _source: CFTypeRef,
    _property_key: CFStringRef,
) -> CFTypeRef {
    let empty_layout = [0u8; 128];
    unsafe {
        cf_data_create(
            ptr::null(),
            empty_layout.as_ptr(),
            empty_layout.len() as CFIndex,
        )
    }
}

pub fn ensure_cfdict_unused_import_satisfied() {
    let _ = cf_dictionary_create_mutable;
}
