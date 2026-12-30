use super::*;
use std::time::{Duration, SystemTime};
pub static PEAK: AtomicU64 = AtomicU64::new(0);
const MAX: u64 = 64 << 20;
const BUDGET: usize = 32 << 20;
struct Item {
    path: String,
    modified: SystemTime,
    edge: u32,
    frame: Frame,
}
static CACHE: Mutex<Vec<Item>> = Mutex::new(Vec::new());
static PLAN: Mutex<Option<Job>> = Mutex::new(None);
static GO: Condvar = Condvar::new();
pub fn clear() {
    PLAN.lock().unwrap().take();
    CACHE.lock().unwrap().clear();
    GO.notify_one()
}
pub fn bytes() -> usize {
    CACHE
        .lock()
        .unwrap()
        .iter()
        .map(|i| i.frame.px.capacity())
        .sum()
}
fn version(p: &str) -> Option<(u64, SystemTime)> {
    let m = std::fs::symlink_metadata(p).ok()?;
    if !m.is_file() || m.len() > MAX {
        return None;
    }
    Some((m.len(), m.modified().ok()?))
}
pub fn take(j: &Job) -> Option<Frame> {
    if j.full || j.page != 0 {
        return None;
    }
    let mut c = CACHE.lock().unwrap();
    let pos = c
        .iter()
        .position(|i| i.path == j.path && i.edge == j.edge)?;
    let item = c.swap_remove(pos);
    drop(c);
    (version(&j.path)? == (item.frame.size, item.modified)).then_some(item.frame)
}
pub fn schedule(j: &Job) {
    if j.full || std::env::args().any(|s| s == "--no-prefetch") {
        return;
    }
    *PLAN.lock().unwrap() = Some(Job {
        start: Instant::now(),
        ..j.clone()
    });
    GO.notify_one()
}
fn adjacent(file: &str, g: u64, small: bool) -> Option<[Option<String>; 2]> {
    let dir = Path::new(file).parent()?;
    let mut items = vec![];
    for e in dir.read_dir().ok()?.flatten() {
        if g != GEN.load(Acquire) {
            return None;
        }
        let p = e.path();
        if !p.extension().is_some_and(|s|"jpg jpeg png webp bmp gif ico tif tiff svg psd psb ai pdf raf arw cr3 nef dng orf blend c4d avif".split_whitespace().any(|v|s.eq_ignore_ascii_case(v))){continue}
        if !e.file_type().ok()?.is_file() {
            continue;
        }
        let Some(p) = p.to_str() else { continue };
        if small && p != file && e.metadata().map_or(true, |m| m.len() > MAX) {
            continue;
        }
        items.push((e.file_name().to_string_lossy().to_lowercase(), p.to_owned()))
    }
    items.sort_unstable();
    let i = items
        .iter()
        .position(|(_, p)| p.eq_ignore_ascii_case(file))?;
    Some([
        items.get(i + 1).map(|v| v.1.clone()),
        i.checked_sub(1).map(|n| items[n].1.clone()),
    ])
}
pub fn arrow(id: u64, p: String, next: bool) {
    let g = GEN.load(Acquire);
    std::thread::spawn(move || {
        if let Some(pair) = adjacent(&p, g, false) {
            if let Some(path) = pair[usize::from(!next)].clone() {
                if GEN.load(Acquire) == g {
                    emit(V::Select(id, path))
                }
            }
        }
    });
}
pub fn worker() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    loop {
        let mut plan = GO
            .wait_while(PLAN.lock().unwrap(), |v| v.is_none())
            .unwrap();
        let until = plan.as_ref().unwrap().start + Duration::from_millis(80);
        if let Some(delay) = until.checked_duration_since(Instant::now()) {
            drop(GO.wait_timeout(plan, delay));
            continue;
        }
        let j = plan.take().unwrap();
        drop(plan);
        let Some(pair) = adjacent(&j.path, j.g, true) else {
            continue;
        };
        if GEN.load(Acquire) != j.g {
            continue;
        }
        CACHE.lock().unwrap().clear();
        for path in pair.into_iter().flatten() {
            if GEN.load(Acquire) != j.g {
                break;
            }
            let Some((len, modified)) = version(&path) else {
                continue;
            };
            let job = Job {
                path: path.clone(),
                page: 0,
                hit: false,
                prefetch: true,
                ..j.clone()
            };
            if let Ok(frame) = decode(&job) {
                let mut c = CACHE.lock().unwrap();
                if GEN.load(Acquire) == j.g
                    && c.len() < 2
                    && len == frame.size
                    && c.iter().map(|i| i.frame.px.capacity()).sum::<usize>() + frame.px.capacity()
                        <= BUDGET
                {
                    c.push(Item {
                        path,
                        edge: j.edge,
                        frame,
                        modified,
                    });
                    PEAK.fetch_max(c.iter().map(|i| i.frame.px.capacity() as u64).sum(), AcqRel);
                }
            }
        }
    }
}
