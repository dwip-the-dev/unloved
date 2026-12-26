//! Real SwiftUI dynamic property & environment storage (`State<T>`,
//! `Binding<T>`, `FocusState<T>`, `EnvironmentValues`).
//!
//! Backs `@State`, `@Binding`, `@FocusState`, and `@Environment` reads/writes
//! with real heap boxes and notifies registered redraw callbacks whenever
//! state mutates so `NSHostingView` re-evaluates its view tree reactively.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use unloved_swift::abi::{
    swift_alloc_object, FullTypeMetadata, MetadataResponse, METADATA_KIND_STRUCT, SAFE_MD_TAIL,
    VWT_BI64, VWT_PAIR64,
};

type RedrawListener = Box<dyn Fn() + Send + Sync>;

static NEXT_STATE_ID: AtomicU64 = AtomicU64::new(1);

fn redraw_listeners() -> &'static Mutex<Vec<RedrawListener>> {
    static LIST: OnceLock<Mutex<Vec<RedrawListener>>> = OnceLock::new();
    LIST.get_or_init(|| Mutex::new(Vec::new()))
}

/// Registers a callback invoked whenever any SwiftUI `@State` / `@Binding`
/// / `@FocusState` / `EnvironmentValues` value changes.
pub fn register_redraw_listener(cb: RedrawListener) {
    if let Ok(mut list) = redraw_listeners().lock() {
        list.push(cb);
    }
}

/// Notifies all registered `NSHostingView` listeners that state changed.
pub fn notify_state_changed() {
    if let Ok(list) = redraw_listeners().lock() {
        for cb in list.iter() {
            cb();
        }
    }
}

/// Opaque storage box backing a `@State<T>` or `@FocusState<T>` property.
#[derive(Debug, Default)]
pub struct StateSlot {
    pub id: u64,
    pub bytes: Vec<u8>,
}

fn state_store() -> &'static Mutex<HashMap<u64, StateSlot>> {
    static STORE: OnceLock<Mutex<HashMap<u64, StateSlot>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Allocates a new reactive state slot initialized from `initial` bytes.
#[must_use]
pub fn alloc_state_slot(initial: &[u8]) -> u64 {
    let id = NEXT_STATE_ID.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut st) = state_store().lock() {
        st.insert(
            id,
            StateSlot {
                id,
                bytes: initial.to_vec(),
            },
        );
    }
    id
}

/// Reads the current bytes of a state slot.
#[must_use]
pub fn read_state_slot(id: u64) -> Option<Vec<u8>> {
    state_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&id).map(|s| s.bytes.clone()))
}

/// Updates a state slot and notifies listeners when bytes actually change.
pub fn write_state_slot(id: u64, bytes: &[u8]) {
    let changed = if let Ok(mut st) = state_store().lock() {
        let entry = st.entry(id).or_insert_with(|| StateSlot {
            id,
            bytes: Vec::new(),
        });
        if entry.bytes != bytes {
            entry.bytes.clear();
            entry.bytes.extend_from_slice(bytes);
            true
        } else {
            false
        }
    } else {
        false
    };
    if changed {
        notify_state_changed();
    }
}

/// Real `SwiftUI.EnvironmentValues` dictionary stored per process/host.
#[derive(Debug, Clone)]
pub struct EnvironmentValues {
    pub image_scale: u8,
    pub scene_phase: u8,
    pub control_size: u8,
    pub truncation_mode: u8,
    pub layout_direction: u8,
    pub font_size: f64,
    pub is_enabled: bool,
    pub line_limit: Option<isize>,
    pub custom: HashMap<usize, Vec<u8>>,
}

impl Default for EnvironmentValues {
    fn default() -> Self {
        Self {
            image_scale: 1,      // .medium
            scene_phase: 0,      // .active
            control_size: 2,     // .regular
            truncation_mode: 2,  // .tail
            layout_direction: 0, // .leftToRight
            font_size: 13.0,
            is_enabled: true,
            line_limit: None,
            custom: HashMap::new(),
        }
    }
}

fn env_store() -> &'static Mutex<EnvironmentValues> {
    static ENV: OnceLock<Mutex<EnvironmentValues>> = OnceLock::new();
    ENV.get_or_init(|| Mutex::new(EnvironmentValues::default()))
}

pub fn with_env<R, F: FnOnce(&EnvironmentValues) -> R>(f: F) -> R {
    let guard = env_store().lock().unwrap_or_else(|e| e.into_inner());
    f(&guard)
}

pub fn with_env_mut<R, F: FnOnce(&mut EnvironmentValues) -> R>(f: F) -> R {
    let mut guard = env_store().lock().unwrap_or_else(|e| e.into_inner());
    let res = f(&mut guard);
    drop(guard);
    notify_state_changed();
    res
}

static MD_ENV_VALUES: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_BI64,
    kind: METADATA_KIND_STRUCT,
    descriptor: std::ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_STATE_BOX: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_PAIR64,
    kind: METADATA_KIND_STRUCT,
    descriptor: std::ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

fn value_size(type_md: *const c_void) -> usize {
    let addr = type_md as usize;
    if !(0x10000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return 8;
    }
    let vwt = unsafe {
        *type_md
            .cast::<*const unloved_swift::abi::ValueWitnessTable>()
            .offset(-1)
    };
    let vwt_addr = vwt as usize;
    if !(0x10000..0x0000_8000_0000_0000).contains(&vwt_addr) || (vwt_addr & 7) != 0 {
        return 8;
    }
    unsafe { (*vwt).size.clamp(1, 256) }
}

extern "C" fn env_ma(_req: usize) -> MetadataResponse {
    MetadataResponse {
        value: MD_ENV_VALUES.metadata_ptr(),
        state: 0,
    }
}

extern "C" fn env_init() -> *mut c_void {
    swift_alloc_object(MD_ENV_VALUES.metadata_ptr(), 32, 7)
}

extern "C" fn env_get_scene_phase() -> u8 {
    with_env(|e| e.scene_phase)
}
extern "C" fn env_set_scene_phase(v: u8) {
    with_env_mut(|e| e.scene_phase = v);
}
extern "C" fn env_get_image_scale() -> u8 {
    with_env(|e| e.image_scale)
}
extern "C" fn env_set_image_scale(v: u8) {
    with_env_mut(|e| e.image_scale = v);
}
extern "C" fn env_get_control_size() -> u8 {
    with_env(|e| e.control_size)
}
extern "C" fn env_set_control_size(v: u8) {
    with_env_mut(|e| e.control_size = v);
}
extern "C" fn env_get_trunc_mode() -> u8 {
    with_env(|e| e.truncation_mode)
}
extern "C" fn env_set_trunc_mode(v: u8) {
    with_env_mut(|e| e.truncation_mode = v);
}
extern "C" fn env_get_layout_dir() -> u8 {
    with_env(|e| e.layout_direction)
}
extern "C" fn env_set_layout_dir(v: u8) {
    with_env_mut(|e| e.layout_direction = v);
}
extern "C" fn env_get_is_enabled() -> bool {
    with_env(|e| e.is_enabled)
}
extern "C" fn env_set_is_enabled(v: bool) {
    with_env_mut(|e| e.is_enabled = v);
}

#[repr(C)]
#[derive(Clone, Copy)]
struct StateHandle {
    slot_id: u64,
    ptr: usize,
}

extern "C" fn state_init_wrapped(value_ptr: *const u8, type_md: *const c_void) -> StateHandle {
    let sz = value_size(type_md);
    let init = if !value_ptr.is_null() && (value_ptr as usize) >= 0x10000 {
        unsafe { std::slice::from_raw_parts(value_ptr, sz) }
    } else {
        &[0u8; 8]
    };
    let slot_id = alloc_state_slot(init);
    let box_ptr = swift_alloc_object(MD_STATE_BOX.metadata_ptr(), 16 + sz.max(16), 7);
    if !box_ptr.is_null() {
        unsafe {
            std::ptr::copy_nonoverlapping(init.as_ptr(), box_ptr.cast::<u8>().add(16), init.len());
        }
    }
    StateHandle {
        slot_id,
        ptr: box_ptr as usize,
    }
}

extern "C" fn state_get_wrapped_impl(
    out_ptr: *mut u8,
    type_md: *const c_void,
    self_ptr: *const StateHandle,
) {
    if out_ptr.is_null() || self_ptr.is_null() {
        return;
    }
    let sz = value_size(type_md);
    let handle = unsafe { *self_ptr };
    if let Some(bytes) = read_state_slot(handle.slot_id) {
        let take = bytes.len().min(sz);
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_ptr, take) };
    } else if handle.ptr >= 0x10000 {
        unsafe {
            std::ptr::copy_nonoverlapping((handle.ptr as *const u8).add(16), out_ptr, sz);
        }
    }
}

#[unsafe(naked)]
extern "C" fn state_get_wrapped() {
    std::arch::naked_asm!(
        "mov rdx, r13",
        "mov rcx, rdi",
        "mov rdi, rax",
        "mov rsi, rcx",
        "jmp {impl_fn}",
        impl_fn = sym state_get_wrapped_impl,
    );
}

extern "C" fn state_set_wrapped_impl(
    new_val: *const u8,
    type_md: *const c_void,
    self_ptr: *const StateHandle,
) {
    if new_val.is_null() || self_ptr.is_null() {
        return;
    }
    let sz = value_size(type_md);
    let bytes = unsafe { std::slice::from_raw_parts(new_val, sz) };
    let handle = unsafe { *self_ptr };
    write_state_slot(handle.slot_id, bytes);
    if handle.ptr >= 0x10000 {
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), (handle.ptr as *mut u8).add(16), sz);
        }
    }
}

#[unsafe(naked)]
extern "C" fn state_set_wrapped() {
    std::arch::naked_asm!(
        "mov rdx, r13",
        "jmp {impl_fn}",
        impl_fn = sym state_set_wrapped_impl,
    );
}

extern "C" fn focus_state_bool_init() -> StateHandle {
    let slot_id = alloc_state_slot(&[0u8]);
    StateHandle { slot_id, ptr: 0 }
}

extern "C" fn state_projected_binding_impl(self_ptr: *const StateHandle) -> StateHandle {
    if self_ptr.is_null() {
        return StateHandle { slot_id: 0, ptr: 0 };
    }
    unsafe { *self_ptr }
}

#[unsafe(naked)]
extern "C" fn state_projected_binding() {
    std::arch::naked_asm!(
        "mov rdi, r13",
        "jmp {impl_fn}",
        impl_fn = sym state_projected_binding_impl,
    );
}

extern "C" fn env_get_font() -> u64 {
    with_env(|e| e.font_size.round() as u64)
}
extern "C" fn env_set_font(v: u64) {
    let sz = (v & 0xFFFF) as f64;
    if sz >= 6.0 {
        with_env_mut(|e| e.font_size = sz);
    }
}
extern "C" fn env_get_line_limit() -> isize {
    with_env(|e| e.line_limit.unwrap_or(0))
}
extern "C" fn env_set_line_limit(v: isize) {
    with_env_mut(|e| e.line_limit = if v > 0 { Some(v) } else { None });
}
extern "C" fn env_get_dismiss() -> usize {
    0
}
extern "C" fn env_subscript_get(key_md: usize) -> usize {
    with_env(|e| {
        e.custom
            .get(&key_md)
            .and_then(|b| b.first().copied())
            .unwrap_or(0) as usize
    })
}
extern "C" fn env_subscript_set(val: u8, key_md: usize) {
    with_env_mut(|e| {
        e.custom.insert(key_md, vec![val]);
    });
}
extern "C" fn binding_init_get_set(
    _get_fn: usize,
    _get_ctx: usize,
    _set_fn: usize,
    _set_ctx: usize,
) -> StateHandle {
    let slot_id = alloc_state_slot(&[0u8; 8]);
    StateHandle { slot_id, ptr: 0 }
}
extern "C" fn bindable_passthrough(obj: *mut c_void) -> *mut c_void {
    obj
}
extern "C" fn env_observable_init(md: *const c_void) -> *const c_void {
    md
}

/// Resolves SwiftUI `State`, `Binding`, `Bindable`, `FocusState`, and `EnvironmentValues` symbols.
#[must_use]
pub fn resolve_dynamic_symbol(normalized: &str) -> Option<usize> {
    let addr = match normalized {
        "$s7SwiftUI17EnvironmentValuesVMa" => env_ma as *const () as usize,
        "$s7SwiftUI17EnvironmentValuesVACycfC" => env_init as *const () as usize,
        "$s7SwiftUI17EnvironmentValuesV10scenePhaseAA05SceneF0Ovg" => {
            env_get_scene_phase as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV10scenePhaseAA05SceneF0Ovs" => {
            env_set_scene_phase as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV10imageScaleAA5ImageV0F0Ovg" => {
            env_get_image_scale as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV10imageScaleAA5ImageV0F0Ovs" => {
            env_set_image_scale as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV11controlSizeAA07ControlF0Ovg" => {
            env_get_control_size as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV11controlSizeAA07ControlF0Ovs" => {
            env_set_control_size as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV14truncationModeAA4TextV010TruncationF0Ovg" => {
            env_get_trunc_mode as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV14truncationModeAA4TextV010TruncationF0Ovs" => {
            env_set_trunc_mode as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV15layoutDirectionAA06LayoutF0Ovg" => {
            env_get_layout_dir as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV15layoutDirectionAA06LayoutF0Ovs" => {
            env_set_layout_dir as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV9isEnabledSbvg" => env_get_is_enabled as *const () as usize,
        "$s7SwiftUI17EnvironmentValuesV9isEnabledSbvs" => env_set_is_enabled as *const () as usize,
        "$s7SwiftUI17EnvironmentValuesV4fontAA4FontVSgvg" => env_get_font as *const () as usize,
        "$s7SwiftUI17EnvironmentValuesV4fontAA4FontVSgvs" => env_set_font as *const () as usize,
        "$s7SwiftUI17EnvironmentValuesV9lineLimitSiSgvg" => {
            env_get_line_limit as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV9lineLimitSiSgvs" => {
            env_set_line_limit as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesV7dismissAA13DismissActionVvg" => {
            env_get_dismiss as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesVy5ValueQzxmcAA0C3KeyRzluig" => {
            env_subscript_get as *const () as usize
        }
        "$s7SwiftUI17EnvironmentValuesVy5ValueQzxmcAA0C3KeyRzluis" => {
            env_subscript_set as *const () as usize
        }
        "$s7SwiftUI11EnvironmentVyACyxGxmcRlzC11Observation10ObservableRzlufC" => {
            env_observable_init as *const () as usize
        }
        "$s7SwiftUI5StateV12wrappedValueACyxGx_tcfC" => state_init_wrapped as *const () as usize,
        "$s7SwiftUI7BindingV3get3setACyxGxyc_yxctcfC" => {
            binding_init_get_set as *const () as usize
        }
        "$s7SwiftUI8BindableV12wrappedValuexvg"
        | "$s7SwiftUI8BindableV14projectedValueACyxGvg"
        | "$s7SwiftUI8BindableVAARlzC11Observation10ObservableRzlE12wrappedValueACyxGx_tcfC"
        | "$s7SwiftUI8BindableVAARlzClE13dynamicMemberAA7BindingVyqd__Gs24ReferenceWritableKeyPathCyxqd__G_tcluig" => {
            bindable_passthrough as *const () as usize
        }
        "$s7SwiftUI5StateV12wrappedValuexvg"
        | "$s7SwiftUI9LazyStateV12wrappedValuexvg"
        | "$s7SwiftUI7BindingV12wrappedValuexvg"
        | "$s7SwiftUI10FocusStateV7BindingV12wrappedValuexvg" => {
            state_get_wrapped as *const () as usize
        }
        "$s7SwiftUI5StateV12wrappedValuexvs"
        | "$s7SwiftUI7BindingV12wrappedValuexvs"
        | "$s7SwiftUI10FocusStateV12wrappedValuexvs"
        | "$s7SwiftUI10FocusStateV7BindingV12wrappedValuexvs" => {
            state_set_wrapped as *const () as usize
        }
        "$s7SwiftUI5StateV14projectedValueAA7BindingVyxGvg"
        | "$s7SwiftUI9LazyStateV14projectedValueAA7BindingVyxGvg"
        | "$s7SwiftUI7BindingV14projectedValueACyxGvg"
        | "$s7SwiftUI7BindingV13dynamicMemberACyqd__Gs15WritableKeyPathCyxqd__G_tcluig"
        | "$s7SwiftUI10FocusStateV14projectedValueAC7BindingVyx_Gvg"
        | "$s7SwiftUI10FocusStateV7BindingV14projectedValueAEyx_Gvg" => {
            state_projected_binding as *const () as usize
        }
        "$s7SwiftUI10FocusStateVACySbGycSbRszrlufC"
        | "$s7SwiftUI10FocusStateVACyqd__SgGycADRszSHRd__lufC" => {
            focus_state_bool_init as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    #[test]
    fn state_slot_notifies_on_mutation() {
        let notified = Arc::new(AtomicBool::new(false));
        let n2 = Arc::clone(&notified);
        register_redraw_listener(Box::new(move || n2.store(true, Ordering::Relaxed)));

        let id = alloc_state_slot(&[1u8]);
        assert_eq!(read_state_slot(id).as_deref(), Some(&[1u8][..]));
        write_state_slot(id, &[2u8]);
        assert_eq!(read_state_slot(id).as_deref(), Some(&[2u8][..]));
        assert!(notified.load(Ordering::Relaxed));
    }

    #[test]
    fn environment_values_round_trip() {
        with_env_mut(|e| {
            e.scene_phase = 2;
            e.is_enabled = false;
        });
        assert_eq!(env_get_scene_phase(), 2);
        assert!(!env_get_is_enabled());
    }
}
