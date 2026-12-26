//! SwiftUI value-type metadata & field-offset tables so optimized (`-O`)
//! guest `View.body` code can lay out `ModifiedContent`, `ZStack`, `VStack`,
//! `HStack`, `TupleView`, `_ConditionalContent`, `LazyVStack`, `ScrollView`,
//! `List`, `ForEach`, `_FrameLayout`, and `_PaddingLayout` directly in `sret`
//! buffers without reading zero/garbage field offsets.

use std::ffi::c_void;
use std::ptr;

use unloved_swift::abi::{
    FullTypeMetadata, MetadataResponse, METADATA_KIND_ENUM, METADATA_KIND_STRUCT, VWT_BI64,
    VWT_PAIR64,
};

#[repr(C)]
struct SwiftUiLeafMetadata {
    vwt: *const unloved_swift::abi::ValueWitnessTable,
    kind: usize,
    descriptor: *const c_void,
}

unsafe impl Sync for SwiftUiLeafMetadata {}
unsafe impl Send for SwiftUiLeafMetadata {}

static MD_LEAF_PAIR: SwiftUiLeafMetadata = SwiftUiLeafMetadata {
    vwt: &raw const VWT_PAIR64,
    kind: METADATA_KIND_STRUCT,
    descriptor: ptr::null(),
};

/// Generates a `FullTypeMetadata` tail containing valid small byte field offsets
/// (`0x10`, `0x20`, `0x30`, `0x40`) packed so both 64-bit pointer loads and
/// 32-bit `movslq 0x2c(%rax), %rax` loads read sane non-overlapping offsets.
const fn container_tail(
    off_a: usize,
    off_b: usize,
    off_c: usize,
    off_d: usize,
) -> [*const c_void; 16] {
    let packed_ab = ((off_b as u64) << 32) | (off_a as u64);
    let packed_cd = ((off_d as u64) << 32) | (off_c as u64);
    [
        packed_ab as *const c_void, // +0x20 (u32 off_a), +0x24 (u32 off_b)
        packed_cd as *const c_void, // +0x28 (u32 off_c), +0x2c (u32 off_d)
        0x0000_0007_0000_0060 as *const c_void, // +0x30 instance size/align
        0x0000_0010_0000_00c0 as *const c_void, // +0x38 class size/addr pt
        off_a as *const c_void,     // +0x40
        off_b as *const c_void,     // +0x48
        off_c as *const c_void,     // +0x50
        off_d as *const c_void,     // +0x58
        (&raw const MD_LEAF_PAIR.kind).cast(),
        (&raw const MD_LEAF_PAIR.kind).cast(),
        (&raw const MD_LEAF_PAIR.kind).cast(),
        (&raw const MD_LEAF_PAIR.kind).cast(),
        off_a as *const c_void,
        off_b as *const c_void,
        off_c as *const c_void,
        off_d as *const c_void,
    ]
}

macro_rules! def_sui_md {
    ($name:ident, $ma:ident, $vwt:expr, $kind:expr, $a:expr, $b:expr, $c:expr, $d:expr) => {
        pub static $name: FullTypeMetadata = FullTypeMetadata {
            vwt: &$vwt,
            kind: $kind,
            descriptor: ptr::null(),
            extra0: 0,
            extra1: 0,
            tail: container_tail($a, $b, $c, $d),
        };

        pub extern "C" fn $ma(_req: usize) -> MetadataResponse {
            MetadataResponse {
                value: $name.metadata_ptr(),
                state: 0,
            }
        }
    };
}

// Core SwiftUI containers: offsets keep child views separated inside caller `sret` buffers.
def_sui_md!(
    MD_MODIFIED_CONTENT,
    ma_modified_content,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x20,
    0x20,
    0x20
);
def_sui_md!(
    MD_ZSTACK,
    ma_zstack,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x10,
    0x10,
    0x10
);
def_sui_md!(
    MD_VSTACK,
    ma_vstack,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x18,
    0x18,
    0x18
);
def_sui_md!(
    MD_HSTACK,
    ma_hstack,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x18,
    0x18,
    0x18
);
def_sui_md!(
    MD_LAZY_VSTACK,
    ma_lazy_vstack,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x20,
    0x20,
    0x20
);
def_sui_md!(
    MD_SCROLL_VIEW,
    ma_scroll_view,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x10,
    0x10,
    0x10
);
def_sui_md!(
    MD_LIST,
    ma_list,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x18,
    0x18,
    0x18
);
def_sui_md!(
    MD_FOR_EACH,
    ma_for_each,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x10,
    0x20,
    0x20
);
def_sui_md!(
    MD_TUPLE_VIEW,
    ma_tuple_view,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x18,
    0x30,
    0x48
);
def_sui_md!(
    MD_CONDITIONAL,
    ma_conditional,
    VWT_PAIR64,
    METADATA_KIND_ENUM,
    0x00,
    0x10,
    0x10,
    0x10
);
def_sui_md!(
    MD_ANY_VIEW,
    ma_any_view,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x08,
    0x08,
    0x08
);
def_sui_md!(
    MD_EMPTY_VIEW,
    ma_empty_view,
    VWT_BI64,
    METADATA_KIND_STRUCT,
    0x00,
    0x00,
    0x00,
    0x00
);

// Leaf views & modifiers.
def_sui_md!(
    MD_TEXT,
    ma_text,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x10,
    0x20,
    0x20
);
def_sui_md!(
    MD_IMAGE,
    ma_image,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x08,
    0x08,
    0x08
);
def_sui_md!(
    MD_BUTTON,
    ma_button,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x10,
    0x10,
    0x10
);
def_sui_md!(
    MD_COLOR,
    ma_color,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x08,
    0x10,
    0x18
);
def_sui_md!(
    MD_FONT,
    ma_font,
    VWT_BI64,
    METADATA_KIND_STRUCT,
    0x00,
    0x08,
    0x10,
    0x18
);
def_sui_md!(
    MD_ALIGNMENT,
    ma_alignment,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x08,
    0x08,
    0x08
);
def_sui_md!(
    MD_EDGE_INSETS,
    ma_edge_insets,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x08,
    0x10,
    0x18
);
def_sui_md!(
    MD_LOCALIZED_KEY,
    ma_localized_key,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x10,
    0x20,
    0x20
);
def_sui_md!(
    MD_FRAME_LAYOUT,
    ma_frame_layout,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x10,
    0x20,
    0x30
);
def_sui_md!(
    MD_FLEX_FRAME_LAYOUT,
    ma_flex_frame_layout,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x10,
    0x20,
    0x30
);
def_sui_md!(
    MD_PADDING_LAYOUT,
    ma_padding_layout,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x10,
    0x20,
    0x30
);
def_sui_md!(
    MD_DRAG_GESTURE,
    ma_drag_gesture,
    VWT_PAIR64,
    METADATA_KIND_STRUCT,
    0x00,
    0x08,
    0x10,
    0x18
);
def_sui_md!(
    MD_LOCAL_COORD_SPACE,
    ma_local_coord_space,
    VWT_BI64,
    METADATA_KIND_STRUCT,
    0x00,
    0x00,
    0x00,
    0x00
);
def_sui_md!(
    MD_GLOBAL_COORD_SPACE,
    ma_global_coord_space,
    VWT_BI64,
    METADATA_KIND_STRUCT,
    0x00,
    0x00,
    0x00,
    0x00
);

/// Resolves SwiftUI type metadata (`...N`) and metadata accessor (`...Ma`) symbols.
#[must_use]
pub fn resolve_metadata_symbol(normalized: &str) -> Option<usize> {
    let addr = match normalized {
        "$s7SwiftUI15ModifiedContentVMa" => ma_modified_content as *const () as usize,
        "$s7SwiftUI6ZStackVMa" => ma_zstack as *const () as usize,
        "$s7SwiftUI6VStackVMa" => ma_vstack as *const () as usize,
        "$s7SwiftUI6HStackVMa" => ma_hstack as *const () as usize,
        "$s7SwiftUI10LazyVStackVMa" => ma_lazy_vstack as *const () as usize,
        "$s7SwiftUI10ScrollViewVMa" => ma_scroll_view as *const () as usize,
        "$s7SwiftUI4ListVMa" => ma_list as *const () as usize,
        "$s7SwiftUI7ForEachVMa" => ma_for_each as *const () as usize,
        "$s7SwiftUI9TupleViewVMa" => ma_tuple_view as *const () as usize,
        "$s7SwiftUI19_ConditionalContentVMa" => ma_conditional as *const () as usize,
        "$s7SwiftUI7AnyViewVMa" => ma_any_view as *const () as usize,
        "$s7SwiftUI9EmptyViewVMa" => ma_empty_view as *const () as usize,
        "$s7SwiftUI4TextVMa" => ma_text as *const () as usize,
        "$s7SwiftUI5ImageVMa" => ma_image as *const () as usize,
        "$s7SwiftUI6ButtonVMa" => ma_button as *const () as usize,
        "$s7SwiftUI5ColorVMa" => ma_color as *const () as usize,
        "$s7SwiftUI4FontVMa" => ma_font as *const () as usize,
        "$s7SwiftUI9AlignmentVMa" => ma_alignment as *const () as usize,
        "$s7SwiftUI10EdgeInsetsVMa" => ma_edge_insets as *const () as usize,
        "$s7SwiftUI18LocalizedStringKeyVMa" => ma_localized_key as *const () as usize,
        "$s7SwiftUI12_FrameLayoutVMa" => ma_frame_layout as *const () as usize,
        "$s7SwiftUI16_FlexFrameLayoutVMa" => ma_flex_frame_layout as *const () as usize,
        "$s7SwiftUI14_PaddingLayoutVMa" => ma_padding_layout as *const () as usize,
        "$s7SwiftUI11DragGestureVMa" => ma_drag_gesture as *const () as usize,
        "$s7SwiftUI20LocalCoordinateSpaceVMa" => ma_local_coord_space as *const () as usize,
        "$s7SwiftUI21GlobalCoordinateSpaceVMa" => ma_global_coord_space as *const () as usize,
        // Direct static metadata pointers (`...N`)
        "$s7SwiftUI4TextVN" => MD_TEXT.metadata_ptr() as usize,
        "$s7SwiftUI5ImageVN" => MD_IMAGE.metadata_ptr() as usize,
        "$s7SwiftUI5ColorVN" => MD_COLOR.metadata_ptr() as usize,
        "$s7SwiftUI4FontVN" => MD_FONT.metadata_ptr() as usize,
        "$s7SwiftUI9AlignmentVN" => MD_ALIGNMENT.metadata_ptr() as usize,
        "$s7SwiftUI10EdgeInsetsVN" => MD_EDGE_INSETS.metadata_ptr() as usize,
        "$s7SwiftUI18LocalizedStringKeyVN" => MD_LOCALIZED_KEY.metadata_ptr() as usize,
        "$s7SwiftUI9EmptyViewVN" => MD_EMPTY_VIEW.metadata_ptr() as usize,
        "$s7SwiftUI7AnyViewVN" => MD_ANY_VIEW.metadata_ptr() as usize,
        "$s7SwiftUI12_FrameLayoutVN" => MD_FRAME_LAYOUT.metadata_ptr() as usize,
        "$s7SwiftUI16_FlexFrameLayoutVN" => MD_FLEX_FRAME_LAYOUT.metadata_ptr() as usize,
        "$s7SwiftUI14_PaddingLayoutVN" => MD_PADDING_LAYOUT.metadata_ptr() as usize,
        "$s7SwiftUI20LocalCoordinateSpaceVN" => MD_LOCAL_COORD_SPACE.metadata_ptr() as usize,
        "$s7SwiftUI21GlobalCoordinateSpaceVN" => MD_GLOBAL_COORD_SPACE.metadata_ptr() as usize,
        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modified_content_metadata_has_nonzero_modifier_offset() {
        let md = ma_modified_content(0).value as *const u8;
        assert!(!md.is_null());
        let off_d = unsafe { ptr::read_unaligned(md.add(0x2c) as *const u32) };
        assert_eq!(off_d, 0x20);
        let off_a = unsafe { ptr::read_unaligned(md.add(0x20) as *const u32) };
        assert_eq!(off_a, 0x00);
    }

    #[test]
    fn resolves_core_swiftui_container_metadata() {
        for sym in [
            "$s7SwiftUI15ModifiedContentVMa",
            "$s7SwiftUI6ZStackVMa",
            "$s7SwiftUI6VStackVMa",
            "$s7SwiftUI6HStackVMa",
            "$s7SwiftUI9TupleViewVMa",
            "$s7SwiftUI16_FlexFrameLayoutVMa",
        ] {
            assert!(resolve_metadata_symbol(sym).is_some(), "missing {sym}");
        }
    }
}
