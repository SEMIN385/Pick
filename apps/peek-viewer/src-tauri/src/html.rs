use super::*;
use std::{
    io::Read,
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use webview2_com::{
    take_pwstr, Microsoft::Web::WebView2::Win32::*, NavigationStartingEventHandler,
    WebResourceRequestedEventHandler,
};
use wv_core::{w, Interface};
#[derive(Clone)]
struct Session {
    id: u64,
    base: String,
    root: PathBuf,
    online: bool,
}
static ACTIVE: Mutex<Option<Session>> = Mutex::new(None);
static INSTALLED: AtomicBool = AtomicBool::new(false);
pub fn revoke() {
    ACTIVE.lock().unwrap().take();
}
#[tauri::command]
pub fn invalidate(id: u64) {
    let mut s = ACTIVE.lock().unwrap();
    if s.as_ref().is_some_and(|v| v.id == id) {
        s.take();
    }
}
#[tauri::command]
pub fn page_url(id: u64, online: bool) -> Result<String, String> {
    if !INSTALLED.load(Ordering::Acquire) {
        return Err("隔离策略未就绪".into());
    }
    let current = CURRENT.lock().unwrap();
    let p = Path::new(&current.as_ref().filter(|v| v.0 == id).ok_or("已取消")?.1);
    if !p
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
    {
        return Err("格式".into());
    }
    let root = p
        .parent()
        .ok_or("目录")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let token = uuid::Uuid::new_v4().simple().to_string();
    let base = format!("http://{token}.peek-html.localhost/{token}/");
    let mut url = tauri::Url::parse(&base).unwrap();
    url.path_segments_mut()
        .unwrap()
        .pop_if_empty()
        .push(p.file_name().unwrap().to_str().ok_or("文件名")?);
    *ACTIVE.lock().unwrap() = Some(Session {
        id,
        base,
        root,
        online,
    });
    Ok(url.to_string())
}
fn resource(s: &Session, tail: &str) -> Option<(&'static str, Vec<u8>)> {
    let raw = tail.split(['?', '#']).next()?;
    let mut p = s.root.clone();
    for part in raw.split('/') {
        let v = percent_encoding::percent_decode_str(part)
            .decode_utf8()
            .ok()?;
        if v.is_empty()
            || v.starts_with('.')
            || v.ends_with(['.', ' '])
            || v.contains([':', '\\', '/', '\0'])
        {
            return None;
        }
        p.push(v.as_ref());
        if std::os::windows::fs::MetadataExt::file_attributes(&p.symlink_metadata().ok()?) & 0x400
            != 0
        {
            return None;
        }
    }
    let mime = match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "wasm" => "application/wasm",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "otf" => "font/otf",
        "ttf" => "font/ttf",
        "bin" => "application/octet-stream",
        _ => return None,
    };
    if !p.canonicalize().ok()?.starts_with(&s.root) {
        return None;
    }
    let f = std::fs::File::open(p).ok()?;
    use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};
    let mut buf = vec![0; 32768];
    let n = unsafe {
        GetFinalPathNameByHandleW(HANDLE(f.as_raw_handle()), &mut buf, Default::default())
    } as usize;
    if n == 0
        || n >= buf.len()
        || !Path::new(&String::from_utf16(&buf[..n]).ok()?).starts_with(&s.root)
    {
        return None;
    }
    let mut b = Vec::new();
    f.take((64 << 20) + 1).read_to_end(&mut b).ok()?;
    if b.len() > 64 << 20
        || !ACTIVE
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|a| a.base == s.base)
    {
        return None;
    }
    Some((mime, b))
}
pub unsafe fn install(v: ICoreWebView2, env: ICoreWebView2Environment) -> wv_core::Result<()> {
    v.cast::<ICoreWebView2_19>()?
        .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)?;
    let mut token = 0;
    v.add_FrameNavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(|_, event| {
            if let Some(e) = event {
                let mut p = wv_core::PWSTR::null();
                e.Uri(&mut p)?;
                let url = take_pwstr(p);
                if url != "about:blank"
                    && !ACTIVE
                        .lock()
                        .unwrap()
                        .as_ref()
                        .is_some_and(|s| url.starts_with(&s.base))
                {
                    e.SetCancel(true)?
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    v.cast::<ICoreWebView2_22>()?
        .AddWebResourceRequestedFilterWithRequestSourceKinds(
            w!("*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        )?;
    v.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move|_,event|{
 let Some(e)=event else{return Ok(())};
 let req=e.Request()?;let mut p=wv_core::PWSTR::null();req.Uri(&mut p)?;let url=take_pwstr(p);
 if !url.starts_with("http://")&&!url.starts_with("https://"){return Ok(())}
 let local=["http://tauri.localhost/","http://ipc.localhost/","http://media.localhost/"];
 if local.iter().any(|v|url.starts_with(v)){return Ok(())}
 let session=ACTIVE.lock().unwrap().clone();
 let mut response=None;
 let mut net="";
 if let Some(s)=session{
 if let Some(tail)=url.strip_prefix(&s.base){
 req.Method(&mut p)?;if take_pwstr(p)=="GET"{response=resource(&s,tail);}
 if s.online{net=" https: http:"}
 }else if s.online&&!url.contains(".localhost"){return Ok(())}
 }
 if !suffix().is_empty(){use std::io::Write;if let Ok(mut f)=std::fs::OpenOptions::new().append(true).create(true).open("page.log"){let _=writeln!(f,"{} {}",url.split('/').last().unwrap_or_default(),response.is_some());}}
 let r=if let Some((mime,body))=response{
 let h=format!("Content-Type: {mime}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nPermissions-Policy: camera=(), microphone=(), geolocation=(), usb=(), payment=()\r\nContent-Security-Policy: default-src 'self' blob: data:{net}; connect-src 'self' data: blob:{net}; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval' blob:{net}; style-src 'self' 'unsafe-inline'{net}; frame-src 'none'; worker-src blob:; object-src 'none'; form-action 'none'; base-uri 'self'; frame-ancestors http://tauri.localhost\r\n");
 let mut body=body;
 if mime.starts_with("text/html"){body.extend_from_slice(br#"<script>addEventListener('keydown',e=>{if(!e.ctrlKey&&!e.altKey&&!e.metaKey&&!e.target.closest?.('input,textarea,[contenteditable]')){if(e.code==='KeyV')parent.postMessage('peek:v','http://tauri.localhost');if(e.code==='Escape')parent.postMessage('peek:esc','http://tauri.localhost')}},true)</script>"#);}
 let stream=web_win::Win32::UI::Shell::SHCreateMemStream(Some(&body));
 env.CreateWebResourceResponse(stream.as_ref(),200,w!("OK"),&wv_core::HSTRING::from(h))?
 }else{env.CreateWebResourceResponse(None,403,w!("Forbidden"),w!("Cache-Control: no-store\r\n"))?};
 e.SetResponse(&r)?;Ok(())})),&mut token)?;
    INSTALLED.store(true, Ordering::Release);
    Ok(())
}

#[tauri::command]
pub fn source_text(id: u64) -> Result<String, String> {
    let p = media::current(id)?;
    if !Path::new(&p)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("htm") || e.eq_ignore_ascii_case("html"))
    {
        return Err("格式".into());
    }
    let mut b = vec![];
    std::fs::File::open(p)
        .and_then(|f| f.take((64 << 20) + 1).read_to_end(&mut b))
        .map_err(|e| e.to_string())?;
    if b.len() > 64 << 20 || !media::latest(id) {
        return Err("源码超过 64 MiB 或已切换".into());
    }
    Ok(String::from_utf8_lossy(&b).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_session() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../sandbox/oss-tests/fixtures/canvas/index.html")
            .canonicalize()
            .unwrap();
        let path = p.to_str().unwrap().to_owned();
        switch(101, Some(path.clone()));
        INSTALLED.store(true, Ordering::Release);
        let u = page_url(101, false).unwrap();
        let s = ACTIVE.lock().unwrap().clone().unwrap();
        assert!(u.starts_with(&s.base) && !s.online);
        for unsafe_name in [
            "../sample.txt",
            "%2e%2e/data.json",
            "..%5cdata.json",
            &format!("{}:/x.png", 'C'),
            "/data.json",
            "data.json:other",
            "%00.png",
        ] {
            assert!(resource(&s, unsafe_name).is_none());
        }
        assert!(resource(&s, "index.html").unwrap().1.len() > 2 << 20);
        invalidate(101);
        assert!(resource(&s, "data.json").is_none());
        assert_ne!(page_url(101, false).unwrap(), u);
        let next = ACTIVE.lock().unwrap().clone().unwrap();
        switch(102, None);
        assert!(resource(&next, "sprite.png").is_none());
        assert!(page_url(101, true).is_err());
    }
}
