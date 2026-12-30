#![windows_subsystem = "windows"]
mod assets;
mod desk;
mod html;
mod media;
mod settings;
mod thumb;
use peek_proto::{DaemonToViewer as D, ViewerToDaemon as V, *};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
use tauri::{Emitter, Manager};
use windows::Win32::UI::WindowsAndMessaging::*;
static ASLEEP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ID: AtomicU64 = AtomicU64::new(0);
static CURRENT: Mutex<Option<(u64, String)>> = Mutex::new(None);
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
static PIPE: Mutex<Option<UnboundedSender<V>>> = Mutex::new(None);
fn notify(msg: V) {
    if let Some(tx) = PIPE.lock().unwrap().as_ref() {
        let _ = tx.send(msg);
    }
}
fn open_pipe() -> std::io::Result<std::sync::mpsc::Receiver<String>> {
    let (_, name) = names(&suffix()).map_err(std::io::Error::other)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()?;
    let client = {
        let _enter = rt.enter();
        tokio::net::windows::named_pipe::ClientOptions::new().open(name)?
    };
    let (tx, mut rx) = unbounded_channel::<V>();
    let (data, read) = std::sync::mpsc::channel();
    *PIPE.lock().unwrap() = Some(tx);
    std::thread::spawn(move || {
        rt.block_on(async move{
 use tokio::io::{AsyncBufReadExt,AsyncWriteExt};
 let (r,mut w)=tokio::io::split(client);
 let mut lines=tokio::io::BufReader::new(r).lines();
 loop{
 tokio::select!{
 event=rx.recv()=>if let Some(m)=event{if w.write_all(line(&m).as_bytes()).await.is_err()||matches!(m,V::Closed){break}}else{break},
 msg=lines.next_line()=>if let Ok(Some(s))=msg{if data.send(s).is_err(){break}}else{break}
 }
 }
 })
    });
    Ok(read)
}
fn memory_mode(window: &tauri::WebviewWindow, id: u64, active: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use wv_core::Interface;
    let _ = window.with_webview(move |web| unsafe {
        if ID.load(Ordering::Acquire) != id {
            return;
        }
        let ctl = web.controller();
        if let Ok(v) = ctl.CoreWebView2() {
            if active {
                if let Ok(api) = v.cast::<ICoreWebView2_3>() {
                    let _ = api.Resume();
                }
            }
            let _ = ctl.SetIsVisible(active);
            if let Ok(api) = v.cast::<ICoreWebView2_19>() {
                let _ = api.SetMemoryUsageTargetLevel(if active {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                });
            }
            if !active {
                if let Ok(api) = v.cast::<ICoreWebView2_3>() {
                    let handler =
                        webview2_com::TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                    let _ = api.TrySuspend(&handler);
                }
            }
        }
    });
}
fn switch(id: u64, path: Option<String>) {
    let mut c = CURRENT.lock().unwrap();
    html::revoke();
    media::cancel();
    ID.store(id, Ordering::Release);
    *c = path.map(|p| (id, p));
}
#[tauri::command]
fn start(window: tauri::WebviewWindow) -> Result<(), String> {
    if PIPE.lock().unwrap().is_some() {
        return Ok(());
    }
    let f = open_pipe().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        notify(V::Ready);
        for s in f {
            let Ok(msg) = serde_json::from_str::<D>(&s) else {
                continue;
            };
            match &msg {
                D::OpenOrSwitch {
                    request_id, path, ..
                } => {
                    switch(*request_id, Some(path.clone()));
                    if ASLEEP.swap(false, Ordering::AcqRel) {
                        memory_mode(&window, *request_id, true);
                    }
                }
                D::Reveal(id) => {
                    present(*id);
                    continue;
                }
                D::Rect([x, y, a, b]) => {
                    unsafe {
                        let _ = SetWindowPos(
                            windows::Win32::Foundation::HWND(VIEW.load(Ordering::Acquire) as _),
                            None,
                            *x,
                            *y,
                            *a,
                            *b,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    continue;
                }
                D::Hide { request_id } => {
                    switch(*request_id, None);
                    hide_native(&window, *request_id);
                    warm_trim(*request_id);
                    notify(V::Hidden(*request_id));
                }
                D::Drain(id) => {
                    // The daemon has sealed this slot. Release the WebView2 browser
                    // first, leaving the control pipe alive during its async shutdown.
                    let id = *id;
                    let _ = window.with_webview(move |view| unsafe {
                        if ID.load(Ordering::Acquire) == id && CURRENT.lock().unwrap().is_none() {
                            let _ = view.controller().Close();
                        }
                    });
                    continue;
                }
                D::Shutdown => break,
                _ => {}
            }
            let _ = window.emit("control", msg);
        }
        notify(V::Closed);
        window.app_handle().exit(0);
    });
    Ok(())
}
// Match SWP_SHOWWINDOW directly, regardless of the framework's cached visibility.
fn hide_native(window: &tauri::WebviewWindow, id: u64) {
    if ID.load(Ordering::Acquire) != id {
        return;
    }
    let hwnd = windows::Win32::Foundation::HWND(VIEW.load(Ordering::Acquire) as _);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_NOTOPMOST),
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        );
        if IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        if IsWindowVisible(hwnd).as_bool() && ID.load(Ordering::Acquire) == id {
            window.app_handle().exit(0);
        }
    }
}
#[tauri::command]
fn hidden(window: tauri::WebviewWindow, id: u64) {
    if ID.load(Ordering::Acquire) != id {
        return;
    }
    hide_native(&window, id);
    if media::latest(id) {
        return;
    }
    ASLEEP.store(true, Ordering::Release);
    memory_mode(&window, id, false);
    trim_after(id, false);
}
#[tauri::command]
fn dismiss(window: tauri::WebviewWindow, id: u64) {
    {
        let mut c = CURRENT.lock().unwrap();
        if ID.load(Ordering::Acquire) != id {
            return;
        }
        html::revoke();
        media::cancel();
        *c = None;
    }
    hide_native(&window, id);
    notify(V::Hidden(id));
    if window.emit("control", D::Hide { request_id: id }).is_err() {
        window.app_handle().exit(0);
    }
}
#[tauri::command]
fn drag(window: tauri::WebviewWindow) {
    let _ = window.start_dragging();
}
#[tauri::command]
fn theme(dark: bool) {
    notify(V::Theme(dark))
}
fn headless() -> std::io::Result<()> {
    let f = open_pipe()?;
    notify(V::Ready);
    for s in f {
        match serde_json::from_str::<D>(&s)? {
            D::OpenOrSwitch {
                request_id: id,
                path,
                ..
            } => {
                switch(id, Some(path.clone()));
                std::thread::spawn(move || {
                    if let Ok(bytes) = media::render(id, false, false, 0, 1.) {
                        let Some(n) = bytes.iter().position(|&b| b == 10) else {
                            return;
                        };
                        let mut state = CURRENT.lock().unwrap();
                        if let Some((i, _)) = state.as_mut() {
                            if *i == id {
                                let hash = sha256(&bytes[n + 1..]);
                                notify(V::Presented(id, format!("{path}|{hash}")));
                            }
                        }
                    }
                });
            }
            D::Hide { request_id } => {
                switch(request_id, None);
                notify(V::Hidden(request_id))
            }
            D::Shutdown => break,
            _ => {}
        }
    }
    notify(V::Closed);
    Ok(())
}
fn sha256(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(data))
}
static VIEW: AtomicU64 = AtomicU64::new(0);
unsafe extern "system" fn foreground(
    _: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    _: u32,
    h: windows::Win32::Foundation::HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    use windows::Win32::{Foundation::*, System::Threading::*};
    let v = HWND(VIEW.load(Ordering::Acquire) as _);
    if v == h || v.0.is_null() || !IsWindowVisible(v).as_bool() {
        return;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    let mut buf = [0; 1024];
    let mut n = 1024;
    if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
        let ok = QueryFullProcessImageNameW(
            p,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut n,
        )
        .is_ok();
        let _ = CloseHandle(p);
        if ok {
            let path = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
            if path.ends_with(r"\explorer.exe") || path.ends_with(r"\rustyfiles.exe") {
                return;
            }
        }
    }
    let _ = SetWindowPos(
        v,
        Some(HWND_NOTOPMOST),
        0,
        0,
        0,
        0,
        SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
    );
}
#[tauri::command]
fn probe(id: u64, detail: String) {
    if !suffix().is_empty() && media::latest(id) && detail.len() < 4096 {
        notify(V::Presented(id, detail))
    }
}
#[tauri::command]
fn testing() -> bool {
    !suffix().is_empty()
}

#[tauri::command]
fn present(id: u64) {
    if !media::latest(id) {
        return;
    }
    let h = VIEW.load(Ordering::Acquire);
    unsafe {
        let _ = SetWindowPos(
            windows::Win32::Foundation::HWND(h as _),
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE,
        );
    }
    notify(V::Shown(id, h));
}
// A short switch may leave an entire browser process tree resident.
// Return cold pages on the first hide of a burst, retaining the renderer,
// GL context and decoded assets. Deeper sleep remains on its own timer.
static LAST_TRIM: Mutex<Option<std::time::Instant>> = Mutex::new(None);
fn warm_trim(id: u64) {
    let last = LAST_TRIM.lock().unwrap();
    if last.is_some_and(|t| t.elapsed().as_millis() < 1500) {
        return;
    }
    drop(last);
    trim_after(id, true);
}
fn trim_after(id: u64, warm: bool) {
    std::thread::spawn(move || unsafe {
        use windows::Win32::{
            Foundation::*,
            System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*},
        };
        if !warm {
            std::thread::sleep(std::time::Duration::from_millis(240));
        }
        if ID.load(Ordering::Acquire) != id || CURRENT.lock().unwrap().is_some() {
            return;
        }
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as _,
            ..Default::default()
        };
        let mut ok = Process32FirstW(s, &mut e);
        let mut list = vec![];
        while ok.is_ok() {
            if String::from_utf16_lossy(&e.szExeFile)
                .trim_end_matches('\0')
                .eq_ignore_ascii_case("msedgewebview2.exe")
            {
                list.push((e.th32ParentProcessID, e.th32ProcessID));
            }
            ok = Process32NextW(s, &mut e);
        }
        let _ = CloseHandle(s);
        let mut owned = vec![std::process::id()];
        for _ in 0..5 {
            for &(parent, pid) in &list {
                if owned.contains(&parent) && !owned.contains(&pid) {
                    owned.push(pid)
                }
            }
        }
        let mut returned = false;
        for pid in owned.into_iter().rev() {
            if ID.load(Ordering::Acquire) != id {
                return;
            }
            if let Ok(h) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, false, pid) {
                let ok = EmptyWorkingSet(h).is_ok();
                returned |= ok && pid != std::process::id();
                let _ = CloseHandle(h);
            }
        }
        // Don't debounce cancelled sweeps. The next hide may be the last
        // chance to release unused browser pages before a burst of 2D work.
        if warm && returned {
            *LAST_TRIM.lock().unwrap() = Some(std::time::Instant::now());
        }
    });
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--thumb-stream") {
        if thumb::run().is_err() {
            std::process::exit(2)
        }
        return;
    }
    if !std::env::args().any(|a| a == "--managed") {
        return;
    }
    if !suffix().is_empty() && std::env::args().any(|a| a == "--headless") {
        let _ = headless();
        return;
    }
    std::env::set_var(
        "WEBVIEW2_USER_DATA_FOLDER",
        assets::data().join("cache/WebView2"),
    );
    std::env::set_var(
        "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
        "--disable-backgrounding-occluded-windows --disable-renderer-backgrounding",
    );
    tauri::Builder::default()
        .invoke_system(include_str!("bridge.js"))
        .setup(|app| {
            let window = app.get_webview_window("main").unwrap();
            if let Some(icon)=app.default_window_icon(){ window.set_icon(icon.clone())?; }
            window.with_webview(|web| unsafe {
                use webview2_com::Microsoft::Web::WebView2::Win32::*;
                use wv_core::Interface;
                if let Ok(core) = web.controller().CoreWebView2() {
                    if let Ok(api) = core.cast::<ICoreWebView2_19>() {
                        let _ = api
                            .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
                    }
                }
            })?;
            if !suffix().is_empty() {
                let _ = window.set_size(tauri::LogicalSize::new(500., 360.));
                let _ = window.set_position(tauri::PhysicalPosition::new(12, 12));
            }
            window.with_webview(|web| unsafe {
                if let Ok(v) = web.controller().CoreWebView2() {
                    let _ = html::install(v, web.environment());
                }
            })?;
            round_window(windows::Win32::Foundation::HWND(window.hwnd()?.0));
            VIEW.store(window.hwnd()?.0 as u64, Ordering::Release);
            unsafe {
                windows::Win32::UI::Accessibility::SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(foreground),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                if let Some(v) = w.get_webview_window("main") {
                    dismiss(v, ID.load(Ordering::Acquire));
                }
            }
        })
        .register_asynchronous_uri_scheme_protocol("media", |_, req, res| {
            tauri::async_runtime::spawn_blocking(move || res.respond(media::stream(req)));
        })
        .invoke_handler(tauri::generate_handler![
            start,
            present,
            html::page_url,
            html::source_text,
            html::invalidate,
            hidden,
            dismiss,
            theme,
            drag,
            probe,
            testing,
            settings::settings, settings::preferences, settings::language, settings::pick_exe,
            desk::targets,
            desk::launch,
            desk::choose,
            desk::folder,
            desk::wall,
            desk::tile,
            desk::save_tile,
            assets::put_mesh,
            assets::asset,
            media::preview,
            media::external,
            media::latest
        ])
        .run(tauri::generate_context!())
        .expect("viewer runtime");
}
