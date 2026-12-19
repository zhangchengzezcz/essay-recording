use super::*;
#[test]
fn synthetic_session() {
    let mut p = Project {
        id: format!("test-{}", stamp()),
        title: "写作测试".into(),
        ..Default::default()
    };
    p.save().unwrap();
    let d = p.dir();
    // Construct a 640 x 360 BGR gradient, without accessing any display.
    let mut b = vec![0u8; 54 + 640 * 360 * 3];
    b[..2].copy_from_slice(b"BM");
    let len = b.len() as u32;
    for (i, n) in [
        (2, len),
        (10, 54),
        (14, 40),
        (18, 640),
        (22, 360),
        (26, 1 + 24 * 65536),
    ] {
        b[i..i + 4].copy_from_slice(&n.to_le_bytes());
    }
    for (i, v) in b[54..].as_chunks_mut::<3>().0.iter_mut().enumerate() {
        v.copy_from_slice(&[(i / 640 / 2) as u8, 170, (i % 640 / 3) as u8]);
    }
    fs::write(d.join("frame.bmp"), b).unwrap();
    for n in 0..6 {
        p.frames.push(Frame {
            session: None,
            sha256: String::new(),
            preview: None,
            display_name: None,
            width: 640,
            height: 360,
            file: "frame.bmp".into(),
            time: now(),
            note: format!("Test {n}"),
            included: n != 1,
        });
    }
    p.save().unwrap();
    let loaded: Project =
        serde_json::from_slice(&fs::read(d.join("project.json")).unwrap()).unwrap();
    assert_eq!(loaded.frames.len(), 6);
    for (mode, file, magic) in [
        (ID_EXPORT_PDF, "Storyboard.pdf", &b"%PDF"[..]),
        (ID_EXPORT_PNG, "page-002.png", &b"\x89PNG"[..]),
        (ID_EXPORT_VIDEO, "essay recording.mp4", &b"ftyp"[..]),
    ] {
        let out = run(p.clone(), mode, (1, 0, true, 0, true)).unwrap();
        let bytes = fs::read(out.join(file)).unwrap();
        assert!(bytes[..12].windows(4).any(|v| v == magic));
        if mode == ID_EXPORT_PDF {
            assert!(bytes.windows(8).any(|v| v == b"/Count 2"));
        }
    }
    fs::remove_dir_all(d).unwrap();
}
