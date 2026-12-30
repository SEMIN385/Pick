use super::*;
use peek_core::{studio, Frame, Source};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::ipc::Response;
pub fn root() -> PathBuf {
    media::runtime()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned()
}
pub fn data() -> PathBuf {
    if !suffix().is_empty() {
        return peek_proto::preferences::directory();
    }
    root()
}
pub fn cache(src: &Source, kind: &str, value: Option<&[u8]>) -> anyhow::Result<Option<Vec<u8>>> {
    studio::cache(&data().join("cache"), &studio::key(&src.path, kind)?, value)
}
pub fn frame(
    src: &Source,
    first: bool,
    full: bool,
    page: u32,
    zoom: f32,
    ok: &dyn Fn() -> bool,
) -> anyhow::Result<Frame> {
    if let Some(f) = peek_core::desk::extra(src)? {
        return Ok(f);
    }
    if ["STEP", "IGES", "IGS"].contains(&src.format.as_str()) {
        if let Ok(Some(bytes)) = cache(src, "cad1", None) {
            return Ok(Frame {
                meta: json!({"mesh":true,"cached":true,"size":src.size,"format":src.format}),
                bytes,
            });
        }
    }
    if src.format == "C4D" {
        use std::io::Read;
        let mut head = [0; 16];
        fs::File::open(&src.path)?.read_exact(&mut head)?;
        if let Some(bytes) = shell_image(src.path.clone()) {
            return Ok(Frame {
                meta: json!({"mime":"image/png","mode":"Shell","format":"C4D","size":src.size}),
                bytes,
            });
        }
        return Ok(Frame {
            meta: json!({"card":format!("Cinema 4D\n未找到缩略图提供程序\n头部 {:02X?}",head),"format":"C4D","size":src.size}),
            bytes: vec![],
        });
    }
    peek_core::render(src, full, first, page, zoom, &media::runtime(), ok)
}
#[tauri::command]
pub async fn put_mesh(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let id = request
        .headers()
        .get("x-id")
        .and_then(|s| s.to_str().ok()?.parse().ok())
        .ok_or("id")?;
    let path = media::current(id)?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("binary".into());
    };
    let src = peek_core::inspect(path.as_ref()).map_err(|e| e.to_string())?;
    if !["STEP", "IGS", "IGES"].contains(&src.format.as_str()) || !bytes.starts_with(b"PKM1") {
        return Err("mesh".into());
    }
    if media::latest(id) {
        cache(&src, "cad1", Some(bytes)).map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[tauri::command]
pub async fn asset(id: u64, name: String, local: bool) -> Result<Response, String> {
    let current = media::current(id)?;
    let path = if local {
        let parent = Path::new(&current)
            .parent()
            .ok_or("目录")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if name.contains([':', '\\', '/'])
            || !["mtl", "png", "jpg", "jpeg", "webp", "bin"].contains(
                &name
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str(),
            )
        {
            return Err("仅允许同目录资源".into());
        }
        let file = parent
            .join(name.as_str())
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if file.parent() != Some(parent.as_path()) {
            return Err("目录越界".into());
        }
        file
    } else {
        if ![
            "scene.js",
            "occt-import-js.js",
            "occt-import-js.wasm",
            "cad-worker.js",
        ]
        .contains(&name.as_str())
        {
            return Err("未授权组件".into());
        }
        media::runtime().join(&name)
    };
    if path.metadata().map_err(|e| e.to_string())?.len() > 128 << 20 {
        return Err("资源过大".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if !local {
        let sums = fs::read_to_string(media::runtime().join("SHA256SUMS.txt"))
            .map_err(|e| e.to_string())?;
        let expected = format!("{:x}  {}", Sha256::digest(&bytes), name);
        if !sums.lines().any(|s| s.eq_ignore_ascii_case(&expected)) {
            return Err(format!("{name} 校验失败"));
        }
    }
    if !media::latest(id) {
        return Err("已取消".into());
    }
    Ok(Response::new(bytes))
}
pub fn shell_image(path: PathBuf) -> Option<Vec<u8>> {
    use std::sync::atomic::AtomicBool;
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::SeqCst) {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        use windows::{
            core::HSTRING,
            Win32::{Foundation::*, Graphics::Gdi::*, System::Com::*, UI::Shell::*},
        };
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() {
            let result = (|| {
                let factory: IShellItemImageFactory =
                    SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).ok()?;
                let bmp = factory
                    .GetImage(SIZE { cx: 768, cy: 768 }, SIIGBF_THUMBNAILONLY)
                    .ok()?;
                let output = (|| {
                    let mut obj = BITMAP::default();
                    GetObjectW(
                        bmp.into(),
                        std::mem::size_of::<BITMAP>() as _,
                        Some((&mut obj as *mut BITMAP).cast()),
                    );
                    let (w, h) = (obj.bmWidth, obj.bmHeight);
                    if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) {
                        return None;
                    }
                    let mut info = BITMAPINFO::default();
                    info.bmiHeader = BITMAPINFOHEADER {
                        biSize: 40,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        ..Default::default()
                    };
                    let mut img = image::RgbaImage::new(w as _, h as _);
                    let dc = GetDC(None);
                    let n = GetDIBits(
                        dc,
                        bmp,
                        0,
                        h as _,
                        Some(img.as_mut_ptr().cast()),
                        &mut info,
                        DIB_RGB_COLORS,
                    );
                    ReleaseDC(None, dc);
                    if n != h {
                        return None;
                    }
                    for p in img.pixels_mut() {
                        p.0.swap(0, 2);
                        p[3] = 255
                    }
                    let mut bytes = std::io::Cursor::new(vec![]);
                    img.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
                    Some(bytes.into_inner())
                })();
                let _ = DeleteObject(bmp.into());
                output
            })();
            CoUninitialize();
            let _ = tx.send(result);
        }
        BUSY.store(false, Ordering::SeqCst);
    });
    rx.recv_timeout(std::time::Duration::from_secs(2))
        .ok()
        .flatten()
}
