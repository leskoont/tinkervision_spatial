//! Optional native affine preprocessing. The scalar Rust implementation remains
//! the fallback; model inputs and sampling conventions are unchanged.
use std::{
    ffi::{c_char, c_int, c_void, CString},
    sync::OnceLock,
};
#[link(name = "dl")]
extern "C" {
    fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}
type Warp = unsafe extern "C" fn(
    *const u8,
    usize,
    usize,
    usize,
    *const f32,
    usize,
    *mut f32,
    usize,
) -> c_int;
static BACKEND: OnceLock<Option<Warp>> = OnceLock::new();

pub fn warp(rgb: &[u8], w: usize, h: usize, m: [f32; 6], n: usize) -> Option<Vec<f32>> {
    let function = BACKEND
        .get_or_init(|| {
            if std::env::var_os("TINKER_RUST_WARP").is_some() {
                eprintln!("preprocess: Rust reference requested");
                return None;
            }
            let path = std::env::var("HOME").ok()?
                + "/jarvis-spatial/edge-native/native/libtinker_preprocess.so";
            let path = CString::new(path).ok()?;
            unsafe {
                let handle = dlopen(path.as_ptr(), 2);
                if handle.is_null() {
                    eprintln!("preprocess: native library unavailable; using Rust");
                    return None;
                }
                let symbol = dlsym(handle, b"tinker_warp_rgb\0".as_ptr().cast());
                if symbol.is_null() {
                    dlclose(handle);
                    eprintln!("preprocess: native symbol unavailable; using Rust");
                    return None;
                }
                // Keep the library loaded for the process lifetime, as the cached
                // function pointer must never outlive it.
                eprintln!("preprocess: C++ NEON active");
                Some(std::mem::transmute::<*mut c_void, Warp>(symbol))
            }
        })
        .as_ref()?;
    let count = n.checked_mul(n)?.checked_mul(3)?;
    let mut output = Vec::<f32>::with_capacity(count);
    // C++ validates sizes before writing and initializes exactly count floats
    // on success, including zero-padding. Output cannot alias the input or m.
    let status = unsafe {
        function(
            rgb.as_ptr(),
            rgb.len(),
            w,
            h,
            m.as_ptr(),
            n,
            output.as_mut_ptr(),
            count,
        )
    };
    if status != 0 {
        return None;
    }
    unsafe {
        output.set_len(count);
    }
    Some(output)
}
