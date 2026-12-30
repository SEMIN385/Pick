pub mod preferences;
use serde::{Deserialize, Serialize};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        System::Threading::*,
    },
};
pub fn sid() -> Result<String> {
    unsafe {
        let mut h = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h)?;
        let mut n = 0;
        let mut buf = [0usize; 128];
        let result = GetTokenInformation(
            h,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            std::mem::size_of_val(&buf) as _,
            &mut n,
        );
        CloseHandle(h)?;
        result?;
        let mut p = PWSTR::null();
        ConvertSidToStringSidW((*(buf.as_ptr().cast::<TOKEN_USER>())).User.Sid, &mut p)?;
        let s = p.to_string();
        let _ = LocalFree(Some(HLOCAL(p.0.cast())));
        Ok(s?)
    }
}
pub fn suffix() -> String {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--pipe-suffix" || a == "--sandbox-pipe" {
            let s = args
                .next()
                .filter(|v| !v.starts_with("--"))
                .unwrap_or("sandbox".into());
            if s.is_empty()
                || s.len() > 64
                || !s
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
            {
                std::process::exit(2)
            }
            return s;
        }
    }
    String::new()
}
pub fn names(s: &str) -> Result<(String, String)> {
    let mut id = sid()?;
    if !s.is_empty() {
        id.push('.');
        id.push_str(s)
    }
    Ok((
        format!(r"\\.\pipe\QuickLook.App.Pipe.{id}"),
        format!(r"\\.\pipe\Pick.Viewer.{id}"),
    ))
}
#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum DaemonToViewer {
    OpenOrSwitch {
        request_id: u64,
        path: String,
        dark: bool,
    },
    Hide {
        request_id: u64,
    },
    Sleep(u64),
    Drain(u64),
    Reveal(u64),
    Rect([i32; 4]),
    Grid(u64),
    Shutdown,
    Language(bool),
    Theme(bool),
}
#[derive(Serialize, Deserialize, Debug)]
pub enum ViewerToDaemon {
    Ready,
    Hidden(u64),
    Closed,
    Shown(u64, u64),
    Grid(u64),
    Fallback(u64),
    Theme(bool),
    Select(u64, String),
    Presented(u64, String),
}
pub fn parse(msg: &str) -> Option<(bool, String)> {
    let (cmd, path) = msg
        .trim_start_matches('\u{feff}')
        .trim_end_matches(['\r', '\n', '\0'])
        .split_once('|')?;
    let toggle = match cmd.strip_prefix("QuickLook.App.PipeMessages.")? {
        "Toggle" => true,
        "Switch" => false,
        _ => return None,
    };
    let p = std::path::Path::new(path);
    (p.is_absolute()
        && path.as_bytes().get(1) == Some(&b':')
        && !path[2..].contains([':', '\0', '|', '\r', '\n']))
    .then(|| (toggle, path.into()))
}
pub fn line<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap() + "\n"
}

pub fn round_window(hwnd: windows::Win32::Foundation::HWND) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(h: isize, attr: u32, v: *const u32, len: u32) -> i32;
    }
    unsafe {
        DwmSetWindowAttribute(hwnd.0 as _, 33, &2, 4);
    }
}
