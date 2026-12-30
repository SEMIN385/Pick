use super::*;
use base64::Engine;
fn bounded(r: impl Read, max: u64) -> Result<Vec<u8>> {
    let mut b = vec![];
    r.take(max).read_to_end(&mut b)?;
    Ok(b)
}
fn vectorcraft(file: File) -> Result<Option<(Vec<u8>, &'static str)>> {
    let b = if let Ok(mut zip) = zip::ZipArchive::new(file.try_clone()?) {
        let mut names = zip
            .file_names()
            .flatten()
            .filter(|s| {
                s.to_ascii_lowercase().ends_with(".png") || s.to_ascii_lowercase().ends_with(".svg")
            })
            .take(1000)
            .map(String::from)
            .collect::<Vec<_>>();
        names.sort_by_key(|s| {
            !s.to_lowercase().contains("preview") && !s.to_lowercase().contains("thumb")
        });
        if let Some(n) = names.first() {
            bounded(zip.by_name(n)?, 16 << 20)?
        } else {
            return Ok(None);
        }
    } else {
        let mut f = file;
        f.rewind()?;
        let b = bounded(f, 16 << 20)?;
        if let Ok(j) = serde_json::from_slice::<serde_json::Value>(&b) {
            let Some(data) = ["preview", "thumbnail", "svg"]
                .iter()
                .find_map(|k| j[k].as_str())
            else {
                return Ok(None);
            };
            if data.contains("base64,") {
                base64::engine::general_purpose::STANDARD
                    .decode(data.split_once("base64,").unwrap().1)?
            } else {
                data.as_bytes().to_vec()
            }
        } else {
            b
        }
    };
    if let Some(i) = memchr::memmem::find(&b, b"\x89PNG\r\n\x1a\n") {
        let (img, _) = decode(Cursor::new(&b[i..]))?;
        let mut png = Cursor::new(vec![]);
        img.write_to(&mut png, ImageFormat::Png)?;
        return Ok(Some((png.into_inner(), "image/png")));
    }
    if let Some(i) = memchr::memmem::find(&b, b"<svg") {
        let Some(end) = memchr::memmem::find(&b[i..], b"</svg>") else {
            return Ok(None);
        };
        let mut opt = resvg::usvg::Options::default();
        opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree = resvg::usvg::Tree::from_data(&b[i..i + end + 6], &opt)?;
        let size = tree.size().to_int_size();
        let (w, h) = dims(size.width(), size.height(), 4096)?;
        let mut pix = resvg::tiny_skia::Pixmap::new(w, h).context("SVG")?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(
                w as f32 / size.width() as f32,
                h as f32 / size.height() as f32,
            ),
            &mut pix.as_mut(),
        );
        return Ok(Some((pix.encode_png()?, "image/png")));
    }
    Ok(None)
}
pub fn extra(src: &Source) -> Result<Option<Frame>> {
    let ext = src
        .path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_uppercase();
    let mut meta = json!({"size":src.size,"format":ext,"pages":1});
    let bytes = match ext.as_str() {
        "VECTORCRAFT" => {
            if let Ok(Some((b, m))) = vectorcraft(File::open(&src.path)?) {
                meta["mime"] = json!(m);
                b
            } else {
                meta["card"] = json!("VectorCraft\n未发现可读预览，请用默认软件打开");
                vec![]
            }
        }
        "OTF" | "TTF" | "WOFF2" => {
            ensure!(src.size <= 40 << 20);
            meta["desk"] = json!("font");
            bounded(File::open(&src.path)?, 40 << 20)?
        }
        "MD" | "JSON" | "TOML" | "YAML" | "YML" | "TXT" | "LOG" | "RS" | "TS" | "CSS" | "HTML" => {
            meta["desk"] = json!("text");
            let b = bounded(File::open(&src.path)?, 2 << 20)?;
            if ext == "MD" {
                meta["html"] = json!(markdown::to_html(&String::from_utf8_lossy(&b)));
            }
            meta["cut"] = json!(src.size > 2 << 20);
            b
        }
        "ZIP" | "7Z" => {
            let mut list = vec![];
            let mut total = 0u128;
            let mut count = 0;
            let mut push = |name: &str, size: u64, dir: bool| {
                if !dir {
                    count += 1;
                    total += size as u128
                }
                if list.len() < 20000 {
                    list.push(name.chars().take(512).collect::<String>())
                }
            };
            if ext == "ZIP" {
                let mut z = zip::ZipArchive::new(File::open(&src.path)?)?;
                for i in 0..z.len() {
                    let entry = z.by_index_raw(i)?;
                    push(&entry.name()?, entry.size(), entry.is_dir())
                }
            } else {
                for entry in sevenz_rust2::Archive::open(&src.path)?.files {
                    push(&entry.name, entry.size, entry.is_directory)
                }
            }
            list.sort();
            meta["desk"] = json!("text");
            let mut text = format!(
                "{} 个文件 · 压缩后占原始 {:.1}%\n\n",
                count,
                100. * src.size as f64 / total.max(1) as f64
            );
            let mut previous = vec![];
            for path in list {
                let parts = path
                    .trim_end_matches('/')
                    .split('/')
                    .map(String::from)
                    .collect::<Vec<_>>();
                let same = parts
                    .iter()
                    .zip(&previous)
                    .take_while(|(a, b)| a == b)
                    .count();
                for (i, s) in parts.iter().enumerate().skip(same) {
                    text += &format!("{}└ {}\n", "  ".repeat(i.min(24)), s)
                }
                previous = parts
            }
            text.into_bytes()
        }
        _ => return Ok(None),
    };
    Ok(Some(Frame { meta, bytes }))
}
