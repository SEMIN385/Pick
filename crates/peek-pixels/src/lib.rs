//! Stable synchronous ABI. The caller owns the buffer and cancellation counter.
use std::{
    ffi::CStr,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};
/// # Safety
/// path must be a UTF-8 C string, generation a live atomic, and alloc must
/// return null or a writable buffer of len bytes, live until this call returns.
#[no_mangle]
pub unsafe extern "C" fn peek_pixels_v2(
    path: *const i8,
    page: u32,
    edge: u32,
    generation: *const AtomicU64,
    id: u64,
    ctx: *mut u8,
    alloc: unsafe extern "C" fn(
        *mut u8,
        usize,
        u32,
        u32,
        u32,
        u32,
        u32,
        *const u8,
        usize,
    ) -> *mut u8,
) -> bool {
    let Some(p) = CStr::from_ptr(path).to_str().ok() else {
        return false;
    };
    let Ok(src) = peek_core::inspect(Path::new(p)) else {
        return false;
    };
    use peek_core::PreviewKind::*;
    if !matches!(src.kind, Raster | VectorDocument | SceneThumbnail)
        || matches!(src.format.as_str(), "AVIF" | "C4D")
    {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut runtime = exe.with_file_name("resources/runtime");
    if !runtime.exists()
        && exe
            .parent()
            .unwrap()
            .parent()
            .is_some_and(|p| p.ends_with("target"))
    {
        runtime = exe.parent().unwrap().join("../../resources/runtime")
    }
    let ok = || (*generation).load(Ordering::Acquire) == id;
    let full = edge == u32::MAX;
    let Ok(f) = peek_core::pixels(
        &src,
        full,
        false,
        page,
        if full { 2. } else { 1. },
        &runtime,
        &ok,
        Some(edge),
    ) else {
        return false;
    };
    let w = f.meta["buffer"][0].as_u64().unwrap_or(0) as u32;
    let h = f.meta["buffer"][1].as_u64().unwrap_or(0) as u32;
    if w == 0 || h == 0 || f.bytes.len() != w as usize * h as usize * 4 || !ok() {
        return false;
    }
    let get = |k: &str| f.meta[k].as_u64().unwrap_or(1) as u32;
    let buf = alloc(
        ctx,
        f.bytes.len(),
        w,
        h,
        get("width"),
        get("height"),
        get("pages"),
        src.format.as_ptr(),
        src.format.len(),
    );
    if buf.is_null() {
        return false;
    }
    std::ptr::copy_nonoverlapping(f.bytes.as_ptr(), buf, f.bytes.len());
    true
}
