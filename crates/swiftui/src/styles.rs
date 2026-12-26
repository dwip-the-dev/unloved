//! SwiftUI `LocalizedStringKey`, `Color`, `Font`, `Alignment`, `Edge.Set`,
//! `Material`, and layout descriptor implementations so view labels, colors,
//! font weights, and frame constraints keep real values instead of collapsing
//! to zero.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use unloved_swift::overlays::{swift_string_to_rust, SwiftString};

use crate::SwiftColor;

/// Font descriptor carried across `SwiftUI.Font` builders.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct FontSpec {
    pub size: f64,
    pub weight: u8, // 0 = regular, 1 = medium, 2 = semibold, 3 = bold
    pub italic: bool,
    pub monospaced: bool,
}

impl FontSpec {
    pub const BODY: Self = Self {
        size: 13.0,
        weight: 0,
        italic: false,
        monospaced: false,
    };
    pub const HEADLINE: Self = Self {
        size: 13.0,
        weight: 3,
        italic: false,
        monospaced: false,
    };
    pub const CAPTION: Self = Self {
        size: 11.0,
        weight: 0,
        italic: false,
        monospaced: false,
    };
}

/// Real `LocalizedStringKey` backing store so SwiftUI `Text`, `Button`,
/// `Label`, `Picker`, `TextField`, and `.help` keep literal and interpolated
/// strings alive without corrupting the Swift string ABI.
const LOCALIZED_KEY_TAG: u64 = 0x554E_4C56_4C4B_4559; // "UNLVLKEY"

static NEXT_KEY_ID: AtomicU64 = AtomicU64::new(1);

fn key_store() -> &'static Mutex<HashMap<u64, String>> {
    static STORE: OnceLock<Mutex<HashMap<u64, String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Interns a `LocalizedStringKey` string and returns its two-word ABI handle.
#[must_use]
pub fn intern_localized_key(value: String) -> (u64, u64) {
    let id = NEXT_KEY_ID.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut map) = key_store().lock() {
        map.insert(id, value);
    }
    (LOCALIZED_KEY_TAG, id)
}

/// Reads a `LocalizedStringKey` handle or falls back to decoding a `SwiftString`.
#[must_use]
pub fn decode_localized_key(a: u64, b: u64) -> String {
    if a == LOCALIZED_KEY_TAG {
        if let Ok(map) = key_store().lock() {
            if let Some(s) = map.get(&b) {
                return s.clone();
            }
        }
        return String::new();
    }
    swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    })
}

extern "C" fn lsk_from_string_literal(a: u64, b: u64) -> SwiftString {
    let s = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    let (tag, id) = intern_localized_key(s);
    SwiftString {
        count_and_flags: tag,
        object: id,
    }
}

extern "C" fn lsk_interp_init(_literal_cap: isize, _interp_count: isize) -> SwiftString {
    let (tag, id) = intern_localized_key(String::new());
    SwiftString {
        count_and_flags: tag,
        object: id,
    }
}

extern "C" fn lsk_interp_append_literal(a: u64, b: u64, self_ptr: *mut SwiftString) {
    let chunk = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    if self_ptr.is_null() || chunk.is_empty() {
        return;
    }
    let handle = unsafe { *self_ptr };
    if handle.count_and_flags == LOCALIZED_KEY_TAG {
        if let Ok(mut map) = key_store().lock() {
            map.entry(handle.object).or_default().push_str(&chunk);
        }
    }
}

#[unsafe(naked)]
extern "C" fn lsk_interp_append_literal_thunk() {
    std::arch::naked_asm!(
        "mov rdx, r13",
        "jmp {impl_fn}",
        impl_fn = sym lsk_interp_append_literal,
    );
}

extern "C" fn lsk_from_interpolation(a: u64, b: u64) -> SwiftString {
    SwiftString {
        count_and_flags: a,
        object: b,
    }
}

// Color getters and constructors.
static COLOR_GRAY: SwiftColor = SwiftColor {
    r: 0.55,
    g: 0.55,
    b: 0.58,
    a: 1.0,
};
static COLOR_ORANGE: SwiftColor = SwiftColor {
    r: 1.0,
    g: 0.58,
    b: 0.0,
    a: 1.0,
};

extern "C" fn color_gray() -> *const SwiftColor {
    &raw const COLOR_GRAY
}
extern "C" fn color_orange() -> *const SwiftColor {
    &raw const COLOR_ORANGE
}
extern "C" fn color_with_opacity(alpha: f64) -> *mut SwiftColor {
    let mut base = SwiftColor::PRIMARY;
    base.a = alpha.clamp(0.0, 1.0);
    Box::into_raw(Box::new(base))
}
extern "C" fn color_gray_white_opacity(_space: u8, white: f64, opacity: f64) -> *mut SwiftColor {
    let w = white.clamp(0.0, 1.0);
    Box::into_raw(Box::new(SwiftColor {
        r: w,
        g: w,
        b: w,
        a: opacity.clamp(0.0, 1.0),
    }))
}

// Font getters and modifiers.
extern "C" fn font_body() -> u64 {
    13
}
extern "C" fn font_headline() -> u64 {
    13 | (3 << 16)
}
extern "C" fn font_caption() -> u64 {
    11
}
extern "C" fn font_bold(packed: u64) -> u64 {
    let sz = if packed == 0 { 13 } else { packed & 0xFFFF };
    sz | (3 << 16) | (packed & (1 << 24))
}
extern "C" fn font_italic(packed: u64) -> u64 {
    let sz = if packed == 0 { 13 } else { packed & 0xFFFF };
    sz | (packed & (0xFF << 16)) | (1 << 24)
}
extern "C" fn font_system(size: f64, weight: u8, _design: u8) -> u64 {
    let sz = if size.is_finite() && size > 1.0 {
        size.round() as u64
    } else {
        13
    };
    sz | (u64::from(weight) << 16)
}
extern "C" fn font_weight_regular() -> u8 {
    0
}

// Edge.Set & Alignment bitmasks / constants.
extern "C" fn edge_top() -> u8 {
    0x01
}
extern "C" fn edge_leading() -> u8 {
    0x02
}
extern "C" fn edge_bottom() -> u8 {
    0x04
}
extern "C" fn edge_trailing() -> u8 {
    0x08
}
extern "C" fn axis_vertical() -> u8 {
    0x02
}
extern "C" fn material_thin() -> u8 {
    1
}
extern "C" fn material_regular() -> u8 {
    2
}
// Resilient enum case tags (`...FWC` — real data globals per Swift ABI).
static LAYOUT_LTR: u32 = 0;
static LAYOUT_RTL: u32 = 1;
static FONT_DESIGN_DEFAULT: u32 = 0;
static FONT_DESIGN_MONOSPACED: u32 = 3;
static TRUNC_MIDDLE: u32 = 1;
static CORNER_CONTINUOUS: u32 = 1;
static COLOR_MODE_NONLINEAR: u32 = 0;
static COLOR_SPACE_SRGB_LINEAR: u32 = 1;
static IMG_RESIZE_STRETCH: u32 = 0;
static IMG_SCALE_LARGE: u32 = 2;
static KEY_PRESS_HANDLED: u32 = 0;
static KEY_PRESS_IGNORED: u32 = 1;
static DROP_OP_MOVE: u32 = 2;
static DRAG_PHASE_ENDED: u32 = 2;
static DROP_PHASE_ENTERING: u32 = 0;
static DROP_PHASE_ACTIVE: u32 = 1;
static DROP_PHASE_ENDED: u32 = 2;

extern "C" fn key_press_down() -> u64 {
    1
}
extern "C" fn key_press_repeat() -> u64 {
    2
}
extern "C" fn event_mod_raw(raw: isize) -> isize {
    raw
}
extern "C" fn key_equiv_char(ch: u32) -> u32 {
    ch
}
extern "C" fn text_date_style_date() -> u8 {
    0
}
extern "C" fn text_date_style_time() -> u8 {
    1
}
extern "C" fn text_line_style_single() -> u8 {
    0
}
extern "C" fn symbol_mode_multicolor() -> u8 {
    2
}
extern "C" fn content_margin_scroll_ind() -> u8 {
    1
}
extern "C" fn shape_style_secondary() -> *const SwiftColor {
    &raw const COLOR_GRAY
}
extern "C" fn a11y_trait_button() -> u64 {
    1
}
extern "C" fn a11y_trait_selected() -> u64 {
    2
}
extern "C" fn a11y_child_ignore() -> u8 {
    0
}
extern "C" fn a11y_child_contain() -> u8 {
    1
}
extern "C" fn a11y_action_default() -> u8 {
    0
}
extern "C" fn coord_space_local() -> u8 {
    0
}
extern "C" fn coord_space_global() -> u8 {
    1
}
extern "C" fn anim_criteria_removed() -> u8 {
    0
}
extern "C" fn kbd_shortcut_cancel() -> u32 {
    0x001B
}
extern "C" fn kbd_shortcut_loc_custom() -> u8 {
    1
}
extern "C" fn color_accent_global() -> *const SwiftColor {
    &raw const COLOR_ACCENT_STYLE
}
static COLOR_ACCENT_STYLE: SwiftColor = SwiftColor::ACCENT;

#[repr(C)]
#[derive(Clone, Copy)]
struct AlignPair {
    h: u64,
    v: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct UnitPoint {
    x: f64,
    y: f64,
}

extern "C" fn align_center() -> AlignPair {
    AlignPair { h: 0, v: 0 }
}
extern "C" fn align_top() -> AlignPair {
    AlignPair { h: 0, v: 1 }
}
extern "C" fn align_leading() -> AlignPair {
    AlignPair { h: 1, v: 0 }
}
extern "C" fn align_trailing() -> AlignPair {
    AlignPair { h: 2, v: 0 }
}
extern "C" fn align_top_leading() -> AlignPair {
    AlignPair { h: 1, v: 1 }
}
extern "C" fn unit_point_center() -> UnitPoint {
    UnitPoint { x: 0.5, y: 0.5 }
}
extern "C" fn key_end() -> u32 {
    0xF72B
}
extern "C" fn key_home() -> u32 {
    0xF729
}
extern "C" fn key_page_up() -> u32 {
    0xF72C
}
extern "C" fn key_page_down() -> u32 {
    0xF72D
}
extern "C" fn key_delete_forward() -> u32 {
    0xF728
}
extern "C" fn submit_triggers_text() -> u64 {
    1
}
extern "C" fn drag_config_passthrough() -> usize {
    0
}
extern "C" fn anim_default() -> f64 {
    0.25
}
extern "C" fn anim_speed(speed: f64) -> f64 {
    if speed > 0.0 && speed.is_finite() {
        0.25 / speed
    } else {
        0.25
    }
}

/// Resolves SwiftUI `LocalizedStringKey`, `Color`, `Font`, `Edge`, `Alignment`,
/// `Material`, `KeyEquivalent`, and `Animation` symbols.
#[must_use]
pub fn resolve_style_symbol(normalized: &str) -> Option<usize> {
    let addr = match normalized {
        "$s7SwiftUI18LocalizedStringKeyV13stringLiteralACSS_tcfC"
        | "$s7SwiftUI18LocalizedStringKeyVyACSScfC" => lsk_from_string_literal as *const () as usize,
        "$s7SwiftUI18LocalizedStringKeyV19stringInterpolationA2C0dG0V_tcfC" => {
            lsk_from_interpolation as *const () as usize
        }
        "$s7SwiftUI18LocalizedStringKeyV0D13InterpolationV15literalCapacity18interpolationCountAESi_SitcfC" => {
            lsk_interp_init as *const () as usize
        }
        "$s7SwiftUI18LocalizedStringKeyV0D13InterpolationV13appendLiteralyySSF"
        | "$s7SwiftUI18LocalizedStringKeyV0D13InterpolationV06appendF0yySSF" => {
            lsk_interp_append_literal_thunk as *const () as usize
        }
        "$s7SwiftUI5ColorV06accentC0ACvgZ" => color_accent_global as *const () as usize,
        "$s7SwiftUI5ColorV4grayACvgZ" => color_gray as *const () as usize,
        "$s7SwiftUI5ColorV6orangeACvgZ" => color_orange as *const () as usize,
        "$s7SwiftUI5ColorV7opacityyACSdF" => color_with_opacity as *const () as usize,
        "$s7SwiftUI5ColorV_5white7opacityA2C13RGBColorSpaceO_S2dtcfC" => {
            color_gray_white_opacity as *const () as usize
        }
        // Resilient enum case tags (`...FWC`)
        "$s7SwiftUI15LayoutDirectionO11leftToRightyA2CmFWC" => (&raw const LAYOUT_LTR) as usize,
        "$s7SwiftUI15LayoutDirectionO11rightToLeftyA2CmFWC" => (&raw const LAYOUT_RTL) as usize,
        "$s7SwiftUI4FontV6DesignO7defaultyA2EmFWC" => (&raw const FONT_DESIGN_DEFAULT) as usize,
        "$s7SwiftUI4FontV6DesignO10monospacedyA2EmFWC" => (&raw const FONT_DESIGN_MONOSPACED) as usize,
        "$s7SwiftUI4TextV14TruncationModeO6middleyA2EmFWC" => (&raw const TRUNC_MIDDLE) as usize,
        "$s7SwiftUI18RoundedCornerStyleO10continuousyA2CmFWC" => {
            (&raw const CORNER_CONTINUOUS) as usize
        }
        "$s7SwiftUI18ColorRenderingModeO9nonLinearyA2CmFWC" => {
            (&raw const COLOR_MODE_NONLINEAR) as usize
        }
        "$s7SwiftUI5ColorV13RGBColorSpaceO10sRGBLinearyA2EmFWC" => {
            (&raw const COLOR_SPACE_SRGB_LINEAR) as usize
        }
        "$s7SwiftUI5ImageV12ResizingModeO7stretchyA2EmFWC" => {
            (&raw const IMG_RESIZE_STRETCH) as usize
        }
        "$s7SwiftUI5ImageV5ScaleO5largeyA2EmFWC" => (&raw const IMG_SCALE_LARGE) as usize,
        "$s7SwiftUI8KeyPressV6ResultO7handledyA2EmFWC" => (&raw const KEY_PRESS_HANDLED) as usize,
        "$s7SwiftUI8KeyPressV6ResultO7ignoredyA2EmFWC" => (&raw const KEY_PRESS_IGNORED) as usize,
        "$s7SwiftUI13DropOperationO4moveyA2CmFWC" => (&raw const DROP_OP_MOVE) as usize,
        "$s7SwiftUI11DragSessionV5PhaseO5endedyAeA13DropOperationOcAEmFWC" => {
            (&raw const DRAG_PHASE_ENDED) as usize
        }
        "$s7SwiftUI11DropSessionV5PhaseO8enteringyA2EmFWC" => {
            (&raw const DROP_PHASE_ENTERING) as usize
        }
        "$s7SwiftUI11DropSessionV5PhaseO6activeyA2EmFWC" => (&raw const DROP_PHASE_ACTIVE) as usize,
        "$s7SwiftUI11DropSessionV5PhaseO5endedyAeA0C9OperationOcAEmFWC" => {
            (&raw const DROP_PHASE_ENDED) as usize
        }
        // Static option & trait getters
        "$s7SwiftUI8KeyPressV6PhasesV4downAEvgZ" => key_press_down as *const () as usize,
        "$s7SwiftUI8KeyPressV6PhasesV6repeatAEvgZ" => key_press_repeat as *const () as usize,
        "$s7SwiftUI14EventModifiersV8rawValueACSi_tcfC" => event_mod_raw as *const () as usize,
        "$s7SwiftUI13KeyEquivalentVyACSJcfC" => key_equiv_char as *const () as usize,
        "$s7SwiftUI4TextV9DateStyleV4dateAEvgZ" => text_date_style_date as *const () as usize,
        "$s7SwiftUI4TextV9DateStyleV4timeAEvgZ" => text_date_style_time as *const () as usize,
        "$s7SwiftUI4TextV9LineStyleV6singleAEvgZ" => text_line_style_single as *const () as usize,
        "$s7SwiftUI19SymbolRenderingModeV10multicolorACvgZ" => {
            symbol_mode_multicolor as *const () as usize
        }
        "$s7SwiftUI22ContentMarginPlacementV16scrollIndicatorsACvgZ" => {
            content_margin_scroll_ind as *const () as usize
        }
        "$s7SwiftUI22HierarchicalShapeStyleV9secondaryACvgZ" => {
            shape_style_secondary as *const () as usize
        }
        "$s7SwiftUI19AccessibilityTraitsV8isButtonACvgZ" => a11y_trait_button as *const () as usize,
        "$s7SwiftUI19AccessibilityTraitsV10isSelectedACvgZ" => {
            a11y_trait_selected as *const () as usize
        }
        "$s7SwiftUI26AccessibilityChildBehaviorV6ignoreACvgZ" => {
            a11y_child_ignore as *const () as usize
        }
        "$s7SwiftUI26AccessibilityChildBehaviorV7containACvgZ" => {
            a11y_child_contain as *const () as usize
        }
        "$s7SwiftUI23AccessibilityActionKindV7defaultACvgZ" => {
            a11y_action_default as *const () as usize
        }
        "$s7SwiftUI23CoordinateSpaceProtocolPA2A05LocalcD0VRszrlE5localAEvgZ" => {
            coord_space_local as *const () as usize
        }
        "$s7SwiftUI23CoordinateSpaceProtocolPA2A06GlobalcD0VRszrlE6globalAEvgZ" => {
            coord_space_global as *const () as usize
        }
        "$s7SwiftUI27AnimationCompletionCriteriaV7removedACvgZ" => {
            anim_criteria_removed as *const () as usize
        }
        "$s7SwiftUI16KeyboardShortcutV12cancelActionACvgZ" => {
            kbd_shortcut_cancel as *const () as usize
        }
        "$s7SwiftUI16KeyboardShortcutV12LocalizationV6customAEvgZ" => {
            kbd_shortcut_loc_custom as *const () as usize
        }
        "$s7SwiftUI4FontV4bodyACvgZ" => font_body as *const () as usize,
        "$s7SwiftUI4FontV8headlineACvgZ" => font_headline as *const () as usize,
        "$s7SwiftUI4FontV7captionACvgZ" => font_caption as *const () as usize,
        "$s7SwiftUI4FontV4boldACyF" => font_bold as *const () as usize,
        "$s7SwiftUI4FontV6italicACyF" => font_italic as *const () as usize,
        "$s7SwiftUI4FontV6WeightV7regularAEvgZ" => font_weight_regular as *const () as usize,
        "$s7SwiftUI4FontV6system4size6weight6designAC12CoreGraphics7CGFloatV_AC6WeightVAC6DesignOtFZ"
        | "$s7SwiftUI4FontV6system4size6weight6designAC12CoreGraphics7CGFloatV_AC6WeightVSgAC6DesignOSgtFZ" => {
            font_system as *const () as usize
        }
        "$s7SwiftUI4EdgeO3SetV3topAEvgZ" => edge_top as *const () as usize,
        "$s7SwiftUI4EdgeO3SetV7leadingAEvgZ" => edge_leading as *const () as usize,
        "$s7SwiftUI4EdgeO3SetV6bottomAEvgZ" => edge_bottom as *const () as usize,
        "$s7SwiftUI4EdgeO3SetV8trailingAEvgZ" => edge_trailing as *const () as usize,
        "$s7SwiftUI4AxisO3SetV8verticalAEvgZ" => axis_vertical as *const () as usize,
        "$s7SwiftUI8MaterialV4thinACvgZ" => material_thin as *const () as usize,
        "$s7SwiftUI8MaterialV7regularACvgZ" => material_regular as *const () as usize,
        "$s7SwiftUI9AlignmentV6centerACvgZ" => align_center as *const () as usize,
        "$s7SwiftUI9AlignmentV3topACvgZ" => align_top as *const () as usize,
        "$s7SwiftUI9AlignmentV7leadingACvgZ" => align_leading as *const () as usize,
        "$s7SwiftUI9AlignmentV8trailingACvgZ" => align_trailing as *const () as usize,
        "$s7SwiftUI9AlignmentV10topLeadingACvgZ" => align_top_leading as *const () as usize,
        "$s7SwiftUI9UnitPointV6centerACvgZ" => unit_point_center as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV3endACvgZ" => key_end as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV4homeACvgZ" => key_home as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV6pageUpACvgZ" => key_page_up as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV8pageDownACvgZ" => key_page_down as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV13deleteForwardACvgZ" => {
            key_delete_forward as *const () as usize
        }
        "$s7SwiftUI14SubmitTriggersV4textACvgZ" => submit_triggers_text as *const () as usize,
        "$s7SwiftUI9AnimationV7defaultACvgZ" => anim_default as *const () as usize,
        "$s7SwiftUI9AnimationV5speedyACSdF" => anim_speed as *const () as usize,
        "$s7SwiftUI17DragConfigurationV19OperationsWithinAppV9allowCopy0H4Move0H6DeleteAESb_S2btcfC"
        | "$s7SwiftUI17DragConfigurationV20OperationsOutsideAppV9allowCopy0H4Move0H6DeleteAESb_S2btcfC"
        | "$s7SwiftUI17DragConfigurationV19operationsWithinApp0e7OutsideG0A2C010OperationsfG0V_AC0ihG0VtcfC" => {
            drag_config_passthrough as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_string_key_round_trips_literal_and_append() {
        let (tag, id) = intern_localized_key("Pin ".to_string());
        let mut s = SwiftString {
            count_and_flags: tag,
            object: id,
        };
        let chunk = SwiftString {
            // small ASCII Swift string "item" (4 bytes)
            count_and_flags: 0x6D65_7469,
            object: 0xE400_0000_0000_0000,
        };
        lsk_interp_append_literal(chunk.count_and_flags, chunk.object, &mut s);
        assert_eq!(
            decode_localized_key(s.count_and_flags, s.object),
            "Pin item"
        );
    }

    #[test]
    fn font_modifiers_preserve_size_and_style() {
        let f = font_bold(font_italic(font_system(14.0, 0, 0)));
        assert_eq!(f & 0xFFFF, 14);
        assert_eq!((f >> 16) & 0xFF, 3);
        assert_ne!(f & (1 << 24), 0);
    }
}
