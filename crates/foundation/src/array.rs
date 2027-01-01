use super::*;

// ---- NSArray / NSMutableArray ----

pub(crate) extern "C" fn nsarray_empty(_cls: Id, _cmd: Sel) -> Id {
    unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsarray_mutable(_cls: Id, _cmd: Sel) -> Id {
    cf_array_create_mutable(ptr::null(), 0, ptr::null()).cast()
}

pub(crate) extern "C" fn nsarray_count(this: Id, _cmd: Sel) -> usize {
    cf_array_get_count(this.cast()).max(0) as usize
}

pub(crate) extern "C" fn nsarray_object_at_index(this: Id, _cmd: Sel, idx: usize) -> Id {
    cf_array_get_value_at_index(this.cast(), idx as isize)
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsarray_add_object(this: Id, _cmd: Sel, obj: Id) {
    cf_array_append_value(this.cast(), obj.cast());
}

pub(crate) extern "C" fn nsarray_first_object(this: Id, _cmd: Sel) -> Id {
    if nsarray_count(this, ptr::null()) == 0 {
        return ptr::null_mut();
    }
    nsarray_object_at_index(this, ptr::null(), 0)
}

pub(crate) extern "C" fn nsarray_with_objects_count(
    _cls: Id,
    _cmd: Sel,
    objects: *const Id,
    count: usize,
) -> Id {
    if objects.is_null() || count == 0 {
        return unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
            .cast_mut()
            .cast();
    }
    // SAFETY: caller passes `count` Id values.
    let slice =
        unsafe { std::slice::from_raw_parts(objects.cast::<*const std::ffi::c_void>(), count) };
    unsafe { cf_array_create(ptr::null(), slice.as_ptr(), count as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsarray_next_object(this: Id, _cmd: Sel) -> Id {
    static NEXT_STATE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<usize, usize>>,
    > = std::sync::OnceLock::new();
    let store = NEXT_STATE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = store.lock().unwrap();
    let cur = guard.entry(this as usize).or_insert(0);
    let total = nsarray_count(this, ptr::null());
    if *cur >= total {
        return ptr::null_mut();
    }
    let item = nsarray_object_at_index(this, ptr::null(), *cur);
    *cur += 1;
    item
}

pub(crate) extern "C" fn nsarray_object_enumerator(this: Id, _cmd: Sel) -> Id {
    let count = nsarray_count(this, ptr::null());
    if count == 0 {
        return unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
            .cast_mut()
            .cast();
    }
    let values: Vec<*const std::ffi::c_void> = (0..count)
        .map(|i| nsarray_object_at_index(this, ptr::null(), i) as *const std::ffi::c_void)
        .collect();
    unsafe { cf_array_create(ptr::null(), values.as_ptr(), count as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

#[repr(C)]
pub(crate) struct NSFastEnumerationState {
    state: usize,
    items_ptr: *mut Id,
    mutations_ptr: *const usize,
    extra: [usize; 5],
}

static FAST_ENUM_MUTATION_SENTINEL: usize = 0;

pub(crate) extern "C" fn nsarray_count_by_enumerating(
    this: Id,
    _cmd: Sel,
    state: *mut NSFastEnumerationState,
    buffer: *mut Id,
    len: usize,
) -> usize {
    if state.is_null() || buffer.is_null() || len == 0 {
        return 0;
    }
    let total = nsarray_count(this, ptr::null());
    // SAFETY: Caller passes a valid state struct and buffer of `len` Id slots.
    let st = unsafe { &mut *state };
    if st.state >= total {
        return 0;
    }
    let n = (total - st.state).min(len);
    for i in 0..n {
        // SAFETY: buffer has at least `len` slots.
        unsafe {
            *buffer.add(i) = nsarray_object_at_index(this, ptr::null(), st.state + i);
        }
    }
    st.state += n;
    st.items_ptr = buffer;
    st.mutations_ptr = &raw const FAST_ENUM_MUTATION_SENTINEL;
    n
}

pub(crate) extern "C" fn nsarray_init(_this: Id, _cmd: Sel) -> Id {
    cf_array_create_mutable(ptr::null(), 0, ptr::null()).cast()
}

pub(crate) extern "C" fn nsarray_set_object_at_indexed_subscript(
    this: Id,
    _cmd: Sel,
    obj: Id,
    idx: usize,
) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        if idx < v.len() {
            v[idx] = obj as usize;
        } else if idx == v.len() {
            v.push(obj as usize);
        } else {
            v.resize(idx, 0);
            v.push(obj as usize);
        }
    }
}

pub(crate) extern "C" fn nsarray_remove_object_at_index(this: Id, _cmd: Sel, idx: usize) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        if idx < v.len() {
            v.remove(idx);
        }
    }
}

pub(crate) extern "C" fn nsarray_remove_all_objects(this: Id, _cmd: Sel) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        v.clear();
    }
}

pub(crate) extern "C" fn nsarray_remove_last_object(this: Id, _cmd: Sel) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        let _ = v.pop();
    }
}

pub(crate) extern "C" fn nsarray_last_object(this: Id, _cmd: Sel) -> Id {
    if this.is_null() {
        return ptr::null_mut();
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) }
    {
        return v.last().copied().unwrap_or(0) as Id;
    }
    ptr::null_mut()
}

pub(crate) extern "C" fn nsarray_insert_object_at_index(this: Id, _cmd: Sel, obj: Id, idx: usize) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        let pos = idx.min(v.len());
        v.insert(pos, obj as usize);
    }
}

pub(crate) extern "C" fn nsarray_init_with_capacity(_this: Id, _cmd: Sel, _cap: usize) -> Id {
    cf_array_create_mutable(ptr::null(), 0, ptr::null()).cast()
}

extern "C" fn nsarray_with_array(_cls: Id, _cmd: Sel, other: Id) -> Id {
    if other.is_null() {
        return unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
            .cast_mut()
            .cast();
    }
    let count = cf_array_get_count(other.cast()).max(0);
    let mut vals = Vec::with_capacity(count as usize);
    for i in 0..count {
        vals.push(cf_array_get_value_at_index(other.cast(), i));
    }
    unsafe { cf_array_create(ptr::null(), vals.as_ptr(), vals.len() as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

pub(crate) fn register_nsarray() {
    let inst: &[(&str, usize)] = &[
        ("init", nsarray_init as *const () as usize),
        (
            "initWithCapacity:",
            nsarray_init_with_capacity as *const () as usize,
        ),
        (
            "setObject:atIndexedSubscript:",
            nsarray_set_object_at_indexed_subscript as *const () as usize,
        ),
        (
            "countByEnumeratingWithState:objects:count:",
            nsarray_count_by_enumerating as *const () as usize,
        ),
        ("count", nsarray_count as *const () as usize),
        ("firstObject", nsarray_first_object as *const () as usize),
        ("nextObject", nsarray_next_object as *const () as usize),
        (
            "subarrayWithRange:",
            nsarray_subarray_with_range as *const () as usize,
        ),
        (
            "objectEnumerator",
            nsarray_object_enumerator as *const () as usize,
        ),
        (
            "objectAtIndex:",
            nsarray_object_at_index as *const () as usize,
        ),
        (
            "objectAtIndexedSubscript:",
            nsarray_object_at_index as *const () as usize,
        ),
        ("addObject:", nsarray_add_object as *const () as usize),
        (
            "insertObject:atIndex:",
            nsarray_insert_object_at_index as *const () as usize,
        ),
        (
            "removeObjectAtIndex:",
            nsarray_remove_object_at_index as *const () as usize,
        ),
        (
            "removeAllObjects",
            nsarray_remove_all_objects as *const () as usize,
        ),
        (
            "removeLastObject",
            nsarray_remove_last_object as *const () as usize,
        ),
        ("lastObject", nsarray_last_object as *const () as usize),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        ("array", nsarray_empty as *const () as usize),
        ("arrayWithArray:", nsarray_with_array as *const () as usize),
        (
            "arrayWithObjects:count:",
            nsarray_with_objects_count as *const () as usize,
        ),
    ];
    register_native_class("NSArray", Some("NSObject"), 64, inst, cls);
    register_native_class(
        "NSMutableArray",
        Some("NSArray"),
        64,
        inst,
        &[("array", nsarray_mutable as *const () as usize)],
    );
    register_native_class("__NSCFArray", Some("NSMutableArray"), 64, inst, cls);
}
