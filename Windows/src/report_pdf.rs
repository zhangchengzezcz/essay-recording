//! The report is laid out in points, independently of Windows text scaling.
//! Subset only embeddable TrueType fonts. CID to Unicode mappings preserve
//! selectable text, including CJK, without exposing unrelated project data.
use anyhow::{ensure, Context, Result};
use essay_history::{report::Block, EditKind};
use image::RgbImage;
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::{collections::HashMap, fmt::Write, fs, path::PathBuf};
use subsetter::GlyphRemapper;
use ttf_parser::{Face, Permissions};

const LEFT: f32 = 46.;
const WIDTH: f32 = 503.;
const BOTTOM: f32 = 56.;
const INK: &str = "0.07 0.09 0.12";
const GRAY: &str = "0.29 0.33 0.38";
const AMBER: &str = "0.61 0.30 0.02";

pub struct Fonts(Vec<(Vec<u8>, &'static str, bool)>);
impl Fonts {
    pub fn load() -> Result<Self> {
        let folder = PathBuf::from(std::env::var_os("SystemRoot").context(crate::lang::t(
            "找不到系统字体。",
            "System fonts not found.",
        ))?)
        .join("Fonts");
        let mut files = Vec::new();
        for (variants, bold) in [
            (&["segoeui.ttf", "arial.ttf"][..], false),
            (&["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"], true),
            (&["msyh.ttc", "Deng.ttf", "simsun.ttc"], false),
            (&["msyhbd.ttc", "Dengb.ttf"], true),
            (&["consola.ttf"], false),
            (&["seguisym.ttf"], false),
            (&["seguiemj.ttf"], false),
        ] {
            for &file in variants {
                if let Ok(buf) = fs::read(folder.join(file)) {
                    let Ok(face) = Face::parse(&buf, 0) else {
                        continue;
                    };
                    if face.tables().glyf.is_none()
                        || matches!(face.permissions(), Some(Permissions::Restricted) | None)
                        || !face.is_subsetting_allowed()
                        || !face.is_outline_embedding_allowed()
                    {
                        continue;
                    }
                    files.push((buf, file, bold));
                    break;
                }
            }
        }
        ensure!(
            !files.is_empty(),
            crate::lang::t(
                "未找到可以嵌入报告的系统字体。",
                "No embeddable system font available."
            )
        );
        Ok(Self(files))
    }
}
struct Font<'a> {
    source: &'a [u8],
    face: Face<'a>,
    bold: bool,
    mono: bool,
    mapper: GlyphRemapper,
    codes: HashMap<char, u16>,
    chars: Vec<(char, u16, i32)>,
}
impl<'a> Font<'a> {
    fn units(&self, n: i32) -> i32 {
        (n as f32 * 1000. / self.face.units_per_em() as f32).round() as i32
    }
    fn add(&mut self, c: char) -> Option<(u16, f32)> {
        if let Some(&cid) = self.codes.get(&c) {
            return Some((cid, self.chars[cid as usize - 1].2 as f32));
        }
        let gid = self.face.glyph_index(c)?;
        let width = self.units(self.face.glyph_hor_advance(gid)? as i32);
        let cid = u16::try_from(self.chars.len() + 1).ok()?;
        self.codes.insert(c, cid);
        self.chars.push((c, self.mapper.remap(gid.0), width));
        Some((cid, width as f32))
    }
    fn embed(&self, doc: &mut Document, index: usize) -> Result<ObjectId> {
        let bytes = subsetter::subset(self.source, 0, &self.mapper).map_err(|_| {
            anyhow::anyhow!(crate::lang::t(
                "无法嵌入报告字体。",
                "Could not embed report font."
            ))
        })?;
        let file = doc.add_object(Stream::new(
            dictionary! {"Length1"=>bytes.len() as i64},
            bytes,
        ));
        let name = format!("ESSAY{}+Writing{}", (b'A' + index as u8) as char, index);
        let bounds = self.face.global_bounding_box();
        let scale = |n: i16| Object::Integer(self.units(n as i32) as i64);
        let descriptor=doc.add_object(dictionary!{
            "Type"=>"FontDescriptor","FontName"=>name.as_str(),"Flags"=>4,
            "FontBBox"=> vec![scale(bounds.x_min),scale(bounds.y_min),scale(bounds.x_max),scale(bounds.y_max)],
            "Ascent"=>scale(self.face.ascender()),"Descent"=>scale(self.face.descender()),
            "CapHeight"=>scale(self.face.capital_height().unwrap_or(self.face.ascender())),
            "StemV"=>if self.bold {120} else {80},"ItalicAngle"=>0, "FontFile2"=>file
        });
        let mut mapping = vec![0u8, 0u8];
        let mut cmap=String::from("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /WritingUnicode def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n");
        let mut widths = Vec::new();
        let mut code = 1;
        for group in self.chars.chunks(96) {
            writeln!(cmap, "{} beginbfchar", group.len())?;
            for &(ch, gid, w) in group {
                mapping.extend(gid.to_be_bytes());
                widths.push(Object::Integer(w as i64));
                write!(cmap, "<{code:04X}> <")?;
                for unit in ch.encode_utf16(&mut [0; 2]) {
                    write!(cmap, "{unit:04X}")?;
                }
                cmap.push_str(">\n");
                code += 1;
            }
            cmap.push_str("endbfchar\n");
        }
        cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        let unicode = doc.add_object(Stream::new(dictionary! {}, cmap.into_bytes()));
        let gids = doc.add_object(Stream::new(dictionary! {}, mapping));
        let cid=doc.add_object(dictionary!{
            "Type"=>"Font","Subtype"=>"CIDFontType2","BaseFont"=>name.as_str(),
            "CIDSystemInfo"=>dictionary!{"Registry"=>Object::string_literal("Adobe"),"Ordering"=>Object::string_literal("Identity"),"Supplement"=>0},
            "FontDescriptor"=>descriptor,"W"=>vec![1.into(),Object::Array(widths)],"CIDToGIDMap"=>gids
        });
        Ok(doc.add_object(
            dictionary! {"Type"=>"Font","Subtype"=>"Type0","BaseFont"=>name.as_str(),
            "Encoding"=>"Identity-H","DescendantFonts"=>vec![cid.into()],"ToUnicode"=>unicode},
        ))
    }
}

#[derive(Clone, Copy)]
struct Glyph {
    font: usize,
    cid: u16,
    width: f32,
    ch: char,
    kind: EditKind,
}
#[derive(Clone, Copy)]
struct Style {
    points: f32,
    bold: bool,
    shade: &'static str,
    gap: f32,
    height: f32,
    mono: bool,
    boxed: bool,
    indent: f32,
    keep: f32,
}
impl Style {
    fn of(key: &str) -> Self {
        let (points, bold, shade, gap, height) = match key {
            "title" => (24., true, INK, 0., 35.),
            "heading" => (17., true, INK, 16., 27.),
            "question" => (14., true, INK, 13., 23.),
            "subheading" => (12., true, INK, 10., 20.),
            "label" => (11.5, true, GRAY, 10., 20.),
            "bullet" | "nested" => (11.5, false, INK, 3., 18.),
            "quote" => (11.8, false, INK, 5., 19.),
            "code" => (11., false, INK, 5., 18.),
            "meta" => (10.5, false, GRAY, 4., 17.),
            "highlight" => (12.5, true, AMBER, 8., 20.),
            "page_number" => (10., false, "0 0 0", 0., 12.),
            "missing" => (12., true, "0.73 0.09 0.09", 4., 19.),
            "gap" => (10.5, true, "0.53 0.27 0.03", 4., 17.),
            "footer" => (9., false, GRAY, 0., 12.),
            _ => (12., false, INK, 3., 19.5),
        };
        let boxed = matches!(key, "quote" | "code");
        let indent = match key {
            "bullet" => 21.,
            "nested" => 37.,
            _ if boxed => 12.,
            _ => 0.,
        };
        Self {
            points,
            bold,
            shade,
            gap,
            height,
            mono: key == "code",
            boxed,
            indent,
            keep: if bold { 36. } else { 0. },
        }
    }
}
pub struct Writer<'a> {
    doc: Document,
    fonts: Vec<Font<'a>>,
    english: bool,
    pages: Vec<ObjectId>,
    tree: ObjectId,
    resources: ObjectId,
    stream: String,
    images: Dictionary,
    y: f32,
}
impl<'a> Writer<'a> {
    pub fn new(fonts: &'a Fonts, english: bool) -> Self {
        let mut doc = Document::with_version("1.7");
        let tree = doc.new_object_id();
        let resources = doc.new_object_id();
        Self {
            doc,
            tree,
            resources,
            english,
            pages: vec![],
            stream: String::new(),
            images: dictionary! {},
            y: 0.,
            fonts: fonts
                .0
                .iter()
                .map(|(source, file, bold)| Font {
                    source,
                    face: Face::parse(source, 0).unwrap(),
                    bold: *bold,
                    mono: *file == "consola.ttf",
                    mapper: GlyphRemapper::new(),
                    codes: HashMap::new(),
                    chars: Vec::new(),
                })
                .collect(),
        }
    }
    fn glyphs(&mut self, text: &str, style: Style, kind: EditKind) -> Result<Vec<Glyph>> {
        let mut items = Vec::new();
        for ch in text.chars() {
            if ch == '\n' {
                items.push(Glyph {
                    font: 0,
                    cid: 0,
                    width: 0.,
                    ch,
                    kind,
                });
                continue;
            }
            if matches!(
                ch,
                '\u{fe0f}' | '\u{fe0e}' | '\u{200d}' | '\u{200b}' | '\u{ad}'
            ) {
                continue;
            }
            if ch.is_control() && ch != '\t' {
                continue;
            }
            let c = if ch == '\t' { ' ' } else { ch };
            let mut found = None;
            for pass in 0..3 {
                for (i, font) in self.fonts.iter_mut().enumerate() {
                    if pass == 0 && (font.bold != style.bold || font.mono != style.mono) {
                        continue;
                    }
                    if pass == 1 && (font.mono || font.bold) {
                        continue;
                    }
                    if let Some((cid, units)) = font.add(c) {
                        found = Some(Glyph {
                            font: i,
                            cid,
                            width: units * style.points / 1000.,
                            ch: c,
                            kind,
                        });
                        break;
                    }
                }
                if found.is_some() {
                    break;
                }
            }
            let g = found.with_context(|| {
                translated_format!(
                    "系统字体缺少字符 U+{:04X}。请安装对应语言的字体后再试。",
                    "Missing glyph U+{:04X}. Install a font for this language.",
                    ch as u32
                )
            })?;
            items.extend(std::iter::repeat_n(g, if ch == '\t' { 4 } else { 1 }));
        }
        Ok(items)
    }
    fn draw(&mut self, line: &[Glyph], style: Style, mut x: f32, y: f32) -> Result<()> {
        for run in line.chunk_by(|a, b| a.font == b.font && a.kind == b.kind) {
            let first = run[0];
            let color = match first.kind {
                EditKind::Same => style.shade,
                EditKind::Remove => "0.72 0.10 0.10",
                _ => "0.02 0.38 0.19",
            };
            write!(
                self.stream,
                "{color} rg BT /F{} {} Tf 1 0 0 1 {x:.2} {y:.2} Tm <",
                first.font, style.points
            )?;
            let mut width = 0.;
            for g in run {
                write!(self.stream, "{:04X}", g.cid)?;
                width += g.width;
            }
            self.stream.push_str("> Tj ET\n");
            if first.kind != EditKind::Same {
                let level = if first.kind == EditKind::Remove {
                    y + 4.
                } else {
                    y - 2.3
                };
                writeln!(self.stream, "{x:.2} {level:.2} {width:.2} 0.8 re f")?;
            }
            x += width;
        }
        Ok(())
    }
    fn flush_page(&mut self) {
        if self.stream.is_empty() {
            return;
        }
        let content = self.doc.add_object(Stream::new(
            dictionary! {},
            std::mem::take(&mut self.stream).into_bytes(),
        ));
        let id=self.doc.add_object(dictionary!{"Type"=>"Page","Parent"=>self.tree,
            "MediaBox"=>vec![0.into(),0.into(),595.into(),842.into()],"Contents"=>content,
            "Resources"=>dictionary!{"Font"=>self.resources,"XObject"=>std::mem::take(&mut self.images)}});
        self.pages.push(id);
    }
    fn next(&mut self) -> Result<()> {
        self.flush_page();
        self.y = 797.;
        let text = (self.pages.len() + 1).to_string();
        let style = Style::of("page_number");
        let line = self.glyphs(&text, style, EditKind::Same)?;
        let width: f32 = line.iter().map(|g| g.width).sum();
        self.draw(&line, style, (595. - width) * 0.5, 27.)
    }
    fn rounded(&mut self, h: f32) -> Result<()> {
        let (t, b) = (self.y, self.y - h);
        let (a, z) = (t - 6., b + 6.);
        writeln!(self.stream,"0.956 g 52 {t} m 543 {t} l 546.31 {t} 549 {} 549 {a} c 549 {z} l 549 {} 546.31 {b} 543 {b} c 52 {b} l 48.69 {b} 46 {} 46 {z} c 46 {a} l 46 {} 48.69 {t} 52 {t} c f",t-2.69,b+2.69,b+2.69,t-2.69)?;
        Ok(())
    }
    pub fn write(&mut self, blocks: &[Block]) -> Result<()> {
        for block in blocks {
            if let Some(spec) = &block.timeline {
                self.timeline(spec, &block.text)?;
            } else {
                self.paragraph(block)?;
            }
        }
        Ok(())
    }
    fn timeline(
        &mut self,
        spec: &essay_history::report::TimelineSpec,
        caption: &str,
    ) -> Result<()> {
        self.paragraph(&Block {
            style: "label".into(),
            text: caption.to_owned(),
            ..Default::default()
        })?;
        let track_x = LEFT + 122.;
        let track_w = WIDTH - 122.;
        let span = (spec.end_ms - spec.start_ms).max(1) as f32;
        if self.y - 26. < BOTTOM {
            self.next()?;
        }
        for (text, right_align) in [
            (chrono::DateTime::from_timestamp_millis(spec.start_ms)
                .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default(), false),
            (chrono::DateTime::from_timestamp_millis(spec.end_ms)
                .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default(), true),
        ] {
            let style = Style::of("meta");
            let glyphs = self.glyphs(&text, style, EditKind::Same)?;
            let w: f32 = glyphs.iter().map(|g| g.width).sum();
            let x = if right_align { track_x + track_w - w } else { track_x };
            self.draw(&glyphs, style, x.max(track_x), self.y - 10.)?;
        }
        self.y -= 26.;
        for lane in &spec.lanes {
            if self.y - 28. < BOTTOM {
                self.next()?;
            }
            let style = Style::of("meta");
            let glyphs = self.glyphs(&lane.label, style, EditKind::Same)?;
            self.draw(&glyphs, style, LEFT, self.y - 13.)?;
            writeln!(
                self.stream,
                "0.93 0.94 0.95 rg {track_x:.2} {:.2} {track_w:.2} 15 re f",
                self.y - 21.
            )?;
            for bar in &lane.bars {
                let color = match bar.tone.as_str() {
                    "active" => "0.16 0.55 0.36",
                    "pause" => "0.58 0.62 0.67",
                    "web" => "0.82 0.49 0.10",
                    "capture" => "0.78 0.28 0.18",
                    "files" => "0.22 0.46 0.78",
                    _ => "0.46 0.38 0.68",
                };
                let bx = track_x
                    + ((bar.start_ms - spec.start_ms).max(0) as f32 / span) * track_w;
                let duration = (bar.end_ms - bar.start_ms).max(0);
                let bw = if duration == 0 {
                    2.5
                } else {
                    (duration as f32 / span * track_w).max(2.5)
                };
                writeln!(
                    self.stream,
                    "{color} rg {:.2} {:.2} {bw:.2} 11 re f",
                    (bx.min(track_x + track_w - bw)).max(track_x),
                    self.y - 19.
                )?;
            }
            self.y -= 27.;
        }
        self.y -= 6.;
        Ok(())
    }
    fn paragraph(&mut self, b: &Block) -> Result<()> {
        let key = b.style.as_str();
        let style = Style::of(key);
        let pad = if style.boxed { 9. } else { 0. };
        let mut text = b.text.as_str();
        let mut prefix = None;
        if matches!(key, "bullet" | "nested") {
            let marker = if let Some((n, rest)) = text.split_once(' ').filter(|(n, _)| {
                *n == "•"
                    || n.strip_suffix('.')
                        .is_some_and(|v| v.parse::<u64>().is_ok())
            }) {
                text = rest;
                n
            } else {
                "•"
            };
            prefix = Some(self.glyphs(marker, Style::of("footer"), EditKind::Same)?);
        }
        let glyphs = if b.marks.is_empty() {
            self.glyphs(text, style, EditKind::Same)?
        } else {
            let mut all = vec![];
            for fragment in &b.marks {
                all.extend(self.glyphs(&fragment.text, style, fragment.kind)?);
            }
            all
        };
        let available = WIDTH - style.indent - if style.boxed { 12. } else { 0. };
        let lines = wrap(&glyphs, available);
        if self.y - style.gap - style.height - style.keep - pad * 2. < BOTTOM {
            self.next()?;
        } else {
            self.y -= style.gap;
        }
        let mut rest = &lines[..];
        while !rest.is_empty() {
            if self.y - style.height - 2. * pad < BOTTOM {
                self.next()?;
            }
            let n = (((self.y - BOTTOM - 2. * pad) / style.height).floor() as usize)
                .max(1)
                .min(rest.len());
            if style.boxed {
                self.rounded(n as f32 * style.height + 2. * pad)?;
            }
            self.y -= pad;
            for row in &rest[..n] {
                let y = self.y - style.points;
                if let Some(marker) = prefix.take() {
                    let w = marker.iter().map(|g| g.width).sum::<f32>();
                    self.draw(
                        &marker,
                        Style::of("footer"),
                        LEFT + style.indent - 6. - w,
                        y,
                    )?;
                }
                self.draw(row, style, LEFT + style.indent, y)?;
                self.y -= style.height;
            }
            self.y -= pad;
            rest = &rest[n..];
        }
        Ok(())
    }
    pub fn image(&mut self, img: &RgbImage, caption: &str, chat: bool) -> Result<()> {
        let scale = (WIDTH / img.width() as f32).min(1.);
        let mut top = 0u32;
        let mut part = 1;
        while top < img.height() {
            let remain = img.height() - top;
            if self.y - BOTTOM < (remain as f32 * scale).min(360.) + 56. {
                self.next()?;
            }
            let suffix = if part == 1 {
                String::new()
            } else if self.english {
                format!(" · continued {part}")
            } else {
                format!(" · 续 {part}")
            };
            self.paragraph(&Block {
                style: "label".into(),
                text: format!("{caption}{suffix}"),
                ..Default::default()
            })?;
            if self.y - BOTTOM < 50. {
                self.next()?
            }
            let rows = remain.min(((self.y - BOTTOM - 6.) / scale) as u32);
            ensure!(
                rows > 0,
                crate::lang::t("图片高度无效。", "Invalid image height.")
            );
            let stride = img.width() as usize * 3;
            let rgb = &img.as_raw()[top as usize * stride..(top + rows) as usize * stride];
            let mut d = dictionary! {"Type"=>"XObject","Subtype"=>"Image","Width"=>i64::from(img.width()),"Height"=>i64::from(rows),
            "ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8};
            let pixels = if chat {
                rgb.to_vec()
            } else {
                let mut jpeg = vec![];
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90).encode(
                    rgb,
                    img.width(),
                    rows,
                    image::ExtendedColorType::Rgb8,
                )?;
                d.set("Filter", "DCTDecode");
                jpeg
            };
            let mut stream = Stream::new(d, pixels);
            if chat {
                stream.compress()?;
            }
            let object = self.doc.add_object(stream);
            let name = format!("I{}", object.0);
            self.images.set(name.as_str(), object);
            let height = rows as f32 * scale;
            self.y -= height + 4.;
            writeln!(
                self.stream,
                "q {:.3} 0 0 {height:.3} 46 {:.3} cm /{name} Do Q",
                img.width() as f32 * scale,
                self.y
            )?;
            self.y -= 14.;
            top += rows;
            part += 1;
        }
        Ok(())
    }
    pub fn finish(mut self) -> Result<Vec<u8>> {
        self.flush_page();
        ensure!(
            !self.pages.is_empty(),
            crate::lang::t("请先选择分享内容。", "Choose content to share first.")
        );
        let mut resources = dictionary! {};
        for (i, font) in self.fonts.iter().enumerate() {
            if !font.chars.is_empty() {
                resources.set(format!("F{i}"), font.embed(&mut self.doc, i)?);
            }
        }
        self.doc.objects.insert(self.resources, resources.into());
        let kids = self
            .pages
            .iter()
            .copied()
            .map(Object::Reference)
            .collect::<Vec<_>>();
        self.doc.objects.insert(
            self.tree,
            dictionary! {"Type"=>"Pages","Count"=>kids.len() as i64,"Kids"=>kids}.into(),
        );
        let catalog = self
            .doc
            .add_object(dictionary! {"Type"=>"Catalog","Pages"=>self.tree});
        self.doc.trailer.set("Root", catalog);
        self.doc.compress();
        let mut bytes = Vec::new();
        self.doc.save_to(&mut bytes)?;
        Ok(bytes)
    }
}

fn wrap(glyphs: &[Glyph], width: f32) -> Vec<&[Glyph]> {
    let mut lines = Vec::new();
    for line in glyphs.split(|g| g.ch == '\n') {
        if line.is_empty() {
            lines.push(line);
            continue;
        }
        let mut start = 0;
        while start < line.len() {
            let mut end = start;
            let mut used = 0.;
            let mut good = start;
            while end < line.len() {
                let c = line[end].ch;
                if used + line[end].width > width && end > start {
                    break;
                }
                used += line[end].width;
                end += 1;
                if c.is_whitespace()
                    || "-–/".contains(c)
                    || (c >= '\u{2e80}'
                        && !"《（【「『“".contains(c)
                        && line
                            .get(end)
                            .is_none_or(|n| !"。，、；：！？…）》】」』”".contains(n.ch)))
                {
                    good = end;
                }
            }
            if end != line.len() && good > start {
                end = good;
            }
            lines.push(&line[start..end]);
            start = end;
        }
    }
    lines
}
