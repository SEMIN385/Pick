use super::*;
// The USER window can present the decoded opaque DIB before the driver is
// ready. It never owns a second D2D target or a second decoded image.
impl View {
    pub unsafe fn first_image(&self, h: HWND) -> bool {
        let Some(f) = &self.frame else { return false };
        let (a, b) = size(h);
        let z = self.scale(h);
        let w = (f.orig[0] as f32 * z).round().max(1.) as i32;
        let t = (f.orig[1] as f32 * z).round().max(1.) as i32;
        let x = (a as i32 - w) / 2 + self.x as i32;
        let y = (b as i32 - t) / 2 + self.y as i32;
        let screen = GetDC(Some(h));
        if screen.0.is_null() {
            return false;
        }
        let dc = CreateCompatibleDC(Some(screen));
        let back = CreateCompatibleBitmap(screen, a as i32, b as i32);
        if back.0.is_null() || dc.0.is_null() {
            if !back.0.is_null() {
                let _ = DeleteObject(back.into());
            }
            if !dc.0.is_null() {
                let _ = DeleteDC(dc);
            }
            ReleaseDC(Some(h), screen);
            return false;
        }
        let previous = SelectObject(dc, back.into());
        let c = paint::tokens::BG[self.dark as usize];
        let brush = CreateSolidBrush(COLORREF((c >> 16) | c & 65280 | (c & 255) << 16));
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: 0,
                right: a as _,
                bottom: b as _,
            },
            brush,
        );
        let _ = DeleteObject(brush.into());
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as _,
                biWidth: f.w as _,
                biHeight: -(f.h as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // Only used until the first hardware target arrives. Keep matte
        // compositing off the source buffer so the sampler retains its alpha.
        let mut matte = Vec::new();
        let source = if f.fmt == "JPEG" || f.px.chunks_exact(4).all(|p| p[3] == 255) {
            &f.px
        } else {
            matte.extend_from_slice(&f.px);
            for p in matte.chunks_exact_mut(4) {
                let delta = 255 - p[3] as u32;
                for k in 0..3 {
                    p[k] = p[k].saturating_add((((c >> (k * 8)) & 255) * delta / 255) as u8)
                }
            }
            &matte
        };
        let _ = SetStretchBltMode(dc, HALFTONE);
        let n = StretchDIBits(
            dc,
            x,
            y,
            w,
            t,
            0,
            0,
            f.w as _,
            f.h as _,
            Some(source.as_ptr().cast()),
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        let ok = n > 0 && BitBlt(screen, 0, 0, a as _, b as _, Some(dc), 0, 0, SRCCOPY).is_ok();
        let _ = GdiFlush();
        SelectObject(dc, previous);
        let _ = DeleteObject(back.into());
        let _ = DeleteDC(dc);
        ReleaseDC(Some(h), screen);
        ok
    }
    pub unsafe fn launch_gpu(&mut self, h: HWND) {
        if self.initializing || self.gpu.is_some() {
            return;
        }
        self.initializing = true;
        let raw = h.0 as usize;
        std::thread::spawn(move || {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let h = HWND(raw as _);
            let target = paint::Gpu::new(h, false)
                .or_else(|_| paint::Gpu::new(h, true))
                .ok();

            // Multi-threaded factory, single transfer. Only the UI thread
            // touches the target from this point on.
            let ptr = Box::into_raw(Box::new(target));
            if PostMessageW(Some(h), WM_APP + 3, WPARAM(0), LPARAM(ptr as _)).is_err() {
                drop(Box::from_raw(ptr))
            }
            CoUninitialize();
        });
    }
    pub unsafe fn attach(&mut self, h: HWND, mut gpu: Option<paint::Gpu>) {
        self.initializing = false;
        if let Some(g) = &mut gpu {
            if let Ok(rt) =
                g.rt.cast::<windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget>()
            {
                let (a, b) = size(h);
                let _ = rt.Resize(&windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                    width: a as _,
                    height: b as _,
                });
            }
            if self.frame.as_ref().is_none_or(|f| g.upload(f).is_ok()) {
                self.gpu = gpu;
                SetTimer(Some(h), 3, 16, None);
                return;
            }
        }
        if self.frame.is_some() {
            emit(V::Fallback(self.id))
        }
    }
}
