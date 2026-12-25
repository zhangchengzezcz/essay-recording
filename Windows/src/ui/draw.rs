//! Direct2D draws the whole client area in DIPs. One conversion at the boundary
//! keeps pointer hit testing, native text edits and vector artwork in agreement.
use super::theme::Color;
use crate::{wide, GetModuleHandleW};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, Interface, Result, PCWSTR},
    Win32::{
        Foundation::{GENERIC_READ, HINSTANCE, RECT},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
            Imaging::*,
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::WindowsAndMessaging::{LoadImageW, HICON, IMAGE_ICON, LR_SHARED},
    },
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        x,
        y,
        w: w.max(0.),
        h: h.max(0.),
    }
}
impl Rect {
    pub fn end(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn cx(self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn inset(self, x: f32, y: f32) -> Self {
        rect(self.x + x, self.y + y, self.w - x * 2., self.h - y * 2.)
    }
    pub fn at(self, x: f32, y: f32, w: f32, h: f32) -> Self {
        rect(self.x + x, self.y + y, w, h)
    }
    pub fn row(self, y: f32, h: f32) -> Self {
        self.at(0., y, self.w, h)
    }
    pub fn center(self, w: f32, h: f32) -> Self {
        rect(self.cx() - w * 0.5, self.cy() - h * 0.5, w, h)
    }
    pub fn contains(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && y >= self.y && x < self.end() && y < self.bottom()
    }
    pub fn intersection(self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        rect(
            x,
            y,
            self.end().min(other.end()) - x,
            self.bottom().min(other.bottom()) - y,
        )
    }
    pub fn visible(self) -> bool {
        self.w > 0. && self.h > 0.
    }
    fn raw(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.end(),
            bottom: self.bottom(),
        }
    }
    fn rounded(self, r: f32) -> D2D1_ROUNDED_RECT {
        let radius = r.min(self.w * 0.5).min(self.h * 0.5);
        D2D1_ROUNDED_RECT {
            rect: self.raw(),
            radiusX: radius,
            radiusY: radius,
        }
    }
}

fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn color(c: Color, a: f32) -> D2D1_COLOR_F {
    let f = |v: u32| (v & 255) as f32 / 255.;
    D2D1_COLOR_F {
        r: f(c >> 16),
        g: f(c >> 8),
        b: f(c),
        a,
    }
}
#[derive(Clone, Copy, Hash, Eq, PartialEq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, Hash, Eq, PartialEq)]
pub struct Font {
    pub size: u16,
    pub weight: i32,
    align: Align,
    wrap: bool,
    mono: bool,
}
pub fn font(size: u16) -> Font {
    Font {
        size,
        weight: 400,
        align: Align::Left,
        wrap: false,
        mono: false,
    }
}
impl Font {
    pub fn bold(mut self) -> Self {
        self.weight = 700;
        self
    }
    pub fn strong(mut self) -> Self {
        self.weight = 600;
        self
    }
    pub fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    pub fn right(mut self) -> Self {
        self.align = Align::Right;
        self
    }
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum ImageKey {
    Icon,
    File(PathBuf, u32),
    Memory(u64),
}

pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub id: u64,
}
impl Raster {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            width,
            height,
            pixels,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }
}

type LayoutKey = (String, Font, u32, u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextMark {
    pub start: u32,
    pub length: u32,
    pub color: Color,
    pub removed: bool,
}
#[derive(Clone)]
pub struct ParagraphLayout {
    layout: IDWriteTextLayout,
    pub height: f32,
}
type ParagraphKey = (String, Vec<TextMark>, u32, bool);
struct CachedBitmap {
    image: ID2D1Bitmap,
    last: u64,
    cost: usize,
}
pub struct Canvas {
    factory: ID2D1Factory,
    paths: RefCell<HashMap<&'static str, ID2D1PathGeometry>>,
    rt: ID2D1DCRenderTarget,
    dw: IDWriteFactory,
    wic: IWICImagingFactory,
    ink: ID2D1SolidColorBrush,
    stroke: ID2D1StrokeStyle,
    formats: RefCell<HashMap<Font, IDWriteTextFormat>>,
    layouts: RefCell<HashMap<LayoutKey, IDWriteTextLayout>>,
    paragraphs: RefCell<HashMap<ParagraphKey, ParagraphLayout>>,
    images: RefCell<HashMap<ImageKey, CachedBitmap>>,
    serial: u64,
    pub scale: f32,
}
impl Canvas {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let rt = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                ..Default::default()
            })?;
            rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            // Natural symmetric antialiasing smooths both axes of Chinese and Latin
            // outlines, including remote and fractional-DPI displays without ClearType.
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            if let Ok(params) = dw.CreateCustomRenderingParams(
                2.2,
                0.6,
                0.,
                DWRITE_PIXEL_GEOMETRY_FLAT,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
            ) {
                rt.SetTextRenderingParams(&params);
            }
            let stroke = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.,
                    ..Default::default()
                },
                None,
            )?;
            let ink = rt.CreateSolidColorBrush(&color(0, 1.), None)?;
            Ok(Self {
                factory,
                paths: Default::default(),
                rt,
                dw,
                wic,
                ink,
                stroke,
                formats: Default::default(),
                images: Default::default(),
                layouts: Default::default(),
                paragraphs: Default::default(),
                serial: 0,
                scale: 1.,
            })
        }
    }
    pub fn begin(
        &mut self,
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        w: i32,
        h: i32,
        scale: f32,
        bg: Color,
    ) -> Result<()> {
        unsafe {
            self.serial += 1;
            self.scale = scale;
            self.rt.BindDC(
                HDC(dc),
                &RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                },
            )?;
            self.rt.SetDpi(96. * scale, 96. * scale);
            self.rt.BeginDraw();
            self.rt.Clear(Some(&color(bg, 1.)));
            Ok(())
        }
    }
    pub fn end(&self) -> Result<()> {
        let result = unsafe { self.rt.EndDraw(None, None) };
        let mut images = self.images.borrow_mut();
        let mut used: usize = images.values().map(|v| v.cost).sum();
        while used > 48 * 1024 * 1024 && images.len() > 1 {
            let Some(key) = images
                .iter()
                .min_by_key(|(_, v)| v.last)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            used -= images.remove(&key).unwrap().cost;
        }
        result
    }
    pub fn forget_images(&self) {
        self.paragraphs.borrow_mut().clear();
        self.images.borrow_mut().clear()
    }
    fn brush(&self, c: Color, a: f32) -> &ID2D1SolidColorBrush {
        unsafe { self.ink.SetColor(&color(c, a)) }
        &self.ink
    }
    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        self.alpha(r, radius, c, 1.)
    }
    pub fn alpha(&self, r: Rect, radius: f32, c: Color, a: f32) {
        if !r.visible() {
            return;
        }
        unsafe {
            self.rt
                .FillRoundedRectangle(&r.rounded(radius), self.brush(c, a))
        }
    }
    pub fn border(&self, r: Rect, radius: f32, c: Color, width: f32) {
        if !r.visible() {
            return;
        }
        unsafe {
            self.rt.DrawRoundedRectangle(
                &r.inset(width / 2., width / 2.)
                    .rounded((radius - width / 2.).max(0.)),
                self.brush(c, 1.),
                width,
                None,
            )
        }
    }
    pub fn line(&self, x: f32, y: f32, x2: f32, y2: f32, c: Color, w: f32) {
        unsafe {
            self.rt.DrawLine(
                point(x, y),
                point(x2, y2),
                self.brush(c, 1.),
                w,
                &self.stroke,
            )
        }
    }
    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color) {
        unsafe {
            self.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: point(x, y),
                    radiusX: r,
                    radiusY: r,
                },
                self.brush(c, 1.),
            )
        }
    }
    pub fn clip(&self, r: Rect) {
        unsafe {
            self.rt
                .PushAxisAlignedClip(&r.raw(), D2D1_ANTIALIAS_MODE_ALIASED)
        }
    }
    pub fn unclip(&self) {
        unsafe { self.rt.PopAxisAlignedClip() }
    }
    fn format(&self, f: Font) -> Result<IDWriteTextFormat> {
        unsafe {
            if let Some(fmt) = self.formats.borrow().get(&f) {
                return Ok(fmt.clone());
            }
            let face = if f.mono {
                w!("Consolas")
            } else {
                w!("Segoe UI")
            };
            let fmt = self.dw.CreateTextFormat(
                face,
                None,
                DWRITE_FONT_WEIGHT(f.weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                f.size as f32,
                w!("zh-CN"),
            )?;
            fmt.SetParagraphAlignment(if f.wrap {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            })?;
            fmt.SetTextAlignment(match f.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            fmt.SetWordWrapping(if f.wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })?;
            // Wrapping body text must never be ellipsis-trimmed mid-paragraph;
            // callers size boxes with measure(). Only single-line labels trim.
            if !f.wrap {
                let marks = self.dw.CreateEllipsisTrimmingSign(&fmt)?;
                fmt.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &marks,
                )?;
            }
            self.formats.borrow_mut().insert(f, fmt.clone());
            Ok(fmt)
        }
    }
    fn layout(&self, s: &str, f: Font, w: f32, h: f32, cache: bool) -> Result<IDWriteTextLayout> {
        unsafe {
            let text = if !f.wrap && s.contains(['\r', '\n']) {
                s.replace(['\n', '\r'], " ")
            } else {
                s.to_owned()
            };
            let key = (text, f, w.to_bits(), h.to_bits());
            if cache {
                if let Some(l) = self.layouts.borrow().get(&key) {
                    return Ok(l.clone());
                }
            }
            let utf16: Vec<u16> = key.0.encode_utf16().collect();
            let layout =
                self.dw
                    .CreateTextLayout(&utf16, &self.format(f)?, w.max(1.), h.max(1.))?;
            // Override CJK runs explicitly instead of relying on the machine's GDI
            // font-linking order (which can resolve to a bitmap SimSun strike).
            let mut start = None;
            for (i, c) in utf16.iter().copied().chain([0]).enumerate() {
                if matches!(c,0x2e80..=0x9fff|0xf900..=0xfaff|0xff01..=0xffef) {
                    start.get_or_insert(i);
                } else if let Some(from) = start.take() {
                    let range = DWRITE_TEXT_RANGE {
                        startPosition: from as u32,
                        length: (i - from) as u32,
                    };
                    layout.SetFontFamilyName(w!("Microsoft YaHei UI"), range)?;
                }
            }
            if f.size >= 20 && !f.wrap {
                if let Ok(ext) = layout.cast::<IDWriteTextLayout1>() {
                    let tracking = if f.size >= 32 { -0.4 } else { -0.15 };
                    let _ = ext.SetCharacterSpacing(
                        tracking,
                        tracking,
                        0.,
                        DWRITE_TEXT_RANGE {
                            startPosition: 0,
                            length: utf16.len() as u32,
                        },
                    );
                }
            }
            if cache && utf16.len() < 4096 {
                let mut layouts = self.layouts.borrow_mut();
                if layouts.len() > 1024 {
                    layouts.clear()
                }
                layouts.insert(key, layout.clone());
            }
            Ok(layout)
        }
    }
    pub fn measure(&self, s: &str, f: Font, w: f32) -> (f32, f32) {
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Ok(l) = self.layout(s, f, w, 1_000_000., true) {
            unsafe {
                let _ = l.GetMetrics(&mut m);
            }
        }
        (m.widthIncludingTrailingWhitespace.ceil(), m.height.ceil())
    }
    pub fn text(&self, r: Rect, s: &str, f: Font, c: Color) {
        if s.is_empty() || !r.visible() {
            return;
        }
        if let Ok(l) = self.layout(s, f, r.w, r.h, true) {
            self.draw_layout(r, &l, c)
        }
    }
    fn draw_layout(&self, r: Rect, l: &IDWriteTextLayout, c: Color) {
        unsafe {
            self.rt.DrawTextLayout(
                point(r.x, r.y),
                l,
                self.brush(c, 1.),
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            )
        }
    }
    // Measure and paint the very same shaped layout. Changing font weights
    // after measuring can wrap one more line on a fractional-DPI display.
    pub fn paragraph(
        &self,
        text: String,
        marks: Vec<TextMark>,
        w: f32,
        contrast: bool,
    ) -> Result<ParagraphLayout> {
        let key = (text, marks, w.to_bits(), contrast);
        if let Some(existing) = self.paragraphs.borrow().get(&key) {
            return Ok(existing.clone());
        }
        let layout = self.layout(&key.0, font(13).wrap(), w, 1_000_000., false)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            let mut brushes = HashMap::new();
            for mark in &key.1 {
                let span = DWRITE_TEXT_RANGE {
                    startPosition: mark.start,
                    length: mark.length,
                };
                if let std::collections::hash_map::Entry::Vacant(slot) = brushes.entry(mark.color) {
                    slot.insert(
                        self.rt
                            .CreateSolidColorBrush(&color(mark.color, 1.), None)?,
                    );
                }
                layout.SetDrawingEffect(&brushes[&mark.color], span)?;
                if mark.removed {
                    layout.SetStrikethrough(true, span)?;
                } else {
                    layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, span)?;
                    if contrast {
                        layout.SetUnderline(true, span)?;
                    }
                }
            }
            layout.GetMetrics(&mut metrics)?;
        }
        let value = ParagraphLayout {
            layout,
            height: metrics.height.ceil().max(17.),
        };
        if key.0.len() <= 4096 && key.1.len() <= 128 {
            let mut cache = self.paragraphs.borrow_mut();
            if cache.len() >= 512 {
                cache.clear()
            }
            cache.insert(key, value.clone());
        }
        Ok(value)
    }
    pub fn draw_paragraph(&self, r: Rect, p: &ParagraphLayout, normal: Color) {
        self.draw_layout(r, &p.layout, normal)
    }
    pub fn change(
        &self,
        r: Rect,
        s: &str,
        range: (u32, u32),
        normal: Color,
        mark: Color,
        deleted: bool,
    ) {
        if let Ok(l) = self.layout(s, font(13).wrap(), r.w, r.h, false) {
            unsafe {
                let span = DWRITE_TEXT_RANGE {
                    startPosition: range.0,
                    length: range.1,
                };
                if let Ok(brush) = self.rt.CreateSolidColorBrush(&color(mark, 1.), None) {
                    let _ = l.SetDrawingEffect(&brush, span);
                    if deleted {
                        let _ = l.SetStrikethrough(true, span);
                    }
                }
                self.draw_layout(r, &l, normal);
            }
        }
    }

    fn bitmap(&self, key: ImageKey, data: Option<&Raster>) -> Result<ID2D1Bitmap> {
        unsafe {
            if let Some(cached) = self.images.borrow_mut().get_mut(&key) {
                cached.last = self.serial;
                return Ok(cached.image.clone());
            }
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
            };
            let image = match &key {
                ImageKey::Memory(_) => {
                    let value = data.unwrap();
                    let size = D2D_SIZE_U {
                        width: value.width,
                        height: value.height,
                    };
                    if value.pixels.len() != size.width as usize * size.height as usize * 4 {
                        return Err(windows::core::Error::empty());
                    }
                    self.rt.CreateBitmap(
                        size,
                        Some(value.pixels.as_ptr().cast()),
                        size.width * 4,
                        &props,
                    )?
                }
                ImageKey::Icon => {
                    let handle = LoadImageW(
                        Some(HINSTANCE(GetModuleHandleW(std::ptr::null()))),
                        PCWSTR(1usize as _),
                        IMAGE_ICON,
                        256,
                        256,
                        LR_SHARED,
                    )?;
                    let bitmap = self.wic.CreateBitmapFromHICON(HICON(handle.0))?;
                    self.rt.CreateBitmapFromWicBitmap(&bitmap, Some(&props))?
                }
                ImageKey::File(file, limit) => {
                    let path = wide(&file.to_string_lossy());
                    let decoder = self.wic.CreateDecoderFromFilename(
                        PCWSTR(path.as_ptr()),
                        None,
                        GENERIC_READ,
                        WICDecodeMetadataCacheOnDemand,
                    )?;
                    let frame = decoder.GetFrame(0)?;
                    let (mut x, mut y) = (0, 0);
                    frame.GetSize(&mut x, &mut y)?;
                    if x == 0 || y == 0 || x as u64 * y as u64 > 100_000_000 {
                        return Err(windows::core::Error::empty());
                    }
                    let ratio = (*limit as f32 / x.max(y) as f32).min(1.);
                    let converter = self.wic.CreateFormatConverter()?;
                    let source: IWICBitmapSource = if ratio < 1. {
                        let scaler = self.wic.CreateBitmapScaler()?;
                        scaler.Initialize(
                            &frame,
                            (x as f32 * ratio).round().max(1.) as u32,
                            (y as f32 * ratio).round().max(1.) as u32,
                            WICBitmapInterpolationModeFant,
                        )?;
                        scaler.cast()?
                    } else {
                        frame.cast()?
                    };
                    converter.Initialize(
                        &source,
                        &GUID_WICPixelFormat32bppPBGRA,
                        WICBitmapDitherTypeNone,
                        None,
                        0.,
                        WICBitmapPaletteTypeMedianCut,
                    )?;
                    self.rt
                        .CreateBitmapFromWicBitmap(&converter, Some(&props))?
                }
            };
            let size = image.GetPixelSize();
            let cost = size.width as usize * size.height as usize * 4;
            self.images.borrow_mut().insert(
                key,
                CachedBitmap {
                    image: image.clone(),
                    last: self.serial,
                    cost,
                },
            );
            Ok(image)
        }
    }
    fn blit(&self, r: Rect, bitmap: &ID2D1Bitmap, radius: f32) {
        unsafe {
            let size = bitmap.GetSize();
            let scale = (r.w / size.width).min(r.h / size.height);
            let dest = r.center(size.width * scale, size.height * scale);
            if radius > 0. {
                if let Ok(brush) = self.rt.CreateBitmapBrush(bitmap, None, None) {
                    brush.SetTransform(&Matrix3x2 {
                        M11: scale,
                        M12: 0.,
                        M21: 0.,
                        M22: scale,
                        M31: dest.x,
                        M32: dest.y,
                    });
                    self.rt.FillRoundedRectangle(&dest.rounded(radius), &brush);
                    return;
                }
            }
            self.rt.DrawBitmap(
                bitmap,
                Some(&dest.raw()),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }
    pub fn app_icon(&self, r: Rect) {
        if let Ok(image) = self.bitmap(ImageKey::Icon, None) {
            self.blit(r, &image, 0.)
        }
    }
    pub fn file(&self, r: Rect, file: &Path, radius: f32) -> bool {
        let limit = if r.w.max(r.h) < 300. {
            (r.w.max(r.h) * self.scale).ceil() as u32
        } else {
            4096
        };
        if let Ok(image) = self.bitmap(ImageKey::File(file.to_owned(), limit), None) {
            self.blit(r, &image, radius);
            true
        } else {
            false
        }
    }
    pub fn raster(&self, r: Rect, data: &Raster) {
        if let Ok(image) = self.bitmap(ImageKey::Memory(data.id), Some(data)) {
            self.blit(r, &image, 0.)
        }
    }
}

impl Canvas {
    // A small path vocabulary keeps the artwork in source, resolution independent.
    // Paths are constants, never parsed from user documents.
    fn geometry(&self, path: &'static str) -> Result<ID2D1PathGeometry> {
        unsafe {
            if let Some(p) = self.paths.borrow().get(path) {
                return Ok(p.clone());
            }
            let geo = self.factory.CreatePathGeometry()?;
            let sink = geo.Open()?;
            let mut words = path.split_ascii_whitespace();
            let (mut open, mut op) = (false, 'M');
            while let Some(word) = words.next() {
                if word == "Z" {
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                    continue;
                }
                let (x, y) = if matches!(word, "M" | "L" | "C") {
                    op = word.as_bytes()[0] as char;
                    (words.next().unwrap(), words.next().unwrap())
                } else {
                    (word, words.next().unwrap())
                };
                let p = point(x.parse().unwrap(), y.parse().unwrap());
                match op {
                    'M' => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN)
                        }
                        sink.BeginFigure(p, D2D1_FIGURE_BEGIN_FILLED);
                        open = true;
                        op = 'L';
                    }
                    'C' => {
                        let mut next = || words.next().unwrap().parse().unwrap();
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: p,
                            point2: point(next(), next()),
                            point3: point(next(), next()),
                        });
                    }
                    _ => sink.AddLine(p),
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN)
            }
            sink.Close()?;
            self.paths.borrow_mut().insert(path, geo.clone());
            Ok(geo)
        }
    }
    pub fn path(&self, r: Rect, path: &'static str, c: Color, width: f32) {
        if let Ok(geo) = self.geometry(path) {
            unsafe {
                let scale = r.w.min(r.h) / 24.;
                self.rt.SetTransform(&Matrix3x2 {
                    M11: scale,
                    M22: scale,
                    M31: r.cx() - 12. * scale,
                    M32: r.cy() - 12. * scale,
                    ..Default::default()
                });
                if width == 0. {
                    self.rt.FillGeometry(&geo, self.brush(c, 1.), None)
                } else {
                    self.rt
                        .DrawGeometry(&geo, self.brush(c, 1.), width, &self.stroke)
                }
                self.rt.SetTransform(&Matrix3x2 {
                    M11: 1.,
                    M22: 1.,
                    ..Default::default()
                });
            }
        }
    }
}
