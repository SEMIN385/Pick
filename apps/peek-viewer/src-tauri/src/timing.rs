//! Bounded metadata walks. Never buffer mdat or WebM clusters.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
#[derive(Copy, Clone)]
struct Span(u64, u64);
struct Reader {
    file: File,
    left: u32,
    ebml: bool,
}
impl Reader {
    fn number(&mut self, p: u64, n: u64, end: u64) -> Option<u64> {
        if n > 8 || p.checked_add(n)? > end {
            return None;
        }
        let mut b = [0; 8];
        self.file.seek(SeekFrom::Start(p)).ok()?;
        self.file.read_exact(&mut b[8 - n as usize..]).ok()?;
        Some(u64::from_be_bytes(b))
    }
    fn vint(&mut self, cursor: &mut u64, end: u64, size: bool) -> Option<u64> {
        let first = self.number(*cursor, 1, end)? as u8;
        let len = 1 + first.leading_zeros() as u64;
        let v = self.number(*cursor, len, end)?;
        *cursor += len;
        if !size {
            return Some(v);
        }
        let mask = (1u64 << (7 * len)) - 1;
        Some(if v & mask == mask {
            end - *cursor
        } else {
            v & mask
        })
    }
    fn find(&mut self, parent: &mut Span, want: u64) -> Option<Span> {
        while parent.0 < parent.1 {
            self.left = self.left.checked_sub(1)?;
            let Span(start, end) = *parent;
            let (mut data, tag, limit);
            if self.ebml {
                data = start;
                tag = self.vint(&mut data, end, false)?;
                limit = self.vint(&mut data, end, true)?.checked_add(data)?;
            } else {
                let n = self.number(start, 4, end)?;
                tag = self.number(start + 4, 4, end)?;
                data = start + 8;
                limit = match n {
                    0 => end,
                    1 => {
                        let n = self.number(data, 8, end)?;
                        data += 8;
                        start.checked_add(n)?
                    }
                    n => start.checked_add(n)?,
                };
            }
            if limit < data || limit > end {
                return None;
            }
            parent.0 = limit;
            if tag == want {
                return Some(Span(data, limit));
            }
        }
        None
    }
    fn atom(&mut self, mut parent: Span, key: &[u8; 4]) -> Option<Span> {
        self.find(&mut parent, u32::from_be_bytes(*key) as u64)
    }
    fn iso(&mut self, root: Span) -> Option<f64> {
        let mut moov = self.atom(root, b"moov")?;
        while let Some(track) = self.find(&mut moov, u32::from_be_bytes(*b"trak") as _) {
            let Some(m) = self.atom(track, b"mdia") else {
                continue;
            };
            let hd = self.atom(m, b"hdlr")?;
            if self.number(hd.0 + 8, 4, hd.1)? != u32::from_be_bytes(*b"vide") as u64 {
                continue;
            }
            let meta = self.atom(m, b"mdhd")?;
            let offset = if self.number(meta.0, 1, meta.1)? == 1 {
                20
            } else {
                12
            };
            let scale = self.number(meta.0 + offset, 4, meta.1)?;
            let info = self.atom(m, b"minf")?;
            let table = self.atom(info, b"stbl")?;
            let t = self.atom(table, b"stts")?;
            // For variable frame durations, prefer measured frame timestamps.
            if self.number(t.0 + 4, 4, t.1)? != 1 {
                return None;
            }
            return Some(self.number(t.0 + 12, 4, t.1)? as f64 / scale as f64);
        }
        None
    }
    fn webm(&mut self, mut root: Span) -> Option<f64> {
        let mut segment = self.find(&mut root, 0x18538067)?;
        let mut tracks = self.find(&mut segment, 0x1654ae6b)?;
        while let Some(mut track) = self.find(&mut tracks, 0xae) {
            let mut fields = track;
            let kind = self.find(&mut fields, 0x83)?;
            if self.number(kind.0, kind.1 - kind.0, kind.1)? != 1 {
                continue;
            }
            let d = self.find(&mut track, 0x23e383)?;
            return Some(self.number(d.0, d.1 - d.0, d.1)? as f64 / 1e9);
        }
        None
    }
}
pub fn period(path: &Path) -> Option<f64> {
    let file = File::open(path).ok()?;
    let root = Span(0, file.metadata().ok()?.len());
    let mut reader = Reader {
        file,
        left: 2048,
        ebml: false,
    };
    let sec = if reader.number(0, 4, root.1)? == 0x1a45dfa3 {
        reader.ebml = true;
        reader.webm(root)?
    } else {
        reader.iso(root)?
    };
    (1. / 1000.0..=1.0).contains(&sec).then_some(sec)
}
#[cfg(test)]
mod tests {
    #[test]
    fn fixture_rates() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sandbox/oss-tests/fixtures");
        for ext in ["mp4", "mov", "webm"] {
            let p = dir.join(format!("movie.{ext}"));
            assert!(
                (super::period(&p).unwrap() - 1. / 24.).abs() < 1e-6,
                "{ext}"
            );
        }
    }
}
