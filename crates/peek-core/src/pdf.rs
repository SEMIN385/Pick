use super::*;
use sha2::{Digest, Sha256};
use std::{ffi::c_void, sync::Mutex};
type Ptr = *mut c_void;
#[repr(C)]
struct Access {
    len: u32,
    read: unsafe extern "C" fn(Ptr, u32, *mut u8, u32) -> i32,
    param: Ptr,
}
unsafe extern "C" fn block<R: Read + Seek>(p: Ptr, off: u32, data: *mut u8, len: u32) -> i32 {
    if len == 0 {
        return 1;
    }
    let f = &mut *p.cast::<R>();
    f.seek(SeekFrom::Start(off.into()))
        .and_then(|_| f.read_exact(std::slice::from_raw_parts_mut(data, len as usize)))
        .is_ok() as i32
}
// Keep the verified file open without write/delete sharing for as long as
// its module is mapped. A manifest change is still checked on every call.
struct Runtime {
    path: std::path::PathBuf,
    hash: String,
    lib: libloading::os::windows::Library,
    _pin: File,
}
static LOCK: Mutex<Option<Runtime>> = Mutex::new(None);
pub fn page(
    path: &Path,
    index: u32,
    zoom: f32,
    dir: &Path,
    meta: &mut serde_json::Value,
    ok: Check,
) -> Result<(Img, String)> {
    stream(File::open(path)?, index, zoom, dir, meta, ok)
}
pub fn stream<R: Read + Seek>(
    mut file: R,
    index: u32,
    zoom: f32,
    dir: &Path,
    meta: &mut serde_json::Value,
    ok: Check,
) -> Result<(Img, String)> {
    let mut runtime = LOCK.lock().unwrap();
    check(ok)?;
    let dll = dir.join("pdfium.dll");
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS.txt"))
        .context("PDF 组件未配置，请运行 resources/runtime/Get-Pdfium.ps1")?;
    use std::os::windows::fs::OpenOptionsExt;
    let allowed = |expected: &str| {
        sums.lines()
            .any(|s| s.trim().eq_ignore_ascii_case(expected))
    };
    if runtime.as_ref().is_none_or(|r| r.path != dll) {
        let mut f = File::options()
            .read(true)
            .share_mode(1)
            .open(&dll)
            .context("缺少 pdfium.dll")?;
        let mut hash = Sha256::new();
        std::io::copy(&mut f, &mut hash)?;
        let expected = format!("{:x}  pdfium.dll", hash.finalize());
        ensure!(allowed(&expected), "PDFium SHA-256 校验失败");
        check(ok)?;
        let lib = unsafe { libloading::os::windows::Library::load_with_flags(&dll, 0x800)? };
        *runtime = Some(Runtime {
            path: dll,
            hash: expected,
            lib,
            _pin: f,
        });
    }
    let rt = runtime.as_ref().unwrap();
    ensure!(allowed(&rt.hash), "PDFium SHA-256 校验失败");
    let lib = &rt.lib;
    check(ok)?;
    let mut access = Access {
        len: file.seek(SeekFrom::End(0))?.try_into()?,
        read: block::<R>,
        param: (&mut file as *mut R).cast(),
    };
    unsafe {
        macro_rules! api {
            ($name:literal,$t:ty) => {
                *lib.get::<$t>($name.as_bytes())?
            };
        }
        let init = api!("FPDF_InitLibrary", unsafe extern "system" fn());
        let done = api!("FPDF_DestroyLibrary", unsafe extern "system" fn());
        let load = api!(
            "FPDF_LoadCustomDocument",
            unsafe extern "system" fn(*mut Access, Ptr) -> Ptr
        );
        let close = api!("FPDF_CloseDocument", unsafe extern "system" fn(Ptr));
        let count = api!("FPDF_GetPageCount", unsafe extern "system" fn(Ptr) -> i32);
        let get = api!("FPDF_LoadPage", unsafe extern "system" fn(Ptr, i32) -> Ptr);
        let release = api!("FPDF_ClosePage", unsafe extern "system" fn(Ptr));
        let width = api!("FPDF_GetPageWidthF", unsafe extern "system" fn(Ptr) -> f32);
        let height = api!("FPDF_GetPageHeightF", unsafe extern "system" fn(Ptr) -> f32);
        let create = api!(
            "FPDFBitmap_CreateEx",
            unsafe extern "system" fn(i32, i32, i32, Ptr, i32) -> Ptr
        );
        let destroy = api!("FPDFBitmap_Destroy", unsafe extern "system" fn(Ptr));
        let draw = api!(
            "FPDF_RenderPageBitmap",
            unsafe extern "system" fn(Ptr, Ptr, i32, i32, i32, i32, i32, i32)
        );
        init();
        let doc = load(&mut access, std::ptr::null_mut());
        let mut pg = std::ptr::null_mut();
        let result = (|| {
            ensure!(!doc.is_null(), "PDF 加密或损坏");
            let pages = count(doc);
            ensure!(pages > 0 && index < pages as u32, "页码无效");
            meta["pages"] = json!(pages);
            pg = get(doc, index as i32);
            ensure!(!pg.is_null(), "无法读取页面");
            let z = zoom.clamp(1., 8.) * 2.;
            let (w, h) = dims(
                (width(pg) * z).ceil() as _,
                (height(pg) * z).ceil() as _,
                8192,
            )?;
            check(ok)?;
            let mut data = vec![255u8; (w * h * 4) as usize];
            let bmp = create(w as _, h as _, 4, data.as_mut_ptr().cast(), (w * 4) as _);
            ensure!(!bmp.is_null(), "页面过大");
            draw(bmp, pg, 0, 0, w as _, h as _, 0, 0x10);
            destroy(bmp);
            check(ok)?;
            Ok((
                Img::ImageRgba8(image::RgbaImage::from_raw(w, h, data).context("页面错误")?),
                "RGB".into(),
            ))
        })();
        if !pg.is_null() {
            release(pg)
        }
        if !doc.is_null() {
            close(doc)
        }
        done();
        result
    }
}
