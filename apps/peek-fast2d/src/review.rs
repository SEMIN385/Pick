use super::*;
use paint::tokens::HEADER;
use windows::Win32::System::DataExchange::*;
pub struct Reference {
    pub name: String,
    pub bmp: windows::Win32::Graphics::Direct2D::ID2D1Bitmap,
    pub frame: Frame,
}
#[derive(Default)]
pub struct Tools {
    pub first: bool,
    pub long: bool,
    pub split: f32,
    pub sliding: bool,
    pub base: Option<Reference>,
    pub pos: (i32, i32),
    pub hold: bool,
    pub pin: bool,
    pub toast: String,
    pub samples: std::cell::Cell<[u32; 2]>,
}
impl Frame {
    pub fn pixel(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return None;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let [b, g, r, a] = self.px[i..i + 4].try_into().ok()?;
        let un = |v: u8| ((v as u32 * 255 + a as u32 / 2) / (a as u32).max(1)).min(255) as u8;
        Some([un(r), un(g), un(b), a])
    }
}
pub fn hex([r, g, b, _]: [u8; 4]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}
impl View {
    pub fn compare(&self) -> Option<&Reference> {
        self.tools.base.as_ref().filter(|v| v.name != self.path)
    }
    pub unsafe fn lock(&mut self) {
        if self.tools.base.take().is_some() {
            return;
        }
        if let (Some(g), Some(f)) = (&mut self.gpu, &self.frame) {
            if let Some(bmp) = g.bmp.clone() {
                self.tools.base = Some(Reference {
                    name: self.path.clone(),
                    bmp,
                    frame: f.clone(),
                });
                self.tools.split = 0.5;
            }
        }
    }
    pub fn align(&mut self, h: HWND) {
        let (a, b) = size(h);
        let Some(f) = self.frame.as_ref() else { return };
        self.tools.long = f.orig[1] >= 1800 && f.orig[1] as f32 >= 2.6 * f.orig[0] as f32;
        if self.tools.long {
            self.z = a / f.orig[0] as f32;
            self.y = (f.orig[1] as f32 * self.z - b) / 2. + HEADER * paint::dpi(h)
        }
    }
    pub fn probe(&self, h: HWND) -> Option<(&Frame, i32, i32)> {
        let (a, b) = size(h);
        let (x, y) = self.tools.pos;
        let cur = self.frame.as_ref()?;
        let f = self
            .compare()
            .filter(|_| (x as f32) < a * self.tools.split)
            .map_or(cur, |v| &v.frame);
        let u = 0.5 + (x as f32 - self.x - a / 2.) / (self.scale(h) * cur.orig[0] as f32);
        let v = 0.5 + (y as f32 - self.y - b / 2.) / (self.scale(h) * cur.orig[1] as f32);
        if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
            return None;
        }
        Some((f, (u * f.w as f32) as i32, (v * f.h as f32) as i32))
    }
    pub unsafe fn pick(&mut self, h: HWND) -> windows::core::Result<()> {
        let Some(color) = self.probe(h).and_then(|(f, x, y)| f.pixel(x, y)) else {
            return Ok(());
        };
        let s = hex(color);
        let data: Vec<u16> = s.encode_utf16().chain([0]).collect();
        OpenClipboard(Some(h))?;
        let res = (|| -> windows::core::Result<()> {
            let m = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2)?;
            let p = GlobalLock(m);
            if p.is_null() {
                let _ = GlobalFree(Some(m));
                return Err(windows::core::Error::from_win32());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p.cast(), data.len());
            let _ = GlobalUnlock(m);
            if let Err(e) = EmptyClipboard().and_then(|_| SetClipboardData(13, Some(HANDLE(m.0)))) {
                let _ = GlobalFree(Some(m));
                return Err(e);
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        res?;
        self.tools.toast = if paint::english(){format!("Copied {s}")}else{format!("已复制 {s}")};
        SetTimer(Some(h), 4, 1000, None);
        Ok(())
    }
    pub unsafe fn verify(&mut self, h: HWND, info: &mut serde_json::Value) {
        let (a, b) = size(h);
        let l = |x: f32, y: f32| LPARAM(x as isize + ((y as isize) << 16));
        match info["name"].as_str().unwrap_or_default() {
            "scroll790.png" => {
                let old = self.y;
                let f = self.frame.as_ref().unwrap();
                let width = f.orig[0] as f32 * self.scale(h);
                let top =
                    b / 2. + old - f.orig[1] as f32 * self.scale(h) / 2. - HEADER * paint::dpi(h);
                self.handle(
                    h,
                    WM_MOUSEWHEEL,
                    WPARAM((-120i16 as u16 as usize) << 16),
                    LPARAM(0),
                );
                info["scroll"] = json!([self.tools.long, width - a, top, self.y - old]);
            }
            "proofA.png" => {
                self.handle(h, WM_KEYDOWN, WPARAM(67), LPARAM(0));
                info["lock"] = json!(self.tools.base.is_some())
            }
            "proofB.png" => {
                info["ab"] = json!(self.tools.samples.get());
                self.handle(h, WM_LBUTTONDOWN, WPARAM(0), l(a / 2., b / 2.));
                self.handle(h, WM_MOUSEMOVE, WPARAM(0), l(a * 0.8, b / 2.));
                self.handle(h, WM_LBUTTONUP, WPARAM(0), LPARAM(0));
                let _ = self.draw(h);
                info["drag"] = json!(self.tools.samples.get());
                self.handle(h, WM_KEYDOWN, WPARAM(27), LPARAM(0));
                self.handle(h, WM_KEYDOWN, WPARAM(73), LPARAM(0));
                let _ = self.draw(h);
                if let Some(rgb) = self.probe(h).and_then(|(f, x, y)| f.pixel(x, y)) {
                    info["rgba"] = json!(rgb);
                    info["hex"] = json!(hex(rgb))
                }
                self.handle(h, WM_KEYUP, WPARAM(73), LPARAM(0));
            }
            "proofClear.png" => {
                let mut states = vec![];
                for _ in 0..4 {
                    let _ = self.draw(h);
                    states.push(self.tools.samples.get());
                    self.handle(h, WM_KEYDOWN, WPARAM(66), LPARAM(0));
                }
                info["states"] = json!(states)
            }
            _ => {}
        }
    }
}
