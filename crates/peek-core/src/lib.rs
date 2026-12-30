use anyhow::{bail, ensure, Context, Result};
use image::{DynamicImage as Img, ImageDecoder, ImageFormat, ImageReader};
use serde_json::json;
use std::{
    fs::File,
    io::{BufReader, Cursor, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
pub mod desk;
pub mod pdf;
pub mod psd;
mod raw;
pub mod studio;
mod ycbcr;
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum PreviewKind {
    Raster,
    VectorDocument,
    Video,
    HdrFloat,
    SceneThumbnail,
    Mesh3D,
    Unsupported,
}
use PreviewKind::*;
pub fn detect(h: &[u8], ext: &str) -> (PreviewKind, String) {
    let has = |s: &[u8]| h.windows(s.len()).any(|v| v == s);
    let ext = ext.to_ascii_uppercase();
    if h.starts_with(&[118, 47, 49, 1]) {
        return (HdrFloat, "EXR".into());
    }
    if h.starts_with(b"#?RADIANCE") || h.starts_with(b"#?RGBE") {
        return (HdrFloat, "HDR".into());
    }
    if h.starts_with(b"BLENDER")
        || ext == "BLEND" && (h.starts_with(&[31, 139]) || h.starts_with(&[40, 181, 47, 253]))
    {
        return (SceneThumbnail, "BLEND".into());
    }
    if ext == "C4D" {
        return (SceneThumbnail, ext);
    }
    if h.starts_with(b"ISO-10303-21") {
        return (Mesh3D, "STEP".into());
    }
    if h.starts_with(b"glTF") {
        return (Mesh3D, "GLB".into());
    }
    if matches!(
        ext.as_str(),
        "FBX" | "GLTF" | "STL" | "OBJ" | "PLY" | "IGES" | "IGS"
    ) {
        return (Mesh3D, ext);
    }
    let fmt = if h.starts_with(b"8BPS") {
        if h.get(5) == Some(&2) {
            "PSB"
        } else {
            "PSD"
        }
    } else if has(b"%PDF-") {
        return (VectorDocument, "PDF".into());
    } else if h.get(4..8) == Some(b"ftyp") {
        if has(b"avif") || has(b"avis") {
            "AVIF"
        } else if has(b"crx ") {
            "CR3"
        } else if has(b"qt  ") {
            return (Video, "MOV".into());
        } else if [
            b"isom", b"iso2", b"mp41", b"mp42", b"avc1", b"M4V ", b"dash",
        ]
        .iter()
        .any(|s| has(*s))
        {
            return (Video, "MP4".into());
        } else {
            "Unknown"
        }
    } else if h.starts_with(b"\x1a\x45\xdf\xa3") && has(b"webm") {
        return (Video, "WebM".into());
    } else if h.starts_with(b"FUJIFILMCCD-RAW") {
        "RAF"
    } else if h.starts_with(b"IIRO")
        || h.starts_with(b"II RS")
        || h.starts_with(b"IIRS")
        || h.starts_with(b"MMOR")
    {
        "ORF"
    } else if h.starts_with(b"II*\0") || h.starts_with(b"MM\0*") {
        match ext.as_str() {
            "ARW" | "NEF" | "DNG" | "ORF" => &ext,
            _ => "TIFF",
        }
    } else if has(b"<svg") || (ext == "SVG" && has(b"<?xml")) {
        "SVG"
    } else {
        match image::guess_format(h) {
            Ok(ImageFormat::Jpeg) => "JPEG",
            Ok(ImageFormat::Png) => "PNG",
            Ok(ImageFormat::WebP) => "WebP",
            Ok(ImageFormat::Gif) => "GIF",
            Ok(ImageFormat::Bmp) => "BMP",
            Ok(ImageFormat::Ico) => "ICO",
            _ => "Unknown",
        }
    };
    (
        if fmt == "Unknown" {
            Unsupported
        } else {
            Raster
        },
        fmt.into(),
    )
}
pub struct Source {
    pub path: PathBuf,
    pub size: u64,
    pub kind: PreviewKind,
    pub format: String,
}
pub fn inspect(path: &Path) -> Result<Source> {
    let mut f = File::open(path)?;
    let m = f.metadata()?;
    ensure!(m.is_file(), "请选择文件");
    let mut h = [0; 64];
    let n = f.read(&mut h)?;
    let (mut kind, mut format) = detect(
        &h[..n],
        path.extension().and_then(|v| v.to_str()).unwrap_or(""),
    );
    if kind == Unsupported {
        let mut b = [0; 1024];
        f.rewind()?;
        let n = f.read(&mut b)?;
        if b[..n].windows(5).any(|x| x == b"%PDF-") {
            kind = VectorDocument;
            format = "PDF".into()
        } else if b[..n].windows(4).any(|x| x == b"<svg") {
            kind = Raster;
            format = "SVG".into()
        }
    }
    Ok(Source {
        path: path.into(),
        size: m.len(),
        kind,
        format,
    })
}
type Check<'a> = &'a dyn Fn() -> bool;
fn check(ok: Check) -> Result<()> {
    ensure!(ok(), "已取消");
    Ok(())
}
fn dims(w: u32, h: u32, max: u32) -> Result<(u32, u32)> {
    ensure!(w > 0 && h > 0, "尺寸无效");
    let d = w.max(h).min(max) as u64;
    let scale = |n: u32| (n as u64 * d / w.max(h) as u64).max(1) as u32;
    let (a, b) = (scale(w), scale(h));
    ensure!(
        a as u64 * b as u64 <= 100_000_000 && a.max(b) <= 300000,
        "图像超出安全解码预算"
    );
    Ok((a, b))
}
struct Interruptible<'a>(File, Check<'a>);
impl Read for Interruptible<'_> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if !(self.1)() {
            return Err(std::io::Error::other("已取消"));
        }
        let n = b.len().min(65536);
        self.0.read(&mut b[..n])
    }
}
impl Seek for Interruptible<'_> {
    fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(p)
    }
}
fn decode<R: std::io::BufRead + Seek>(r: R) -> Result<(Img, String)> {
    let mut reader = ImageReader::new(r).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let mut d = reader.into_decoder()?;
    let mode = format!("{:?}", d.color_type());
    ensure!(
        d.total_bytes() <= 512 * 1024 * 1024,
        "位图超出 512 MiB 解码预算"
    );
    let icc = d.icc_profile().ok().flatten();
    let o = d
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = Img::from_decoder(d)?;
    if let Some(p) = icc {
        let mut rgba = img.to_rgba8();
        if convert(&p, &mut rgba, false) {
            img = Img::ImageRgba8(rgba);
        }
    }
    img.apply_orientation(o);
    Ok((img, mode))
}
fn convert(bytes: &[u8], pixels: &mut [u8], cmyk: bool) -> bool {
    use moxcms::{ColorProfile, Layout};
    if bytes.len() > 8388608 {
        return false;
    }
    let Ok(p) = ColorProfile::new_from_slice(bytes) else {
        return false;
    };
    if cmyk != (bytes.get(16..20) == Some(b"CMYK")) {
        return false;
    }
    let Ok(t) = p.create_transform_8bit(
        Layout::Rgba,
        &ColorProfile::new_srgb(),
        Layout::Rgba,
        Default::default(),
    ) else {
        return false;
    };
    let mut out = vec![0; 65536];
    for chunk in pixels.chunks_mut(65536) {
        if t.transform(chunk, &mut out[..chunk.len()]).is_err() {
            return false;
        }
        for (s, d) in chunk.chunks_exact_mut(4).zip(out.chunks_exact(4)) {
            s[..3].copy_from_slice(&d[..3]);
            if cmyk {
                s[3] = 255
            }
        }
    }
    true
}
pub struct Frame {
    pub meta: serde_json::Value,
    pub bytes: Vec<u8>,
}
pub fn render(
    src: &Source,
    full: bool,
    first: bool,
    page: u32,
    zoom: f32,
    runtime: &Path,
    ok: Check,
) -> Result<Frame> {
    pixels(src, full, first, page, zoom, runtime, ok, None)
}
pub fn pixels(
    src: &Source,
    full: bool,
    first: bool,
    page: u32,
    zoom: f32,
    runtime: &Path,
    ok: Check,
    edge: Option<u32>,
) -> Result<Frame> {
    check(ok)?;
    let mut meta = json!({"format":src.format,"size":src.size,"pages":1,"mode":"","mime":"image/png","width":0,"height":0});
    let max = if full { u32::MAX } else { edge.unwrap_or(4096) };
    let file = File::open(&src.path)?;
    let (img, mode) = match src.format.as_str() {
        "BLEND" => studio::scene(BufReader::new(Interruptible(file, ok)), ok, 32 << 20)?,
        _ if src.kind == HdrFloat => {
            let (w, h, px, mode) = studio::float(
                BufReader::new(Interruptible(file, ok)),
                src.format == "EXR",
                ok,
                512 << 20,
            )?;
            meta["width"] = json!(w);
            meta["height"] = json!(h);
            meta["mode"] = json!(mode);
            meta["float"] = json!(true);
            check(ok)?;
            return Ok(Frame {
                meta,
                bytes: bytemuck::cast_slice(&px).to_vec(),
            });
        }
        _ if src.kind == Mesh3D => {
            ensure!(src.size <= 128 << 20, "模型超出 128 MiB");
            let mut bytes = vec![];
            Interruptible(file, ok)
                .take(128 << 20)
                .read_to_end(&mut bytes)?;
            meta["mesh"] = json!(true);
            return Ok(Frame { meta, bytes });
        }
        _ if src.kind == Video => {
            meta["video"] = json!(true);
            return Ok(Frame {
                meta,
                bytes: vec![],
            });
        }
        "AVIF" => {
            ensure!(src.size <= 128 << 20, "AVIF 过大");
            meta["mime"] = json!("image/avif");
            meta["mode"] = json!("AVIF");
            let mut bytes = vec![];
            Interruptible(file, ok)
                .take(128 << 20)
                .read_to_end(&mut bytes)?;
            check(ok)?;
            return Ok(Frame { meta, bytes });
        }
        "PSD" | "PSB" => psd::read(file, max, first, &mut meta, ok)?,
        "PDF" => pdf::page(&src.path, page, zoom, runtime, &mut meta, ok)?,
        "RAF" | "ORF" | "DNG" | "ARW" | "NEF" | "CR3" => {
            decode(Cursor::new(raw_preview(file, ok)?))?
        }
        "SVG" => {
            ensure!(src.size <= 8 << 20, "SVG 过大");
            let mut data = vec![];
            file.take(8 << 20).read_to_end(&mut data)?;
            let mut opt = resvg::usvg::Options::default();
            opt.fontdb_mut().load_system_fonts();
            opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
            let tree = resvg::usvg::Tree::from_data(&data, &opt)?;
            let size = tree.size().to_int_size();
            let (w, h) = (size.width(), size.height());
            meta["width"] = json!(w);
            meta["height"] = json!(h);
            let (a, b) = dims(w, h, max)?;
            let mut pix = resvg::tiny_skia::Pixmap::new(a, b).context("SVG 尺寸错误")?;
            resvg::render(
                &tree,
                resvg::tiny_skia::Transform::from_scale(a as f32 / w as f32, b as f32 / h as f32),
                &mut pix.as_mut(),
            );
            check(ok)?;
            meta["mode"] = json!("RGBA");
            return Ok(Frame {
                meta: {
                    meta["buffer"] = json!([a, b]);
                    meta
                },
                bytes: if edge.is_some() {
                    {
                        let mut bytes = pix.take();
                        for p in bytes.chunks_exact_mut(4) {
                            p.swap(0, 2)
                        }
                        bytes
                    }
                } else {
                    pix.encode_png()?
                },
            });
        }
        "Unknown" => bail!("暂不支持此格式。AI 请启用 PDF 兼容保存"),
        "TIFF" => decode(BufReader::new(Interruptible(file, ok)))
            .or_else(|_| ycbcr::read(&src.path, ok))?,
        _ => decode(BufReader::new(Interruptible(file, ok)))?,
    };
    check(ok)?;
    meta["mode"] = json!(mode);
    if meta["width"] == 0 {
        meta["width"] = json!(img.width());
        meta["height"] = json!(img.height());
    }
    let img = if img.width().max(img.height()) > max {
        img.thumbnail(max, max)
    } else {
        img
    };
    check(ok)?;
    let mut bytes = vec![];
    use image::{codecs::png::*, ImageEncoder};
    let rgba = img.into_rgba8();
    if edge.is_some() {
        meta["buffer"] = json!([rgba.width(), rgba.height()]);
        let mut bytes = rgba.into_raw();
        for p in bytes.chunks_exact_mut(4) {
            if p[3] != 255 {
                for i in 0..3 {
                    p[i] = ((p[i] as u16 * p[3] as u16 + 127) / 255) as u8
                }
            }
            p.swap(0, 2)
        }
        return Ok(Frame { meta, bytes });
    }
    PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::NoFilter)
        .write_image(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            image::ExtendedColorType::Rgba8,
        )?;
    check(ok)?;
    Ok(Frame { meta, bytes })
}
pub use raw::raw_preview;
pub fn range(header: Option<&str>, len: u64) -> Option<(u64, u64)> {
    if len == 0 {
        return None;
    }
    let (a, b) = header
        .unwrap_or("bytes=0-")
        .strip_prefix("bytes=")?
        .split_once('-')?;
    let start = if a.is_empty() {
        len.saturating_sub(b.parse().ok()?)
    } else {
        a.parse().ok()?
    };
    let end = if b.is_empty() || a.is_empty() {
        len - 1
    } else {
        b.parse::<u64>().ok()?.min(len - 1)
    };
    (start <= end).then(|| (start, end.min(start.saturating_add(1024 * 1024 - 1))))
}
#[test]
fn icc() {
    let p = moxcms::ColorProfile::new_srgb().encode().unwrap();
    let mut data = [128, 25, 100, 77];
    assert!(convert(&p, &mut data, false));
    assert_eq!(data[3], 77);
}
