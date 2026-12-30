use peek_core::*;
use std::{
    fs::File,
    path::{Path, PathBuf},
    time::Instant,
};
fn sandbox() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sandbox/oss-tests")
}
fn source(n: &str) -> Source {
    inspect(&sandbox().join("fixtures").join(n)).unwrap()
}
fn frame(n: &str) -> Frame {
    render(
        &source(n),
        false,
        false,
        0,
        1.,
        &sandbox().join("../../resources/runtime"),
        &|| true,
    )
    .unwrap()
}
fn pixel(f: &Frame) -> [u8; 4] {
    image::load_from_memory(&f.bytes)
        .unwrap()
        .to_rgba8()
        .get_pixel(0, 0)
        .0
}
#[test]
fn raster() {
    for (n, kind) in [
        ("1.png", "PNG"),
        ("photo.jpg", "JPEG"),
        ("photo.webp", "WebP"),
        ("photo.bmp", "BMP"),
        ("photo.tiff", "TIFF"),
        ("photo.gif", "GIF"),
        ("photo.ico", "ICO"),
        ("shape.svg", "SVG"),
    ] {
        let f = frame(n);
        assert_eq!(f.meta["format"], kind);
        assert!(f.bytes.starts_with(b"\x89PNG"));
        println!("{n} {}", f.meta);
    }
    assert_eq!(source("photo.avif").format, "AVIF");
    assert_eq!(frame("orient.jpg").meta["width"], 96);
    assert_eq!(pixel(&frame("50.png")), [50, 120, 210, 255]);
    std::fs::write(sandbox().join("reference50.png"), frame("50.png").bytes).unwrap();
}
#[test]
fn psd() {
    assert_eq!(pixel(&frame("rgb.psd")), [7, 33, 98, 255]);
    assert_eq!(pixel(&frame("cmyk.psd")), [100, 50, 0, 255]);
    assert_eq!(pixel(&frame("gray.psb")), [88, 88, 88, 255]);
    let read = |n: &str, first| render(&source(n), false, first, 0, 1., &sandbox(), &|| true);
    assert_eq!(read("rgb.psd", true).unwrap().meta["thumbnail"], true);
    assert!(read("broken.psd", false).is_err());
}
#[test]
fn camera() {
    let jpg = std::fs::read(source("photo.jpg").path).unwrap();
    for ext in ["cr3", "arw", "nef", "dng", "raf", "orf"] {
        let name = format!("sample.{ext}");
        let src = source(&name);
        let start = Instant::now();
        let data = raw_preview(File::open(&src.path).unwrap(), &|| true).unwrap();
        println!("{name} extract {:?}", start.elapsed());
        assert_eq!(data, jpg);
        assert_eq!(frame(&name).meta["width"], 128);
    }
}
#[test]
fn document() {
    let path = sandbox().join("../../resources/runtime");
    let src = source("vector.ai");
    assert_eq!(src.kind, PreviewKind::VectorDocument);
    assert!(render(
        &src,
        false,
        false,
        0,
        1.,
        &sandbox().join("missing"),
        &|| true
    )
    .is_err());
    let a = frame("vector.ai");
    assert_eq!(a.meta["pages"], 2);
    assert_eq!(pixel(&a), [255, 0, 0, 255]);
    let b = render(&source("vector.pdf"), false, false, 1, 2., &path, &|| true).unwrap();
    assert_eq!(b.meta["width"], 280);
    assert_eq!(pixel(&b), [255; 4]);
    assert!(render(&src, false, false, 2, 1., &path, &|| true).is_err());
}
#[test]
fn movie() {
    let src = source("movie.mp4");
    assert_eq!(src.kind, PreviewKind::Video);
    assert!(frame("movie.mp4").bytes.is_empty());
    assert_eq!(range(Some("bytes=22-54"), src.size), Some((22, 54)));
    assert_eq!(
        range(Some("bytes=-12"), src.size),
        Some((src.size - 12, src.size - 1))
    );
    assert_eq!(range(None, 1 << 32), Some((0, 1048575)));
    assert_eq!(range(Some("bytes=22-3"), 44), None);
    assert_eq!(range(Some("bytes=0-"), 0), None);
}
#[test]
fn cancel_and_scale() {
    let src = source("big.png");
    assert!(render(&src, false, false, 0, 1., &sandbox(), &|| false).is_err());
    let f = frame("big.png");
    assert_eq!(f.meta["width"], 6200);
    assert_eq!(image::load_from_memory(&f.bytes).unwrap().width(), 4096);
    let f = render(&src, true, false, 0, 1., &sandbox(), &|| true).unwrap();
    assert_eq!(image::load_from_memory(&f.bytes).unwrap().width(), 6200);
}
#[test]
fn secondary_formats() {
    assert_eq!(source("movie.mov").format, "MOV");
    assert_eq!(source("movie.webm").format, "WebM");
    assert_eq!(frame("two.nef").meta["width"], 128);
    let src = source("vector.ai");
    let wrong = sandbox().join("bad-hash");
    std::fs::create_dir_all(&wrong).unwrap();
    std::fs::write(wrong.join("pdfium.dll"), b"invalid test data").unwrap();
    std::fs::write(wrong.join("SHA256SUMS.txt"), "00  pdfium.dll").unwrap();
    let err = render(&src, false, false, 0, 1., &wrong, &|| true)
        .err()
        .unwrap();
    assert!(err.to_string().contains("SHA-256"));
    let actual = sandbox().join("../../resources/runtime");
    assert_eq!(
        render(&src, false, false, 0, 1., &actual, &|| true)
            .unwrap()
            .meta["pages"],
        2
    );
}
#[test]
fn deflate() {
    for depth in [8, 16] {
        for m in [2, 3] {
            let f = frame(&format!("zip{m}-{depth}.psd"));
            assert_eq!(
                image::load_from_memory(&f.bytes)
                    .unwrap()
                    .to_rgba8()
                    .get_pixel(2, 1)
                    .0,
                [16, 28, 40, 255]
            );
        }
    }
}
#[test]
fn light() {
    use ruzstd::encoding::*;
    let d = sandbox().join("fixtures");
    let b = std::fs::read(d.join("sample.blend")).unwrap();
    std::fs::write(
        d.join("zstd.blend"),
        compress_to_vec(&b[..], CompressionLevel::Fastest),
    )
    .unwrap();
    for n in ["sample.blend", "gzip.blend", "zstd.blend"] {
        assert_eq!(pixel(&frame(n)), [200, 120, 40, 255]);
    }
    exr::prelude::write_rgba_file(d.join("light.exr"), 128, 64, |x, y| {
        (x as f32 / 20., y as f32 / 30., 3f32, 1f32)
    })
    .unwrap();
    for file in ["light.exr", "sky.hdr"] {
        let fr = frame(file);
        assert_eq!(fr.bytes.len(), 128 * 64 * 16);
        assert!(f32::from_le_bytes(fr.bytes[8..12].try_into().unwrap()) > 1.);
    }
    let p = sandbox().join("test-cache");
    studio::cache(&p, "sample", Some(b"mesh")).unwrap();
    assert_eq!(studio::cache(&p, "sample", None).unwrap().unwrap(), b"mesh");
}
#[test]
fn desk_files() {
    let open = |n| peek_core::desk::extra(&source(n)).unwrap().unwrap();
    assert!(open("notes.md").meta["html"]
        .as_str()
        .unwrap()
        .contains("<strong>"));
    assert_eq!(open("long.log").bytes.len(), 2097152);
    assert_eq!(open("type.ttf").meta["desk"], "font");
    assert!(open("test.vectorcraft").bytes.starts_with(b"\x89PNG"));
    assert!(open("private.vectorcraft").meta["card"].is_string());
    assert!(String::from_utf8(open("test.zip").bytes)
        .unwrap()
        .contains("preview.png"));
}
#[test]
fn exr_matrix() {
    use exr::prelude::*;
    for (name, compression) in [
        ("dwaa.exr", Compression::DWAA(None)),
        ("piz.exr", Compression::PIZ),
        ("rle.exr", Compression::RLE),
        ("zip.exr", Compression::ZIP16),
    ] {
        let layer = Layer::new(
            (128, 64),
            LayerAttributes::named("Beauty"),
            Encoding {
                compression,
                blocks: Blocks::ScanLines,
                line_order: LineOrder::Increasing,
            },
            SpecificChannels::rgba(|p: Vec2<usize>| {
                (
                    f16::from_f32(p.x() as f32 / 50.),
                    f16::from_f32(0.42),
                    f16::from_f32(1.6),
                    f16::ONE,
                )
            }),
        );
        Image::from_layer(layer)
            .write()
            .to_file(sandbox().join("fixtures").join(name))
            .unwrap();
        let f = frame(name);
        assert_eq!(f.bytes.len(), 128 * 64 * 16);
        assert!(f.meta["mode"].as_str().unwrap().contains("Beauty"));
    }
}
