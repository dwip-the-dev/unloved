//! Apple `CoreText.framework`, `ImageIO.framework`, and `HIToolbox` text-input
//! key constants compatibility subsystem for Unloved.
//!
//! Provides font descriptors, typographic metrics (`CTFontGetAscent`,
//! `CTFontGetDescent`, `CTFontGetLeading`, `CTFontGetUnitsPerEm`,
//! `CTFontGetGlyphsForCharacters`, `CTFontGetAdvancesForGlyphs`), `CTLine` /
//! `CTTypesetter` / `CTRun` layout queries, `kCTFont*` and `kCGImageProperty*`
//! constants, and `kTIS*` input source notification keys.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod font_tables;

use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::{Mutex, Once, OnceLock};

use thiserror::Error;
use unloved_corefoundation::{
    cf_array_create, cfstring_from_str, cfstring_to_rust, CFArrayRef, CFDataRef, CFDictionaryRef,
    CFIndex, CFStringRef, CFTypeRef,
};
use unloved_coregraphics::{CGFloat, CGPoint, CGRect, CGSize};

#[derive(Debug, Error)]
pub enum CoreTextError {
    #[error("CoreText operation is not supported: {0}")]
    Unsupported(&'static str),
}

static INIT_CORETEXT: Once = Once::new();
static CT_STATE: OnceLock<Mutex<CtState>> = OnceLock::new();

#[derive(Clone)]
struct CtFont {
    name: String,
    size: CGFloat,
}

struct CtLine {
    text: String,
    font_size: CGFloat,
}

struct CtState {
    consts: HashMap<&'static str, usize>,
    fonts: HashMap<usize, CtFont>,
    lines: HashMap<usize, CtLine>,
}

fn state() -> &'static Mutex<CtState> {
    CT_STATE.get_or_init(|| {
        Mutex::new(CtState {
            consts: HashMap::new(),
            fonts: HashMap::new(),
            lines: HashMap::new(),
        })
    })
}

const CT_AND_IMAGEIO_CONSTS: &[&str] = &[
    "kCTFontFamilyNameAttribute",
    "kCTFontFamilyNameKey",
    "kCTFontFormatAttribute",
    "kCTFontSlantTrait",
    "kCTFontStyleNameAttribute",
    "kCTFontTraitsAttribute",
    "kCTFontVariationAttribute",
    "kCTFontVariationAxesAttribute",
    "kCTFontVariationAxisDefaultValueKey",
    "kCTFontVariationAxisIdentifierKey",
    "kCTFontVariationAxisMaximumValueKey",
    "kCTFontVariationAxisMinimumValueKey",
    "kCTFontWeightTrait",
    "kCTFontWidthTrait",
    "kCTFontAttributeName",
    "kCTForegroundColorAttributeName",
    "kCTParagraphStyleAttributeName",
    "kCGImagePropertyHasAlpha",
    "kCGImagePropertyOrientation",
    "kCGImagePropertyPixelHeight",
    "kCGImagePropertyPixelWidth",
    "kTISNotifySelectedKeyboardInputSourceChanged",
    "kTISPropertyUnicodeKeyLayoutData",
];

pub fn ensure_coretext_initialized() {
    INIT_CORETEXT.call_once(|| {
        let mut st = state().lock().unwrap();
        for &name in CT_AND_IMAGEIO_CONSTS {
            let cf = cfstring_from_str(name) as usize;
            let slot = Box::into_raw(Box::new(cf)) as usize;
            st.consts.insert(name, slot);
        }
    });
}

pub extern "C" fn ct_font_create_with_name(
    name: CFStringRef,
    size: CGFloat,
    _matrix: *const c_void,
) -> *const c_void {
    ensure_coretext_initialized();
    let font_name = cfstring_to_rust(name).unwrap_or_else(|| "SystemFont".to_string());
    let pt_size = if size <= 0.0 { 13.0 } else { size };
    let handle = Box::into_raw(Box::new(0usize)) as usize;
    state().lock().unwrap().fonts.insert(
        handle,
        CtFont {
            name: font_name,
            size: pt_size,
        },
    );
    handle as *const c_void
}

pub extern "C" fn ct_font_create_with_font_descriptor(
    desc: CFTypeRef,
    size: CGFloat,
    matrix: *const c_void,
) -> *const c_void {
    let f = ct_font_create_with_name(ptr::null(), size, matrix);
    font_tables::attach_descriptor_sfnt_to_font(desc, f);
    f
}

pub(crate) fn register_font_handle() {}

pub extern "C" fn ct_font_descriptor_create_with_attributes(_attrs: CFDictionaryRef) -> CFTypeRef {
    cfstring_from_str("CTFontDescriptor")
}

pub extern "C" fn ct_font_copy_family_name(font: *const c_void) -> CFStringRef {
    let name = state()
        .lock()
        .ok()
        .and_then(|st| st.fonts.get(&(font as usize)).map(|f| f.name.clone()))
        .unwrap_or_else(|| "Sans".to_string());
    cfstring_from_str(&name)
}

pub extern "C" fn ct_font_get_size(font: *const c_void) -> CGFloat {
    state()
        .lock()
        .ok()
        .and_then(|st| st.fonts.get(&(font as usize)).map(|f| f.size))
        .unwrap_or(13.0)
}

pub extern "C" fn ct_font_get_ascent(font: *const c_void) -> CGFloat {
    font_tables::font_metrics_scaled(font).0
}

pub extern "C" fn ct_font_get_descent(font: *const c_void) -> CGFloat {
    font_tables::font_metrics_scaled(font).1
}

pub extern "C" fn ct_font_get_leading(font: *const c_void) -> CGFloat {
    font_tables::font_metrics_scaled(font).2
}

pub extern "C" fn ct_font_get_units_per_em(font: *const c_void) -> u32 {
    font_tables::font_metrics_scaled(font).3
}

/// # Safety
/// `chars` and `glyphs` must hold at least `count` valid elements.
pub unsafe extern "C" fn ct_font_get_glyphs_for_characters(
    font: *const c_void,
    chars: *const u16,
    glyphs: *mut u16,
    count: CFIndex,
) -> bool {
    if chars.is_null() || glyphs.is_null() || count <= 0 {
        return false;
    }
    let mut all_found = true;
    for i in 0..(count as usize) {
        // SAFETY: Caller guarantees `count` elements in `chars` and `glyphs`.
        let unit = unsafe { *chars.add(i) };
        let ch = char::from_u32(u32::from(unit)).unwrap_or('\0');
        let gid = font_tables::glyph_id_for_char(font, ch);
        if gid == 0 {
            all_found = false;
        }
        unsafe { *glyphs.add(i) = gid };
    }
    all_found
}

/// # Safety
/// `glyphs` and `advances` must hold `count` valid elements when non-null.
pub unsafe extern "C" fn ct_font_get_advances_for_glyphs(
    font: *const c_void,
    _orientation: u32,
    glyphs: *const u16,
    advances: *mut CGSize,
    count: CFIndex,
) -> f64 {
    let mut total = 0.0;
    if count > 0 {
        for i in 0..(count as usize) {
            let gid = if !glyphs.is_null() {
                unsafe { *glyphs.add(i) }
            } else {
                0
            };
            let adv = font_tables::glyph_advance(font, gid);
            total += adv;
            if !advances.is_null() {
                // SAFETY: Caller guarantees `count` elements in `advances`.
                unsafe {
                    *advances.add(i) = CGSize {
                        width: adv,
                        height: 0.0,
                    };
                }
            }
        }
    }
    total
}

pub extern "C" fn ct_line_create_with_attributed_string(attr_str: CFTypeRef) -> *const c_void {
    let text = cfstring_to_rust(attr_str).unwrap_or_default();
    let handle = Box::into_raw(Box::new(0usize)) as usize;
    state().lock().unwrap().lines.insert(
        handle,
        CtLine {
            text,
            font_size: 13.0,
        },
    );
    handle as *const c_void
}

pub extern "C" fn ct_line_get_glyph_count(line: *const c_void) -> CFIndex {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.lines
                .get(&(line as usize))
                .map(|l| l.text.chars().count() as CFIndex)
        })
        .unwrap_or(0)
}

/// # Safety
/// Optional out pointers `ascent`, `descent`, `leading` must be null or writable.
pub unsafe extern "C" fn ct_line_get_typographic_bounds(
    line: *const c_void,
    ascent: *mut CGFloat,
    descent: *mut CGFloat,
    leading: *mut CGFloat,
) -> f64 {
    let (len, sz) = state()
        .lock()
        .ok()
        .and_then(|st| {
            st.lines
                .get(&(line as usize))
                .map(|l| (l.text.chars().count(), l.font_size))
        })
        .unwrap_or((0, 13.0));
    if !ascent.is_null() {
        unsafe { *ascent = sz * 0.8 };
    }
    if !descent.is_null() {
        unsafe { *descent = sz * 0.2 };
    }
    if !leading.is_null() {
        unsafe { *leading = 0.0 };
    }
    (len as f64) * sz * 0.55
}

pub extern "C" fn ct_line_get_glyph_runs(_line: *const c_void) -> CFArrayRef {
    unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
}

pub extern "C" fn ct_line_get_bounds(_line: *const c_void, _opts: usize) -> CGRect {
    CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 0.0,
            height: 0.0,
        },
    }
}

pub extern "C" fn ct_font_manager_copy_available_font_family_names() -> CFArrayRef {
    let sans = cfstring_from_str("DejaVu Sans");
    unsafe { cf_array_create(ptr::null(), &raw const sans, 1, ptr::null()) }
}

pub extern "C" fn ct_font_manager_register_fonts_for_url(
    _url: CFTypeRef,
    _scope: u32,
    _err: *mut CFTypeRef,
) -> bool {
    true
}

pub extern "C" fn cg_font_copy_table_for_tag(font: *const c_void, tag: u32) -> CFDataRef {
    font_tables::copy_sfnt_table_cfdata(font, tag)
}

pub extern "C" fn cg_image_source_create_with_data(
    data: CFDataRef,
    _opts: CFDictionaryRef,
) -> *const c_void {
    data
}

pub extern "C" fn cg_image_source_copy_properties_at_index(
    _isrc: *const c_void,
    _idx: usize,
    _opts: CFDictionaryRef,
) -> CFDictionaryRef {
    unloved_corefoundation::cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null())
}

/// Resolves `CoreText.framework`, `ImageIO.framework`, `CGFont*`, and `HIToolbox`
/// key-layout/input constants.
#[must_use]
extern "C" fn ct_font_copy_traits(_font: *const c_void) -> *const c_void {
    unloved_corefoundation::cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null())
        .cast()
}

extern "C" fn ct_font_create_with_graphics_font(
    graphics_font: *const c_void,
    size: f64,
    matrix: *const c_void,
    _attributes: *const c_void,
) -> *const c_void {
    let _ = graphics_font;
    ct_font_create_with_name(cfstring_from_str("Helvetica"), size, matrix.cast())
}

pub fn resolve_coretext_symbol(symbol_name: &str) -> Option<usize> {
    ensure_coretext_initialized();

    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    if let Some(&slot) = state().lock().unwrap().consts.get(normalized) {
        return Some(slot);
    }

    let addr: usize = match normalized {
        "CTFontCreateWithName" => ct_font_create_with_name as *const () as usize,
        "CTFontCreateWithFontDescriptor" => {
            ct_font_create_with_font_descriptor as *const () as usize
        }
        "CTFontDescriptorCreateWithAttributes" => {
            ct_font_descriptor_create_with_attributes as *const () as usize
        }
        "CTFontCopyFamilyName" | "CTFontCopyPostScriptName" => {
            ct_font_copy_family_name as *const () as usize
        }
        "CTFontCopyFullName" => font_tables::ct_font_copy_full_name as *const () as usize,
        "CTFontCopyLocalizedName" => font_tables::ct_font_copy_localized_name as *const () as usize,
        "CTFontCopyAttribute" => font_tables::ct_font_copy_attribute as *const () as usize,
        "CTFontCopyAvailableTables" => {
            font_tables::ct_font_copy_available_tables as *const () as usize
        }
        "CTFontCopyCharacterSet" => font_tables::ct_font_copy_character_set as *const () as usize,
        "CTFontCopyFontDescriptor" => {
            font_tables::ct_font_copy_font_descriptor as *const () as usize
        }
        "CTFontCopyGraphicsFont" => font_tables::ct_font_copy_graphics_font as *const () as usize,
        "CTFontCopyTable" => font_tables::ct_font_copy_table as *const () as usize,
        "CTFontCopyVariation" => font_tables::ct_font_copy_variation as *const () as usize,
        "CTFontCopyVariationAxes" => font_tables::ct_font_copy_variation_axes as *const () as usize,
        "CTFontCreateCopyWithAttributes" => {
            font_tables::ct_font_create_copy_with_attributes as *const () as usize
        }
        "CTFontCreateCopyWithSymbolicTraits" => {
            font_tables::ct_font_create_copy_with_symbolic_traits as *const () as usize
        }
        "CTFontCreateForStringWithLanguage" => {
            font_tables::ct_font_create_for_string_with_language as *const () as usize
        }
        "CTFontCreatePathForGlyph" => {
            font_tables::ct_font_create_path_for_glyph as *const () as usize
        }
        "CTFontCreateUIFontForLanguage" => {
            font_tables::ct_font_create_ui_font_for_language as *const () as usize
        }
        "CTFontDrawGlyphs" => font_tables::ct_font_draw_glyphs as *const () as usize,
        "CTFontGetSize" => ct_font_get_size as *const () as usize,
        "CTFontGetAscent" => ct_font_get_ascent as *const () as usize,
        "CTFontGetDescent" => ct_font_get_descent as *const () as usize,
        "CTFontGetLeading" => ct_font_get_leading as *const () as usize,
        "CTFontGetCapHeight" => font_tables::ct_font_get_cap_height as *const () as usize,
        "CTFontGetXHeight" => font_tables::ct_font_get_x_height as *const () as usize,
        "CTFontGetSlantAngle" => font_tables::ct_font_get_slant_angle as *const () as usize,
        "CTFontGetSymbolicTraits" => font_tables::ct_font_get_symbolic_traits as *const () as usize,
        "CTFontGetUnderlinePosition" => {
            font_tables::ct_font_get_underline_position as *const () as usize
        }
        "CTFontGetUnderlineThickness" => {
            font_tables::ct_font_get_underline_thickness as *const () as usize
        }
        "CTFontGetBoundingBox" => font_tables::ct_font_get_bounding_box as *const () as usize,
        "CTFontGetBoundingRectsForGlyphs" => {
            font_tables::ct_font_get_bounding_rects_for_glyphs as *const () as usize
        }
        "CTFontGetGlyphCount" => font_tables::ct_font_get_glyph_count as *const () as usize,
        "CTFontGetUnitsPerEm" | "CGFontGetUnitsPerEm" => {
            ct_font_get_units_per_em as *const () as usize
        }
        "CTFontGetGlyphsForCharacters" => ct_font_get_glyphs_for_characters as *const () as usize,
        "CTFontGetAdvancesForGlyphs" => ct_font_get_advances_for_glyphs as *const () as usize,
        "CTFontCollectionCreateFromAvailableFonts" => {
            font_tables::ct_font_collection_create_from_available_fonts as *const () as usize
        }
        "CTFontCollectionCreateMatchingFontDescriptors" => {
            font_tables::ct_font_collection_create_matching_font_descriptors as *const () as usize
        }
        "CTFontDescriptorCopyAttribute" => {
            font_tables::ct_font_descriptor_copy_attribute as *const () as usize
        }
        "CTFontDescriptorCreateMatchingFontDescriptor" => {
            font_tables::ct_font_descriptor_create_matching_font_descriptor as *const () as usize
        }
        "CTFontDescriptorCreateMatchingFontDescriptors" => {
            font_tables::ct_font_descriptor_create_matching_font_descriptors as *const () as usize
        }
        "CTFontManagerCreateFontDescriptorFromData" => {
            font_tables::ct_font_manager_create_font_descriptor_from_data as *const () as usize
        }
        "CTLineCreateWithAttributedString" | "CTTypesetterCreateWithAttributedString" => {
            ct_line_create_with_attributed_string as *const () as usize
        }
        "CTLineGetGlyphCount" => ct_line_get_glyph_count as *const () as usize,
        "CTLineGetTypographicBounds" => ct_line_get_typographic_bounds as *const () as usize,
        "CTLineGetGlyphRuns" => ct_line_get_glyph_runs as *const () as usize,
        "CTLineGetBoundsWithOptions" => ct_line_get_bounds as *const () as usize,
        "CTFontManagerCopyAvailableFontFamilyNames" => {
            ct_font_manager_copy_available_font_family_names as *const () as usize
        }
        "CTFontManagerRegisterFontsForURL" => {
            ct_font_manager_register_fonts_for_url as *const () as usize
        }
        "CGFontCopyTableForTag" => cg_font_copy_table_for_tag as *const () as usize,
        "CGImageSourceCreateWithData" => cg_image_source_create_with_data as *const () as usize,
        "CGImageSourceCreateWithDataProvider" => {
            font_tables::cg_image_source_create_with_data_provider as *const () as usize
        }
        "CGImageSourceCreateImageAtIndex" => {
            font_tables::cg_image_source_create_image_at_index as *const () as usize
        }
        "CGImageSourceCopyPropertiesAtIndex" => {
            cg_image_source_copy_properties_at_index as *const () as usize
        }
        "LMGetKbdLast" => font_tables::lm_get_kbd_last as *const () as usize,
        "TISCopyCurrentKeyboardInputSource" | "TISCopyCurrentKeyboardLayoutInputSource" => {
            font_tables::tis_copy_current_keyboard_input_source as *const () as usize
        }
        "TISGetInputSourceProperty" => {
            font_tables::tis_get_input_source_property as *const () as usize
        }
        "CTFontCopyTraits" => ct_font_copy_traits as *const () as usize,
        "CTFontCreateWithGraphicsFont" => ct_font_create_with_graphics_font as *const () as usize,
        _ => return None,
    };
    let _keep: c_char = 0;
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ct_font_and_line_metrics_work() {
        let f = ct_font_create_with_name(cfstring_from_str("Inter"), 20.0, ptr::null());
        assert_eq!(ct_font_get_size(f), 20.0);
        let ascent = ct_font_get_ascent(f);
        let descent = ct_font_get_descent(f);
        assert!(
            ascent > 10.0 && ascent < 30.0,
            "unexpected ascent: {ascent}"
        );
        assert!(
            descent > 1.0 && descent < 15.0,
            "unexpected descent: {descent}"
        );

        let line = ct_line_create_with_attributed_string(cfstring_from_str("LocalSend"));
        assert_eq!(ct_line_get_glyph_count(line), 9);
    }

    #[test]
    fn ct_font_create_for_string_with_language_does_not_deadlock() {
        let base = ct_font_create_with_name(cfstring_from_str("Inter"), 16.0, ptr::null());
        let fallback = font_tables::ct_font_create_for_string_with_language(
            base,
            cfstring_from_str("Send"),
            0,
            4,
            ptr::null(),
        );
        assert!(!fallback.is_null());
        assert_eq!(ct_font_get_size(fallback), 16.0);
    }
}
