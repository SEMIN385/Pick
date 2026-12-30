use super::*;
pub fn blend<R: Read>(mut f: R, ok: Check, limit: usize) -> Result<(Img, String)> {
    let mut h = [0; 12];
    f.read_exact(&mut h)?;
    ensure!(h.starts_with(b"BLENDER"));
    let wide = h[7] == b'-';
    let le = h[8] == b'v';
    let int = |b: &[u8]| {
        let mut a = [0; 4];
        a.copy_from_slice(b);
        if le {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        }
    };
    let mut skipped = 0;
    loop {
        check(ok)?;
        let mut block = [0; 24];
        f.read_exact(&mut block[..if wide { 24 } else { 20 }])?;
        let n = int(&block[4..8]) as usize;
        if &block[..4] == b"TEST" {
            let mut wh = [0; 8];
            f.read_exact(&mut wh)?;
            let (w, hgt) = (int(&wh[..4]), int(&wh[4..]));
            ensure!(
                w > 0
                    && hgt > 0
                    && w.max(hgt) <= 8192
                    && w as usize * hgt as usize * 4 + 8 == n
                    && n <= limit
            );
            let mut rgba = image::RgbaImage::new(w, hgt);
            f.read_exact(&mut rgba)?;
            image::imageops::flip_vertical_in_place(&mut rgba);
            return Ok((
                Img::ImageRgba8(rgba),
                format!(
                    "Blender {} · {} bit",
                    String::from_utf8_lossy(&h[9..]),
                    if wide { 64 } else { 32 }
                ),
            ));
        }
        skipped += n + 20;
        ensure!(
            &block[..4] != b"ENDB" && skipped <= 128 << 20,
            "无 TEST 预览"
        );
        let mut left = n;
        let mut buf = [0; 32768];
        while left > 0 {
            check(ok)?;
            let l = left.min(buf.len());
            f.read_exact(&mut buf[..l])?;
            left -= l
        }
    }
}
pub fn scene<R: Read + Seek>(mut f: R, ok: Check, limit: usize) -> Result<(Img, String)> {
    let mut h = [0; 4];
    f.read_exact(&mut h)?;
    f.rewind()?;
    match h {
        [31, 139, ..] => blend(flate2::read::GzDecoder::new(f), ok, limit),
        [40, 181, 47, 253] => blend(
            ruzstd::decoding::StreamingDecoder::new(f)
                .map_err(|_| anyhow::anyhow!("Zstd 头无效"))?,
            ok,
            limit,
        ),
        _ => blend(f, ok, limit),
    }
}
pub fn float<R: std::io::BufRead + Seek>(
    mut f: R,
    exr: bool,
    ok: Check,
    limit: usize,
) -> Result<(u32, u32, Vec<f32>, String)> {
    if !exr {
        let decoder = image::codecs::hdr::HdrDecoder::new(f)?;
        let (w, h) = decoder.dimensions();
        ensure!(w as u64 * h as u64 * 32 <= limit as u64, "HDR 超出预算");
        let rgb = Img::from_decoder(decoder)?.into_rgba32f();
        return Ok((w, h, rgb.into_raw(), "RGBE".into()));
    }
    use exr::prelude::*;
    let meta = MetaData::read_from_buffered(&mut f, false)?;
    let mut cost = 0u128;
    for m in &meta.headers {
        let size = m.layer_size;
        cost +=
            size.width() as u128 * size.height() as u128 * (20 + m.channels.list.len() * 4) as u128;
    }
    anyhow::ensure!(cost <= limit as u128, "EXR 超出预算");
    f.rewind()?;
    let image = read()
        .no_deep_data()
        .largest_resolution_level()
        .all_channels()
        .all_layers()
        .all_attributes()
        .non_parallel()
        .from_buffered(f)?;
    let mut labels = vec![];
    let mut out = vec![];
    let (mut w, mut h) = (0, 0);
    for layer in &image.layer_data {
        let channels = &layer.channel_data.list;
        labels.push(format!(
            "{} [{}]",
            layer
                .attributes
                .layer_name
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
            channels
                .iter()
                .map(|c| c.name.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        ));
        if !out.is_empty() {
            continue;
        }
        w = layer.size.width();
        h = layer.size.height();
        let mut px = vec![0f32; w * h * 4];
        for p in px.chunks_exact_mut(4) {
            p[3] = 1.
        }
        let mut color = false;
        for c in channels {
            let name = c.name.to_string();
            let index = match name.rsplit('.').next().unwrap_or("") {
                "R" => 0,
                "G" => 1,
                "B" => 2,
                "A" => 3,
                "Y" => 4,
                _ => continue,
            };
            color |= index != 3;
            for (i, (v, p)) in c
                .sample_data
                .values_as_f32()
                .zip(px.chunks_exact_mut(4))
                .enumerate()
            {
                if i % 16384 == 0 {
                    check(ok)?
                }
                let value = if v.is_finite() { v } else { 0. };
                if index == 4 {
                    p[..3].fill(value)
                } else {
                    p[index] = value
                }
            }
        }
        if color {
            out = px
        }
    }
    anyhow::ensure!(!out.is_empty(), "无 RGB/Y 通道");
    Ok((w as _, h as _, out, labels.join(" / ")))
}
pub fn cache(path: &Path, key: &str, write: Option<&[u8]>) -> Result<Option<Vec<u8>>> {
    use rusqlite::{Connection, OptionalExtension};
    std::fs::create_dir_all(path)?;
    let mut c = Connection::open(path.join("peek-cache.sqlite"))?;
    c.execute_batch("PRAGMA auto_vacuum=FULL; PRAGMA max_page_count=131072; CREATE TABLE IF NOT EXISTS items(k TEXT PRIMARY KEY,t INTEGER,b BLOB);CREATE INDEX IF NOT EXISTS touched ON items(t);")?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_micros() as i64;
    let result = if let Some(data) = write {
        ensure!(data.len() <= 128 << 20);
        tx.execute("DELETE FROM items WHERE k=?1", [key])?;
        let mut total: i64 =
            tx.query_row("SELECT coalesce(sum(length(b)),0) FROM items", [], |r| {
                r.get(0)
            })?;
        while total + data.len() as i64 > 500 * 1024 * 1024 {
            let (k, n): (String, i64) = tx.query_row(
                "SELECT k,length(b) FROM items ORDER BY t LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            tx.execute("DELETE FROM items WHERE k=?1", [k])?;
            total -= n;
        }
        tx.execute("INSERT INTO items VALUES(?1,?2,?3)", (key, t, data))?;
        None
    } else {
        tx.execute("UPDATE items SET t=?1 WHERE k=?2", (t, key))?;
        tx.query_row("SELECT b FROM items WHERE k=?1", [key], |r| r.get(0))
            .optional()?
    };
    tx.commit()?;
    Ok(result)
}
pub fn key(path: &Path, kind: &str) -> Result<String> {
    let m = path.metadata()?;
    Ok(format!(
        "{kind}|{}|{}|{}",
        path.canonicalize()?.display(),
        m.modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos(),
        m.len()
    ))
}
