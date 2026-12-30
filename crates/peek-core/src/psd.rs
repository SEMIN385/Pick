use super::*;

fn num(f: &mut (impl Read + Seek), n: usize) -> Result<u64> {
    let mut b = [0; 8];
    f.read_exact(&mut b[8 - n..])?;
    Ok(u64::from_be_bytes(b))
}
fn skip(f: &mut (impl Read + Seek), n: u64) -> Result<()> {
    f.seek(SeekFrom::Current(i64::try_from(n)?))?;
    Ok(())
}
pub(super) fn unpack(buf: &[u8], out: &mut [u8]) -> Result<()> {
    let (mut i, mut j) = (0, 0);
    while j < out.len() {
        let t = *buf.get(i).context("RLE 截断")? as i8;
        i += 1;
        if t == -128 {
            continue;
        }
        let n = t.unsigned_abs() as usize + 1;
        let row = out.get_mut(j..j + n).context("RLE 越界")?;
        if t < 0 {
            row.fill(*buf.get(i).context("RLE 缺值")?);
            i += 1
        } else {
            row.copy_from_slice(buf.get(i..i + n).context("RLE 缺行")?);
            i += n
        }
        j += n;
    }
    Ok(())
}
pub fn read(
    mut file: impl Read + Seek,
    max: u32,
    first: bool,
    meta: &mut serde_json::Value,
    ok: Check,
) -> Result<(Img, String)> {
    let len = file.seek(SeekFrom::End(0))?;
    file.rewind()?;
    let mut f = BufReader::new(file);
    ensure!(num(&mut f, 4)? == 0x38425053);
    let ver = num(&mut f, 2)?;
    ensure!(matches!(ver, 1 | 2));
    skip(&mut f, 6)?;
    let channels = num(&mut f, 2)?;
    let h = num(&mut f, 4)? as u32;
    let w = num(&mut f, 4)? as u32;
    let depth = num(&mut f, 2)?;
    let mode = num(&mut f, 2)?;
    let (count, label) = match mode {
        1 => (1, "Gray"),
        3 => (3, "RGB"),
        4 => (4, "CMYK"),
        _ => bail!("PSD 色彩模式不支持"),
    };
    ensure!((count..=56).contains(&channels) && w.max(h) <= 300000);
    let (a, b) = dims(w, h, max)?;
    meta["width"] = json!(w);
    meta["height"] = json!(h);
    let label = format!("{label} {depth} bit");
    let colors = num(&mut f, 4)?;
    skip(&mut f, colors)?;
    let resources = num(&mut f, 4)?;
    let end = f.stream_position()? + resources;
    ensure!(end <= len);
    let mut icc = vec![];
    {
        let mut thumb = None;
        while f.stream_position()? + 12 <= end {
            check(ok)?;
            if num(&mut f, 4)? != 0x3842494d {
                break;
            }
            let id = num(&mut f, 2)?;
            let name = num(&mut f, 1)?;
            skip(&mut f, name + (name + 1) % 2)?;
            let size = num(&mut f, 4)?;
            let at = f.stream_position()?;
            if at + size > end {
                break;
            }
            if id == 1039 && size <= 8388608 {
                icc.resize(size as usize, 0);
                f.read_exact(&mut icc)?
            }
            if first
                && (id == 1036 || id == 1033)
                && (29..=16777216).contains(&size)
                && num(&mut f, 4)? == 1
            {
                skip(&mut f, 16)?;
                let jpeg = num(&mut f, 4)?;
                skip(&mut f, 4)?;
                if jpeg <= size - 28 {
                    let mut data = vec![0; jpeg as usize];
                    f.read_exact(&mut data)?;
                    if let Ok((mut img, _)) = decode(Cursor::new(data)) {
                        if id == 1033 {
                            let mut rgb = img.into_rgb8();
                            for px in rgb.pixels_mut() {
                                px.0.swap(0, 2)
                            }
                            img = Img::ImageRgb8(rgb)
                        }
                        thumb = Some(img);
                        if id == 1036 {
                            break;
                        }
                    }
                }
            }
            f.seek(SeekFrom::Start(at + size + size % 2))?;
        }
        if let Some(img) = thumb {
            meta["thumbnail"] = json!(true);
            return Ok((img, label));
        }
    }
    f.seek(SeekFrom::Start(end))?;
    let layer = num(&mut f, if ver == 1 { 4 } else { 8 })?;
    skip(&mut f, layer)?;
    let compression = num(&mut f, 2)?;
    ensure!(compression <= 3, "不支持此压缩");
    ensure!(matches!(depth, 8 | 16 | 32), "不支持此位深");
    let bytes = depth as usize / 8;
    let row = w as usize * bytes;
    let mut sizes = Vec::new();
    if compression == 1 {
        for i in 0..count * h as u64 {
            if i % 1024 == 0 {
                check(ok)?
            }
            let n = num(&mut f, if ver == 1 { 2 } else { 4 })? as usize;
            ensure!(n <= row * 2 + 64);
            sizes.push(n)
        }
        skip(
            &mut f,
            (channels - count) * h as u64 * if ver == 1 { 2 } else { 4 },
        )?;
    }
    let mut zip = flate2::read::ZlibDecoder::new(f);
    let mut pixels = vec![255; (a * b * 4) as usize];
    let mut line = vec![0; row];
    let mut encoded = vec![];
    for c in 0..count as usize {
        let mut dy = 0;
        for y in 0..h {
            check(ok)?;
            let size = if compression == 1 {
                sizes[c * h as usize + y as usize]
            } else {
                row
            };
            if compression >= 2 {
                zip.read_exact(&mut line)?
            }
            if dy >= b || dy as u64 * h as u64 / b as u64 != y as u64 {
                if compression < 2 {
                    skip(zip.get_mut(), size as u64)?
                }
                continue;
            }
            if compression == 1 {
                encoded.resize(size, 0);
                zip.get_mut().read_exact(&mut encoded)?;
                unpack(&encoded, &mut line)?
            } else if compression == 3 {
                match bytes {
                    2 => {
                        for i in (2..row).step_by(2) {
                            let val = u16::from_be_bytes([line[i], line[i + 1]])
                                .wrapping_add(u16::from_be_bytes([line[i - 2], line[i - 1]]));
                            line[i..i + 2].copy_from_slice(&val.to_be_bytes())
                        }
                    }
                    _ => {
                        for i in 1..row {
                            line[i] = line[i].wrapping_add(line[i - 1])
                        }
                        if bytes == 4 {
                            encoded.resize(row, 0);
                            for x in 0..w as usize {
                                for i in 0..4 {
                                    encoded[4 * x + i] = line[i * w as usize + x]
                                }
                            }
                            std::mem::swap(&mut line, &mut encoded)
                        }
                    }
                }
            } else if compression == 0 {
                zip.get_mut().read_exact(&mut line)?
            }
            for x in 0..a {
                let i = (x as u64 * w as u64 / a as u64) as usize * bytes;
                let v = if bytes == 4 {
                    (f32::from_be_bytes(line[i..i + 4].try_into()?).clamp(0., 1.) * 255.) as u8
                } else {
                    line[i]
                };
                let j = ((dy * a + x) * 4) as usize;
                if mode == 1 {
                    pixels[j..j + 3].fill(v)
                } else if mode == 4 {
                    pixels[j + c] = 255 - v
                } else if c == 3 {
                    // Photoshop stores inverted CMYK planes. Device conversion without ICC.
                    for p in &mut pixels[j..j + 3] {
                        *p = ((*p as u16 * v as u16 + 127) / 255) as u8
                    }
                } else {
                    pixels[j + c] = v
                }
            }
            dy += 1;
        }
    }
    if !convert(&icc, &mut pixels, mode == 4) && mode == 4 {
        for px in pixels.chunks_exact_mut(4) {
            let k = 255 - px[3] as u16;
            for p in &mut px[..3] {
                let v = ((255 - *p as u16) * k + 127) / 255;
                let hi = v.saturating_sub(192);
                *p = (v - hi * hi / 256) as u8
            }
            px[3] = 255
        }
    }
    Ok((
        Img::ImageRgba8(image::RgbaImage::from_raw(a, b, pixels).context("尺寸错误")?),
        label,
    ))
}
