//! `getifaddrs` and `freeifaddrs` for Android, defined here so that the program's library names no
//! function Android 5.1's C library lacks (it gained them in 7.0, API 24).
//!
//! Each forwards to the system's own function when the C library has it. The functions are looked
//! up on the C library's own handle, never in the process's global scope, where the lookup could
//! find these very definitions and call itself. Where the system has none, listing fails with
//! `ENOSYS`, and online play is not offered (see [`system_has_interface_listing`]).

use std::ffi::{c_int, c_void, CStr};
use std::sync::OnceLock;

/// The system's C library, opened by name as every Android version ships it.
const C_LIBRARY: &CStr = c"libc.so";
const LIST_FUNCTION: &CStr = c"getifaddrs";
const FREE_FUNCTION: &CStr = c"freeifaddrs";

type ListFunction = unsafe extern "C" fn(*mut *mut libc::ifaddrs) -> c_int;
type FreeFunction = unsafe extern "C" fn(*mut libc::ifaddrs);

/// The C library's own interface listing, when it has one.
#[derive(Clone, Copy)]
struct SystemFunctions {
    list: ListFunction,
    free: FreeFunction,
}

/// Looked up once, on first use.
static SYSTEM_FUNCTIONS: OnceLock<Option<SystemFunctions>> = OnceLock::new();

fn system_functions() -> Option<SystemFunctions> {
    *SYSTEM_FUNCTIONS.get_or_init(look_up_system_functions)
}

fn look_up_system_functions() -> Option<SystemFunctions> {
    // SAFETY: the names are NUL-terminated; the handle is never closed, so the functions found on
    // it stay valid for the life of the process; each symbol is the C function of that name, whose
    // signature is the one it is cast to.
    unsafe {
        let library = libc::dlopen(C_LIBRARY.as_ptr(), libc::RTLD_NOW);
        if library.is_null() {
            return None;
        }
        let list = libc::dlsym(library, LIST_FUNCTION.as_ptr());
        let free = libc::dlsym(library, FREE_FUNCTION.as_ptr());
        if list.is_null() || free.is_null() {
            return None;
        }
        Some(SystemFunctions {
            list: std::mem::transmute::<*mut c_void, ListFunction>(list),
            free: std::mem::transmute::<*mut c_void, FreeFunction>(free),
        })
    }
}

/// Whether the system's C library lists network interfaces (Android 7.0 and later).
pub(super) fn system_has_interface_listing() -> bool {
    system_functions().is_some()
}

/// The C library's `getifaddrs` where the system has it; elsewhere it fails with `ENOSYS`.
///
/// # Safety
///
/// As the C function: `list` must be valid to write a pointer to.
#[no_mangle]
pub unsafe extern "C" fn getifaddrs(list: *mut *mut libc::ifaddrs) -> c_int {
    match system_functions() {
        // SAFETY: the caller keeps the C function's contract.
        Some(functions) => unsafe { (functions.list)(list) },
        None => {
            // SAFETY: `__errno` gives this thread's errno, always valid to write.
            unsafe { *libc::__errno() = libc::ENOSYS };
            -1
        }
    }
}

/// The C library's `freeifaddrs` where the system has it; elsewhere nothing was ever listed, so
/// there is nothing to free.
///
/// # Safety
///
/// As the C function: `list` must be what `getifaddrs` gave, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn freeifaddrs(list: *mut libc::ifaddrs) {
    if let Some(functions) = system_functions() {
        // SAFETY: the caller keeps the C function's contract.
        unsafe { (functions.free)(list) }
    }
}
