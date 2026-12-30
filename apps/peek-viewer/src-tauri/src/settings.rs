use super::*;
use serde_json::{json, Value};
use windows::Win32::UI::Shell::*;
use winreg::{enums::*, RegKey};
const FORMATS: [&str; 8] = ["psd", "psb", "ai", "hdr", "exr", "blend", "stp", "obj"];
const ID: &str = "{38E60F99-5AB9-4454-83FC-1F19EBD25814}";
const HANDLER: &str = "{e357fccd-a995-4576-b01f-234630154e96}";
fn value(root: &RegKey, k: &str) -> Option<String> {
    root.open_subkey(k).ok()?.get_value("").ok()
}
fn empty_remove(root: &RegKey, path: &str) {
    if let Ok(key) = root.open_subkey(path) {
        if key.enum_values().next().is_none() && key.enum_keys().next().is_none() {
            drop(key);
            let _ = root.delete_subkey(path);
        }
    }
}
fn run(action: &str, selected: Vec<String>) -> anyhow::Result<Value> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let base = user.open_subkey(r"Software\Classes")?;
    let merged = RegKey::predef(HKEY_CLASSES_ROOT);
    let cls = format!(r"CLSID\{ID}");
    let server = format!(r"{cls}\InprocServer32");
    let dll = assets::root().join("resources/shell/peek-thumb.dll");
    let dllpath = dll.to_str().ok_or_else(|| anyhow::anyhow!("路径无效"))?;
    let key = |ext: &str| format!(r".{ext}\ShellEx\{HANDLER}");
    let owner = value(&base, &server);
    let owned = owner.as_deref() == Some(dllpath);
    if action != "list" {
        anyhow::ensure!(
            !cfg!(test) && suffix().is_empty()
                && CURRENT
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|c| c.1 == "::settings"),
            "仅允许正式设置面板操作"
        );
        anyhow::ensure!(matches!(action, "save" | "clean" | "refresh"));
        if action != "refresh" {
            let base = user.open_subkey_with_flags(r"Software\Classes", KEY_READ | KEY_WRITE)?;
            anyhow::ensure!(
                owned || base.open_subkey(&cls).is_err() && merged.open_subkey(&cls).is_err(),
                "其他安装拥有此 CLSID"
            );
            let enable = |s: &str| action == "save" && selected.iter().any(|v| v == s);
            if FORMATS.iter().any(|e| enable(e)) {
                anyhow::ensure!(dll.is_file(), "缺少外置组件");
                for e in FORMATS {
                    if enable(e) {
                        let k = key(e);
                        anyhow::ensure!(
                            (owned && value(&base, &k).as_deref() == Some(ID))
                                || (merged.open_subkey(&k).is_err()
                                    && base.open_subkey(&k).is_err()),
                            "已有处理程序 {e}"
                        )
                    }
                }
                let (srv, _) = base.create_subkey(&server)?;
                srv.set_value("", &dllpath)?;
                srv.set_value("ThreadingModel", &"Apartment")?;
            }
            for e in FORMATS {
                let k = key(e);
                let own = owned && value(&base, &k).as_deref() == Some(ID);
                if enable(e) && !own {
                    let mut flags = 0u32;
                    if base.open_subkey(format!(".{e}")).is_err() {
                        flags |= 1
                    }
                    if base.open_subkey(format!(r".{e}\ShellEx")).is_err() {
                        flags |= 2
                    }
                    base.open_subkey_with_flags(&server, KEY_WRITE)?
                        .set_value(e, &flags)?;
                    base.create_subkey(&k)?.0.set_value("", &ID)?;
                } else if !enable(e) && own {
                    let srv = base.open_subkey_with_flags(&server, KEY_READ | KEY_WRITE)?;
                    let flags: u32 = srv.get_value(e).unwrap_or(0);
                    base.open_subkey_with_flags(&k, KEY_WRITE)?
                        .delete_value("")?;
                    empty_remove(&base, &k);
                    if flags & 2 != 0 {
                        empty_remove(&base, &format!(r".{e}\ShellEx"))
                    }
                    if flags & 1 != 0 {
                        empty_remove(&base, &format!(".{e}"))
                    }
                    let _ = srv.delete_value(e);
                }
            }
            if owned && !FORMATS.iter().any(|e| enable(e)) {
                let srv = base.open_subkey_with_flags(&server, KEY_WRITE)?;
                srv.delete_value("")?;
                let _ = srv.delete_value("ThreadingModel");
                drop(srv);
                empty_remove(&base, &server);
                empty_remove(&base, &cls)
            }
        }
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
    }
    Ok(Value::Array(FORMATS.iter().map(|s|{
 let k=key(s);let active=value(&base,&k).as_deref()==Some(ID)&&value(&base,&server).as_deref()==Some(dllpath);
 json!({"ext":s,"active":active,"blocked":!active&&(merged.open_subkey(&k).is_ok()||base.open_subkey(&k).is_ok())})
 }).collect()))
}
#[tauri::command]
pub fn settings(action: String, selected: Vec<String>) -> Result<Value, String> {
    run(&action, selected).map_err(|e| e.to_string())
}

use peek_proto::preferences as prefs;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
fn startup_path(path: &std::path::Path) -> String {
    format!("\"{}\"", path.display())
}
fn startup() -> Option<String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .ok()?
        .get_value("Pick")
        .ok()
}
fn panel() -> bool {
    CURRENT
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|c| c.1 == "::settings")
}
#[tauri::command]
pub fn language() -> &'static str {
    if prefs::chinese() {
        "zh-CN"
    } else {
        "en-US"
    }
}
#[tauri::command]
pub fn pick_exe() -> Result<Option<String>, String> {
    if !panel() || !suffix().is_empty() {
        return Err("Unavailable".into());
    }
    unsafe {
        use windows::{core::w, Win32::System::Com::*};
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| e.to_string())?;
        dlg.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
            pszName: w!("Windows (*.exe)"),
            pszSpec: w!("*.exe"),
        }])
        .map_err(|e| e.to_string())?;
        if dlg.Show(None).is_err() {
            return Ok(None);
        }
        let p = dlg
            .GetResult()
            .and_then(|v| v.GetDisplayName(SIGDN_FILESYSPATH))
            .map_err(|e| e.to_string())?;
        let name = p.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(p.as_ptr().cast()));
        name.map(Some)
    }
}
#[tauri::command]
pub fn preferences(
    action: String,
    apps: Option<prefs::Apps>,
    start: Option<bool>,
    lang: Option<String>,
) -> Result<Value, String> {
    if !panel() {
        return Err("Settings only".into());
    }
    let daemon = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("peek-daemon.exe");
    let expected = startup_path(&daemon);
    match action.as_str() {
        "defaults" => return Ok(json!(prefs::defaults())),
        "list" => {}
        "language" => prefs::set_language(&lang.ok_or("Language")?).map_err(|e| e.to_string())?,
        "save" => {
            let rows = apps.ok_or("Missing list")?;
            let mut seen = std::collections::HashSet::new();
            if rows.iter().any(|(n, p)| {
                n.trim().is_empty()
                    || n.contains('\0')
                    || !seen.insert(n.trim().to_lowercase())
                    || !prefs::valid(p)
            }) {
                return Err("名称重复或路径无效".into());
            }
            if start.is_some() && (cfg!(test) || !suffix().is_empty() || !daemon.is_file()) {
                return Err("Unavailable".into());
            }
            prefs::write(&prefs::directory().join("send_to.json"), &rows)
                .map_err(|e| e.to_string())?;
            if let Some(on) = start {
                let user = RegKey::predef(HKEY_CURRENT_USER);
                if on {
                    user.create_subkey(RUN)
                        .and_then(|(k, _)| k.set_value("Pick", &expected))
                        .map_err(|e| e.to_string())?
                } else if startup().as_ref() == Some(&expected) {
                    user.open_subkey_with_flags(RUN, KEY_SET_VALUE)
                        .and_then(|k| k.delete_value("Pick"))
                        .map_err(|e| e.to_string())?
                }
            }
        }
        _ => return Err("Unknown action".into()),
    }
    Ok(
        json!({"apps":prefs::apps(),"start":startup()==Some(expected),"lang":language(),"sandbox":!suffix().is_empty()}),
    )
}
#[test]
fn quoted_startup() {
    let path = std::env::temp_dir()
        .join("Peek Lab")
        .join("peek-daemon.exe");
    assert_eq!(
        startup_path(&path),
        format!("\"{}\"", path.to_str().unwrap())
    );
    let _ = startup();
}
