use super::*;
use windows::Win32::Graphics::{
    Direct2D::{Common::*, *},
    DirectWrite::*,
    Dxgi::Common::*,
};
#[allow(dead_code)]
pub mod tokens {
    include!(concat!(env!("OUT_DIR"), "/tokens.rs"));
}
use tokens::*;
pub static EN:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
pub fn english()->bool{EN.load(std::sync::atomic::Ordering::Relaxed)}
pub const LABELS: [&str; 9] = ["×", "◐", "定位", "打开", "›", "1:1", "适应", "‹", "吸管"];
pub fn dpi(h: HWND) -> f32 {
    unsafe { GetDpiForWindow(h).max(96) as f32 / 96. }
}
pub fn button(width: f32) -> f32 {
    (width / 13.).clamp(30., 48.)
}
pub struct Gpu {
    pub rt: ID2D1RenderTarget,
    pub chain: Option<windows::Win32::Graphics::Dxgi::IDXGISwapChain>,
    text: Option<IDWriteTextFormat>,
    pub bmp: Option<ID2D1Bitmap>,
}
fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}
fn rgb(v: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (v >> 16 & 255) as f32 / 255.,
        g: (v >> 8 & 255) as f32 / 255.,
        b: (v & 255) as f32 / 255.,
        a: 1.,
    }
}
impl Gpu {
    pub unsafe fn font(h: HWND) -> windows::core::Result<IDWriteTextFormat> {
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let text = dw.CreateTextFormat(
            &HSTRING::from(FONT),
            None,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            BODY * dpi(h),
            w!("zh-CN"),
        )?;
        text.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        text.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        Ok(text)
    }
    pub unsafe fn labels(&mut self, h: HWND) {
        if self.text.is_none() {
            self.text = Self::font(h).ok();
        }
    }
    pub unsafe fn new(h: HWND, warp: bool) -> windows::core::Result<Self> {
        let f: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
        let text = None;
        let (a, b) = size(h);
        use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::*};
        let mut props = D2D1_RENDER_TARGET_PROPERTIES {
            dpiX: 96.,
            dpiY: 96.,
            r#type: D2D1_RENDER_TARGET_TYPE_HARDWARE,
            usage: if !suffix().is_empty() {
                D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE
            } else {
                D2D1_RENDER_TARGET_USAGE_NONE
            },
            ..Default::default()
        };
        let mut chain = None;
        let rt = if warp {
            let desc = DXGI_SWAP_CHAIN_DESC {
                BufferDesc: DXGI_MODE_DESC {
                    Width: a as _,
                    Height: b as _,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    ..Default::default()
                },
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 1,
                OutputWindow: h,
                Windowed: true.into(),
                SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
                Flags: if !suffix().is_empty() {
                    DXGI_SWAP_CHAIN_FLAG_GDI_COMPATIBLE.0 as _
                } else {
                    0
                },
            };
            let mut device = None;
            D3D11CreateDeviceAndSwapChain(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&desc),
                Some(&mut chain),
                Some(&mut device),
                None,
                None,
            )?;
            let surface: IDXGISurface = chain.as_ref().unwrap().GetBuffer(0)?;
            props.r#type = D2D1_RENDER_TARGET_TYPE_DEFAULT;
            props.pixelFormat = D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            };
            f.CreateDxgiSurfaceRenderTarget(&surface, &props)?
        } else {
            if !suffix().is_empty() && std::env::var_os("PEEK_TEST_WARP").is_some() {
                return Err(windows::core::Error::from_hresult(E_FAIL));
            }
            f.CreateHwndRenderTarget(
                &props,
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: h,
                    pixelSize: D2D_SIZE_U {
                        width: a as _,
                        height: b as _,
                    },
                    presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
                },
            )?
            .cast()?
        };
        Ok(Self {
            rt,
            text,
            bmp: None,
            chain,
        })
    }
    pub unsafe fn upload(&mut self, f: &Frame) -> windows::core::Result<()> {
        let size = D2D_SIZE_U {
            width: f.w,
            height: f.h,
        };
        if let Some(b) = &self.bmp {
            if b.GetPixelSize() == size {
                return b.CopyFromMemory(None, f.px.as_ptr().cast(), f.w * 4);
            }
        }
        self.bmp = None;
        self.bmp = Some(self.rt.CreateBitmap(
            size,
            Some(f.px.as_ptr().cast()),
            f.w * 4,
            &D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
            },
        )?);
        Ok(())
    }
}
impl View {
    pub unsafe fn draw(&self, h: HWND) -> windows::core::Result<()> {
        let (Some(g), Some(f)) = (&self.gpu, &self.frame) else {
            return Ok(());
        };
        let r = &g.rt;
        let (a, b) = size(h);
        let d = dpi(h);
        let z = self.scale(h);
        let (x, y) = (a / 2. + self.x, b / 2. + self.y);
        let (w, t) = (f.orig[0] as f32 * z / 2., f.orig[1] as f32 * z / 2.);
        let idx = self.dark as usize;
        let bg = rgb(BG[idx]);
        let bar = rgb(SURFACE[idx]);
        let ink = rgb(INK[idx]);
        let brush = r.CreateSolidColorBrush(&bg, None)?;
        r.BeginDraw();
        r.Clear(Some(&bg));
        let pad = HEADER * d;
        r.PushAxisAlignedClip(
            &rect(0., pad, a, (b - pad).max(pad)),
            D2D1_ANTIALIAS_MODE_ALIASED,
        );
        let area = rect(x - w, y - t, x + w, y + t);
        r.PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_ALIASED);
        let base = [0xffffff, 0x333438, 0, 0xffffff][self.check as usize];
        brush.SetColor(&rgb(base));
        r.FillRectangle(&area, &brush);
        if self.check < 2 {
            brush.SetColor(&rgb(if self.check == 0 { 0xe2e3e5 } else { 0x212226 }));
            for j in 0..(b as i32 / 14 + 1) {
                for i in (j % 2..a as i32 / 14 + 1).step_by(2) {
                    let (l, t) = ((i * 14) as f32, (j * 14) as f32);
                    r.FillRectangle(&rect(l, t, l + 14., t + 14.), &brush)
                }
            }
        }
        let split = a * self.tools.split;
        if let Some(old) = self.compare() {
            r.PushAxisAlignedClip(&rect(0., 0., split, b), D2D1_ANTIALIAS_MODE_ALIASED);
            r.DrawBitmap(
                &old.bmp,
                Some(&area),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
            r.PopAxisAlignedClip();
            r.PushAxisAlignedClip(&rect(split, 0., a, b), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        if let Some(bmp) = &g.bmp {
            r.DrawBitmap(
                bmp,
                Some(&area),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            )
        }
        if self.compare().is_some() {
            r.PopAxisAlignedClip();
        }
        r.PopAxisAlignedClip();
        if self.compare().is_some() {
            brush.SetColor(&ink);
            r.FillRectangle(&rect(split - 1., pad, split + 2., b - pad), &brush);
            brush.SetColor(&bar);
            r.FillRectangle(&rect(split, pad, split + 1., b - pad), &brush);
        }
        r.PopAxisAlignedClip();
        if !suffix().is_empty()
            && (self.path.ends_with("proofB.png") || self.path.ends_with("proofClear.png"))
        {
            if let Ok(io) = r.cast::<ID2D1GdiInteropRenderTarget>() {
                if let Ok(dc) = io.GetDC(D2D1_DC_INITIALIZE_MODE_COPY) {
                    self.tools
                        .samples
                        .set([0.35, 0.65].map(|u| GetPixel(dc, (u * a) as i32, (b / 2.) as i32).0));
                    let _ = io.ReleaseDC(None);
                }
            }
        }
        if let Some(format) = g.text.as_ref().filter(|_| self.opacity > 0.) {
            let k = self.opacity;
            brush.SetOpacity(k);
            brush.SetColor(&bar);
            r.FillRectangle(&rect(0., 0., a, pad), &brush);
            r.FillRectangle(&rect(0., b - pad, a, b), &brush);
            brush.SetColor(&rgb(LINE[idx]));
            for y in [pad - 1., b - pad] {
                r.FillRectangle(&rect(0., y, a, y + 1.), &brush)
            }
            brush.SetColor(&ink);
            let text = |s: &str, bounds: D2D_RECT_F| {
                r.DrawText(
                    &s.encode_utf16().collect::<Vec<_>>(),
                    format,
                    &bounds,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                )
            };
            let step = button(a / d) * d;
            let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let name = Path::new(&self.path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            let pages = if f.pages > 1 {
                format!("{} / {}   ", self.page + 1, f.pages)
            } else {
                String::new()
            };
            text(
                &format!(
                    "{}{pages}{name}   {}   {} × {}   {:.1} KiB",
                    if self.tools.base.is_some() {
                        if english(){"A locked   "}else{"A 已锁定   "}
                    } else {
                        ""
                    },
                    f.fmt,
                    f.orig[0],
                    f.orig[1],
                    f.size as f32 / 1024.
                ),
                rect(
                    INSET * d,
                    0.,
                    (a - step * LABELS.len() as f32).max(13. * d),
                    pad,
                ),
            );
            let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let labels=if english(){["×","◐","Find","Open","›","1:1","Fit","‹","Pick"]}else{LABELS};
            for (i, s) in labels.iter().enumerate() {
                let x = a - step * i as f32;
                text(
                    if i == 8 && (self.tools.pin || self.tools.hold) {
                        if english(){"Pick"}else{"取色"}
                    } else if i == 6 && self.tools.long {
                        if english(){"Full"}else{"整图"}
                    } else if i == 7 && f.pages <= 1 {
                        if english(){"BG"}else{"底纹"}
                    } else if i == 4 && f.pages <= 1 {
                        "▦"
                    } else {
                        s
                    },
                    rect(x - step, 0., x, pad),
                )
            }
            for (i, s) in [if english(){"Grid G"}else{"网格 G"}, if english(){"Copy PNG"}else{"复制 PNG"}, if english(){"Send to …"}else{"发送到 …"}].iter().enumerate() {
                let x = a / 2. + (i as f32 - 1.5) * 100. * d;
                text(s, rect(x, b - pad, x + 100. * d, b))
            }
        }
        if let Some(format) = g.text.as_ref() {
            brush.SetOpacity(1.);
            let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let badge = |s: &str, area: D2D_RECT_F| {
                let pill = D2D1_ROUNDED_RECT {
                    rect: area,
                    radiusX: RADIUS * d,
                    radiusY: RADIUS * d,
                };
                brush.SetColor(&bar);
                r.FillRoundedRectangle(&pill, &brush);
                brush.SetColor(&rgb(LINE[idx]));
                r.DrawRoundedRectangle(&pill, &brush, BORDER, None);
                brush.SetColor(&ink);
                r.DrawText(
                    &s.encode_utf16().collect::<Vec<_>>(),
                    format,
                    &area,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                )
            };
            if let Some(old) = self.compare() {
                for (label, path, left) in [("A", &old.name, GAP * d), ("B", &self.path, a * 0.55)]
                {
                    let name = Path::new(path)
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy();
                    badge(
                        &format!("{label}  {name}"),
                        rect(left, pad + GAP * d, left + a * 0.42, pad + 34. * d),
                    )
                }
            } else if self.tools.base.is_some() {
                badge(
                    if english(){"A locked"}else{"A 已锁定"},
                    rect(8. * d, pad + 6. * d, 104. * d, pad + 34. * d),
                )
            }
            if self.tools.hold || self.tools.pin {
                if let Some((f, cx, cy)) = self.probe(h) {
                    let side = 10. * d;
                    let l = (self.tools.pos.0 as f32 + 18. * d)
                        .min(a - 184. * d)
                        .max(0.);
                    let t = (self.tools.pos.1 as f32 + 18. * d)
                        .min(b - 154. * d)
                        .max(0.);
                    let rgba = f.pixel(cx, cy).unwrap();
                    badge(
                        &format!(
                            "{}\n{}, {}, {}, {}",
                            review::hex(rgba),
                            rgba[0],
                            rgba[1],
                            rgba[2],
                            rgba[3]
                        ),
                        rect(l, t + 92. * d, l + 180. * d, t + 140. * d),
                    );
                    for j in 0..9 {
                        for i in 0..9 {
                            let (x, y) = (l + 45. * d + i as f32 * side, t + j as f32 * side);
                            let p = f.pixel(cx + i - 4, cy + j - 4).unwrap_or_default();
                            brush.SetColor(&rgb(u32::from_be_bytes([0, p[0], p[1], p[2]])));
                            let cell = rect(x, y, x + side, y + side);
                            r.FillRectangle(&cell, &brush);
                            brush.SetColor(&rgb(LINE[idx]));
                            r.DrawRectangle(&cell, &brush, BORDER, None)
                        }
                    }
                    brush.SetColor(&rgb(ACCENT[idx]));
                    r.DrawRectangle(
                        &rect(l + 85. * d, t + 40. * d, l + 95. * d, t + 50. * d),
                        &brush,
                        2.,
                        None,
                    );
                }
            }
            if !self.tools.toast.is_empty() {
                badge(
                    &self.tools.toast,
                    rect(
                        a / 2. - 76. * d,
                        b - pad - 38. * d,
                        a / 2. + 76. * d,
                        b - pad - 6. * d,
                    ),
                )
            }
        }
        brush.SetOpacity(1.);
        brush.SetColor(&rgb(LINE[idx]));
        r.DrawRectangle(&rect(0.5, 0.5, a - 0.5, b - 0.5), &brush, BORDER, None);
        r.EndDraw(None, None)?;
        if let Some(s) = &g.chain {
            s.Present(0, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0))
                .ok()?
        }
        Ok(())
    }
}
