use std::{
    cell::RefCell,
    ffi::c_void,
    io::{Read, Write},
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::*},
        UI::Shell::{PropertiesSystem::*, *},
    },
};
static LIVE: AtomicUsize = AtomicUsize::new(0);
const ID: GUID = GUID::from_u128(0x38e60f995ab9445483fc1f19ebd25814);
struct Lease;
impl Lease {
    fn new() -> Self {
        LIVE.fetch_add(1, Ordering::SeqCst);
        Lease
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::SeqCst);
    }
}
#[implement(IClassFactory)]
struct Factory {
    _life: Lease,
}
#[implement(IInitializeWithStream, IThumbnailProvider)]
struct Provider {
    _life: Lease,
    stream: RefCell<Option<IStream>>,
}
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        p: *mut *mut c_void,
    ) -> Result<()> {
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        if iid.is_null() || p.is_null() {
            return Err(E_POINTER.into());
        }
        let obj: IUnknown = Provider {
            _life: Lease::new(),
            stream: RefCell::new(None),
        }
        .into();
        unsafe { obj.query(iid, p).ok() }
    }
    fn LockServer(&self, b: BOOL) -> Result<()> {
        if b.as_bool() {
            LIVE.fetch_add(1, Ordering::SeqCst);
        } else {
            LIVE.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}
impl IInitializeWithStream_Impl for Provider_Impl {
    fn Initialize(&self, s: Ref<IStream>, _: u32) -> Result<()> {
        let mut cell = self.stream.try_borrow_mut().map_err(|_| E_FAIL)?;
        if cell.is_some() {
            return Err(E_FAIL.into());
        }
        *cell = Some(s.ok()?.clone());
        Ok(())
    }
}
unsafe fn thumbnail(stream: &IStream, cx: u32) -> Result<HBITMAP> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let mut module = HMODULE::default();
    GetModuleHandleExW(
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        PCWSTR(DllCanUnloadNow as *const u16),
        &mut module,
    )?;
    let mut path = [0; 2048];
    let n = GetModuleFileNameW(Some(module), &mut path) as usize;
    let dll = std::path::PathBuf::from(String::from_utf16_lossy(&path[..n]));
    let dir = dll.parent().ok_or(E_FAIL)?;
    let exe = if dir.ends_with("shell") {
        dir.parent()
            .and_then(|p| p.parent())
            .ok_or(E_FAIL)?
            .join("peek-viewer.exe")
    } else {
        dir.join("peek-viewer.exe")
    };
    let mut len = 0;
    stream.Seek(0, STREAM_SEEK_END, Some(&mut len))?;
    let mut child = Command::new(exe)
        .args(["--thumb-stream", &len.to_string(), &cx.to_string()])
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| E_FAIL)?;
    let result = (|| -> Result<HBITMAP> {
        let mut input = child.stdin.take().ok_or(E_FAIL)?;
        let mut out = child.stdout.take().ok_or(E_FAIL)?;
        let mut buf = vec![0u8; 65536];
        loop {
            let mut a = [0; 8];
            let mut b = [0; 4];
            out.read_exact(&mut a).map_err(|_| E_FAIL)?;
            out.read_exact(&mut b).map_err(|_| E_FAIL)?;
            let offset = u64::from_le_bytes(a);
            let count = u32::from_le_bytes(b) as usize;
            if offset == u64::MAX {
                out.read_exact(&mut b).map_err(|_| E_FAIL)?;
                let h = u32::from_le_bytes(b) as usize;
                if !(1..=512).contains(&count) || !(1..=512).contains(&h) {
                    return Err(E_FAIL.into());
                }
                buf.resize(count * h * 4, 0);
                out.read_exact(&mut buf).map_err(|_| E_FAIL)?;
                let mut info = BITMAPINFO::default();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: 40,
                    biWidth: count as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                };
                let mut ptr = std::ptr::null_mut();
                let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut ptr, None, 0)?;
                std::ptr::copy_nonoverlapping(buf.as_ptr(), ptr.cast(), buf.len());
                return Ok(bitmap);
            }
            if count > buf.len() || offset > len || count as u64 > len - offset {
                return Err(E_FAIL.into());
            }
            stream.Seek(offset as _, STREAM_SEEK_SET, None)?;
            let mut got = 0;
            stream
                .Read(buf.as_mut_ptr().cast(), count as _, Some(&mut got))
                .ok()?;
            if got as usize != count {
                return Err(E_FAIL.into());
            }
            input.write_all(&buf[..count]).map_err(|_| E_FAIL)?;
        }
    })();
    let _ = child.wait();
    result
}
impl IThumbnailProvider_Impl for Provider_Impl {
    fn GetThumbnail(&self, cx: u32, b: *mut HBITMAP, alpha: *mut WTS_ALPHATYPE) -> Result<()> {
        if b.is_null() || alpha.is_null() {
            return Err(E_POINTER.into());
        }
        let s = self
            .stream
            .try_borrow()
            .map_err(|_| E_FAIL)?
            .clone()
            .ok_or(E_FAIL)?;
        unsafe {
            *b = HBITMAP::default();
            *b = thumbnail(&s, cx)?;
            *alpha = WTSAT_ARGB;
        }
        Ok(())
    }
}
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LIVE.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    id: *const GUID,
    iid: *const GUID,
    p: *mut *mut c_void,
) -> HRESULT {
    if id.is_null() || iid.is_null() || p.is_null() {
        return E_POINTER;
    }
    *p = std::ptr::null_mut();
    if *id != ID {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IUnknown = Factory {
        _life: Lease::new(),
    }
    .into();
    factory.query(iid, p)
}
