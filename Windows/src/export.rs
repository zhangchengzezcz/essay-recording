use super::*;
pub fn run(
    p: Project,
    mode: i32,
    (size, speed, marks, grid, zh): (usize, usize, bool, usize, bool),
) -> Result<PathBuf, String> {
    let dir = p.dir().join(format!("export-{}", stamp()));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let frames: Vec<_> = p.frames.iter().filter(|f| f.included).collect();
    let files: Vec<_> = frames
        .iter()
        .map(|f| path(&p.dir().join(f.image_name())))
        .collect();
    let titles: Vec<_> = frames
        .iter()
        .enumerate()
        .map(|(i, f)| {
            cs(&if mode == ID_EXPORT_VIDEO {
                format!(
                    "{} · {} · #{}",
                    p.title,
                    navigation::display_time(&f.time),
                    i + 1
                )
            } else {
                format!(
                    "#{:03}  {}\n{}",
                    i + 1,
                    navigation::display_time(&f.time),
                    f.note
                )
            })
        })
        .collect();
    let paths: Vec<_> = files.iter().map(|s| s.as_ptr()).collect();
    let labels: Vec<_> = titles.iter().map(|s| s.as_ptr()).collect();
    if mode == ID_EXPORT_VIDEO {
        let out = path(&dir.join("essay recording.mp4"));
        unsafe {
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
            let err = video(
                out.as_ptr(),
                paths.as_ptr(),
                labels.as_ptr(),
                frames.len() as i32,
                [1920, 1280][size],
                (speed + 1) as f64 * 0.5,
                marks,
            );
            CoUninitialize();
            if !err.is_null() {
                return Err(read(err));
            }
        }
    } else {
        let (cols, rows) = [(2, 2), (2, 3), (3, 3)][grid];
        let count = cols * rows;
        let total = frames.len().div_ceil(count);
        let mut pages = Vec::new();
        let apps = p
            .apps
            .iter()
            .map(|(name, t)| format!("{name} {t}s"))
            .collect::<Vec<_>>()
            .join("    ");
        let [keys, clicks, scrolls, distance] = p.counts;
        let stats = if zh {
            format!("时长 {} 秒    已选 {} / {} 帧    已删除 {} 帧\n按键 {keys}    点击 {clicks}    滚动 {scrolls}    移动 {distance} px",p.seconds,frames.len(),p.frames.len(),p.deleted.len())
        } else {
            format!("Duration {} s     Selected {} / {} frames     Deleted {}\nKeys {keys}    Clicks {clicks}    Scrolls {scrolls}    Distance {distance} px",p.seconds,frames.len(),p.frames.len(),p.deleted.len())
        };
        for (i, chunk) in paths.chunks(count).enumerate() {
            let file = dir.join(format!(
                "page-{:03}.{}",
                i + 1,
                if mode == ID_EXPORT_PNG { "png" } else { "jpg" }
            ));
            let head = cs(&format!("{}   ·   {} / {}", p.title, i + 1, total));
            let summary = cs(&format!("{stats}\n{apps}"));
            if !unsafe {
                page(
                    path(&file).as_ptr(),
                    mode == ID_EXPORT_PNG,
                    head.as_ptr(),
                    summary.as_ptr(),
                    chunk.as_ptr(),
                    labels[i * count..].as_ptr(),
                    chunk.len() as i32,
                    cols as i32,
                    rows as i32,
                )
            } {
                return Err("无法生成分镜页，请检查图片文件。".into());
            }
            pages.push(file);
        }
        if mode == ID_EXPORT_PDF {
            pdf(&pages, &dir.join("Storyboard.pdf")).map_err(|e| e.to_string())?;
            for file in pages {
                let _ = fs::remove_file(file);
            }
        }
    }
    Ok(dir)
}
pub(super) fn pdf(pages: &[PathBuf], out: &Path) -> std::io::Result<()> {
    use std::io::{Seek, Write};
    let mut doc = fs::File::create(out)?;
    let mut offsets = Vec::new();
    writeln!(doc, "%PDF-1.4")?;
    macro_rules! object {
        ($s:expr) => {{
            offsets.push(doc.stream_position()?);
            writeln!(doc, "{} 0 obj\n{}\nendobj", offsets.len(), $s)?;
        }};
    }
    object!("<< /Type /Catalog /Pages 2 0 R >>");
    let kids = (0..pages.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect::<Vec<_>>()
        .join(" ");
    object!(format!(
        "<< /Type /Pages /Count {} /Kids [{kids}] >>",
        pages.len()
    ));
    for (i, file) in pages.iter().enumerate() {
        let content = 4 + i * 3;
        let image = content + 1;
        object!(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /XObject << /Im {image} 0 R >> >> /Contents {content} 0 R >>"));
        let ops = "q 595 0 0 842 0 0 cm /Im Do Q";
        object!(format!(
            "<< /Length {} >>\nstream\n{ops}\nendstream",
            ops.len()
        ));
        let data = fs::read(file)?;
        offsets.push(doc.stream_position()?);
        writeln!(doc,"{image} 0 obj\n<< /Type /XObject /Subtype /Image /Width 1654 /Height 2339 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream",data.len())?;
        doc.write_all(&data)?;
        writeln!(doc, "\nendstream\nendobj")?;
    }
    let start = doc.stream_position()?;
    let n = offsets.len() + 1;
    writeln!(doc, "xref\n0 {n}\n0000000000 65535 f ")?;
    for o in offsets {
        writeln!(doc, "{o:010} 00000 n ")?;
    }
    writeln!(
        doc,
        "trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF"
    )
}

#[cfg(test)]
#[path = "tests/export.rs"]
mod tests;
