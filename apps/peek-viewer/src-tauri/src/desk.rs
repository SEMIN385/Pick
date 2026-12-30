use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::ipc::Response;
#[tauri::command]
pub fn targets()->Vec<String>{peek_proto::preferences::apps().into_iter().map(|v|v.0).collect()}
#[tauri::command]
pub fn launch(id: u64, name: String) -> Result<(), String> {
    let apps = peek_proto::preferences::apps();
    let exe = Path::new(apps.iter().find(|v|v.0==name).map(|v|&v.1).ok_or("未配置")?);
    if !exe.is_absolute()
        || exe
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("exe"))
        || exe.to_string_lossy().starts_with('\\')
    {
        return Err("只接受本地 EXE".into());
    }
    std::process::Command::new(exe)
        .arg(media::current(id)?)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn neighbor(id: u64, name: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(media::current(id)?);
    let parent = path.parent().ok_or("目录")?;
    if name.contains(['/', '\\', ':']) || name == ".." || name == "." {
        return Err("越界".into());
    }
    let p = parent.join(name);
    if !p.is_file() || p.is_symlink() {
        return Err("文件无效".into());
    }
    Ok(p)
}
#[tauri::command]
pub fn choose(id: u64, name: String) -> Result<(), String> {
    let path = neighbor(id, &name)?;
    notify(V::Select(id, path.to_string_lossy().into()));
    Ok(())
}
#[tauri::command]
pub async fn folder(id: u64) -> Result<Vec<String>, String> {
    let file = PathBuf::from(media::current(id)?);
    let mut names = vec![];
    for item in fs::read_dir(file.parent().ok_or("目录")?)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        if !media::latest(id) {
            return Err("取消".into());
        }
        if item.file_type().is_ok_and(|t| t.is_file()) {
            names.push(item.file_name().to_string_lossy().to_string())
        }
    }
    names.sort();
    Ok(names)
}
static WALL: AtomicU64 = AtomicU64::new(0);
#[tauri::command]
pub fn wall(epoch: u64) {
    media::clear_clips();
    WALL.store(epoch, Ordering::Release)
}
#[tauri::command]
pub async fn tile(id: u64, epoch: u64, name: String) -> Result<Response, String> {
    let path = neighbor(id, &name)?;
    tauri::async_runtime::spawn_blocking(move || -> anyhow::Result<Response> {
        let valid = || media::latest(id) && WALL.load(Ordering::Acquire) == epoch;
        anyhow::ensure!(valid());
        let src = peek_core::inspect(&path)?;
        if let Ok(Some(b)) = assets::cache(&src, "tile2", None) {
            return Ok(Response::new(b));
        }
        use peek_core::PreviewKind::*;
        let img = match src.kind {
            Video => {
                return Ok(Response::new(
                    format!(
                        "VIDEO{}",
                        media::clip(id, path.to_string_lossy().into_owned())
                    )
                    .into_bytes(),
                ))
            }
            Raster if src.format == "AVIF" => {
                return Ok(Response::new(
                    assets::frame(&src, true, false, 0, 1., &valid)?.bytes,
                ))
            }
            Mesh3D | Unsupported => anyhow::bail!("无缩略图"),
            _ => {
                let frame = if matches!(src.kind, Raster | VectorDocument | SceneThumbnail)
                    && src.format != "C4D"
                {
                    peek_core::pixels(
                        &src,
                        false,
                        true,
                        0,
                        1.,
                        &media::runtime(),
                        &valid,
                        Some(256),
                    )?
                } else {
                    assets::frame(&src, true, false, 0, 1., &valid)?
                };
                anyhow::ensure!(valid());
                if src.kind == HdrFloat {
                    let w = frame.meta["width"].as_u64().unwrap() as u32;
                    let h = frame.meta["height"].as_u64().unwrap() as u32;
                    let mut out = image::RgbaImage::new(w, h);
                    for (i, (p, c)) in out
                        .pixels_mut()
                        .zip(frame.bytes.chunks_exact(16))
                        .enumerate()
                    {
                        if i % 16384 == 0 {
                            anyhow::ensure!(valid())
                        }
                        for k in 0..3 {
                            let x = f32::from_le_bytes(c[4 * k..4 * k + 4].try_into()?).max(0.);
                            p[k] = ((x / (1. + x)).sqrt() * 255.) as u8
                        }
                        p[3] = 255
                    }
                    image::DynamicImage::ImageRgba8(out)
                } else {
                    if let Some(dim) = frame.meta["buffer"].as_array() {
                        let mut b = frame.bytes;
                        for p in b.chunks_exact_mut(4) {
                            p.swap(0, 2)
                        }
                        image::DynamicImage::ImageRgba8(
                            image::RgbaImage::from_raw(
                                dim[0].as_u64().unwrap() as _,
                                dim[1].as_u64().unwrap() as _,
                                b,
                            )
                            .ok_or_else(|| anyhow::anyhow!("尺寸"))?,
                        )
                    } else {
                        image::load_from_memory(&frame.bytes)?
                    }
                }
            }
        };
        anyhow::ensure!(valid());
        let mut out = std::io::Cursor::new(vec![]);
        img.thumbnail(256, 180)
            .to_rgb8()
            .write_to(&mut out, image::ImageFormat::Jpeg)?;
        let b = out.into_inner();
        anyhow::ensure!(valid());
        let _ = assets::cache(&src, "tile2", Some(&b));
        Ok(Response::new(b))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn save_tile(id: u64, epoch: u64, name: String, bytes: Vec<u8>) -> Result<(), String> {
    if WALL.load(Ordering::Acquire) != epoch
        || bytes.len() > 512000
        || !bytes.starts_with(b"\xff\xd8")
    {
        return Err("已取消".into());
    }
    let src = peek_core::inspect(&neighbor(id, &name)?).map_err(|e| e.to_string())?;
    if src.kind != peek_core::PreviewKind::Video {
        return Err("格式".into());
    }
    assets::cache(&src, "tile2", Some(&bytes)).map_err(|e| e.to_string())?;
    Ok(())
}
