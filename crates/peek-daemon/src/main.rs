#![windows_subsystem = "windows"]
mod shell;
use peek_proto::{DaemonToViewer as D, ViewerToDaemon as V, *};
use std::{
    io,
    os::windows::io::AsRawHandle,
    process::{Child, Command},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::windows::named_pipe::*,
    sync::mpsc::*,
    time::*,
};
use windows::Win32::{Foundation::HANDLE, System::Pipes::GetNamedPipeClientProcessId};
enum Event {
    Timeout,
    Path(bool, String),
    Hide,
    Theme,
    Language(bool),
    Recycle,
    Exit,
    Connected(NamedPipeServer, u32),
    Msg(u32, V),
    Gone(u32),
}
type Tx = UnboundedSender<Event>;
fn pipe(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    ServerOptions::new()
        .first_pipe_instance(first)
        .reject_remote_clients(true)
        .create(name)
}
async fn accept(
    name: String,
    mut server: NamedPipeServer,
    internal: bool,
    tx: Tx,
) -> io::Result<()> {
    loop {
        let connected = server.connect().await;
        let next = pipe(&name, false)?;
        if connected.is_ok() {
            if internal {
                let mut pid = 0;
                if unsafe { GetNamedPipeClientProcessId(HANDLE(server.as_raw_handle()), &mut pid) }
                    .is_ok()
                {
                    let _ = tx.send(Event::Connected(server, pid));
                }
            } else {
                let t = tx.clone();
                tokio::spawn(async move {
                    use tokio::io::AsyncReadExt;
                    let mut r = BufReader::new(server.take(131072));
                    let mut s = String::new();
                    while let Ok(Ok(n)) = timeout(Duration::from_secs(2), r.read_line(&mut s)).await
                    {
                        if n == 0 {
                            break;
                        }
                        if let Some((toggle, path)) = parse(&s) {
                            shell::pipe_received();
                            let _ = t.send(Event::Path(toggle, path));
                        } else if !suffix().is_empty() {
                            match s.trim() {
                                "#exit" => {
                                    let _ = t.send(Event::Exit);
                                }
                                "#hide" => {
                                    let _ = t.send(Event::Hide);
                                }
                                _ => {}
                            }
                        }
                        s.clear()
                    }
                });
            }
        }
        server = next;
    }
}
fn session(server: NamedPipeServer, pid: u32, tx: Tx) -> UnboundedSender<D> {
    let (r, mut w) = tokio::io::split(server);
    let (send, mut rx) = unbounded_channel::<D>();
    tokio::spawn(async move {
        let mut lines = BufReader::new(r).lines();
        loop {
            tokio::select! {
            msg=rx.recv()=>if let Some(v)=msg{if w.write_all(line(&v).as_bytes()).await.is_err(){break}}else{break},
            msg=lines.next_line()=>if let Ok(Some(v))=msg{if let Ok(m)=serde_json::from_str(&v){let _=tx.send(Event::Msg(pid,m));}}else{break}
            }
        }
        let _ = tx.send(Event::Gone(pid));
    });
    send
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    // Cross-process rectangles must be physical pixels on both sides.
    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDpiAwarenessContext(value: isize) -> i32;
    }
    unsafe {
        SetProcessDpiAwarenessContext(-4);
    }
    let tag = suffix();
    let idle = std::env::args()
        .skip_while(|s| s != "--idle-reclaim-secs")
        .nth(1)
        .map(|s| s.parse::<u64>().map_err(io::Error::other))
        .transpose()?
        .unwrap_or(60);
    if idle > 31536000 {
        return Err(io::Error::other("idle timeout exceeds one year"));
    }
    let (external, internal) = names(&tag).map_err(io::Error::other)?;
    let (tx, mut rx) = unbounded_channel();
    for (name, inside) in [(external, false), (internal, true)] {
        let srv = pipe(&name, true)?;
        if !inside {
            for _ in 0..3 {
                tokio::spawn(accept(name.clone(), pipe(&name, false)?, false, tx.clone()));
            }
        }
        let t = tx.clone();
        tokio::spawn(async move {
            if accept(name, srv, inside, t.clone()).await.is_err() {
                let _ = t.send(Event::Exit);
            }
        });
    }
    if tag.is_empty() || std::env::args().any(|s| s == "--measure-shell") {
        let t = tx.clone();
        std::thread::spawn(move || unsafe { shell::run(t) });
    }

    let headless = !tag.is_empty() && std::env::args().any(|a| a == "--headless");
    let custom = std::env::args().any(|v| v == "--idle-reclaim-secs");
    let seconds = |key: &str, default: u64| -> io::Result<u64> {
        let mut args = std::env::args();
        if !args.any(|s| s == key) {
            return Ok(default);
        }
        args.next()
            .and_then(|s| s.parse().ok())
            .filter(|n| *n <= 31536000)
            .ok_or_else(|| io::Error::other(key.to_owned()))
    };
    let fast = seconds("--fast2d-reclaim-secs", 900)?;
    let warm = seconds("--web-warm-secs", 8)?;
    let mut trim_at = Some(Instant::now() + Duration::from_millis(950));
    let mut sleep_at = None;
    let mut reveal_at = None;
    let mut slots = [Slot::default(), Slot::default()];
    let mut active = None::<usize>;
    let mut shown = None::<usize>;
    let mut rect = None;
    let mut path = String::new();
    let mut dark = false;
    // Keep the single IPC dispatcher responsive under compilation load.
    // It sleeps in IOCP when idle. Rendering and decoding run out of process.
    unsafe {
        use windows::Win32::System::Threading::*;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
    let mut seq = 0u64;
    let mut quit = false;
    trim();
    loop {
        let deadline = slots
            .iter()
            .filter_map(|s| s.until)
            .chain(slots[1].drain)
            .chain(trim_at)
            .chain(sleep_at)
            .chain(reveal_at)
            .min();
        let ev = tokio::select! {
            Some(e)=rx.recv()=>e,
            _=async{if let Some(t)=deadline{sleep_until(t).await}else{std::future::pending::<()>().await}}=>Event::Timeout,
            _=sleep(Duration::from_millis(300)),if slots.iter().any(|s|matches!(s.state,State::Launching|State::Stopping))=>{
                if let Some(s)=slots.iter_mut().find_map(|s|s.child.as_mut().and_then(|c|c.try_wait().ok().flatten().map(|_|c.id()))){Event::Gone(s)}else{continue}
            }
        };
        let probe_rect = !tag.is_empty()
            && matches!(&ev,Event::Msg(_,V::Shown(id,_)) if *id==seq)
            && std::env::var_os("PEEK_RECT_TEST").is_some();
        let mut open = None;
        let mut hide = false;
        if trim_at.is_some_and(|t| t <= Instant::now()) {
            trim_at = None;
            if active.is_none() {
                trim_at = Some(Instant::now() + Duration::from_secs(15));
                trim()
            }
        }
        if matches!(ev, Event::Gone(_) | Event::Msg(_, V::Hidden(_))) {
            trim_at = Some(Instant::now() + Duration::from_millis(400));
        }
        match ev {
            Event::Path(toggle, p) if !quit => {
                seq += 1;
                if toggle && active.is_some() {
                    hide = true
                } else {
                    path = p;
                    let ext = std::path::Path::new(&path)
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase();
                    open=Some((usize::from(headless||!"jpg jpeg jpe png webp bmp gif ico tif tiff svg avif psd psb ai pdf cr3 arw nef dng raf orf blend c4d".split_ascii_whitespace().any(|x|x==ext)),false));
                }
            }
            Event::Hide => {
                seq += 1;
                hide = true
            }
            Event::Language(english) => { for slot in &mut slots {slot.send(D::Language(english))} }
            Event::Theme => {
                dark = !dark;
                for s in &mut slots {
                    s.send(D::Theme(dark))
                }
            }
            Event::Connected(server, p) => {
                if let Some(s) = slots.iter_mut().find(|s| s.pid() == p && s.out.is_none()) {
                    s.out = Some(session(server, p, tx.clone()))
                }
            }
            Event::Msg(p, m) => {
                let Some(i) = slots.iter().position(|s| s.pid() == p) else {
                    continue;
                };
                if !tag.is_empty() {
                    record(&tag, &m)
                }
                let s = &mut slots[i];
                match m {
                    V::Ready => {
                        if matches!(s.state, State::Stopping) {
                            s.send(D::Shutdown)
                        } else {
                            s.state = State::Hidden;
                            for cmd in std::mem::take(&mut s.queue) {
                                s.send(cmd)
                            }
                        }
                    }
                    V::Select(id, p) if seq == id && active == Some(i) => {
                        let _ = tx.send(Event::Path(false, p));
                    }
                    V::Theme(d) => dark = d,
                    V::Grid(id) | V::Fallback(id) if seq == id && active == Some(0) && i == 0 => {
                        open = Some((1, matches!(m, V::Grid(_))));
                    }
                    V::Shown(id, h) if active == Some(i) && seq == id => {
                        reveal_at = None;
                        s.hwnd = h;
                        s.state = State::Visible(id);
                        shown = Some(i);
                        let other = &mut slots[1 - i];
                        if other.busy() {
                            other.send(D::Hide { request_id: id })
                        }
                    }
                    V::Hidden(id) if s.last == id && !matches!(s.state, State::Stopping) => {
                        s.state = State::Hidden;
                        if i == 1 {
                            sleep_at = Some(Instant::now() + Duration::from_secs(warm));
                        }
                        // The configured Web duration is a deadline for the whole tree,
                        // including WebView2's asynchronous browser/GPU shutdown.
                        let budget = Duration::from_secs(if i == 0 {
                            fast
                        } else if custom {
                            idle
                        } else {
                            30
                        });
                        let deadline = Instant::now() + budget;
                        if i == 1 && budget.as_secs() > warm {
                            // Drain browser children before retiring their host. New
                            // opens during this short interval start a fresh viewer.
                            s.drain = Some(deadline - Duration::from_millis(850));
                            s.until = Some(deadline - Duration::from_millis(150));
                        } else {
                            s.until = Some(deadline);
                        }
                        if shown == Some(i) {
                            shown = None
                        }
                        if id == seq && active == Some(i) {
                            active = None;
                            if slots[1 - i].busy() {
                                slots[1 - i].send(D::Hide { request_id: id })
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Gone(pid) => {
                if let Some(i) = slots.iter().position(|s| s.pid() == pid) {
                    let s = &mut slots[i];
                    if let Some(mut c) = s.child.take() {
                        std::thread::spawn(move || c.wait());
                    }
                    if shown == Some(i) {
                        shown = None
                    }
                    if !matches!(s.state, State::Stopping) && active == Some(i) {
                        active = None
                    }
                    s.drain = None;
                    s.out = None;
                    s.until = None;
                    s.state = State::Stopped;
                }
            }
            Event::Exit | Event::Recycle | Event::Timeout => {
                quit |= matches!(ev, Event::Exit);
                let timeout = matches!(ev, Event::Timeout);
                if !timeout {
                    sleep_at = None;
                    reveal_at = None;
                }
                if reveal_at.is_some_and(|t| t <= Instant::now()) {
                    reveal_at = None;
                    if let Some(i) = active {
                        slots[i].send(D::Reveal(seq))
                    }
                }
                if sleep_at.is_some_and(|t| t <= Instant::now()) {
                    sleep_at = None;
                    if slots[1].until.is_some() {
                        let last = slots[1].last;
                        slots[1].send(D::Sleep(last))
                    }
                }
                if !timeout {
                    active = None;
                    shown = None
                }
                if timeout && slots[1].drain.is_some_and(|t| t <= Instant::now()) {
                    let slot = &mut slots[1];
                    slot.drain = None;
                    slot.send(D::Drain(slot.last));
                    slot.state = State::Stopping;
                }
                for s in &mut slots {
                    if !timeout || s.until.is_some_and(|t| t <= Instant::now()) {
                        if !timeout {
                            s.queue.clear();
                        }
                        s.drain = None;
                        s.until = None;
                        if s.child.is_some() {
                            s.send(D::Shutdown);
                            s.state = State::Stopping
                        }
                    }
                }
            }
            _ => {}
        }
        if let Some(i) = shown {
            use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
            let mut r = RECT::default();
            unsafe {
                let h = HWND(slots[i].hwnd as _);
                let mut p = 0;
                GetWindowThreadProcessId(h, Some(&mut p));
                if p == slots[i].pid() && !IsIconic(h).as_bool() && GetWindowRect(h, &mut r).is_ok()
                {
                    rect = Some([r.left, r.top, r.right - r.left, r.bottom - r.top]);
                    if probe_rect {
                        use std::io::Write;
                        if let Ok(mut f) = std::fs::OpenOptions::new()
                            .append(true)
                            .create(true)
                            .open("geometry.ndjson")
                        {
                            let _ = writeln!(
                                f,
                                "{}",
                                serde_json::json!([seq, i, rect, IsWindowVisible(h).as_bool()])
                            );
                        }
                    }
                }
            }
        }
        if hide {
            reveal_at = None;
            if slots.iter().all(|s| !s.busy()) && !tag.is_empty() {
                record(&tag, &V::Hidden(seq))
            }
            for s in &mut slots {
                if s.busy() {
                    s.send(D::Hide { request_id: seq })
                }
            }
            active = None;
            shown = None;
        }
        if let Some((i, grid)) = open {
            if active == Some(1 - i) && shown != active {
                slots[1 - i].send(D::Hide { request_id: seq })
            }
            if i == 1 {
                sleep_at = None
            }
            reveal_at = if shown.is_some_and(|j| j != i) {
                Some(Instant::now() + Duration::from_millis(800))
            } else {
                None
            };
            active = Some(i);
            let s = &mut slots[i];
            if let Some(r) = rect {
                if shown != Some(i) {
                    s.send(D::Rect(r))
                }
            }
            s.send(D::OpenOrSwitch {
                request_id: seq,
                path: path.clone(),
                dark,
            });
            if grid {
                s.send(D::Grid(seq))
            }
        }
        for (i, s) in slots.iter_mut().enumerate() {
            if s.child.is_none() && !s.queue.is_empty() && !quit {
                let mut cmd = Command::new(
                    std::env::current_exe()?
                        .with_file_name(["peek-fast2d.exe", "peek-viewer.exe"][i]),
                );
                if !tag.is_empty() {
                    cmd.args(["--sandbox-pipe", &tag]);
                }
                if headless {
                    cmd.arg("--headless");
                }
                if i == 0 && std::env::args().any(|s| s == "--no-prefetch") {
                    cmd.arg("--no-prefetch");
                }
                if i == 0 {
                    use std::os::windows::process::CommandExt;
                    // Short interactive start only. Never change another process.
                    cmd.creation_flags(
                        windows::Win32::System::Threading::ABOVE_NORMAL_PRIORITY_CLASS.0,
                    );
                    // This hint only overlaps JPEG entropy decoding with HWND setup.
                    // The pipe remains authoritative for identity and cancellation.
                    if let Some(D::OpenOrSwitch {
                        request_id, path, ..
                    }) = s.queue.iter().find(|d| matches!(d, D::OpenOrSwitch { .. }))
                    {
                        if std::path::Path::new(path).extension().is_some_and(|e| {
                            e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg")
                        }) && !path.starts_with('\u{5c}')
                        {
                            cmd.env("PEEK_COLD_JPEG", path)
                                .env("PEEK_COLD_ID", request_id.to_string());
                        }
                    }
                }
                if let Ok(c) = cmd.arg("--managed").spawn() {
                    if !tag.is_empty() {
                        let _ = std::fs::write(format!("viewer-{tag}.pid"), c.id().to_string());
                    }
                    s.child = Some(c);
                    s.state = State::Launching;
                } else {
                    s.queue.clear();
                    active = None
                }
            }
        }
        if quit && slots.iter().all(|s| s.child.is_none()) {
            break;
        }
        shell::VISIBLE.store(active.is_some(), std::sync::atomic::Ordering::Relaxed);
        shell::VIEWER.store(
            shown.or(active).map(|i| slots[i].pid()).unwrap_or(0),
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    shell::cleanup();
    Ok(())
}
fn record(tag: &str, m: &V) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("events-{tag}.ndjson"))
    {
        let _ = f.write_all(line(m).as_bytes());
    }
}
fn trim() {
    unsafe {
        use windows::Win32::System::{Memory::*, Threading::*};
        let _ = SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            Default::default(),
        );
    }
}
#[derive(Default)]
enum State {
    #[default]
    Stopped,
    Launching,
    Visible(u64),
    Hidden,
    Stopping,
}
#[derive(Default)]
struct Slot {
    state: State,
    child: Option<Child>,
    out: Option<UnboundedSender<D>>,
    queue: Vec<D>,
    until: Option<Instant>,
    drain: Option<Instant>,
    hwnd: u64,
    last: u64,
}
impl Slot {
    fn pid(&self) -> u32 {
        self.child.as_ref().map(Child::id).unwrap_or(0)
    }
    fn busy(&self) -> bool {
        matches!(self.state,State::Visible(n) if n<=self.last)
            || matches!(self.state, State::Launching)
            || self.child.is_some()
                && self.until.is_none()
                && !matches!(self.state, State::Stopping)
    }
    fn send(&mut self, v: D) {
        if matches!(self.state, State::Stopped | State::Stopping) && matches!(v, D::Theme(_) | D::Language(_)) {
            return;
        }
        if let D::OpenOrSwitch { request_id, .. } | D::Hide { request_id } = v {
            if matches!(self.state, State::Stopping) && self.until.is_some() {
                if let Some(o) = &self.out {
                    let _ = o.send(D::Shutdown);
                }
            }
            self.drain = None;
            self.last = request_id;
            self.until = None;
            self.queue
                .retain(|x| !matches!(x, D::OpenOrSwitch { .. } | D::Grid(_)));
        }
        if matches!(
            self.state,
            State::Launching | State::Stopped | State::Stopping
        ) && !matches!(v, D::Shutdown)
        {
            if matches!(v, D::Rect(_)) {
                self.queue.retain(|x| !matches!(x, D::Rect(_)))
            }
            self.queue.push(v)
        } else if let Some(o) = &self.out {
            let _ = o.send(v);
        }
    }
}
