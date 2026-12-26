//! Real SwiftUI view-node constructors (`Text`, `VStack`, `HStack`, `ScrollView`,
//! `Button`, `Divider`, `Image`, `Label`, `TextField`, `EmptyView`) backed by
//! a thread-local scene-graph builder stack so guest view closures build real
//! renderable [`ViewNode`] trees instead of returning zero.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

use unloved_swift::overlays::{swift_string_to_rust, SwiftString};

use crate::{EdgeInsets, SwiftColor, ViewNode};

static NEXT_BUTTON_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static BUILDER_STACK: RefCell<Vec<Vec<ViewNode>>> = const { RefCell::new(Vec::new()) };
}

/// Begins capturing child [`ViewNode`]s pushed during a container closure.
pub fn begin_container() {
    BUILDER_STACK.with(|s| s.borrow_mut().push(Vec::new()));
}

/// Ends the active container scope and returns its collected children.
#[must_use]
pub fn end_container() -> Vec<ViewNode> {
    BUILDER_STACK.with(|s| s.borrow_mut().pop().unwrap_or_default())
}

/// Appends a [`ViewNode`] to the active container scope, if any.
pub fn push_node(node: ViewNode) {
    BUILDER_STACK.with(|s| {
        if let Some(top) = s.borrow_mut().last_mut() {
            top.push(node);
        }
    });
}

/// Runs a Swift closure that populates the active container scope and returns
/// the collected child nodes.
pub fn capture_children<F: FnOnce()>(f: F) -> Vec<ViewNode> {
    begin_container();
    f();
    end_container()
}

/// Opaque handle representing a constructed SwiftUI view value.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SwiftUiViewHandle {
    pub tag: u64,
    pub node_ptr: usize,
}

fn leak_node(node: ViewNode) -> SwiftUiViewHandle {
    let pushed = node.clone();
    push_node(pushed);
    let ptr = Box::into_raw(Box::new(node)) as usize;
    SwiftUiViewHandle {
        tag: 0x554E_4C56_5649_4557, // "UNLVVIEW"
        node_ptr: ptr,
    }
}

/// Extracts a cloned [`ViewNode`] from a `SwiftUiViewHandle`, if valid.
#[must_use]
pub fn read_view_node(ptr: *const c_void) -> Option<ViewNode> {
    if ptr.is_null() {
        return None;
    }
    let addr = ptr as usize;
    if !(0x10000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return None;
    }
    let handle = unsafe { *ptr.cast::<SwiftUiViewHandle>() };
    if handle.tag != 0x554E_4C56_5649_4557 || handle.node_ptr == 0 {
        return None;
    }
    Some(unsafe { (*(handle.node_ptr as *const ViewNode)).clone() })
}

extern "C" fn text_init_string(a: u64, b: u64) -> SwiftUiViewHandle {
    let value = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    if !value.is_empty() {
        tracing::debug!("SwiftUI Text(\"{value}\")");
    }
    leak_node(ViewNode::Text {
        value,
        color: SwiftColor::PRIMARY,
        font_size: 13.0,
    })
}

extern "C" fn text_field_init(a: u64, b: u64) -> SwiftUiViewHandle {
    let placeholder = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    leak_node(ViewNode::TextField {
        placeholder,
        value: String::new(),
        focused: false,
    })
}

extern "C" fn any_view_passthrough(view_ptr: *const c_void) -> SwiftUiViewHandle {
    if let Some(node) = read_view_node(view_ptr) {
        return leak_node(node);
    }
    leak_node(ViewNode::Empty)
}

extern "C" fn tuple_view_passthrough(val_ptr: *const c_void) -> SwiftUiViewHandle {
    if let Some(node) = read_view_node(val_ptr) {
        return leak_node(node);
    }
    SwiftUiViewHandle {
        tag: 0,
        node_ptr: 0,
    }
}

extern "C" fn list_container_init(
    _selection: *const c_void,
    content_fn: Option<extern "C" fn(*mut c_void)>,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = capture_children(|| {
        if let Some(f) = content_fn {
            f(content_ctx);
        }
    });
    leak_node(ViewNode::VStack {
        spacing: 2.0,
        children,
    })
}

extern "C" fn lazy_vstack_init(
    align: usize,
    spacing: f64,
    _pinned: usize,
    content_fn: Option<extern "C" fn(*mut c_void)>,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    stack_container_init(align, spacing, content_fn, content_ctx, true)
}

extern "C" fn modifier_noop() -> usize {
    0
}

extern "C" fn edge_bottom_getter() -> u8 {
    0x04
}

extern "C" fn text_modifier_passthrough(self_val: SwiftUiViewHandle) -> SwiftUiViewHandle {
    self_val
}

extern "C" fn divider_init() -> SwiftUiViewHandle {
    leak_node(ViewNode::Divider)
}

extern "C" fn spacer_init(min_len: f64) -> SwiftUiViewHandle {
    leak_node(ViewNode::Spacer {
        min_length: min_len.max(0.0),
    })
}

extern "C" fn image_system_name(a: u64, b: u64) -> SwiftUiViewHandle {
    let name = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    leak_node(ViewNode::Text {
        value: format!("[{name}]"),
        color: SwiftColor::SECONDARY,
        font_size: 12.0,
    })
}

extern "C" fn button_init_text(a: u64, b: u64) -> SwiftUiViewHandle {
    let label = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    leak_node(ViewNode::Button {
        id: NEXT_BUTTON_ID.fetch_add(1, Ordering::Relaxed),
        label,
    })
}

extern "C" fn label_init_text_image(a: u64, b: u64) -> SwiftUiViewHandle {
    let label = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    leak_node(ViewNode::HStack {
        spacing: 6.0,
        children: vec![ViewNode::Text {
            value: label,
            color: SwiftColor::PRIMARY,
            font_size: 13.0,
        }],
    })
}

extern "C" fn stack_container_init(
    _align: usize,
    spacing: f64,
    content_fn: Option<extern "C" fn(*mut c_void)>,
    content_ctx: *mut c_void,
    vertical: bool,
) -> SwiftUiViewHandle {
    let children = capture_children(|| {
        if let Some(f) = content_fn {
            f(content_ctx);
        }
    });
    let sp = if spacing.is_finite() && spacing >= 0.0 {
        spacing
    } else {
        4.0
    };
    let node = if vertical {
        ViewNode::VStack {
            spacing: sp,
            children,
        }
    } else {
        ViewNode::HStack {
            spacing: sp,
            children,
        }
    };
    leak_node(node)
}

extern "C" fn vstack_init(
    align: usize,
    spacing: f64,
    content_fn: Option<extern "C" fn(*mut c_void)>,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    stack_container_init(align, spacing, content_fn, content_ctx, true)
}

extern "C" fn hstack_init(
    align: usize,
    spacing: f64,
    content_fn: Option<extern "C" fn(*mut c_void)>,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    stack_container_init(align, spacing, content_fn, content_ctx, false)
}

extern "C" fn scroll_view_init(
    _axes: u8,
    _shows_indicators: bool,
    content_fn: Option<extern "C" fn(*mut c_void)>,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = capture_children(|| {
        if let Some(f) = content_fn {
            f(content_ctx);
        }
    });
    leak_node(ViewNode::Padding {
        insets: EdgeInsets {
            top: 0.0,
            leading: 0.0,
            bottom: 0.0,
            trailing: 0.0,
        },
        child: Box::new(ViewNode::VStack {
            spacing: 4.0,
            children,
        }),
    })
}

/// Resolves core SwiftUI view constructor symbols to real [`ViewNode`] builders.
#[must_use]
pub fn resolve_view_builder_symbol(normalized: &str) -> Option<usize> {
    let addr = match normalized {
        "$s7SwiftUI4TextVyACxcSyRzlufC"
        | "$s7SwiftUI4TextV_9tableName6bundle7commentAcA18LocalizedStringKeyV_SSSgSo8NSBundleCSgs06StaticI0VSgtcfC" => {
            text_init_string as *const () as usize
        }
        "$s7SwiftUI7DividerVACycfC" => divider_init as *const () as usize,
        "$s7SwiftUI6SpacerV9minLengthAC12CoreGraphics7CGFloatVSg_tcfC" => {
            spacer_init as *const () as usize
        }
        "$s7SwiftUI5ImageV10systemNameACSS_tcfC" => image_system_name as *const () as usize,
        "$s7SwiftUI6ButtonVA2A4TextVRszrlE_4role6actionACyAEGAA18LocalizedStringKeyV_AA0C4RoleVSgyyctcfC"
        | "$s7SwiftUI6ButtonVA2A4TextVRszrlE_4role6actionACyAEGqd___AA0C4RoleVSgyyctcSyRd__lufC"
        | "$s7SwiftUI6ButtonVA2A4TextVRszrlE_6actionACyAEGqd___yyctcSyRd__lufC" => {
            button_init_text as *const () as usize
        }
        "$s7SwiftUI5LabelVA2A4TextVRszAA5ImageVRs_rlE_06systemE0ACyAeGGAA18LocalizedStringKeyV_SStcfC"
        | "$s7SwiftUI5LabelVA2A4TextVRszAA5ImageVRs_rlE_06systemE0ACyAeGGqd___SStcSyRd__lufC" => {
            label_init_text_image as *const () as usize
        }
        "$s7SwiftUI6VStackV9alignment7spacing7contentACyxGAA19HorizontalAlignmentV_12CoreGraphics7CGFloatVSgxyXEtcfC" => {
            vstack_init as *const () as usize
        }
        "$s7SwiftUI6HStackV9alignment7spacing7contentACyxGAA17VerticalAlignmentV_12CoreGraphics7CGFloatVSgxyXEtcfC" => {
            hstack_init as *const () as usize
        }
        "$s7SwiftUI10ScrollViewV_15showsIndicators7contentACyxGAA4AxisO3SetV_SbxyXEtcfC" => {
            scroll_view_init as *const () as usize
        }
        "$s7SwiftUI10LazyVStackV9alignment7spacing11pinnedViews7contentACyxGAA19HorizontalAlignmentV_12CoreGraphics7CGFloatVSgAA016PinnedScrollableH0VxyXEtcfC" => {
            lazy_vstack_init as *const () as usize
        }
        "$s7SwiftUI4ListV9selection7contentACyxq_GAA7BindingVyxG_q_yXEtcfC" => {
            list_container_init as *const () as usize
        }
        "$s7SwiftUI9TextFieldVA2A0C0VRszrlE_4text16onEditingChanged0F6CommitACyAEGAA18LocalizedStringKeyV_AA7BindingVySSGySbcyyctcfC" => {
            text_field_init as *const () as usize
        }
        "$s7SwiftUI7AnyViewVyACxcAA0D0RzlufC" => any_view_passthrough as *const () as usize,
        "$s7SwiftUI9TupleViewVyACyxGxcfC" => tuple_view_passthrough as *const () as usize,
        "$s7SwiftUI4TextV4fontyAcA4FontVSgF"
        | "$s7SwiftUI4TextV15foregroundStyleyACxAA05ShapeE0RzlF" => {
            text_modifier_passthrough as *const () as usize
        }
        "$s7SwiftUI4EdgeO3SetV6bottomAEvgZ" => edge_bottom_getter as *const () as usize,
        "$s7SwiftUI16_FlexFrameLayoutV8minWidth05idealG003maxG00F6Height0hJ00iJ09alignmentAC12CoreGraphics7CGFloatVSg_A5nA9AlignmentVtcfC"
        | "$s7SwiftUI11DragGestureV15minimumDistance15coordinateSpaceAC12CoreGraphics7CGFloatV_xtcAA010CoordinateH8ProtocolRzlufC"
        | "$s7SwiftUI7GesturePAAE7onEndedyAA01_eC0VyxGy5ValueQzcF"
        | "$s7SwiftUI9AnimationV9easeInOut8durationACSd_tFZ"
        | "$s7SwiftUI4ViewPAAE15ignoresSafeArea_5edgesQrAA0eF7RegionsV_AA4EdgeO3SetVtF"
        | "$s7SwiftUI4ViewPAAE7gesture_9includingQrqd___AA11GestureMaskVtAA0F0Rd__lF"
        | "$s7SwiftUI4ViewPAAE11environmentyQrqd__SgRld__C11Observation10ObservableRd__lF"
        | "$s7SwiftUI4ViewPAAE8onChange2of7initial_Qrqd___Sbyqd___qd__tctSQRd__lF"
        | "$s7SwiftUI4ViewPAAE19accessibilityHiddenyAA15ModifiedContentVyxAA31AccessibilityAttachmentModifierVGSbF" => {
            modifier_noop as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_stack_collects_nested_views() {
        let children = capture_children(|| {
            let inner = capture_children(|| {
                let _ = divider_init();
                let _ = spacer_init(8.0);
            });
            push_node(ViewNode::VStack {
                spacing: 4.0,
                children: inner,
            });
        });
        assert_eq!(children.len(), 1);
        match &children[0] {
            ViewNode::VStack { children: sub, .. } => assert_eq!(sub.len(), 2),
            other => panic!("expected VStack, got {other:?}"),
        }
    }
}
