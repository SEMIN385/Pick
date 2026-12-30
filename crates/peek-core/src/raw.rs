use super::*;
use memchr::memmem;
fn at<const N: usize>(f: &mut BufReader<File>, off: u64) -> Result<[u8; N]> {
    let mut a = [0; N];
    f.seek(SeekFrom::Start(off))?;
    f.read_exact(&mut a)?;
    Ok(a)
}
fn area(f: &mut BufReader<File>, off: u64) -> Option<u64> {
    if at::<2>(f, off).ok()? != [255, 216] {
        return None;
    }
    let mut p = off + 2;
    for _ in 0..128 {
        let [a, m, x, y] = at(f, p).ok()?;
        if a != 255 {
            return None;
        }
        if matches!(m, 192..=194) {
            let [_, h, l, w, r] = at(f, p + 4).ok()?;
            return Some(u16::from_be_bytes([h, l]) as u64 * u16::from_be_bytes([w, r]) as u64);
        }
        let n = u16::from_be_bytes([x, y]);
        if n < 2 {
            return None;
        }
        p += 2 + n as u64;
    }
    None
}
fn indexed(f: &mut BufReader<File>, ok: Check) -> Result<Vec<(u64, u64)>> {
    let h = at::<4>(f, 0)?;
    if &h == b"FUJI" {
        return Ok(vec![(
            u32::from_be_bytes(at(f, 84)?) as _,
            u32::from_be_bytes(at(f, 88)?) as _,
        )]);
    }
    let le = &h[..2] == b"II";
    if !le && &h[..2] != b"MM" {
        return Ok(vec![]);
    }
    let u=|x|if le{u32::from_le_bytes(x)}else{u32::from_be_bytes(x)} as u32;
    let s = |x| {
        if le {
            u16::from_le_bytes(x)
        } else {
            u16::from_be_bytes(x)
        }
    };
    let mut stack = vec![u(at(f, 4)?) as u64];
    let mut out = vec![];
    let mut seen = vec![];
    while let Some(o) = stack.pop() {
        check(ok)?;
        if seen.len() >= 64 {
            break;
        }
        if o == 0 || seen.contains(&o) {
            continue;
        }
        seen.push(o);
        let n = s(at(f, o)?) as u64;
        if n > 2048 {
            continue;
        }
        let (mut start, mut len) = (0, 0);
        for i in 0..n {
            let b = at::<12>(f, o + 2 + i * 12)?;
            let tag = s(b[..2].try_into()?);
            let count = u(b[4..8].try_into()?);
            let val = u(b[8..].try_into()?) as u64;
            match tag {
                273 | 513 if count == 1 => start = val,
                279 | 514 if count == 1 => len = val,
                330 | 34665 if count == 1 => stack.push(val),
                330 if count <= 64 => {
                    for j in 0..count {
                        stack.push(u(at(f, val + 4 * j as u64)?) as u64)
                    }
                }
                _ => {}
            }
        }
        if start > 0 && len > 0 {
            out.push((start, len))
        }
        stack.push(u(at(f, o + 2 + n * 12)?) as u64)
    }
    Ok(out)
}
pub fn raw_preview(file: File, ok: Check) -> Result<Vec<u8>> {
    let len = file.metadata()?.len();
    let mut f = BufReader::new(file);
    let mut best = (0, 0, 0);
    for (o, n) in indexed(&mut f, ok).unwrap_or_default() {
        if n <= 64 << 20 && o + n <= len {
            if let Some(a) = area(&mut f, o) {
                if a > best.0 {
                    best = (a, o, n)
                }
            }
        }
    }
    // Vendor maker notes and CR3 PRVW/mdat may carry unindexed JPEGs.
    if best.0 < 1_000_000 {
        let mut p = 0;
        let mut buf = vec![0; 512 * 1024];
        while p + 3 < len {
            check(ok)?;
            f.seek(SeekFrom::Start(p))?;
            let n = f.read(&mut buf)?;
            if n <= 2 {
                break;
            }
            for i in memmem::find_iter(&buf[..n], b"\xff\xd8\xff") {
                let o = p + i as u64;
                if let Some(a) = area(&mut f, o) {
                    if a > best.0 {
                        best = (a, o, 0)
                    }
                }
            }
            p += n as u64 - 2;
        }
    }
    ensure!(best.0 > 0, "RAW 中未找到可用 JPEG");
    f.seek(SeekFrom::Start(best.1))?;
    let mut out = vec![];
    if best.2 > 0 {
        f.take(best.2).read_to_end(&mut out)?;
    } else {
        // Skip APP segments including nested EXIF thumbnails before searching EOI.
        let mut p = best.1 + 2;
        for _ in 0..256 {
            let [a, m, x, y] = at(&mut f, p)?;
            ensure!(a == 255);
            p += 2 + u16::from_be_bytes([x, y]) as u64;
            if m == 218 {
                break;
            }
        }
        ensure!(p - best.1 <= 64 << 20);
        f.seek(SeekFrom::Start(best.1))?;
        out.resize((p - best.1) as usize, 0);
        f.read_exact(&mut out)?;
        let mut b = [0; 32768];
        loop {
            check(ok)?;
            let n = f.read(&mut b)?;
            ensure!(n > 0 && out.len() < 64 << 20, "JPEG 截断或过大");
            let pos = out.len() - 1;
            out.extend_from_slice(&b[..n]);
            if let Some(i) = memmem::find(&out[pos..], b"\xff\xd9") {
                out.truncate(pos + i + 2);
                break;
            }
        }
    }
    Ok(out)
}
