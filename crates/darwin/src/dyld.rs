//! Darwin `dyld` introspection, `_NSGet*` process metadata, and guest `dladdr`.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr;
use std::sync::atomic::{AtomicI32, AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
struct GuestImageRecord {
    header_addr: usize,
    slide: isize,
    start_addr: usize,
    end_addr: usize,
    path: CString,
    is_main_executable: bool,
}

type AddImageCallback = unsafe extern "C" fn(mh: *const c_void, vmaddr_slide: isize);

struct DyldState {
    images: Vec<GuestImageRecord>,
    add_callbacks: Vec<AddImageCallback>,
    remove_callbacks: Vec<AddImageCallback>,
}

static DYLD_STATE: OnceLock<Mutex<DyldState>> = OnceLock::new();
static NS_ARGC: AtomicI32 = AtomicI32::new(1);
static NS_ARGV: AtomicPtr<*mut c_char> = AtomicPtr::new(ptr::null_mut());
static NS_ENVIRON: AtomicPtr<*mut c_char> = AtomicPtr::new(ptr::null_mut());

fn dyld_state() -> &'static Mutex<DyldState> {
    DYLD_STATE.get_or_init(|| {
        Mutex::new(DyldState {
            images: Vec::new(),
            add_callbacks: Vec::new(),
            remove_callbacks: Vec::new(),
        })
    })
}

/// Configures guest `argc`/`argv`/`environ` pointers returned by `_NSGetArgc`,
/// `_NSGetArgv`, and `_NSGetEnviron`.
pub fn set_guest_process_args(argc: c_int, argv: *mut *mut c_char) {
    NS_ARGC.store(argc, Ordering::Release);
    NS_ARGV.store(argv, Ordering::Release);
    unsafe extern "C" {
        static mut environ: *mut *mut c_char;
    }
    // SAFETY: Host POSIX `environ` global pointer.
    let envp = unsafe { environ };
    NS_ENVIRON.store(envp, Ordering::Release);
}

/// Clears previously registered guest images (before launching a new guest).
pub fn clear_guest_dyld_images() {
    if let Ok(mut guard) = dyld_state().lock() {
        guard.images.clear();
        guard.add_callbacks.clear();
        guard.remove_callbacks.clear();
    }
}

/// Registers a loaded Mach-O guest image for `_dyld_*` and `dladdr` queries.
pub fn register_guest_dyld_image(
    header_addr: usize,
    slide: isize,
    start_addr: usize,
    end_addr: usize,
    path: &str,
    is_main_executable: bool,
) {
    let c_path = CString::new(path).unwrap_or_else(|_| CString::new("<invalid>").unwrap());
    if std::env::var_os("UNLOVED_DUMP_IMAGES").is_some() {
        eprintln!(
            "[IMG] 0x{:x}..0x{:x} hdr=0x{:x} {}",
            start_addr, end_addr, header_addr, path
        );
    }
    let callbacks = {
        let mut guard = dyld_state().lock().unwrap();
        if let Some(existing) = guard
            .images
            .iter_mut()
            .find(|img| img.header_addr == header_addr)
        {
            existing.slide = slide;
            existing.start_addr = start_addr;
            existing.end_addr = end_addr;
            existing.path = c_path;
            existing.is_main_executable = is_main_executable;
            return;
        }
        guard.images.push(GuestImageRecord {
            header_addr,
            slide,
            start_addr,
            end_addr,
            path: c_path,
            is_main_executable,
        });
        guard.add_callbacks.clone()
    };

    for cb in callbacks {
        // SAFETY: Registered guest `dyld` add-image callback expects `(mh, vmaddr_slide)`.
        unsafe { cb(header_addr as *const c_void, slide) };
    }
}

pub extern "C" fn darwin_dyld_image_count() -> u32 {
    dyld_state()
        .lock()
        .map(|g| g.images.len() as u32)
        .unwrap_or(0)
}

pub extern "C" fn darwin_dyld_get_image_header(image_index: u32) -> *const c_void {
    dyld_state()
        .lock()
        .ok()
        .and_then(|g| {
            g.images
                .get(image_index as usize)
                .map(|img| img.header_addr as *const c_void)
        })
        .unwrap_or(ptr::null())
}

pub extern "C" fn darwin_dyld_get_image_vmaddr_slide(image_index: u32) -> isize {
    dyld_state()
        .lock()
        .ok()
        .and_then(|g| g.images.get(image_index as usize).map(|img| img.slide))
        .unwrap_or(0)
}

pub extern "C" fn darwin_dyld_get_image_name(image_index: u32) -> *const c_char {
    dyld_state()
        .lock()
        .ok()
        .and_then(|g| {
            g.images
                .get(image_index as usize)
                .map(|img| img.path.as_ptr())
        })
        .unwrap_or(ptr::null())
}

/// # Safety
/// `func` must be a valid `void (*)(const struct mach_header *, intptr_t)` function pointer.
pub unsafe extern "C" fn darwin_dyld_register_func_for_add_image(func: *const c_void) {
    if func.is_null() {
        return;
    }
    // SAFETY: Caller provides `void (*)(const struct mach_header *, intptr_t)`.
    let cb: AddImageCallback = unsafe { std::mem::transmute(func) };
    let snapshot: Vec<(usize, isize)> = {
        let mut guard = dyld_state().lock().unwrap();
        guard.add_callbacks.push(cb);
        guard
            .images
            .iter()
            .map(|img| (img.header_addr, img.slide))
            .collect()
    };
    for (hdr, slide) in snapshot {
        // SAFETY: `dyld_register_func_for_add_image` notifies caller for all loaded images.
        unsafe { cb(hdr as *const c_void, slide) };
    }
}

/// # Safety
/// `func` must be a valid dyld image callback function pointer.
pub unsafe extern "C" fn darwin_dyld_register_func_for_remove_image(func: *const c_void) {
    if func.is_null() {
        return;
    }
    // SAFETY: Caller provides `void (*)(const struct mach_header *, intptr_t)`.
    let cb: AddImageCallback = unsafe { std::mem::transmute(func) };
    if let Ok(mut guard) = dyld_state().lock() {
        guard.remove_callbacks.push(cb);
    }
}

pub extern "C" fn darwin_ns_get_mach_execute_header() -> *const c_void {
    dyld_state()
        .lock()
        .ok()
        .and_then(|g| {
            g.images
                .iter()
                .find(|img| img.is_main_executable)
                .or_else(|| g.images.first())
                .map(|img| img.header_addr as *const c_void)
        })
        .unwrap_or(ptr::null())
}

pub extern "C" fn darwin_ns_get_argc() -> *mut c_int {
    NS_ARGC.as_ptr()
}

pub extern "C" fn darwin_ns_get_argv() -> *mut *mut *mut c_char {
    NS_ARGV.as_ptr()
}

pub extern "C" fn darwin_ns_get_environ() -> *mut *mut *mut c_char {
    if NS_ENVIRON.load(Ordering::Acquire).is_null() {
        unsafe extern "C" {
            static mut environ: *mut *mut c_char;
        }
        // SAFETY: Read POSIX `environ`.
        NS_ENVIRON.store(unsafe { environ }, Ordering::Release);
    }
    NS_ENVIRON.as_ptr()
}

/// Darwin `dladdr(const void *addr, Dl_info *info)`.
///
/// # Safety
/// `info` must point to a writable `libc::Dl_info` struct.
pub unsafe extern "C" fn darwin_dladdr(addr: *const c_void, info: *mut libc::Dl_info) -> c_int {
    if info.is_null() {
        return 0;
    }
    let addr_usize = addr as usize;
    if let Ok(guard) = dyld_state().lock() {
        if let Some(img) = guard
            .images
            .iter()
            .find(|img| addr_usize >= img.start_addr && addr_usize < img.end_addr)
        {
            // SAFETY: Caller guarantees `info` is valid for writes.
            unsafe {
                (*info).dli_fname = img.path.as_ptr();
                (*info).dli_fbase = img.header_addr as *mut c_void;
                (*info).dli_sname = ptr::null();
                (*info).dli_saddr = ptr::null_mut();
            }
            return 1;
        }
    }
    // SAFETY: Fallback to host `dladdr` for host HLE trampolines/symbols.
    unsafe { libc::dladdr(addr, info) }
}

/// Darwin `getsectiondata(const struct mach_header_64 *, const char *segname, const char *sectname, unsigned long *size)`.
///
/// # Safety
/// `mhp`, `segname`, and `sectname` must point to valid Mach-O header and NUL-terminated names.
pub unsafe extern "C" fn darwin_getsectiondata(
    mhp: *const c_void,
    segname: *const c_char,
    sectname: *const c_char,
    size_out: *mut usize,
) -> *const u8 {
    if !size_out.is_null() {
        // SAFETY: Caller provides writable `size_out`.
        unsafe { *size_out = 0 };
    }
    if mhp.is_null() || segname.is_null() || sectname.is_null() {
        return ptr::null();
    }
    // SAFETY: Validates 64-bit Mach-O magic and walks in-memory load commands cleanly.
    unsafe {
        let base = mhp.cast::<u8>();
        let magic = ptr::read_unaligned(base.cast::<u32>());
        if magic != 0xfeed_facf {
            return ptr::null();
        }
        let ncmds = ptr::read_unaligned(base.add(16).cast::<u32>()) as usize;
        let target_seg = CStr::from_ptr(segname).to_bytes();
        let target_sec = CStr::from_ptr(sectname).to_bytes();

        let mut slide: isize = 0;
        let mut cursor = base.add(32);
        for _ in 0..ncmds {
            let cmd = ptr::read_unaligned(cursor.cast::<u32>());
            let cmdsize = ptr::read_unaligned(cursor.add(4).cast::<u32>()) as usize;
            if cmdsize < 8 {
                break;
            }
            if cmd == 0x19 && cmdsize >= 72 {
                // LC_SEGMENT_64
                let seg_bytes = std::slice::from_raw_parts(cursor.add(8), 16);
                let seg_len = seg_bytes.iter().position(|&b| b == 0).unwrap_or(16);
                let seg_slice = &seg_bytes[..seg_len];
                let vmaddr = ptr::read_unaligned(cursor.add(24).cast::<u64>());
                if seg_slice == b"__TEXT" {
                    slide = (mhp as isize).wrapping_sub(vmaddr as isize);
                }
                if seg_slice == target_seg {
                    let nsects = ptr::read_unaligned(cursor.add(64).cast::<u32>()) as usize;
                    let mut sec = cursor.add(72);
                    for _ in 0..nsects {
                        let s_bytes = std::slice::from_raw_parts(sec, 16);
                        let s_len = s_bytes.iter().position(|&b| b == 0).unwrap_or(16);
                        if &s_bytes[..s_len] == target_sec {
                            let addr = ptr::read_unaligned(sec.add(32).cast::<u64>());
                            let sz = ptr::read_unaligned(sec.add(40).cast::<u64>()) as usize;
                            if !size_out.is_null() {
                                *size_out = sz;
                            }
                            return ((addr as isize).wrapping_add(slide)) as *const u8;
                        }
                        sec = sec.add(80);
                    }
                }
            }
            cursor = cursor.add(cmdsize);
        }
    }
    ptr::null()
}

/// Global symbol table of exports from linked guest Mach-O images, used for
/// `dlsym(RTLD_DEFAULT, ...)` so guest plugins (notably Flutter's AOT Dart
/// snapshot lookup for `kDartVmSnapshotData`) can resolve symbols embedded in
/// bundled frameworks such as `App.framework/App`.
fn guest_global_exports() -> &'static Mutex<std::collections::HashMap<String, usize>> {
    static EXPORTS: OnceLock<Mutex<std::collections::HashMap<String, usize>>> = OnceLock::new();
    EXPORTS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Registers a guest export under both its raw (`_name`) and stripped (`name`) forms.
pub fn register_guest_global_symbol(name: &str, addr: usize) {
    let mut map = guest_global_exports().lock().unwrap();
    map.entry(name.to_string()).or_insert(addr);
    if let Some(stripped) = name.strip_prefix('_') {
        map.entry(stripped.to_string()).or_insert(addr);
    } else {
        map.entry(format!("_{name}")).or_insert(addr);
    }
}

/// Looks up a guest export by symbol name.
#[must_use]
pub fn lookup_guest_global_symbol(name: &str) -> Option<usize> {
    guest_global_exports().lock().unwrap().get(name).copied()
}
