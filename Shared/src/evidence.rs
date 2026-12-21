//! Chat pictures are explicit, ordered attachments. Decode the pixels and
//! create a new opaque image. Source bytes, EXIF and crop coordinates never
//! enter the project history, report, or a temporary file.
use crate::{objects, schema, Entry, Policy};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, ImageFormat, ImageReader, Limits, Rgb, RgbImage};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::io::Cursor;

const MAX_INPUT: usize = 24 * 1024 * 1024;
const MAX_PIXELS: u64 = 32_000_000;

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Picture {
    pub id: i64,
    pub data: String,
    /// Digest of the original project capture, before conversion or masking.
    /// Never store a file path or unsanitized bytes with the attachment.
    pub origin: String,
    /// Edges in the displayed image's coordinate system, top left = (0,0).
    pub crop: Option<[f64; 4]>,
    pub masks: Vec<[f64; 4]>,
}

pub fn encode(data: &[u8]) -> String {
    STANDARD.encode(data)
}

fn bounds(rect: [f64; 4], w: u32, h: u32, mask: bool) -> Result<[u32; 4]> {
    let [x, y, right, bottom] = rect;
    ensure!(
        rect.iter().all(|v| (0.0..=1.0).contains(v)) && x < right && y < bottom,
        "请重新框选图片区域"
    );
    // Round masks outwards and crops inwards, never retaining an edge pixel
    // beyond the student's chosen disclosure boundary.
    let start = |v: f64| (if mask { v.floor() } else { v.ceil() }) as u32;
    let end = |v: f64| (if mask { v.ceil() } else { v.floor() }) as u32;
    let [l, t, r, b] = [
        start(x * w as f64),
        start(y * h as f64),
        end(right * w as f64),
        end(bottom * h as f64),
    ];
    ensure!(l < r && t < b, "选择区域太小");
    Ok([l, t, r, b])
}

pub fn decode(bytes: &[u8]) -> Result<RgbImage> {
    ensure!(bytes.len() <= objects::LIMIT, "图片过大");
    let format = image::guess_format(bytes).context("请选择 PNG 或 JPEG 聊天截图")?;
    ensure!(
        matches!(format, ImageFormat::Png | ImageFormat::Jpeg),
        "请选择 PNG 或 JPEG 聊天截图"
    );
    let reader = || ImageReader::with_format(Cursor::new(bytes), format);
    let (w, h) = reader().into_dimensions()?;
    ensure!(
        w > 0 && h > 0 && w <= 32768 && h <= 32768 && w as u64 * h as u64 <= MAX_PIXELS,
        "截图分辨率过大，请分段添加"
    );
    let mut input = reader();
    let mut limits = Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    input.limits(limits);
    let decoded = input.decode().context("图片损坏，请重新选择")?;
    if !decoded.color().has_alpha() {
        return Ok(decoded.into_rgb8());
    }
    let rgba = decoded.into_rgba8();
    Ok(RgbImage::from_fn(w, h, |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let white = |c: u8| 255 - ((255 - c) as u16 * a as u16 / 255) as u8;
        Rgb([white(r), white(g), white(b)])
    }))
}

pub fn sanitized(bytes: &[u8], settings: &Picture) -> Result<Vec<u8>> {
    ensure!(settings.masks.len() <= 80, "一张截图最多添加 80 处遮挡");
    let mut pixels = decode(bytes)?;
    let (w, h) = pixels.dimensions();
    for rect in &settings.masks {
        let [l, t, r, b] = bounds(*rect, w, h, true)?;
        for y in t..b {
            for x in l..r {
                pixels.put_pixel(x, y, Rgb([30, 30, 30]));
            }
        }
    }
    if let Some(crop) = settings.crop {
        let [l, t, r, b] = bounds(crop, w, h, false)?;
        pixels = image::imageops::crop_imm(&pixels, l, t, r - l, b - t).to_image();
    }
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(pixels).write_to(&mut out, ImageFormat::Png)?;
    ensure!(
        out.get_ref().len() <= objects::LIMIT,
        "处理后的图片过大，请分段添加"
    );
    Ok(out.into_inner())
}

fn input(db: &Connection, item: &Picture) -> Result<Vec<u8>> {
    if item.id > 0 {
        let event = schema::entry(db, item.id)?;
        ensure!(
            event.kind == "ai.image" && item.data.is_empty(),
            "无效的截图引用"
        );
        objects::read(db, &event.hash)
    } else {
        ensure!(
            item.id == 0 && !item.data.is_empty() && item.data.len() <= MAX_INPUT * 4 / 3,
            "请选择不超过 24 MB 的图片"
        );
        Ok(STANDARD.decode(&item.data)?)
    }
}

pub(crate) fn preview(db: &Connection, item: &Picture) -> Result<String> {
    Ok(encode(&sanitized(&input(db, item)?, item)?))
}

pub(crate) fn store(db: &Connection, items: Vec<Picture>) -> Result<Vec<i64>> {
    ensure!(items.len() <= 20, "每条说明最多添加 20 张截图");
    let mut ids = Vec::new();
    let mut used = objects::bytes(db)?;
    let quota = Policy::load(db)?.quota;
    for item in items {
        let bytes = input(db, &item)?;
        let id = if item.id > 0 && item.crop.is_none() && item.masks.is_empty() {
            item.id
        } else {
            let detail = if item.id > 0 {
                // A revision of an existing attachment must inherit its source,
                // even when it is re-cropped or the caller sends no metadata.
                schema::entry(db, item.id)?.detail
            } else if item.origin.is_empty() {
                "local".into()
            } else {
                ensure!(
                    item.origin.len() == 64 && item.origin.bytes().all(|b| b.is_ascii_hexdigit()),
                    "无法确认这张录制截图的来源，请重新选择"
                );
                format!("capture:{}", item.origin.to_ascii_lowercase())
            };
            let pixels = sanitized(&bytes, &item)?;
            let hash = objects::put_with_quota(db, &pixels, "", &mut used, quota)?
                .context("项目空间不足，未保存本次说明或图片")?;
            schema::append(
                db,
                Entry {
                    kind: "ai.image".into(),
                    detail,
                    hash,
                    resource: schema::uid(db)?,
                    ..Default::default()
                },
            )?
        };
        ensure!(!ids.contains(&id), "同一张截图只能引用一次");
        ids.push(id);
    }
    Ok(ids)
}
