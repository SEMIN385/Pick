use super::*;
use windows::Win32::{System::DataExchange::*, UI::Shell::*};
fn straight(f: &Frame) -> Vec<u8> {
    let mut data = f.px.clone();
    for p in data.chunks_exact_mut(4) {
        if p[3] > 0 && p[3] < 255 {
            for i in 0..3 {
                p[i] = ((p[i] as u32 * 255 + p[3] as u32 / 2) / p[3] as u32).min(255) as u8
            }
        }
    }
    data
}
pub fn png(f: &Frame) -> anyhow::Result<Vec<u8>> {
    use image::ImageEncoder;
    let mut data = straight(f);
    for p in data.chunks_exact_mut(4) {
        p.swap(0, 2)
    }
    let mut b = vec![];
    image::codecs::png::PngEncoder::new(&mut b).write_image(
        &data,
        f.w,
        f.h,
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(b)
}
unsafe fn copy(h: HWND, f: &Frame) -> anyhow::Result<()> {
    let b = png(f)?;
    let mut dib = vec![0u8; 124];
    for (offset, n) in [
        (0, 124u32),
        (4, f.w),
        (8, 0u32.wrapping_sub(f.h)),
        (12, 0x00200001),
        (16, 3),
        (20, f.w * f.h * 4),
        (40, 0xff0000),
        (44, 0xff00),
        (48, 255),
        (52, 0xff000000),
        (56, 0x73524742),
        (108, 4),
    ] {
        dib[offset..offset + 4].copy_from_slice(&n.to_le_bytes())
    }
    dib.extend(straight(f));
    let format = RegisterClipboardFormatW(w!("PNG"));
    OpenClipboard(Some(h))?;
    let result = (|| -> windows::core::Result<()> {
        EmptyClipboard()?;
        for (k, v) in [(format, b), (17, dib)] {
            let m = GlobalAlloc(GMEM_MOVEABLE, v.len())?;
            let p = GlobalLock(m);
            if p.is_null() {
                let _ = GlobalFree(Some(m));
                continue;
            }
            std::ptr::copy_nonoverlapping(v.as_ptr(), p.cast(), v.len());
            let _ = GlobalUnlock(m);
            if SetClipboardData(k, Some(HANDLE(m.0))).is_err() {
                let _ = GlobalFree(Some(m));
            }
        }
        Ok(())
    })();
    let _ = CloseClipboard();
    result?;
    Ok(())
}
impl View {
    pub unsafe fn action(&mut self, h: HWND, n: usize) {
        match n {
            0 => self.hide(h, self.id),
            1 => {
                self.dark = !self.dark;
                emit(V::Theme(self.dark))
            }
            2 => {
                if let Some(root) = std::env::var_os("SystemRoot") {
                    let _ = std::process::Command::new(Path::new(&root).join("explorer.exe"))
                        .args(["/select,", &self.path])
                        .spawn();
                }
            }
            3 => {
                ShellExecuteW(
                    Some(h),
                    w!("open"),
                    &HSTRING::from(&self.path),
                    None,
                    None,
                    SW_SHOWNORMAL,
                );
            }
            4 | 7 => {
                let count = self.frame.as_ref().map_or(0, |v| v.pages);
                if count <= 1 {
                    self.check = (self.check + 1) % 4
                } else {
                    self.page = if n == 4 {
                        (self.page + 1).min(count - 1)
                    } else {
                        self.page.saturating_sub(1)
                    };
                    self.request(h)
                }
            }
            5 | 6 => {
                self.tools.long = false;
                self.tools.first = false;
                self.z = if n == 5 { 1. } else { 0. };
                self.x = 0.;
                self.y = 0.;
                if self.full != (n == 5) {
                    self.full = n == 5;
                    self.request(h)
                }
            }
            8 => emit(V::Grid(self.id)),
            9 => {
                if let Some(f) = &self.frame {
                    let _ = copy(h, f);
                }
            }
            10 => {
                let apps=peek_proto::preferences::apps();
                if let Ok(m) = CreatePopupMenu() {
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    if apps.is_empty() {
                        let _ = AppendMenuW(m, MF_GRAYED, 0, if paint::english(){w!("Configure Send To")}else{w!("快捷发送设置")});
                    }
                    for (i, key) in apps.iter().map(|v|&v.0).enumerate() {
                        let _ = AppendMenuW(m, MF_STRING, i + 1, &HSTRING::from(key));
                    }
                    let k = TrackPopupMenu(m, TPM_RETURNCMD, p.x, p.y, None, h, None).0;
                    let _ = DestroyMenu(m);
                    if k > 0 {
                        if let Some(v) = apps.get(k as usize - 1).map(|v|&v.1) {
                            let p = Path::new(v);
                            if p.is_absolute()
                                && !v.starts_with('\\')
                                && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
                            {
                                let _ = std::process::Command::new(p).arg(&self.path).spawn();
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
