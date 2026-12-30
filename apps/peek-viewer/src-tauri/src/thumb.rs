use anyhow::{ensure, Result};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use windows::Win32::System::{JobObjects::*, Threading::*};
struct Source {
    len: u64,
    pos: u64,
}
impl Read for Source {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = b
            .len()
            .min(65536)
            .min(self.len.saturating_sub(self.pos) as usize);
        if n == 0 {
            return Ok(0);
        }
        let mut out = io::stdout().lock();
        out.write_all(&self.pos.to_le_bytes())?;
        out.write_all(&(n as u32).to_le_bytes())?;
        out.flush()?;
        io::stdin().read_exact(&mut b[..n])?;
        self.pos += n as u64;
        Ok(n)
    }
}
impl Seek for Source {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        self.pos = match p {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}
pub fn run() -> Result<()> {
    unsafe {
        let job = CreateJobObjectW(None, None)?;
        let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        limit.ProcessMemoryLimit = 56 << 20;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&limit as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&limit) as _,
        )?;
        AssignProcessToJobObject(job, GetCurrentProcess())?;
    }
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(4));
        std::process::exit(3)
    });
    let len = std::env::args().nth(2).unwrap_or_default().parse::<u64>()?;
    let cx = std::env::args()
        .nth(3)
        .unwrap_or_default()
        .parse::<u32>()?
        .clamp(1, 512);
    let mut r = BufReader::new(Source { pos: 0, len });
    let mut h = [0; 64];
    let n = r.read(&mut h)?;
    r.rewind()?;
    let (_, fmt) = peek_core::detect(&h[..n], "blend");
    let mut meta = serde_json::json!({});
    let img = match fmt.as_str() {
        "PSD" | "PSB" => peek_core::psd::read(r, cx, true, &mut meta, &|| true)?.0,
        "BLEND" => peek_core::studio::scene(r, &|| true, 12 << 20)?.0,
        "PDF" => peek_core::pdf::stream(r, 0, 1., &super::media::runtime(), &mut meta, &|| true)?.0,
        "EXR" | "HDR" => {
            let (w, h, v, _) = peek_core::studio::float(r, fmt == "EXR", &|| true, 26 << 20)?;
            let mut rgba = image::RgbaImage::new(w, h);
            for (p, c) in rgba.pixels_mut().zip(v.chunks_exact(4)) {
                for j in 0..3 {
                    let x = c[j].max(0.);
                    p[j] = ((x / (1. + x)).sqrt() * 255.) as u8
                }
                p[3] = 255
            }
            image::DynamicImage::ImageRgba8(rgba)
        }
        _ => {
            let mut text = vec![];
            r.take(4 << 20).read_to_end(&mut text)?;
            let mut pts = vec![];
            for line in String::from_utf8_lossy(&text).lines().take(50000) {
                let data = if let Some(s) = line.strip_prefix("v ") {
                    s
                } else if line.contains("CARTESIAN_POINT") {
                    line.rsplit('(').next().unwrap_or("")
                } else {
                    continue;
                };
                let v: Vec<f32> = data
                    .split([' ', ',', ')'])
                    .filter_map(|s| s.parse().ok())
                    .take(3)
                    .collect();
                if v.len() == 3 {
                    pts.push((v[0] - 0.5 * v[2], v[1] + 0.35 * v[2]))
                }
            }
            ensure!(pts.len() > 1);
            let mut rgba = image::RgbaImage::new(cx, cx);
            let mut lo = (f32::MAX, f32::MAX);
            let mut hi = (f32::MIN, f32::MIN);
            for &(x, y) in &pts {
                lo = (lo.0.min(x), lo.1.min(y));
                hi = (hi.0.max(x), hi.1.max(y))
            }
            let scale = 0.8 * cx as f32 / (hi.0 - lo.0).max(hi.1 - lo.1).max(0.00001);
            for (x, y) in pts {
                for j in 0..4 {
                    for k in 0..4 {
                        let i = ((x - lo.0) * scale) as u32 + cx / 10 + j;
                        let y = ((hi.1 - y) * scale) as u32 + cx / 10 + k;
                        if i < cx && y < cx {
                            rgba.put_pixel(i, y, image::Rgba([60, 121, 200, 255]))
                        }
                    }
                }
            }
            image::DynamicImage::ImageRgba8(rgba)
        }
    };
    let mut px = img.thumbnail(cx, cx).into_rgba8();
    for p in px.pixels_mut() {
        p.0.swap(0, 2);
        for i in 0..3 {
            p[i] = (p[i] as u16 * p[3] as u16 / 255) as u8
        }
    }
    let mut out = io::stdout().lock();
    out.write_all(&u64::MAX.to_le_bytes())?;
    out.write_all(&px.width().to_le_bytes())?;
    out.write_all(&px.height().to_le_bytes())?;
    out.write_all(&px)?;
    out.flush()?;
    Ok(())
}
