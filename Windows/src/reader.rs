//! UI-independent, page-at-a-time WinRT rendering and on-device OCR.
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
extern "C" {
    fn decode_document(
        bytes: *const u8,
        size: usize,
        pdf: bool,
        page: u32,
        ocr: bool,
        context: *mut std::ffi::c_void,
        receive: unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, u32, u32, u32, Str),
    ) -> bool;
}
unsafe extern "C" fn receive(
    out: *mut std::ffi::c_void,
    bytes: *const u8,
    w: u32,
    h: u32,
    total: u32,
    text: Str,
) {
    let size = u64::from(w) * u64::from(h);
    let image = if !bytes.is_null() && (1..=40_000_000).contains(&size) {
        Some(Raster::new(
            w,
            h,
            std::slice::from_raw_parts(bytes, size as usize * 4).to_vec(),
        ))
    } else {
        None
    };
    *out.cast::<PageData>() = PageData {
        image,
        total,
        text: read(text),
    };
}
pub fn decode(data: &[u8], pdf: bool, page: u32, ocr: bool) -> Result<PageData, String> {
    let mut output = PageData::default();
    if !unsafe {
        decode_document(
            data.as_ptr(),
            data.len(),
            pdf,
            page,
            ocr,
            (&mut output as *mut PageData).cast(),
            receive,
        )
    } {
        return Err(if ocr {
            "无法识别，请检查系统 OCR 语言包。"
        } else {
            "无法预览此文件。请确认文件格式受支持且未加密。"
        }
        .into());
    }
    if ocr && output.text.trim().is_empty() {
        return Err("当前页没有识别到文字。".into());
    }
    Ok(output)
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
    .map_err(|_| "此 PDF 没有可读取的文字层，请按页识别。")?;
    if doc.is_encrypted() {
        return Err("无法索引受密码保护的 PDF。".into());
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
        return Err("此 PDF 没有可索引的文字层，请在阅读时按页识别。".into());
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
        self.job = Some(std::thread::spawn(move || decode(&bytes, pdf, page, ocr)));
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
        let item = self.history.entry(id).ok_or("找不到资料。")?;
        if !readable(&item.name) {
            self.compare(id);
            return Ok(());
        }
        let p = self.project().ok_or("请先打开项目。")?;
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
        let result = self
            .reader
            .job
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err("无法读取页面。".into()));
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
            return Err("请先输入内容或识别当前页。".into());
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
    pub fn report(bytes: Vec<u8>) -> Self {
        let mut reader = Reader {
            name: "分享前预览".into(),
            pdf: true,
            data: Arc::new(bytes),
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
