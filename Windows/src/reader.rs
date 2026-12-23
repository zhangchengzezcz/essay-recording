//! Render a single PDF page on a worker. Use WinRT for pictures and on-device OCR.
use super::*;
use essay_history::Annotation;
use std::sync::Arc;
use ui::Raster;

#[derive(Default)]
pub struct PageData {
    pub image: Option<Raster>,
    pub total: u32,
    pub text: String,
}
fn render_pdf(data: Arc<Vec<u8>>, page: u32, ocr: bool) -> anyhow::Result<PageData> {
    use hayro::{
        hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE, PixmapSettings, RenderCache,
    };
    let doc = Pdf::new(data)
        .map_err(|_| anyhow::anyhow!(crate::lang::t("无法读取 PDF", "Cannot read PDF")))?;
    let total = u32::try_from(doc.pages().len())?;
    anyhow::ensure!(
        (1..=total).contains(&page),
        crate::lang::t("页码超出范围", "Page out of range")
    );
    let source = &doc.pages()[page as usize - 1];
    let (w, h) = source.render_dimensions();
    anyhow::ensure!(
        w.is_finite() && h.is_finite() && w > 0. && h > 0.,
        crate::lang::t("页面尺寸无效", "Invalid page size")
    );
    let scale = (1800. / w).min(2400. / h);
    anyhow::ensure!(
        scale.is_finite() && w * scale >= 1. && h * scale >= 1.,
        crate::lang::t("页面比例无效", "Invalid page scale")
    );
    let pix = hayro::render(
        source,
        &RenderCache::new(),
        &Default::default(),
        &Default::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    if ocr {
        return load_image(&pix.into_png()?, total, true);
    }
    let mut pixels = pix.data_as_u8_slice().to_vec();
    for px in pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Ok(PageData {
        image: Some(Raster::new(pix.width().into(), pix.height().into(), pixels)),
        total,
        ..Default::default()
    })
}

fn load_image(data: &[u8], total: u32, ocr: bool) -> anyhow::Result<PageData> {
    use windows::{
        Graphics::Imaging::{
            BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform,
            ColorManagementMode, ExifOrientationMode,
        },
        Media::Ocr::OcrEngine,
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
        Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    };
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }
    anyhow::ensure!(!data.is_empty(), crate::lang::t("页面无效", "Invalid page"));
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? }
    let _apartment = Apartment;
    let input = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&input)?;
    writer.WriteBytes(data)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    input.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(&input)?.join()?;
    let w = decoder.PixelWidth()?;
    let h = decoder.PixelHeight()?;
    let count = u64::from(w) * u64::from(h);
    anyhow::ensure!(
        (1..=40_000_000).contains(&count),
        crate::lang::t("图片过大", "Image too large")
    );
    let format = BitmapPixelFormat::Bgra8;
    let alpha = BitmapAlphaMode::Premultiplied;
    if ocr {
        let bitmap = decoder
            .GetSoftwareBitmapConvertedAsync(format, alpha)?
            .join()?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let text = engine
            .RecognizeAsync(&bitmap)?
            .join()?
            .Text()?
            .to_string_lossy();
        return Ok(PageData {
            image: None,
            total,
            text,
        });
    }
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            format,
            alpha,
            &BitmapTransform::new()?,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    anyhow::ensure!(
        pixels.len() as u64 == count * 4,
        crate::lang::t("预览像素不完整", "Incomplete preview")
    );
    Ok(PageData {
        image: Some(Raster::new(w, h, pixels.to_vec())),
        total,
        text: String::new(),
    })
}
#[cfg(test)]
pub fn decode(data: &[u8]) -> Result<PageData, String> {
    read_result(load_image(data, 1, false), false)
}

fn read_result(result: anyhow::Result<PageData>, ocr: bool) -> Result<PageData, String> {
    let result = result.map_err(|e| {
        if ocr {
            translated_format!(
                "无法识别，请检查系统 OCR 语言包。{e}",
                "Recognition failed. Check installed OCR languages. {e}"
            )
        } else {
            translated_format!(
                "无法预览此文件。请确认文件格式受支持且未加密。{e}",
                "Cannot preview this file. Check the format and encryption. {e}"
            )
        }
    })?;
    if ocr && result.text.trim().is_empty() {
        return Err(
            crate::lang::t("当前页没有识别到文字。", "No text recognized on this page.").into(),
        );
    }
    Ok(result)
}
pub fn readable(name: &str) -> bool {
    matches!(
        name.rsplit('.')
            .next()
            .unwrap_or("")
            .to_lowercase()
            .as_str(),
        "pdf" | "jpg" | "jpeg" | "heic" | "png" | "webp" | "bmp" | "tiff"
    )
}
pub fn extract(data: &[u8], id: i64) -> Result<Vec<Annotation>, String> {
    let doc = lopdf::Document::load_mem_with_options(
        data,
        lopdf::LoadOptions {
            max_decompressed_size: Some(16 * 1024 * 1024),
            ..Default::default()
        },
    )
    .map_err(|_| {
        crate::lang::t(
            "此 PDF 没有可读取的文字层，请按页识别。",
            "No readable text layer. Try recognizing individual pages.",
        )
    })?;
    if doc.is_encrypted() {
        return Err(crate::lang::t(
            "无法索引受密码保护的 PDF。",
            "Cannot index a password-protected PDF.",
        )
        .into());
    }
    let mut size = 0;
    let mut pages = vec![];
    for i in doc.get_pages().keys().take(10_000) {
        if let Ok(text) = doc.extract_text_with_limit(&[*i], 16 * 1024 * 1024) {
            if text.trim().is_empty() {
                continue;
            }
            size += text.len();
            if size > 5_000_000 {
                break;
            }
            pages.push(Annotation {
                id,
                page: *i as i64,
                source: "text".into(),
                text,
                selected: String::new(),
            });
        }
    }
    if pages.is_empty() {
        return Err(crate::lang::t(
            "此 PDF 没有可索引的文字层，请在阅读时按页识别。",
            "No text layer to index. Try recognizing individual pages.",
        )
        .into());
    }
    Ok(pages)
}
#[derive(Default)]
pub struct Reader {
    pub id: i64,
    pub name: String,
    pub pdf: bool,
    pub reference: bool,
    pub page: u32,
    pub total: u32,
    pub data: Arc<Vec<u8>>,
    pub image: Option<Raster>,
    pub ocr: bool,
    pub pages: Vec<Annotation>,
    pub show_text: bool,
    pub zoom: bool,
    pub job: Option<JoinHandle<Result<PageData, String>>>,
    is_ocr: bool,
    text_job: Option<JoinHandle<Result<Vec<Annotation>, String>>>,
}
impl Reader {
    pub fn start(&mut self, page: u32, ocr: bool) {
        if self.job.is_some() {
            return;
        }
        self.page = page.max(1);
        self.is_ocr = ocr;
        if !ocr {
            self.image = None;
            self.ocr = false;
        }
        let (bytes, pdf, page) = (self.data.clone(), self.pdf, self.page);
        self.job = Some(std::thread::spawn(move || {
            let result = if pdf {
                render_pdf(bytes, page, ocr)
            } else {
                load_image(&bytes, 1, ocr)
            };
            read_result(result, ocr)
        }));
    }
    pub fn text(&self) -> &str {
        self.pages
            .iter()
            .find(|a| a.page == self.page as i64)
            .map_or("", |p| p.text.as_str())
    }
    pub fn finding(&self) -> bool {
        self.text_job.is_some()
    }
}
impl App {
    pub fn read_item(&mut self, id: i64, page: u32) -> Result<(), String> {
        let item = self
            .history
            .entry(id)
            .ok_or(crate::lang::t("找不到资料。", "Source not found."))?;
        if !readable(&item.name) {
            self.compare(id);
            return Ok(());
        }
        let p = self
            .project()
            .ok_or(crate::lang::t("请先打开项目。", "Open a project first."))?;
        let bytes = essay_history::contents(&p.dir(), id).map_err(|e| e.to_string())?;
        let pdf = item.name.to_lowercase().ends_with(".pdf");
        let reference = item.kind == "reference.added";
        let mut reader = Reader {
            id,
            pdf,
            reference,
            name: file_title(&item.name).to_owned(),
            data: Arc::new(bytes),
            ..Default::default()
        };
        if pdf {
            let data = reader.data.clone();
            reader.text_job = Some(std::thread::spawn(move || extract(&data, id)));
        }
        reader.start(page, false);
        self.reader = reader;
        self.open_panel(Panel::Reader);
        Ok(())
    }
    pub fn read_tick(&mut self) {
        if self
            .reader
            .text_job
            .as_ref()
            .is_some_and(|j| j.is_finished())
        {
            if let Ok(Ok(pages)) = self.reader.text_job.take().unwrap().join() {
                self.reader.pages = pages;
            }
            self.changed()
        }
        if !self.reader.job.as_ref().is_some_and(|j| j.is_finished()) {
            return;
        }
        let result = self.reader.job.take().unwrap().join().unwrap_or_else(|_| {
            Err(crate::lang::t("无法读取页面。", "Could not load this page.").into())
        });
        match result {
            Ok(page) => {
                self.reader.total = page.total;
                if self.reader.is_ocr {
                    self.reader.ocr = true;
                    self.set(Field::Annotation, page.text);
                    self.focus = Some(Field::Annotation);
                } else {
                    self.reader.image = page.image;
                }
            }
            Err(e) => self.fail(e),
        }
        self.changed()
    }
    pub fn change_page(&mut self, page: u32, discard: bool) {
        if page == 0 || page > self.reader.total || self.reader.job.is_some() {
            return;
        }
        if !discard
            && (!self.field(Field::Annotation).is_empty() || !self.field(Field::Excerpt).is_empty())
        {
            self.open_panel(Panel::Confirm(Confirm::DiscardPage(page)));
            return;
        }
        self.set(Field::Annotation, "");
        self.set(Field::Excerpt, "");
        self.reader.start(page, false);
        self.scroll_to(Zone::Reader, 0.);
        self.reset_images = true;
    }
    pub fn save_annotation(&mut self, index: bool) -> Result<(), String> {
        let id = self.reader.id;
        let text = self.field(Field::Annotation).trim();
        let excerpt = self.field(Field::Excerpt).trim();
        let content = if text.is_empty() && !index {
            excerpt
        } else {
            text
        }
        .to_owned();
        if !self.reader.reference || content.is_empty() {
            return Err(crate::lang::t(
                "请先输入内容或识别当前页。",
                "Enter text or recognize the current page first.",
            )
            .into());
        }
        let annotation = Annotation {
            id,
            page: self.reader.page as i64,
            text: content,
            source: if self.reader.ocr { "ocr" } else { "text" }.into(),
            selected: if text.is_empty() || text == excerpt {
                String::new()
            } else {
                excerpt.to_owned()
            },
        };
        let (op, json) = if index {
            ("pages", serde_json::to_string(&[annotation]))
        } else {
            ("annotation", serde_json::to_string(&annotation))
        };
        self.submit(op, format!("{id}\n{}", json.map_err(|e| e.to_string())?));
        Ok(())
    }
}

impl Reader {
    pub fn report(bytes: Arc<Vec<u8>>) -> Self {
        let mut reader = Reader {
            name: crate::lang::t("老师收到的 PDF", "Teacher’s PDF Preview").into(),
            pdf: true,
            data: bytes,
            ..Default::default()
        };
        reader.start(1, false);
        reader
    }
}

pub fn match_range(text: &str, query: &str) -> Option<(u32, u32)> {
    if query.is_empty() {
        return None;
    }
    let lower = text.to_lowercase();
    let target = query.to_lowercase();
    let start = lower.find(&target)?;
    // DirectWrite uses UTF-16 offsets. Case conversion can change the number
    // of code units, so map through the original characters for the highlight.
    let (mut at, mut units) = (0, 0);
    let mut from = None;
    for c in text.chars() {
        if at == start {
            from = Some(units)
        }
        at += c.to_lowercase().map(char::len_utf8).sum::<usize>();
        units += c.len_utf16() as u32;
        if at >= start + target.len() {
            return from.map(|s| (s, units - s));
        }
    }
    None
}
