//! Explicit chat attachments. Never persist the original clipboard/file bytes.
use super::*;
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use essay_history::evidence::{self, Picture};
use image::{imageops, RgbImage};
use ui::Raster;
pub const MAX_BYTES: usize = 24 * 1024 * 1024;
pub struct Attachment {
    pub settings: Picture,
    pub thumbnail: Raster,
}
pub struct Editing {
    pub index: usize,
    pub settings: Picture,
    pub image: Raster,
    pub masking: bool,
    pub zoom: bool,
    pub selection: Option<[f64; 4]>,
}
fn read(dir: &Path, item: &Picture) -> Result<Vec<u8>> {
    if item.id > 0 {
        return essay_history::contents(dir, item.id);
    }
    Ok(STANDARD.decode(&item.data)?)
}
fn scaled(rgb: &RgbImage, w: u32, h: u32) -> Raster {
    let scale = (w as f64 / rgb.width() as f64)
        .min(h as f64 / rgb.height() as f64)
        .min(1.);
    let dim = |x: u32| (x as f64 * scale).round().max(1.) as u32;
    let (w, h) = (dim(rgb.width()), dim(rgb.height()));
    let small;
    let rgb = if scale < 1. {
        small = imageops::resize(rgb, w, h, imageops::FilterType::Triangle);
        &small
    } else {
        rgb
    };
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for px in rgb.pixels() {
        let [r, g, b] = px.0;
        pixels.extend_from_slice(&[b, g, r, 255]);
    }
    Raster::new(w, h, pixels)
}
impl Attachment {
    pub fn from_file(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() <= MAX_BYTES,
            crate::lang::t(
                "请选择不超过 24 MB 的聊天截图。",
                "Choose chat screenshots up to 24 MB each."
            )
        );
        let rgb = evidence::decode(bytes)?;
        Ok(Self {
            settings: Picture {
                data: evidence::encode(bytes),
                ..Default::default()
            },
            thumbnail: scaled(&rgb, 224, 154),
        })
    }
    pub fn load(dir: &Path, settings: Picture) -> Result<Self> {
        let bytes = read(dir, &settings)?;
        let cleaned;
        let data = if settings.crop.is_some() || !settings.masks.is_empty() {
            cleaned = evidence::sanitized(&bytes, &settings)?;
            &cleaned
        } else {
            &bytes
        };
        Ok(Self {
            thumbnail: scaled(&evidence::decode(data)?, 224, 154),
            settings,
        })
    }
}
impl Editing {
    pub fn open(dir: &Path, index: usize, settings: Picture) -> Result<Self> {
        let bytes = read(dir, &settings)?;
        let image = scaled(&evidence::decode(&bytes)?, 2560, 8192);
        Ok(Self {
            index,
            settings,
            image,
            masking: true,
            zoom: false,
            selection: None,
        })
    }
    pub fn drag(&mut self, start: (f32, f32), end: (f32, f32), finished: bool) {
        let (x, y) = (start.0.clamp(0., 1.) as f64, start.1.clamp(0., 1.) as f64);
        let (r, b) = (end.0.clamp(0., 1.) as f64, end.1.clamp(0., 1.) as f64);
        let edges = [x.min(r), y.min(b), x.max(r), y.max(b)];
        self.selection = None;
        if (edges[2] - edges[0]) * f64::from(self.image.width) < 1.
            || (edges[3] - edges[1]) * f64::from(self.image.height) < 1.
        {
            return;
        }
        if !finished {
            self.selection = Some(edges);
        } else if !self.masking {
            self.settings.crop = Some(edges);
        } else if self.settings.masks.len() < 80 {
            self.settings.masks.push(edges);
        }
    }
}
pub fn local(path: &Path, limit: usize) -> Result<Vec<u8>> {
    use std::{io::Read, os::windows::fs::MetadataExt};
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.file_attributes() & 0x400 == 0,
        crate::lang::t("请选择普通本地文件。", "Choose a regular local file.")
    );
    let mut data = vec![];
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)?;
    ensure!(
        data.len() <= limit,
        crate::lang::t("所选文件过大。", "This file is too large.")
    );
    Ok(data)
}

pub enum Clipboard {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}
impl Clipboard {
    pub fn open(owner: HWND) -> Result<Self> {
        use windows_sys::Win32::System::{DataExchange::*, Memory::*};
        struct ClipboardLock;
        impl Drop for ClipboardLock {
            fn drop(&mut self) {
                unsafe {
                    CloseClipboard();
                }
            }
        }
        unsafe {
            ensure!(
                OpenClipboard(owner) != 0,
                crate::lang::t(
                    "剪贴板正忙，请稍后重试。",
                    "Clipboard busy. Try again later."
                )
            );
            let _lock = ClipboardLock;
            let png = RegisterClipboardFormatW(wide("PNG").as_ptr());
            let format = if png != 0 && IsClipboardFormatAvailable(png) != 0 {
                png
            } else {
                8
            }; // CF_DIB
            let handle = GetClipboardData(format);
            ensure!(
                !handle.is_null(),
                crate::lang::t("剪贴板中没有可用的图片。", "No image on the clipboard.")
            );
            let n = GlobalSize(handle);
            ensure!(
                n > 0
                    && n <= if format == png {
                        MAX_BYTES
                    } else {
                        128 * 1024 * 1024
                    },
                crate::lang::t(
                    "剪贴板图片过大，请分段添加。",
                    "The clipboard image is too large. Add smaller sections."
                )
            );
            let ptr = GlobalLock(handle);
            ensure!(
                !ptr.is_null(),
                crate::lang::t(
                    "无法读取剪贴板中的图片。",
                    "Could not read clipboard image."
                )
            );
            let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), n).to_vec();
            GlobalUnlock(handle);
            Ok(if format == png {
                Self::Png(bytes)
            } else {
                Self::Dib(bytes)
            })
        }
    }
    pub fn attachment(self) -> Result<Attachment> {
        match self {
            Self::Png(bytes) => Attachment::from_file(&bytes),
            Self::Dib(data) => Attachment::from_file(&dib_png(&data)?),
        }
    }
}
fn dib_png(data: &[u8]) -> Result<Vec<u8>> {
    // CF_DIB stores rows on DWORD boundaries, normally bottom-up. A fourth
    // channel in BI_RGB is reserved, not a reliable alpha mask.
    ensure!(
        data.len() >= 40,
        crate::lang::t("剪贴板图片不完整。", "Incomplete clipboard image.")
    );
    let word = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
    let int = |i: usize| i32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    let offset = int(0);
    let w = int(4);
    let signed = int(8);
    let h = signed.unsigned_abs();
    let bits = word(14);
    ensure!(
        (1..=32768).contains(&w)
            && (1..=32768).contains(&h)
            && u64::from(w as u32) * u64::from(h) <= 32_000_000,
        crate::lang::t("图片分辨率过大。", "Image resolution is too high.")
    );
    ensure!(
        matches!(offset, 40 | 108 | 124)
            && word(12) == 1
            && matches!(bits, 24 | 32)
            && int(16) == 0
            && int(32) == 0,
        crate::lang::t(
            "请先将图片保存成 PNG 或 JPEG。",
            "Save the image as PNG or JPEG first."
        )
    );
    let pixel = usize::from(bits / 8);
    let stride = (w as usize * pixel).next_multiple_of(4);
    let data = data
        .get(offset as usize..)
        .context(crate::lang::t("图片不完整", "Incomplete image"))?;
    ensure!(
        stride * h as usize <= data.len(),
        crate::lang::t("图片不完整。", "Incomplete image.")
    );
    let rgb = RgbImage::from_fn(w as u32, h, |x, y| {
        let row = if signed > 0 { h - 1 - y } else { y };
        let i = row as usize * stride + x as usize * pixel;
        image::Rgb([data[i + 2], data[i + 1], data[i]])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    rgb.write_to(&mut png, image::ImageFormat::Png)?;
    Ok(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_rows_and_bounds() {
        let mut data = vec![0u8; 48];
        data[0] = 40;
        data[4] = 1;
        data[8] = 2;
        data[12] = 1;
        data[14] = 24;
        data[42] = 255;
        data[44] = 255;
        let pic = evidence::decode(&dib_png(&data).unwrap()).unwrap();
        assert_eq!(pic.get_pixel(0, 0).0, [0, 0, 255]);
        assert_eq!(pic.get_pixel(0, 1).0, [255, 0, 0]);
        assert!(dib_png(&data[..47]).is_err());
        data[7] = 127;
        assert!(dib_png(&data).is_err());
    }
}
