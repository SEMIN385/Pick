use super::{Event, Tx};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{sync_channel, SyncSender},
    OnceLock,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*, Variant::*},
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};
pub static VISIBLE: AtomicBool = AtomicBool::new(false);
static TX: OnceLock<Tx> = OnceLock::new();
type Input = (isize, bool, bool, bool, std::time::Instant);
static KEYS: OnceLock<SyncSender<Input>> = OnceLock::new();
pub static VIEWER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static MEASURING: AtomicBool = AtomicBool::new(false);
static TRAY: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
pub fn cleanup() {
    let h = TRAY.swap(0, Ordering::AcqRel);
    if h != 0 {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &icon(HWND(h as _)));
        }
    }
}
static HELD: AtomicBool = AtomicBool::new(false);
unsafe fn class(h: HWND) -> String {
    let mut b = [0; 128];
    let n = GetClassNameW(h, &mut b);
    String::from_utf16_lossy(&b[..n as usize])
}
unsafe extern "system" fn key(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n == 0 && !MEASURING.load(Ordering::Relaxed) {
        let data = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let esc = data.vkCode == 27;
        if data.vkCode == 32 && w.0 as u32 == WM_KEYUP {
            HELD.store(false, Ordering::Relaxed)
        }
        let arrow = matches!(data.vkCode, 37..=40) && VISIBLE.load(Ordering::Acquire);
        if (esc || data.vkCode == 32 || arrow)
            && w.0 as u32 == WM_KEYDOWN
            && [16, 17, 18, 91, 92]
                .iter()
                .all(|&k| GetAsyncKeyState(k) >= 0)
        {
            let h = GetForegroundWindow();
            let injected = data.flags.contains(LLKHF_INJECTED);
            if esc && !injected && VISIBLE.load(Ordering::Acquire) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid != VIEWER.load(Ordering::Relaxed) {
                    let _ = TX.get().unwrap().send(Event::Hide);
                }
            } else if !esc && (arrow || !HELD.swap(true, Ordering::Relaxed)) {
                let name = class(h);
                let shell = matches!(name.as_str(), "CabinetWClass" | "Progman" | "WorkerW");
                if (shell && !arrow && !injected) || (!shell && rusty_title(h)) {
                    let _ = KEYS.get().unwrap().try_send((
                        h.0 as _,
                        name != "CabinetWClass",
                        !shell,
                        arrow,
                        std::time::Instant::now(),
                    ));
                }
            }
        }
    }
    CallNextHookEx(None, n, w, l)
}
unsafe fn selected(ui: &IUIAutomation, h: HWND, desktop: bool) -> Option<String> {
    if h != GetForegroundWindow() {
        return None;
    }
    let mut el = ui.GetFocusedElement().ok()?;
    let walk = ui.ControlViewWalker().ok()?;
    let mut item = false;
    for _ in 0..12 {
        let k = el.CurrentControlType().ok()?;
        if [
            UIA_EditControlTypeId,
            UIA_ComboBoxControlTypeId,
            UIA_DocumentControlTypeId,
            UIA_ToolBarControlTypeId,
        ]
        .contains(&k)
        {
            return None;
        }
        if k == UIA_ListItemControlTypeId
            || k == UIA_DataItemControlTypeId
            || k == UIA_ListControlTypeId
        {
            item = true;
            break;
        }
        el = walk.GetParentElement(&el).ok()?;
    }
    if !item {
        return None;
    }
    let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
    let disp = if desktop {
        all.FindWindowSW(
            &VARIANT::from(0i32),
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut 0,
            SWFO_NEEDDISPATCH,
        )
        .ok()?
    } else {
        (0..all.Count().ok()?).find_map(|i| {
            let d = all.Item(&VARIANT::from(i)).ok()?;
            let b: IWebBrowser2 = d.cast().ok()?;
            (b.HWND().ok()?.0 == h.0 as isize).then_some(d)
        })?
    };
    let browser: IShellBrowser = disp
        .cast::<IServiceProvider>()
        .ok()?
        .QueryService(&SID_STopLevelBrowser)
        .ok()?;
    let view: IFolderView2 = browser.QueryActiveShellView().ok()?.cast().ok()?;
    let p = view
        .GetSelection(false)
        .ok()?
        .GetItemAt(0)
        .ok()?
        .GetDisplayName(SIGDN_FILESYSPATH)
        .ok()?;
    let path = p.to_string().ok();
    CoTaskMemFree(Some(p.0.cast()));
    path.filter(|s| GetForegroundWindow() == h && std::path::Path::new(s).is_file())
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_APP + 1 && l.0 as u32 == WM_RBUTTONUP {
        if let Ok(menu) = CreatePopupMenu() {
            let zh=peek_proto::preferences::chinese();
            let status = if VISIBLE.load(Ordering::Relaxed) {
                if zh {w!("Pick · 预览中")}else{w!("Pick · Previewing")}
            } else {
                if zh {w!("Pick · 待机")}else{w!("Pick · Idle")}
            };
            let _ = AppendMenuW(menu, MF_GRAYED, 0, status);
            for (i, title) in [
                (5,if zh {w!("English")}else{w!("简体中文")}),
                (1, if zh {w!("切换 Mist / Graphite")}else{w!("Switch Mist / Graphite")}),
                (2, if zh {w!("立即回收视口")}else{w!("Release viewers")}),
                (4, if zh {w!("设置与系统缩略图")}else{w!("Settings & thumbnails")}),
                (3, if zh {w!("退出")}else{w!("Exit")}),
            ] {
                let _ = AppendMenuW(menu, MF_STRING, i, title);
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(h);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                h,
                None,
            )
            .0;
            let _ = DestroyMenu(menu);
            let e = match id {
                5=>{if peek_proto::preferences::set_language(if zh {"en-US"}else{"zh-CN"}).is_err(){return LRESULT(0)} Event::Language(zh)},
                4 => Event::Path(false, "::settings".into()),
                1 => Event::Theme,
                2 => Event::Recycle,
                3 => {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &icon(h));
                    Event::Exit
                }
                _ => return LRESULT(0),
            };
            let _ = TX.get().unwrap().send(e);
        }
        return LRESULT(0);
    }
    DefWindowProcW(h, m, w, l)
}
unsafe fn logo() -> HICON {
    let n=GetSystemMetrics(SM_CXSMICON).max(16);
    let module=HINSTANCE(GetModuleHandleW(None).unwrap().0);
    let handle=LoadImageW(Some(module),IDI_APPLICATION,IMAGE_ICON,n,n,LR_SHARED).unwrap_or_default();
    HICON(handle.0)
}
unsafe fn icon(h: HWND) -> NOTIFYICONDATAW {
    let mut d = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as _,
        hWnd: h,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_APP + 1,
        hIcon: logo(),
        ..Default::default()
    };
    d.szTip[..4].copy_from_slice(&"Pick".encode_utf16().collect::<Vec<_>>());
    d
}
pub unsafe fn run(tx: Tx) {
    let _ = TX.set(tx.clone());
    let (t, r) = sync_channel::<Input>(16);
    let _ = KEYS.set(t);
    std::thread::spawn(move || {
        let mut ui = None;
        while let Ok(mut event) = r.recv() {
            if event.2 {
                std::thread::sleep(std::time::Duration::from_millis(24));
                while let Ok(next) = r.try_recv() {
                    event = next;
                }
            }
            let (h, d, rf, arrow, when) = event;
            if rf {
                if received(when) || !rusty_exe(HWND(h as _)) {
                    continue;
                }

                if arrow && !VISIBLE.load(Ordering::Acquire) {
                    continue;
                }
            }
            if ui.is_none() {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return;
                }
                ui = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
            }
            if rf {
                let path = ui.as_ref().and_then(|u| rusty_selection(u, HWND(h as _)));
                if let Some(p) = path {
                    if !received(when) && GetForegroundWindow().0 as isize == h {
                        let _ = tx.send(Event::Path(!arrow, p));
                    }
                }
                continue;
            }
            if let Some(p) = ui.as_ref().and_then(|u| selected(u, HWND(h as _), d)) {
                let _ = tx.send(Event::Path(true, p));
            }
        }
    });
    let inst = HINSTANCE(GetModuleHandleW(None).unwrap().0);
    let name = w!("PickTray");
    RegisterClassW(&WNDCLASSW {
        hIcon: logo(),
        hInstance: inst,
        lpszClassName: name,
        lpfnWndProc: Some(proc),
        ..Default::default()
    });
    let h = CreateWindowExW(
        Default::default(),
        name,
        name,
        WS_OVERLAPPED,
        0,
        0,
        0,
        0,
        None,
        None,
        Some(inst),
        None,
    )
    .unwrap();
    MEASURING.store(!peek_proto::suffix().is_empty(), Ordering::Release);
    TRAY.store(h.0 as isize, Ordering::Release);
    let tray = Shell_NotifyIconW(NIM_ADD, &icon(h));
    let _hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), Some(inst), 0);
    if !peek_proto::suffix().is_empty() {
        let _ = std::fs::write(
            "shell-status",
            format!(
                "tray={} hook={}",
                tray.as_bool() && !logo().0.is_null(),
                _hook.is_ok()
            ),
        );
    }
    super::trim();
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
        DispatchMessageW(&msg);
    }
}

static LAST_PIPE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
pub fn pipe_received() {
    *LAST_PIPE.lock().unwrap() = Some(std::time::Instant::now())
}
fn received(t: std::time::Instant) -> bool {
    LAST_PIPE.lock().unwrap().is_some_and(|x| x >= t)
}
unsafe fn rusty_title(h: HWND) -> bool {
    let mut title = [0u16; 512];
    let n = GetWindowTextW(h, &mut title);
    String::from_utf16_lossy(&title[..n as usize]).ends_with(" - rustyfiles")
}
unsafe fn rusty_exe(h: HWND) -> bool {
    use windows::Win32::System::Threading::*;
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return false;
    };
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    let ok =
        QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
    let _ = CloseHandle(p);
    ok && String::from_utf16_lossy(&b[..n as usize])
        .to_ascii_lowercase()
        .ends_with("\\rustyfiles.exe")
}

// Only accept a complete local breadcrumb trail and one explicitly selected file.
fn component(s: &str) -> bool {
    !s.is_empty()
        && !matches!(s, "." | "..")
        && !s.contains(['/', '\\', ':', '\0'])
        && !s.ends_with(['.', ' '])
}
unsafe fn rusty_selection(ui: &IUIAutomation, h: HWND) -> Option<String> {
    if GetForegroundWindow() != h {
        return None;
    }
    let root = ui.ElementFromHandle(h).ok()?;
    let f = ui.GetFocusedElement().ok()?;
    if !ui.CompareElements(&root, &f).ok()?.as_bool()
        && f.CurrentControlType().ok()? != UIA_ListItemControlTypeId
    {
        return None;
    }
    let title = root.CurrentName().ok()?.to_string();
    let leaf = title.strip_suffix(" - rustyfiles")?;
    let cond = ui.CreateTrueCondition().ok()?;
    let children = root.FindAll(TreeScope_Children, &cond).ok()?;
    let mut dir = None;
    let mut filename = None;
    for i in 0..children.Length().ok()? {
        let e = children.GetElement(i).ok()?;
        let kind = e.CurrentControlType().ok()?;
        if kind == UIA_GroupControlTypeId
            && matches!(
                e.CurrentName().ok()?.to_string().as_str(),
                "地址" | "Address"
            )
        {
            let crumbs = e.FindAll(TreeScope_Children, &cond).ok()?;
            let mut path = std::path::PathBuf::new();
            for j in 0..crumbs.Length().ok()? {
                let b = crumbs.GetElement(j).ok()?;
                if b.CurrentControlType().ok()? != UIA_ButtonControlTypeId {
                    return None;
                }
                let part = b.CurrentName().ok()?.to_string();
                if matches!(
                    part.as_str(),
                    "命令面板" | "Command palette" | "Command Palette" | "搜索" | "Search"
                ) {
                    break;
                }
                if path.as_os_str().is_empty() {
                    if part.len() == 2
                        && part.ends_with(':')
                        && part.as_bytes()[0].is_ascii_alphabetic()
                    {
                        path.push(format!("{part}\\"));
                    }
                } else if component(&part) {
                    path.push(part)
                } else {
                    return None;
                }
            }
            if path.file_name()?.to_str()? != leaf {
                return None;
            }
            dir = Some(path);
        } else if kind == UIA_ListControlTypeId
            && matches!(
                e.CurrentName().ok()?.to_string().as_str(),
                "文件列表" | "Files" | "File list"
            )
        {
            let list = e
                .GetCurrentPatternAs::<IUIAutomationSelectionPattern>(UIA_SelectionPatternId)
                .ok()?
                .GetCurrentSelection()
                .ok()?;
            if list.Length().ok()? != 1 {
                return None;
            }
            let item = list.GetElement(0).ok()?;
            let name = item.CurrentName().ok()?.to_string();
            if !component(&name) {
                return None;
            }
            filename = Some(name);
        }
    }
    let path = dir?.join(filename?);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}
