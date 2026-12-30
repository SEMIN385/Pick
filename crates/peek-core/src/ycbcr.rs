use super::*;
use tiff::{decoder::Decoder, tags::Tag::*};
// TIFF 6.0 chunky YCbCr, four Y values followed by shared Cb and Cr.
pub fn read(path: &Path, ok: Check) -> Result<(Img, String)> {
    let mut file = File::open(path)?;
    let mut d = Decoder::new(BufReader::new(&file))?;
    let (w, h) = d.dimensions()?;
    dims(w, h, u32::MAX)?;
    ensure!(
        d.get_tag_u32(PhotometricInterpretation)? == 6
            && d.get_tag_u16_vec(BitsPerSample)? == [8, 8, 8]
            && d.get_tag_u16_vec(ChromaSubsampling)? == [2, 2],
        "不支持此 TIFF 色彩布局"
    );
    let compression = d.get_tag_u32(Compression)?;
    ensure!(matches!(compression, 1 | 32773), "此 TIFF 压缩不受支持");
    let offsets = d.get_tag_u64_vec(StripOffsets)?;
    let sizes = d.get_tag_u64_vec(StripByteCounts)?;
    let rows = d.get_tag_u32(RowsPerStrip)?;
    let orientation = d.find_tag_unsigned::<u8>(Orientation)?.unwrap_or(1);
    drop(d);
    ensure!(rows > 0 && offsets.len() == sizes.len() && offsets.len() == h.div_ceil(rows) as usize);
    let mut rgb = image::RgbImage::new(w, h);
    for (i, (&off, &n)) in offsets.iter().zip(&sizes).enumerate() {
        check(ok)?;
        let y0 = i as u32 * rows;
        let height = rows.min(h - y0);
        let count = w.div_ceil(2) as usize * height.div_ceil(2) as usize * 6;
        ensure!(n <= 128 << 20 && count <= 128 << 20);
        file.seek(SeekFrom::Start(off))?;
        let mut b = vec![0; n as usize];
        file.read_exact(&mut b)?;
        if compression == 32773 {
            let mut decoded = vec![0; count];
            psd::unpack(&b, &mut decoded)?;
            b = decoded;
        }
        ensure!(b.len() == count);
        for (j, v) in b.chunks_exact(6).enumerate() {
            let x = j as u32 % w.div_ceil(2) * 2;
            let y = j as u32 / w.div_ceil(2) * 2 + y0;
            let cb = v[4] as f32 - 128.;
            let cr = v[5] as f32 - 128.;
            for k in 0..4 {
                let a = x + k % 2;
                let b = y + k / 2;
                if a < w && b < y0 + height {
                    let l = v[k as usize] as f32;
                    rgb.put_pixel(
                        a,
                        b,
                        image::Rgb([
                            (l + 1.402 * cr) as u8,
                            (l - 0.344136 * cb - 0.714136 * cr) as u8,
                            (l + 1.772 * cb) as u8,
                        ]),
                    );
                }
            }
        }
    }
    let mut img = Img::ImageRgb8(rgb);
    if let Some(o) = image::metadata::Orientation::from_exif(orientation) {
        img.apply_orientation(o)
    }
    Ok((img, "YCbCr 4:2:0".into()))
}
