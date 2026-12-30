#![windows_subsystem = "windows"]
mod actions;
mod first;
mod neighbors;
mod paint;
mod review;
use peek_proto::{DaemonToViewer as D, ViewerToDaemon as V, *};
use serde_json::json;
use std::{
    fs::File,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering::*},
        Condvar, Mutex,
    },
    time::Instant,
};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use windows::{
    core::{w, Interface, HSTRING},
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, Imaging::*},
        System::{Com::*, LibraryLoader::*, Memory::*, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
static PIPE: Mutex<Option<UnboundedSender<V>>> = Mutex::new(None);
fn emit(msg: V) {
    if let Some(tx) = PIPE.lock().unwrap().as_ref() {
        let _ = tx.send(msg);
    }
}
fn serve(window: std::sync::mpsc::Receiver<usize>) -> std::io::Result<()> {
    let (_, name) = names(&suffix()).map_err(std::io::Error::other)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()?;
    let client = {
        let _enter = rt.enter();
        tokio::net::windows::named_pipe::ClientOptions::new().open(name)?
    };
    let (tx, mut rx) = unbounded_channel::<V>();
    *PIPE.lock().unwrap() = Some(tx);
    rt.block_on(async move {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
        let (r, mut w) = tokio::io::split(client);
        w.write_all(line(&V::Ready).as_bytes()).await?;
        let mut lines = tokio::io::BufReader::new(r).lines();
        // Build the HWND and negotiate the pipe concurrently. The daemon
        // can already queue requests, but none can reach an invalid HWND.
        let Ok(hwnd) = window.recv() else {
            return Ok(());
        };
        let h = HWND(hwnd as _);
        loop {
            tokio::select! {
                event=rx.recv()=>if let Some(m)=event {
                    if w.write_all(line(&m).as_bytes()).await.is_err()||matches!(m,V::Closed){break}
                }else{break},
                msg=lines.next_line()=>if let Ok(Some(s))=msg{
                    if let Ok(d)=serde_json::from_str::<D>(&s){
                        if matches!(d,D::Hide{..}|D::OpenOrSwitch{..}){GEN.fetch_add(1,AcqRel);}
                        let p=Box::into_raw(Box::new(d));
                        unsafe{
                            if PostMessageW(Some(h),WM_APP,WPARAM(0),LPARAM(p as _)).is_err(){
                                drop(Box::from_raw(p));break
                            }
                        }
                    }
                }else{break}
            }
        }
        unsafe {
            let _ = PostMessageW(Some(h), WM_QUIT, WPARAM(0), LPARAM(0));
        }
        Ok(())
    })
}
static GEN: AtomicU64 = AtomicU64::new(0);
static WAIT: Condvar = Condvar::new();
static NEXT: Mutex<Option<Job>> = Mutex::new(None);
static DONE: Mutex<Option<(Job, Option<Frame>)>> = Mutex::new(None);
#[derive(Clone)]
struct Job {
    hit: bool,
    prefetch: bool,
    g: u64,
    id: u64,
    path: String,
    page: u32,
    full: bool,
    edge: u32,
    start: Instant,
}
#[derive(Clone)]
struct Frame {
    w: u32,
    h: u32,
    orig: [u32; 2],
    px: Vec<u8>,
    fmt: String,
    pages: u32,
    size: u64,
}
unsafe fn wic(
    path: &Path,
    edge: u32,
    fmt: &str,
    gen: u64,
    prefetch: bool,
) -> anyhow::Result<Frame> {
    thread_local! {static COM:()={let _=unsafe{CoInitializeEx(None,COINIT_MULTITHREADED)};};}
    COM.with(|_| ());
    let f: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    let mut src: IWICBitmapSource = if fmt == "C4D" {
        use windows::Win32::UI::Shell::*;
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        let b = item.GetImage(SIZE { cx: 768, cy: 768 }, SIIGBF_THUMBNAILONLY)?;
        let image = f.CreateBitmapFromHBITMAP(b, HPALETTE::default(), WICBitmapUseAlpha);
        let _ = DeleteObject(b.into());
        image?.cast()?
    } else {
        let decoder = f.CreateDecoderFromFilename(
            &HSTRING::from(path.as_os_str()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        decoder.GetFrame(0)?.cast()?
    };
    let (mut w, mut h) = (0, 0);
    src.GetSize(&mut w, &mut h)?;
    anyhow::ensure!(w > 0 && h > 0 && w as u64 * h as u64 <= 400_000_000);
    let orig = [w, h];
    let m = w.max(h);
    let edge = if h >= 1800 && h as f32 >= w as f32 * 2.6 {
        edge.max(8192.min(h))
    } else {
        edge
    };
    if m > edge {
        w = (w as u64 * edge as u64 / m as u64).max(1) as u32;
        h = (h as u64 * edge as u64 / m as u64).max(1) as u32;
        let scale = f.CreateBitmapScaler()?;
        scale.Initialize(&src, w, h, WICBitmapInterpolationModeLinear)?;
        src = scale.cast()?;
    }
    anyhow::ensure!(w as u64 * h as u64 <= 64_000_000);
    let cv = f.CreateFormatConverter()?;
    cv.Initialize(
        &src,
        &GUID_WICPixelFormat32bppPBGRA,
        WICBitmapDitherTypeNone,
        None,
        0.,
        WICBitmapPaletteTypeCustom,
    )?;
    if prefetch {
        anyhow::ensure!(w as usize * h as usize * 4 <= 16 << 20);
    }
    let mut px = vec![0; (w * h * 4) as usize];
    for (i, rows) in px.chunks_mut(w as usize * 4 * 128).enumerate() {
        anyhow::ensure!(GEN.load(Acquire) == gen);
        cv.CopyPixels(
            &WICRect {
                X: 0,
                Y: (i * 128) as _,
                Width: w as _,
                Height: (rows.len() / 4 / w as usize) as _,
            },
            w * 4,
            rows,
        )?;
    }
    Ok(Frame {
        w,
        h,
        orig,
        px,
        fmt: fmt.into(),
        pages: 1,
        size: path.metadata()?.len(),
    })
}
struct Primed {
    id: u64,
    path: String,
    modified: std::time::SystemTime,
    len: u64,
    frame: Frame,
    edge: u32,
}
type Starter = std::thread::JoinHandle<Option<Primed>>;
static STARTER: Mutex<Option<Starter>> = Mutex::new(None);
fn small_jpeg(path: &Path) -> Option<image::DynamicImage> {
    use image::ImageDecoder;
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > 4 << 20 {
        return None;
    }
    let mut reader = image::codecs::jpeg::JpegDecoder::new(std::io::BufReader::new(file)).ok()?;
    let (w, h) = reader.dimensions();
    if w as u64 * h as u64 > 2_000_000 {
        return None;
    }
    let orientation = reader
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut im = image::DynamicImage::from_decoder(reader).ok()?;
    im.apply_orientation(orientation);
    Some(im)
}
fn jpeg_frame(path: &Path, edge: u32) -> Option<Frame> {
    let im = small_jpeg(path)?;
    let orig = [im.width(), im.height()];
    // Integer box filter and BGRA packing in one pass. The original
    // stays available via the full-resolution job, including EXIF orientation.
    let [ow, oh] = orig;
    let long = ow.max(oh);
    let dim =
        |n: u32| ((n as u64 * edge.min(long) as u64 + long as u64 / 2) / long as u64).max(1) as u32;
    let (w, h) = (dim(ow), dim(oh));
    let bytes = im.into_rgb8().into_raw();
    let mut px = Vec::with_capacity(w as usize * h as usize * 4);
    if long <= edge {
        for p in bytes.chunks_exact(3) {
            px.extend_from_slice(&[p[2], p[1], p[0], 255])
        }
    } else {
        let span = |i: u32, src: u32, dst: u32| {
            let cut = |v: u32| ((v as u64 * src as u64 + dst as u64 / 2) / dst as u64) as usize;
            (cut(i), cut(i + 1))
        };
        let columns: Vec<_> = (0..w).map(|i| span(i, ow, w)).collect();
        let stride = ow as usize * 3;
        for row in 0..h {
            let (top, bottom) = span(row, oh, h);
            let rows = &bytes[top * stride..bottom * stride];
            for &(l, r) in &columns {
                let n = ((r - l) * (bottom - top)) as u32;
                let (mut red, mut green, mut blue) = (n / 2, n / 2, n / 2);
                for src in rows.chunks_exact(stride) {
                    for c in src[l * 3..r * 3].chunks_exact(3) {
                        red += c[0] as u32;
                        green += c[1] as u32;
                        blue += c[2] as u32;
                    }
                }
                px.extend_from_slice(&[(blue / n) as u8, (green / n) as u8, (red / n) as u8, 255]);
            }
        }
    }
    Some(Frame {
        w,
        h,
        orig,
        px,
        fmt: "JPEG".into(),
        pages: 1,
        size: path.metadata().ok()?.len(),
    })
}
fn primed(j: &Job, path: &Path) -> Option<Frame> {
    let t = STARTER.lock().unwrap().take()?;
    let p = t.join().ok().flatten()?;
    let m = path.metadata().ok()?;
    (p.id == j.id
        && p.path == j.path
        && p.edge == j.edge
        && p.len == m.len()
        && p.modified == m.modified().ok()?
        && j.g == GEN.load(Acquire))
    .then_some(p.frame)
}
fn prime(a: i32, b: i32, dpi: u32) {
    if let (Ok(path), Ok(id)) = (
        std::env::var("PEEK_COLD_JPEG"),
        std::env::var("PEEK_COLD_ID"),
    ) {
        std::env::remove_var("PEEK_COLD_JPEG");
        std::env::remove_var("PEEK_COLD_ID");
        *STARTER.lock().unwrap() = Some(std::thread::spawn(move || {
            let mut border = RECT::default();
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                AdjustWindowRectExForDpi(
                    &mut border,
                    WS_POPUP | WS_THICKFRAME,
                    false,
                    WS_EX_APPWINDOW,
                    dpi,
                )
                .ok()?;
            }
            let edge = (a + border.left - border.right)
                .max(b + border.top - border.bottom)
                .clamp(128, 2048) as u32;
            let m = std::fs::metadata(&path).ok()?;
            Some(Primed {
                id: id.parse().ok()?,
                modified: m.modified().ok()?,
                len: m.len(),
                edge,
                frame: jpeg_frame(Path::new(&path), edge)?,
                path,
            })
        }));
    }
}
fn decode(j: &Job) -> anyhow::Result<Frame> {
    let path = Path::new(&j.path);
    if j.g <= 2 && !j.full && j.page == 0 {
        if let Some(f) = primed(j, path) {
            return Ok(f);
        }
    }
    let mut buf = [0u8; 64];
    let n = std::io::Read::read(&mut File::open(path)?, &mut buf)?;
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let edge = if j.full { u32::MAX } else { j.edge };
    use image::ImageFormat::*;
    let fmt = match image::guess_format(&buf[..n]) {
        Ok(Jpeg) => "JPEG",
        Ok(Png) => "PNG",
        Ok(WebP) => "WebP",
        Ok(Gif) => "GIF",
        Ok(Bmp) => "BMP",
        Ok(Ico) => "ICO",
        Ok(Tiff) if matches!(ext.as_str(), "tif" | "tiff") => "TIFF",
        _ if ext == "avif" => "AVIF",
        _ if ext == "c4d" => "C4D",
        _ => "",
    };
    // Avoid codec enumeration on cold start for small JPEGs. Large photos
    // stay on WIC so downsampling never needs a full-size RGBA staging area.
    if fmt == "JPEG" && j.g <= 2 && path.metadata()?.len() <= 4 << 20 {
        if let Some(im) = jpeg_frame(path, edge) {
            return Ok(im);
        }
    }
    if !fmt.is_empty() {
        let oriented = matches!(fmt, "JPEG" | "TIFF")
            && image::ImageReader::open(path)?
                .with_guessed_format()?
                .into_decoder()
                .ok()
                .and_then(|mut d| image::ImageDecoder::orientation(&mut d).ok())
                .is_some_and(|o| o != image::metadata::Orientation::NoTransforms);
        if !oriented {
            if let Ok(f) = unsafe { wic(path, edge, fmt, j.g, j.prefetch) } {
                return Ok(f);
            }
            anyhow::ensure!(GEN.load(Acquire) == j.g && !j.prefetch);
        }
    }
    anyhow::ensure!(!matches!(fmt, "AVIF" | "C4D"));
    type Alloc =
        unsafe extern "C" fn(*mut u8, usize, u32, u32, u32, u32, u32, *const u8, usize) -> *mut u8;
    unsafe extern "C" fn alloc(
        ctx: *mut u8,
        len: usize,
        w: u32,
        h: u32,
        ow: u32,
        oh: u32,
        pages: u32,
        name: *const u8,
        n: usize,
    ) -> *mut u8 {
        if len > 256 << 20 {
            return std::ptr::null_mut();
        }
        let slot = &mut *ctx.cast::<Option<Frame>>();
        slot.insert(Frame {
            w,
            h,
            orig: [ow, oh],
            px: vec![0; len],
            fmt: String::from_utf8_lossy(std::slice::from_raw_parts(name, n)).into_owned(),
            pages,
            size: 0,
        })
        .px
        .as_mut_ptr()
    }
    let mut f: Option<Frame> = None;
    let c = std::ffi::CString::new(j.path.as_str())?;
    unsafe {
        static MODULE: std::sync::OnceLock<libloading::os::windows::Library> =
            std::sync::OnceLock::new();
        if MODULE.get().is_none() {
            let lib = libloading::os::windows::Library::load_with_flags(
                std::env::current_exe()?.with_file_name("peek_pixels.dll"),
                0x800,
            )?;
            let _ = MODULE.set(lib);
        }
        let lib = MODULE.get().unwrap();
        let fun = lib.get::<unsafe extern "C" fn(
            *const i8,
            u32,
            u32,
            *const AtomicU64,
            u64,
            *mut u8,
            Alloc,
        ) -> bool>(b"peek_pixels_v2")?;
        anyhow::ensure!(fun(
            c.as_ptr(),
            j.page,
            edge,
            &GEN,
            j.g,
            (&mut f as *mut Option<Frame>).cast(),
            alloc
        ));
    }
    let mut f = f.unwrap();
    f.size = path.metadata()?.len();
    Ok(f)
}
fn worker(hwnd: usize) {
    loop {
        let mut j = WAIT
            .wait_while(NEXT.lock().unwrap(), |x| x.is_none())
            .unwrap()
            .take()
            .unwrap();
        if GEN.load(Acquire) != j.g {
            continue;
        }
        if j.g > 2 {
            STARTER.lock().unwrap().take();
        }
        let cached = neighbors::take(&j);
        j.hit = cached.is_some();
        let frame = cached.or_else(|| decode(&j).ok());
        let mut done = DONE.lock().unwrap();
        if GEN.load(Acquire) == j.g {
            *done = Some((j, frame));
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as _)), WM_APP + 2, WPARAM(0), LPARAM(0));
            }
        } else {
            drop(frame);
            if NEXT.lock().unwrap().is_none() {
                trim()
            }
        }
    }
}
fn trim() {
    unsafe {
        let _ = SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            Default::default(),
        );
    }
}
#[derive(Default)]
struct View {
    initializing: bool,
    started: Option<Instant>,
    id: u64,
    path: String,
    frame: Option<Frame>,
    gpu: Option<paint::Gpu>,
    dark: bool,
    check: u8,
    tools: review::Tools,
    page: u32,
    full: bool,
    z: f32,
    x: f32,
    y: f32,
    drag: Option<(i32, i32)>,
    bars: bool,
    opacity: f32,
}
fn size(h: HWND) -> (f32, f32) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(h, &mut r);
    }
    (r.right.max(1) as f32, r.bottom.max(1) as f32)
}
impl View {
    fn ensure_pixels(&mut self, h: HWND) {
        if !self.full && self.frame.as_ref().is_some_and(|f| [f.w, f.h] != f.orig) {
            self.full = true;
            self.request(h)
        }
    }
    fn request(&mut self, h: HWND) {
        let (w, b) = size(h);
        let g = GEN.fetch_add(1, AcqRel) + 1;
        let job = Job {
            hit: false,
            prefetch: false,
            g,
            id: self.id,
            path: self.path.clone(),
            page: self.page,
            full: self.full,
            edge: (w.max(b) as u32).clamp(128, 2048),
            start: Instant::now(),
        };
        if g <= 2
            && !self.full
            && self.page == 0
            && STARTER
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|t| t.is_finished())
        {
            if let Some(frame) = primed(&job, Path::new(&job.path)) {
                *DONE.lock().unwrap() = Some((job, Some(frame)));
                unsafe { self.commit(h) }
                return;
            }
        }
        *NEXT.lock().unwrap() = Some(job);
        WAIT.notify_one();
    }
    unsafe fn hide(&mut self, h: HWND, id: u64) {
        GEN.fetch_add(1, AcqRel);
        NEXT.lock().unwrap().take();
        DONE.lock().unwrap().take();
        let _ = ShowWindow(h, SW_HIDE);
        let _ = KillTimer(Some(h), 1);
        let _ = KillTimer(Some(h), 7);
        let _ = KillTimer(Some(h), 4);
        let _ = KillTimer(Some(h), 3);
        STARTER.lock().unwrap().take();
        neighbors::clear();
        let mut gpu = self.gpu.take();
        if let Some(g) = &mut gpu {
            g.bmp = None
        }
        *self = Self {
            initializing: self.initializing,
            gpu,
            ..Default::default()
        };
        if !suffix().is_empty() {
            emit(V::Presented(
                id,
                json!({"cacheAfterHide":neighbors::bytes()}).to_string(),
            ))
        }
        trim();
        emit(V::Hidden(id))
    }
    unsafe fn commit(&mut self, h: HWND) {
        let pending = DONE.lock().unwrap().take();
        let Some((j, f)) = pending else { return };
        if j.g != GEN.load(Acquire) || j.id != self.id {
            return;
        }
        let Some(f) = f else {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
            let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
            emit(V::Fallback(j.id));
            return;
        };
        let decode_ms = j.start.elapsed().as_secs_f64() * 1000.;
        let mut gpu = self.gpu.take();
        let immediate = gpu.is_none() && (self.initializing || f.w.max(f.h) <= 4096);
        if gpu.is_none() && !immediate {
            gpu = paint::Gpu::new(h, false)
                .or_else(|_| paint::Gpu::new(h, true))
                .ok();
        }
        SetTimer(Some(h), 3, 16, None);
        if self.tools.base.is_some() {
            if let Some(g) = &mut gpu {
                g.bmp = None
            }
        }
        if !immediate && gpu.as_mut().is_none_or(|g| g.upload(&f).is_err()) {
            emit(V::Fallback(j.id));
            return;
        }
        self.frame = Some(f);
        self.gpu = gpu;
        if self.tools.first {
            self.tools.first = false;
            self.align(h)
        }
        self.wake(h);
        if self.draw(h).is_err() {
            emit(V::Fallback(j.id));
            return;
        }
        if GEN.load(Acquire) != j.g {
            return;
        }
        let _ = SetWindowPos(
            h,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        static BACKGROUND: std::sync::Once = std::sync::Once::new();
        BACKGROUND.call_once(|| {
            let _ = PostMessageW(Some(h), WM_APP + 4, WPARAM(0), LPARAM(0));
        });
        if immediate {
            self.started.get_or_insert(j.start);
            if !self.first_image(h) {
                emit(V::Fallback(j.id));
                return;
            }
            let _ = PostMessageW(Some(h), WM_APP + 5, WPARAM(0), LPARAM(0));
        }
        if GEN.load(Acquire) != j.g {
            return;
        }
        static NORMAL: std::sync::Once = std::sync::Once::new();
        NORMAL.call_once(|| {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
            let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
        });
        neighbors::schedule(&j);
        emit(V::Shown(j.id, h.0 as u64));
        if !suffix().is_empty() {
            let f = self.frame.as_ref().unwrap();
            let p = &f.px;
            let mut info = json!({"decode_ms":decode_ms,"name":Path::new(&j.path).file_name().unwrap().to_string_lossy(),"format":f.fmt,"dim":[f.w,f.h],"pixel":[p[2],p[1],p[0],p[3]],"ms":j.start.elapsed().as_secs_f64()*1000.,"engine":if immediate{"DIB"}else{"D2D"},"videoCleared":true});
            if j.path.ends_with("alpha.png") {
                let n = p.chunks_exact(4).filter(|v| v[3] == 0).count();
                info["transparent"] = json!(n);
                info["filled"] = json!(p.len() / 4 - n);
                info["alphaPreserved"] = json!(n > 0);
                info["png"] = json!(actions::png(f).is_ok())
            }
            info["pages"] = json!(f.pages);
            info["warp"] = json!(self.gpu.as_ref().is_some_and(|g| g.chain.is_some()));
            info["hit"] = json!(j.hit);
            info["cache"] = json!(neighbors::PEAK.load(Acquire));
            if std::env::var_os("PEEK_ZOOM_TEST").is_some() && j.g <= 2 {
                SetTimer(Some(h), 7, 30, None);
            }
            self.verify(h, &mut info);
            emit(V::Presented(j.id, info.to_string()));
            if j.path.ends_with("test-close.jpg") {
                self.hide(h, j.id)
            }
        }
    }
    unsafe fn wake(&mut self, h: HWND) {
        self.bars = true;
        self.opacity = 1.;
        SetTimer(Some(h), 1, 2000, None);
    }
    fn scale(&self, h: HWND) -> f32 {
        if self.z > 0. {
            return self.z;
        }
        let (w, b) = size(h);
        let Some(f) = &self.frame else { return 1. };
        (w / f.orig[0] as f32)
            .min((b - 2. * paint::tokens::HEADER * paint::dpi(h)).max(1.) / f.orig[1] as f32)
            .min(1.)
    }
    unsafe fn handle(&mut self, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let (mut x, mut y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
        match m {
            WM_APP => {
                let d = *Box::from_raw(l.0 as *mut D);
                match d {
                    D::OpenOrSwitch {
                        request_id,
                        path,
                        dark,
                    } => {
                        paint::EN.store(!peek_proto::preferences::chinese(),std::sync::atomic::Ordering::Relaxed);
                        self.tools.first = true;
                        self.tools.long = false;
                        self.tools.hold = false;
                        self.tools.pin = false;
                        self.id = request_id;
                        self.path = path;
                        self.dark = dark;
                        self.page = 0;
                        self.full = false;
                        self.z = 0.;
                        self.x = 0.;
                        self.y = 0.;
                        self.request(h)
                    }
                    D::Hide { request_id } => self.hide(h, request_id),
                    D::Reveal(i) if i == self.id => {
                        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                        emit(V::Shown(i, h.0 as _))
                    }
                    D::Shutdown => PostQuitMessage(0),
                    D::Language(en)=>paint::EN.store(en,Relaxed),
                    D::Theme(v) => self.dark = v,
                    D::Rect([x, y, a, b]) => {
                        let _ = SetWindowPos(h, None, x, y, a, b, SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                    _ => {}
                }
            }
            k if k == WM_APP + 5 => {
                if self.frame.is_some() {
                    self.launch_gpu(h)
                }
            }
            k if k == WM_APP + 3 => {
                self.attach(h, *Box::from_raw(l.0 as *mut Option<paint::Gpu>));
                if let Some(t) = self.started.take() {
                    if !suffix().is_empty() && self.gpu.is_some() && self.draw(h).is_ok() {
                        let _ = std::fs::write(
                            "gpu-ready-ms",
                            format!("{:.3}", t.elapsed().as_secs_f64() * 1000.),
                        );
                    }
                }
            }
            k if k == WM_APP + 4 => {
                // Defer the system menu until the first painted frame.
                let style = GetWindowLongW(h, GWL_STYLE) as u32;
                SetWindowLongW(h, GWL_STYLE, (style | WS_SYSMENU.0) as i32);
                round_window(h);
                std::thread::spawn(neighbors::worker);
                HWND_ID.store(h.0 as _, Release);

                let _hook = windows::Win32::UI::Accessibility::SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(foreground),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
            }
            k if k == WM_APP + 2 => self.commit(h),
            WM_CLOSE => self.hide(h, self.id),
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let _ = BeginPaint(h, &mut ps);
                if self.gpu.is_none() && self.frame.is_some() {
                    self.first_image(h);
                } else {
                    let _ = self.draw(h);
                }
                let _ = EndPaint(h, &ps);
                return Some(LRESULT(0));
            }
            WM_EXITSIZEMOVE if self.frame.is_some() && !self.full => {
                self.request(h);
            }
            WM_SIZE => {
                if let Some(g) = self.gpu.as_ref() {
                    let (a, b) = size(h);
                    let dims = windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                        width: a as _,
                        height: b as _,
                    };
                    if let Ok(rt) =
                        g.rt.cast::<windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget>()
                    {
                        let _ = rt.Resize(&dims);
                    } else if g.rt.GetPixelSize() != dims {
                        self.gpu = None;
                        if let Ok(mut g) = paint::Gpu::new(h, true) {
                            if let Some(r) = &mut self.tools.base {
                                if g.upload(&r.frame).is_ok() {
                                    r.bmp = g.bmp.take().unwrap()
                                }
                            }
                            if let Some(f) = &self.frame {
                                let _ = g.upload(f);
                            }
                            g.labels(h);
                            self.gpu = Some(g);
                        }
                    }
                    if self.tools.long {
                        self.align(h)
                    }
                }
            }
            WM_TIMER if w.0 == 7 => {
                let _ = KillTimer(Some(h), 7);
                if let Some(t) = self.started {
                    let old = self.scale(h);
                    self.handle(h, WM_MOUSEWHEEL, WPARAM(120 << 16), LPARAM(0));
                    let ok = self.first_image(h);
                    emit(V::Presented(
                        self.id,
                        json!({"earlyZoom":[old,self.scale(h),t.elapsed().as_secs_f64()*1000.,ok]})
                            .to_string(),
                    ));
                }
            }
            WM_TIMER if w.0 == 3 => {
                let _ = KillTimer(Some(h), 3);
                if let Some(g) = self.gpu.as_mut() {
                    g.labels(h);
                }
            }
            WM_TIMER if w.0 == 4 => {
                let _ = KillTimer(Some(h), 4);
                self.tools.toast.clear();
            }
            WM_MOUSEWHEEL if self.tools.long && w.0 & 8 == 0 => {
                if let Some(f) = &self.frame {
                    let max = (self.scale(h) * f.orig[1] as f32 - size(h).1
                        + 2. * paint::tokens::HEADER * paint::dpi(h))
                    .max(0.)
                        / 2.;
                    self.y =
                        (self.y + (w.0 >> 16) as i16 as f32 * 0.8 * paint::dpi(h)).clamp(-max, max)
                }
            }
            WM_TIMER => {
                if self.bars {
                    self.bars = false;
                    SetTimer(Some(h), 1, 20, None);
                }
                self.opacity = (self.opacity - 0.15).max(0.);
                if self.opacity <= 0. {
                    let _ = KillTimer(Some(h), 1);
                }
            }
            WM_MOUSEWHEEL => {
                let mut pt = POINT { x, y };
                let _ = ScreenToClient(h, &mut pt);
                let (a, b) = size(h);
                let old = self.scale(h);
                let z = (old
                    * if (w.0 >> 16) as i16 > 0 {
                        1.2
                    } else {
                        1. / 1.2
                    })
                .clamp(0.002, 32.);
                let (u, v) = (pt.x as f32 - a / 2., pt.y as f32 - b / 2.);
                self.x = u - (u - self.x) * z / old;
                self.y = v - (v - self.y) * z / old;
                self.z = z;
                if z >= 1. && !self.full {
                    self.full = true;
                    self.request(h)
                }
                self.wake(h);
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (a, b) = size(h);
                let d = paint::dpi(h);
                x = (x as f32 / d) as _;
                y = (y as f32 / d) as _;
                if y < paint::tokens::HEADER as i32 && self.opacity > 0. {
                    let n = ((a / d - x as f32) / paint::button(a / d)) as usize;
                    if n >= paint::LABELS.len() {
                        let _ = ReleaseCapture();
                        let _ = PostMessageW(Some(h), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as _), l);
                    } else {
                        if n == 8 {
                            self.tools.pin = !self.tools.pin;
                            if self.tools.pin {
                                self.ensure_pixels(h)
                            }
                        } else {
                            self.action(h, n)
                        }
                    }
                } else if y as f32 > b / d - paint::tokens::HEADER && self.opacity > 0. {
                    let n = ((x as f32 - a / d / 2. + 150.) / 100.).floor() as i32;
                    if (0..3).contains(&n) {
                        self.action(h, 8 + n as usize)
                    }
                } else if self.tools.hold || self.tools.pin {
                    self.tools.pos = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
                    let _ = self.pick(h);
                } else if self.compare().is_some()
                    && (x as f32 * d - self.tools.split * a).abs() < 10. * d
                {
                    SetCapture(h);
                    self.tools.sliding = true;
                } else if m == WM_LBUTTONDBLCLK {
                    self.action(h, if self.z == 0. { 5 } else { 6 })
                } else {
                    SetCapture(h);
                    self.drag = Some((l.0 as i16 as i32, (l.0 >> 16) as i16 as i32))
                }
            }
            WM_MOUSEMOVE => {
                self.tools.pos = (x, y);
                if self.tools.sliding {
                    self.tools.split = (x as f32 / size(h).0).clamp(0.02, 0.98)
                } else if let Some((a, b)) = self.drag {
                    self.x += (x - a) as f32;
                    self.y += (y - b) as f32;
                    self.drag = Some((x, y))
                }
                self.wake(h);
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                self.tools.sliding = false;
                self.drag = None;
                if m == WM_LBUTTONUP {
                    let _ = ReleaseCapture();
                }
            }
            WM_KEYUP if w.0 == 73 => self.tools.hold = false,
            WM_KILLFOCUS => self.tools.hold = false,
            WM_KEYDOWN => match w.0 {
                27 if self.tools.base.is_some() => self.tools.base = None,
                66 if l.0 & (1 << 30) == 0 => self.check = (self.check + 1) % 4,
                73 => {
                    self.tools.hold = true;
                    self.ensure_pixels(h)
                }
                67 if GetKeyState(17) >= 0 && l.0 & (1 << 30) == 0 => self.lock(),
                27 | 32 => self.hide(h, self.id),
                71 => self.action(h, 8),
                37 | 39
                    if self.tools.base.is_some()
                        || self.frame.as_ref().is_some_and(|f| f.pages == 1) =>
                {
                    neighbors::arrow(self.id, self.path.clone(), w.0 == 39)
                }
                37 => self.action(h, 7),
                39 => self.action(h, 4),
                67 if GetKeyState(17) < 0 => self.action(h, 9),
                _ => return None,
            },
            _ => return None,
        }
        let _ = InvalidateRect(Some(h), None, false);
        Some(LRESULT(0))
    }
}
thread_local! {static UI:std::cell::RefCell<View>=Default::default();}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    UI.with(|v| {
        v.try_borrow_mut()
            .ok()
            .and_then(|mut v| v.handle(h, m, w, l))
    })
    .unwrap_or_else(|| DefWindowProcW(h, m, w, l))
}
static HWND_ID: AtomicU64 = AtomicU64::new(0);
unsafe extern "system" fn foreground(
    _: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    _: u32,
    h: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let v = HWND(HWND_ID.load(Acquire) as _);
    if v != h && IsWindowVisible(v).as_bool() {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0; 1024];
            let mut n = 1024;
            let ok = QueryFullProcessImageNameW(
                p,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buf.as_mut_ptr()),
                &mut n,
            )
            .is_ok();
            let _ = CloseHandle(p);
            let name = String::from_utf16_lossy(&buf[..n as usize]).to_lowercase();
            if ok && (name.ends_with("\\explorer.exe") || name.ends_with("\\rustyfiles.exe")) {
                return;
            }
        }
        let _ = SetWindowPos(
            v,
            Some(HWND_NOTOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE,
        );
    }
}
fn main() -> anyhow::Result<()> {
    if !std::env::args().any(|s| s == "--managed") {
        return Ok(());
    }

    unsafe {
        // Short input-latency boost. Restore the normal thread priority
        // after the first frame, with a non-blocking input loop during startup.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let d = GetDpiForSystem() as i32;
        let (a, b) = if suffix().is_empty() {
            (980 * d / 96, 710 * d / 96)
        } else {
            (500, 360)
        };
        prime(a, b, d as u32);
        let (mounted, window) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if serve(window).is_err() {
                std::process::exit(1)
            }
        });
        let (launch, job) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok(hwnd) = job.recv() {
                worker(hwnd)
            }
        });
        let i = HINSTANCE(GetModuleHandleW(None)?.0);
        let class = w!("Peek.Fast2D");
        RegisterClassW(&WNDCLASSW {
            style: CS_DBLCLKS,
            hIcon: LoadIconW(Some(i),IDI_APPLICATION)?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpfnWndProc: Some(proc),
            lpszClassName: class,
            hInstance: i,
            ..Default::default()
        });
        let h = CreateWindowExW(
            WS_EX_APPWINDOW,
            class,
            w!("Pick"),
            WS_POPUP | WS_THICKFRAME,
            (GetSystemMetrics(SM_CXSCREEN) - a) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - b) / 2,
            a,
            b,
            None,
            None,
            Some(i),
            None,
        )?;

        // This canvas has no text fields. Keep C/B/I shortcuts out of IME composition.
        let _ = windows::Win32::UI::Input::Ime::ImmAssociateContext(h, Default::default());
        let hwnd = h.0 as usize;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        launch.send(hwnd)?;
        mounted.send(hwnd)?;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
