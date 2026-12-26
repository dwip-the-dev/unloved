//! Real SwiftUI view-node constructors (`Text`, `VStack`, `HStack`, `ScrollView`,
//! `Button`, `Divider`, `Image`, `Label`, `TextField`, `Toggle`, `Picker`,
//! `ForEach`, `EmptyView`) and style modifiers backed by a thread-local
//! scene-graph builder stack and `swiftcc` closure invocation.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

use unloved_swift::overlays::{swift_string_to_rust, SwiftString};

use crate::styles::decode_localized_key;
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

/// Runs a closure that populates the active container scope and returns the
/// collected child nodes.
pub fn capture_children<F: FnOnce()>(f: F) -> Vec<ViewNode> {
    begin_container();
    f();
    end_container()
}

/// Invokes a zero-arg Swift `@ViewBuilder` closure under `swiftcc`, passing
/// `ctx_ptr` in `r13` and an indirect `sret` buffer in `rax`.
#[unsafe(naked)]
unsafe extern "C" fn call_swift_closure_sret(
    _fn_ptr: usize,
    _ctx_ptr: *mut c_void,
    _sret_buf: *mut u8,
) {
    // SysV args: rdi = fn_ptr, rsi = ctx_ptr, rdx = sret_buf
    std::arch::naked_asm!(
        "push r13",
        "mov r10, rdi",
        "mov r13, rsi",
        "mov rax, rdx",
        "call r10",
        "pop r13",
        "ret",
    );
}

fn invoke_builder_closure(content_fn: usize, content_ctx: *mut c_void) -> Vec<ViewNode> {
    if content_fn < 0x10000 {
        return Vec::new();
    }
    let mut sret = vec![0u8; 2048];
    capture_children(|| unsafe {
        call_swift_closure_sret(content_fn, content_ctx, sret.as_mut_ptr());
    })
}

/// Opaque handle representing a constructed SwiftUI view value.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SwiftUiViewHandle {
    pub tag: u64,
    pub node_ptr: usize,
}

const VIEW_HANDLE_TAG: u64 = 0x554E_4C56_5649_4557; // "UNLVVIEW"

fn leak_node(node: ViewNode) -> SwiftUiViewHandle {
    let pushed = node.clone();
    push_node(pushed);
    let ptr = Box::into_raw(Box::new(node)) as usize;
    SwiftUiViewHandle {
        tag: VIEW_HANDLE_TAG,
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
    if handle.tag != VIEW_HANDLE_TAG || handle.node_ptr == 0 {
        return None;
    }
    Some(unsafe { (*(handle.node_ptr as *const ViewNode)).clone() })
}

extern "C" fn text_init_string(a: u64, b: u64) -> SwiftUiViewHandle {
    let value = decode_localized_key(a, b);
    if !value.is_empty() {
        tracing::debug!("SwiftUI Text(\"{value}\")");
    }
    leak_node(ViewNode::Text {
        value,
        color: SwiftColor::PRIMARY,
        font_size: 13.0,
    })
}

extern "C" fn text_init_localized_key(a: u64, b: u64) -> SwiftUiViewHandle {
    let value = decode_localized_key(a, b);
    leak_node(ViewNode::Text {
        value,
        color: SwiftColor::PRIMARY,
        font_size: 13.0,
    })
}

extern "C" fn text_field_init(a: u64, b: u64) -> SwiftUiViewHandle {
    let placeholder = decode_localized_key(a, b);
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
    content_fn: usize,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = invoke_builder_closure(content_fn, content_ctx);
    leak_node(ViewNode::VStack {
        spacing: 2.0,
        children,
    })
}

extern "C" fn lazy_vstack_init(
    _align: usize,
    spacing: f64,
    _pinned: usize,
    content_fn: usize,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = invoke_builder_closure(content_fn, content_ctx);
    let sp = if spacing.is_finite() && spacing >= 0.0 {
        spacing
    } else {
        4.0
    };
    leak_node(ViewNode::VStack {
        spacing: sp,
        children,
    })
}

extern "C" fn vstack_init(
    _align: usize,
    spacing: f64,
    content_fn: usize,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = invoke_builder_closure(content_fn, content_ctx);
    let sp = if spacing.is_finite() && spacing >= 0.0 {
        spacing
    } else {
        4.0
    };
    leak_node(ViewNode::VStack {
        spacing: sp,
        children,
    })
}

extern "C" fn hstack_init(
    _align: usize,
    spacing: f64,
    content_fn: usize,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = invoke_builder_closure(content_fn, content_ctx);
    let sp = if spacing.is_finite() && spacing >= 0.0 {
        spacing
    } else {
        4.0
    };
    leak_node(ViewNode::HStack {
        spacing: sp,
        children,
    })
}

extern "C" fn scroll_view_init(
    _axes: u8,
    _shows_indicators: bool,
    content_fn: usize,
    content_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = invoke_builder_closure(content_fn, content_ctx);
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

extern "C" fn control_group_init(content_fn: usize, content_ctx: *mut c_void) -> SwiftUiViewHandle {
    let children = invoke_builder_closure(content_fn, content_ctx);
    leak_node(ViewNode::HStack {
        spacing: 4.0,
        children,
    })
}

extern "C" fn modifier_noop() -> usize {
    0
}

extern "C" fn text_modifier_passthrough(self_val: SwiftUiViewHandle) -> SwiftUiViewHandle {
    self_val
}

extern "C" fn text_font_modifier(
    packed_font: u64,
    self_val: SwiftUiViewHandle,
) -> SwiftUiViewHandle {
    if self_val.tag == VIEW_HANDLE_TAG && self_val.node_ptr != 0 {
        let size = (packed_font & 0xFFFF) as f64;
        if size >= 6.0 {
            let mut node = unsafe { (*(self_val.node_ptr as *const ViewNode)).clone() };
            if let ViewNode::Text { font_size, .. } = &mut node {
                *font_size = size;
            }
            return leak_node(node);
        }
    }
    self_val
}

extern "C" fn view_padding_modifier(
    edges: u8,
    length: f64,
    _has_len: bool,
    self_ptr: *const c_void,
) -> SwiftUiViewHandle {
    let pad = if length.is_finite() && length >= 0.0 {
        length
    } else {
        8.0
    };
    let insets = EdgeInsets {
        top: if (edges & 0x01) != 0 { pad } else { 0.0 },
        leading: if (edges & 0x02) != 0 { pad } else { 0.0 },
        bottom: if (edges & 0x04) != 0 { pad } else { 0.0 },
        trailing: if (edges & 0x08) != 0 { pad } else { 0.0 },
    };
    let child = read_view_node(self_ptr).unwrap_or(ViewNode::Empty);
    leak_node(ViewNode::Padding {
        insets,
        child: Box::new(child),
    })
}

extern "C" fn divider_init() -> SwiftUiViewHandle {
    leak_node(ViewNode::Divider)
}

extern "C" fn spacer_init(min_len: f64) -> SwiftUiViewHandle {
    leak_node(ViewNode::Spacer {
        min_length: if min_len.is_finite() {
            min_len.max(0.0)
        } else {
            0.0
        },
    })
}

extern "C" fn image_system_name(a: u64, b: u64) -> SwiftUiViewHandle {
    let name = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    leak_node(ViewNode::Badge { label: name })
}

extern "C" fn button_init_text(a: u64, b: u64) -> SwiftUiViewHandle {
    let label = decode_localized_key(a, b);
    leak_node(ViewNode::Button {
        id: NEXT_BUTTON_ID.fetch_add(1, Ordering::Relaxed),
        label,
    })
}

extern "C" fn button_init_action_label(
    _action_fn: usize,
    _action_ctx: *mut c_void,
    label_fn: usize,
    label_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = invoke_builder_closure(label_fn, label_ctx);
    let label = children
        .iter()
        .find_map(|n| match n {
            ViewNode::Text { value, .. } => Some(value.clone()),
            ViewNode::Badge { label } => Some(label.clone()),
            _ => None,
        })
        .unwrap_or_default();
    leak_node(ViewNode::Button {
        id: NEXT_BUTTON_ID.fetch_add(1, Ordering::Relaxed),
        label,
    })
}

extern "C" fn label_init_text_image(a: u64, b: u64) -> SwiftUiViewHandle {
    let label = decode_localized_key(a, b);
    leak_node(ViewNode::HStack {
        spacing: 6.0,
        children: vec![ViewNode::Text {
            value: label,
            color: SwiftColor::PRIMARY,
            font_size: 13.0,
        }],
    })
}

extern "C" fn toggle_init_label(
    _binding: *const c_void,
    label_fn: usize,
    label_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = invoke_builder_closure(label_fn, label_ctx);
    leak_node(ViewNode::HStack {
        spacing: 8.0,
        children,
    })
}

extern "C" fn labeled_content_init(
    content_fn: usize,
    content_ctx: *mut c_void,
    label_fn: usize,
    label_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let mut children = invoke_builder_closure(label_fn, label_ctx);
    children.push(ViewNode::Spacer { min_length: 8.0 });
    children.extend(invoke_builder_closure(content_fn, content_ctx));
    leak_node(ViewNode::HStack {
        spacing: 8.0,
        children,
    })
}

extern "C" fn link_init(
    _url: *const c_void,
    label_fn: usize,
    label_ctx: *mut c_void,
) -> SwiftUiViewHandle {
    let children = invoke_builder_closure(label_fn, label_ctx);
    leak_node(ViewNode::HStack {
        spacing: 4.0,
        children,
    })
}

extern "C" fn progress_view_init() -> SwiftUiViewHandle {
    leak_node(ViewNode::Text {
        value: "…".to_string(),
        color: SwiftColor::SECONDARY,
        font_size: 13.0,
    })
}

/// Runs a Swift `withAnimation`/`withTransaction` body closure immediately.
#[unsafe(naked)]
extern "C" fn call_body_thunk(_arg0: usize, _body_fn: usize, _body_ctx: usize) {
    // SysV args: rdi=animation/tx, rsi=body_fn, rdx=body_ctx
    std::arch::naked_asm!(
        "push r13",
        "mov r10, rsi",
        "mov r13, rdx",
        "call r10",
        "pop r13",
        "ret",
    );
}

/// Resolves core SwiftUI view constructor and modifier symbols to real [`ViewNode`] builders.
#[must_use]
pub fn resolve_view_builder_symbol(normalized: &str) -> Option<usize> {
    let addr = match normalized {
        "$s7SwiftUI4TextVyACxcSyRzlufC"
        | "$s7SwiftUI4TextVyAC10Foundation16AttributedStringVcfC" => {
            text_init_string as *const () as usize
        }
        "$s7SwiftUI4TextV_9tableName6bundle7commentAcA18LocalizedStringKeyV_SSSgSo8NSBundleCSgs06StaticI0VSgtcfC" => {
            text_init_localized_key as *const () as usize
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
        "$s7SwiftUI6ButtonV6action5labelACyxGyyc_xyXEtcfC" => {
            button_init_action_label as *const () as usize
        }
        "$s7SwiftUI6ToggleV4isOn5labelACyxGAA7BindingVySbG_xyXEtcfC" => {
            toggle_init_label as *const () as usize
        }
        "$s7SwiftUI14LabeledContentVA2A4ViewRzAaDR_rlE7content5labelACyxq_Gq_yXE_xyXEtcfC" => {
            labeled_content_init as *const () as usize
        }
        "$s7SwiftUI4LinkV11destination5labelACyxG10Foundation3URLV_xyXEtcfC" => {
            link_init as *const () as usize
        }
        "$s7SwiftUI12ProgressViewVA2A05EmptyD0VRs_rlEACyA2EGycAERszrlufC" => {
            progress_view_init as *const () as usize
        }
        "$s7SwiftUI13withAnimationyxAA0D0VSg_xyKXEtKlF"
        | "$s7SwiftUI15withTransactionyxAA0D0V_xyKXEtKlF" => {
            call_body_thunk as *const () as usize
        }
        "$s7SwiftUI5LabelVA2A4TextVRszAA5ImageVRs_rlE_06systemE0ACyAeGGAA18LocalizedStringKeyV_SStcfC"
        | "$s7SwiftUI5LabelVA2A4TextVRszAA5ImageVRs_rlE_06systemE0ACyAeGGqd___SStcSyRd__lufC" => {
            label_init_text_image as *const () as usize
        }
        "$s7SwiftUI12ControlGroupV7contentACyxGxyXE_tcfC" => {
            control_group_init as *const () as usize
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
        "$s7SwiftUI4TextV4fontyAcA4FontVSgF" => text_font_modifier as *const () as usize,
        "$s7SwiftUI4TextV15foregroundStyleyACxAA05ShapeE0RzlF" => {
            text_modifier_passthrough as *const () as usize
        }
        "$s7SwiftUI4ViewPAAE7paddingyQrAA4EdgeO3SetV_12CoreGraphics7CGFloatVSgtF" => {
            view_padding_modifier as *const () as usize
        }
        "$s7SwiftUI16_FlexFrameLayoutV8minWidth05idealG003maxG00F6Height0hJ00iJ09alignmentAC12CoreGraphics7CGFloatVSg_A5nA9AlignmentVtcfC"
        | "$s7SwiftUI12_FrameLayoutV5width6height9alignmentAC12CoreGraphics7CGFloatVSg_AjA9AlignmentVtcfC"
        | "$s7SwiftUI11DragGestureV15minimumDistance15coordinateSpaceAC12CoreGraphics7CGFloatV_xtcAA010CoordinateH8ProtocolRzlufC"
        | "$s7SwiftUI7GesturePAAE7onEndedyAA01_eC0VyxGy5ValueQzcF"
        | "$s7SwiftUI7GesturePAASQ5ValueRpzrlE9onChangedyAA01_fC0VyxGyAEcF"
        | "$s7SwiftUI9AnimationV9easeInOut8durationACSd_tFZ"
        | "$s7SwiftUI4ViewPAAE15ignoresSafeArea_5edgesQrAA0eF7RegionsV_AA4EdgeO3SetVtF"
        | "$s7SwiftUI4ViewPAAE7gesture_9includingQrqd___AA11GestureMaskVtAA0F0Rd__lF"
        | "$s7SwiftUI4ViewPAAE11environmentyQrqd__SgRld__C11Observation10ObservableRd__lF"
        | "$s7SwiftUI4ViewPAAE11environmentyQrs15WritableKeyPathCyAA17EnvironmentValuesVqd__G_qd__tlF"
        | "$s7SwiftUI4ViewPAAE8onChange2of7initial_Qrqd___Sbyqd___qd__tctSQRd__lF"
        | "$s7SwiftUI4ViewPAAE8onChange2of7initial_Qrqd___SbyyctSQRd__lF"
        | "$s7SwiftUI4ViewPAAE8onChange2of7performQrqd___yqd__ctSQRd__lF"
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

    #[test]
    fn padding_modifier_wraps_child_node() {
        let child = divider_init();
        let wrapped = view_padding_modifier(0x0F, 12.0, true, (&raw const child).cast());
        let node = read_view_node((&raw const wrapped).cast()).expect("wrapped node");
        match node {
            ViewNode::Padding { insets, child } => {
                assert_eq!(insets.top, 12.0);
                assert_eq!(insets.trailing, 12.0);
                assert!(matches!(*child, ViewNode::Divider));
            }
            other => panic!("expected Padding, got {other:?}"),
        }
    }
}
