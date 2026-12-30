use peek_proto::suffix;
#[path = "../apps/peek-viewer/src-tauri/src/assets.rs"]
mod assets;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
static CURRENT: Mutex<Option<(u64, String)>> = Mutex::new(None);
static ID: AtomicU64 = AtomicU64::new(31);
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
#[path = "../apps/peek-viewer/src-tauri/src/media.rs"]
#[allow(dead_code)]
mod media;
#[test]
fn http() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../sandbox/oss-tests/fixtures/movie.mp4");
    *CURRENT.lock().unwrap() = Some((31, p.to_str().unwrap().into()));
    let call = |method: &str, id: u32, range: &str| {
        media::stream(
            tauri::http::Request::builder()
                .method(method)
                .uri(format!("http://media.localhost/{id}"))
                .header("Range", range)
                .body(vec![])
                .unwrap(),
        )
    };
    assert_eq!(call("POST", 31, "bytes=0-").status(), 405);
    assert_eq!(call("GET", 30, "bytes=0-").status(), 410);
    assert_eq!(call("GET", 31, "bytes=50-10").status(), 416);
    let r = call("GET", 31, "bytes=4-7");
    assert_eq!(r.status(), 206);
    assert_eq!(r.body(), b"ftyp");
    assert_eq!(r.headers()["content-type"], "video/mp4");
    assert!(call("HEAD", 31, "bytes=0-").body().is_empty());
    *CURRENT.lock().unwrap() = None;
    assert_eq!(call("GET", 31, "bytes=0-").status(), 410);
}
