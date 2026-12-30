use std::{
    fs, io,
    path::{Path, PathBuf},
};
use winreg::{enums::*, RegKey};
pub type Apps = Vec<(String, String)>;
pub fn directory() -> PathBuf {
    if !super::suffix().is_empty() || cfg!(test) {
        return std::env::var_os("PEEK_SANDBOX")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join(format!("peek-{}", std::process::id())));
    }
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned()
}
pub fn write(path: &Path, value: &impl serde::Serialize) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        serde_json::to_writer_pretty(&mut file, value)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn set_language(lang: &str) -> io::Result<()> {
    if !matches!(lang, "zh-CN" | "en-US") {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    write(&directory().join("language.json"), &lang)
}
#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}
pub fn chinese() -> bool {
    match fs::read(directory().join("language.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<String>(&b).ok())
        .as_deref()
    {
        Some("zh-CN") => true,
        Some("en-US") => false,
        _ => unsafe { GetUserDefaultUILanguage() & 0x3ff == 4 },
    }
}
pub fn valid(path: &str) -> bool {
    let p = Path::new(path);
    p.is_absolute()
        && path.as_bytes().get(1) == Some(&b':')
        && p.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe"))
        && !path.contains(['\0', '"'])
}
pub fn defaults() -> Apps {
    let mut items = vec![];
    for name in [
        "Photoshop",
        "Illustrator",
        "Blender",
        "Cinema 4D",
        "VectorCraft",
        "PhotoCraft",
    ] {
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            if let Ok(path) = RegKey::predef(hive)
                .open_subkey(format!(
                    r"Software\Microsoft\Windows\CurrentVersion\App Paths\{name}.exe"
                ))
                .and_then(|k| k.get_value::<String, _>(""))
            {
                let path = path.trim_matches('"');
                if valid(path) && Path::new(path).is_file() {
                    items.push((name.to_string(), path.to_string()));
                    break;
                }
            }
        }
    }
    items
}
pub fn load(path: &Path) -> Apps {
    let Ok(bytes) = fs::read(path) else {
        return defaults();
    };
    serde_json::from_slice::<Apps>(&bytes)
        .or_else(|_| {
            serde_json::from_slice::<std::collections::BTreeMap<String, String>>(&bytes)
                .map(|m| m.into_iter().collect())
        })
        .unwrap_or_else(|_| defaults())
}
pub fn apps() -> Apps {
    load(&directory().join("send_to.json"))
}
#[test]
fn ordered_and_legacy() {
    let p = std::env::temp_dir()
        .join(format!("peek-{}-test", std::process::id()))
        .join("send_to.json");
    let rows = vec![("Z".into(), "z.exe".into()), ("A".into(), "a.exe".into())];
    write(&p, &rows).unwrap();
    assert_eq!(load(&p), rows);
    fs::write(&p, r#"{"A":"a.exe"}"#).unwrap();
    assert_eq!(load(&p), rows[1..]);
    fs::write(&p, "[").unwrap();
    assert_eq!(load(&p), defaults());
    fs::remove_file(&p).unwrap();
    assert_eq!(load(&p), defaults());
    fs::remove_dir(p.parent().unwrap()).unwrap();
}
