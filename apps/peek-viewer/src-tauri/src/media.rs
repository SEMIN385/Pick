#[path = "timing.rs"]
mod timing;
use super::*;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
};
use tauri::http::{Request, Response};
static GENERATION: AtomicU64 = AtomicU64::new(0);
static DECODER: Mutex<()> = Mutex::new(());
static CLIPS: Mutex<Vec<(u64, String)>> = Mutex::new(Vec::new());
pub fn clear_clips() {
    CLIPS.lock().unwrap().clear()
}
pub fn clip(id: u64, path: String) -> usize {
    let mut clips = CLIPS.lock().unwrap();
    clips.push((id, path));
    clips.len()
}
pub fn cancel() {
    clear_clips();
    GENERATION.fetch_add(1, Ordering::AcqRel);
}
pub fn current(id: u64) -> Result<String, String> {
    CURRENT
        .lock()
        .unwrap()
        .as_ref()
        .filter(|v| v.0 == id)
        .map(|v| v.1.clone())
        .ok_or("已取消".into())
}
pub fn runtime() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let base = exe.parent().unwrap();
    if base
        .parent()
        .and_then(|p| p.file_name())
        .is_some_and(|s| s == "target")
    {
        base.parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("resources/runtime")
    } else {
        base.join("resources/runtime")
    }
}
pub fn render(id: u64, full: bool, first: bool, page: u32, zoom: f32) -> Result<Vec<u8>, String> {
    let (path, generation) = {
        let c = CURRENT.lock().unwrap();
        let path = c.as_ref().filter(|v| v.0 == id).ok_or("已取消")?.1.clone();
        (path, GENERATION.fetch_add(1, Ordering::AcqRel) + 1)
    };
    let valid =
        || ID.load(Ordering::Acquire) == id && GENERATION.load(Ordering::Acquire) == generation;
    let _guard = DECODER.lock().unwrap();
    if !valid() {
        return Err("已取消".into());
    }
    let src = peek_core::inspect(path.as_ref()).map_err(|e| e.to_string())?;
    let mut frame =
        assets::frame(&src, first, full, page, zoom, &valid).map_err(|e| e.to_string())?;
    if frame.meta["video"] == true {
        frame.meta["period"] = serde_json::json!(timing::period(&src.path));
    }
    let mut packet = serde_json::to_vec(&frame.meta).unwrap();
    packet.push(b'\n');
    packet.extend_from_slice(&frame.bytes);
    if !valid() {
        return Err("已取消".into());
    }
    Ok(packet)
}
#[tauri::command]
pub async fn preview(
    id: u64,
    full: bool,
    first: bool,
    page: u32,
    zoom: f32,
) -> Result<tauri::ipc::Response, String> {
    type Job = (
        u64,
        bool,
        bool,
        u32,
        f32,
        tokio::sync::oneshot::Sender<Result<Vec<u8>, String>>,
    );
    static SLOT: Mutex<Option<Job>> = Mutex::new(None);
    static WAIT: std::sync::Condvar = std::sync::Condvar::new();
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        std::thread::spawn(|| loop {
            let (i, f, t, p, z, reply) = WAIT
                .wait_while(SLOT.lock().unwrap(), |x| x.is_none())
                .unwrap()
                .take()
                .unwrap();
            let _ = reply.send(render(i, f, t, p, z));
        });
    });
    let (tx, rx) = tokio::sync::oneshot::channel();
    {
        let mut slot = SLOT.lock().unwrap();
        if !latest(id) {
            return Err("已取消".into());
        }
        GENERATION.fetch_add(1, Ordering::AcqRel);
        *slot = Some((id, full, first, page, zoom, tx));
        WAIT.notify_one();
    }
    rx.await
        .map_err(|_| "已取消".to_string())?
        .map(tauri::ipc::Response::new)
}
#[tauri::command]
pub fn latest(id: u64) -> bool {
    current(id).is_ok()
}
#[tauri::command]
pub fn external(id: u64, reveal: bool) -> Result<(), String> {
    let path = current(id)?;
    if reveal {
        let exe =
            PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?).join("explorer.exe");
        std::process::Command::new(exe)
            .args(["/select,", &path])
            .spawn()
            .map_err(|e| e.to_string())?;
    } else {
        use windows::{
            core::{w, HSTRING},
            Win32::UI::Shell::ShellExecuteW,
        };
        let ext = std::path::Path::new(&path)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !"jpg jpeg png webp avif gif bmp tif tiff ico svg psd psb ai pdf cr3 arw nef dng raf orf mp4 mov webm hdr exr blend c4d obj fbx gltf glb ply stl stp step igs iges vectorcraft md json toml yaml txt log rs ts css html htm zip 7z ttf otf woff2".split_whitespace().any(|e|e==ext){return Err("此扩展名不允许直接打开".into())}
        if unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &HSTRING::from(path),
                None,
                None,
                SW_SHOWNORMAL,
            )
        }
        .0 as isize
            <= 32
        {
            return Err("无法打开默认程序".into());
        }
    }
    Ok(())
}
pub fn stream(req: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let fail = |s: u16| Response::builder().status(s).body(vec![]).unwrap();
    if !matches!(req.method().as_str(), "GET" | "HEAD") {
        return fail(405);
    }
    let mut parts = req.uri().path().trim_start_matches('/').split('/');
    let Ok(id) = parts.next().unwrap_or("").parse() else {
        return fail(404);
    };
    let Ok(path) = current(id) else {
        return fail(410);
    };
    let path = if let Some(k) = parts.next() {
        let Some(i) = k.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) else {
            return fail(404);
        };
        let clips = CLIPS.lock().unwrap();
        let Some((_, s)) = clips.get(i).filter(|c| c.0 == id) else {
            return fail(410);
        };
        s.clone()
    } else {
        path
    };
    let Ok(src) = peek_core::inspect(path.as_ref()) else {
        return fail(404);
    };
    if src.kind != peek_core::PreviewKind::Video {
        return fail(415);
    }
    let mime = match src.format.as_str() {
        "MOV" => "video/quicktime",
        "WebM" => "video/webm",
        _ => "video/mp4",
    };
    let header = req.headers().get("range").and_then(|s| s.to_str().ok());
    let mut r = Response::builder()
        .header("Content-Type", mime)
        .header("Access-Control-Allow-Origin", "*")
        .header("Accept-Ranges", "bytes")
        .header("Cache-Control", "no-store");
    if req.method() == "HEAD" {
        return r.header("Content-Length", src.size).body(vec![]).unwrap();
    }
    let Some((a, b)) = peek_core::range(header, src.size) else {
        return r
            .status(416)
            .header("Content-Range", format!("bytes */{}", src.size))
            .body(vec![])
            .unwrap();
    };
    let mut data = vec![0; (b - a + 1) as usize];
    let Ok(mut f) = File::open(path) else {
        return fail(404);
    };
    if f.seek(SeekFrom::Start(a))
        .and_then(|_| f.read_exact(&mut data))
        .is_err()
        || !latest(id)
    {
        return fail(410);
    }
    r = r
        .status(206)
        .header("Content-Range", format!("bytes {a}-{b}/{}", src.size))
        .header("Content-Length", data.len());
    r.body(data).unwrap()
}
