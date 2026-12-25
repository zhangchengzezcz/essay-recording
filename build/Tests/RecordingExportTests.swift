import AVFoundation
import AppKit
import PDFKit
import UniformTypeIdentifiers
import CryptoKit
@main
struct RecordingExportTests {
    static func teacherPDF(_ project: WritingProject, folder: URL, snapshot: HistorySnapshot, root: URL) async throws {
        let engine = HistoryEngine.shared
        let original = try await engine.run(folder, "declare", "DRAFT_PRIVATE")
        let old = original.entries[0].id
        _ = try await engine.run(folder, "declare", "OTHER_PRIVATE")
        let context = CGContext(data: nil, width: 600, height: 2050, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
        context.setFillColor(CGColor(gray: 0.95, alpha: 1))
        context.fill(CGRect(x: 0, y: 0, width: 600, height: 2050))
        context.setFillColor(CGColor(red: 0.1, green: 0.35, blue: 1, alpha: 1))
        for n in 0...15 { context.fill(CGRect(x: n.isMultiple(of: 2) ? 85 : 260, y: n*125+35, width: 280, height: 68)) }
        let bytes = NSBitmapImageRep(cgImage: context.makeImage()!).representation(using: .png, properties: [:])!
        let picture = AIPicture(data: bytes, origin: project.frames[0].sha256!, crop: [0.1,0,1,1], masks: [[0.4,0.4,0.6,0.6]])
        let version = snapshot.files[0].latest
        let md = """
        ## 我问了什么
        > 如何把河边道路的变化改写为一个中性的采访问题？
        ## 得到了什么回答
        ```text
        “河边修路后有什么变化？”
        ```
        ## 我如何核实或取舍
        - 我担心这样问已经预设了变化。
        - 保留了地点，删去了预设结论。

        [提问记录](https://example.invalid/SECRET_LINK)  TEST_HIDE
        ![SECRET_ALT](file:///PRIVATE_FILE)
        """
        let statement = AIStatement(tool: "Cursor", status: "used", purpose: "论文写作", markdown: md, version: version, excerpt: "你平时怎样去河边？")
        let saved = try await engine.request(folder, "ai-note", AIDraft(prior: old, statement: statement, pictures: [picture]))
        let note = saved.activity.notes[0]
        precondition(note.revision == 2 && note.images.count == 1)
        precondition(saved.saved_note == note.id)
        var pinned = ReportSelection()
        pinned.selectSafeFrames(project, saved.activity)
        precondition(pinned.screenshots.isEmpty && project.frames.count == 2)
        pinned.saved(note.id, prior: old, include: true, snapshot: saved)
        let revision = try await engine.request(folder, "ai-note", AIDraft(prior: note.id,
            statement: AIStatement(tool: "Cursor", status: "manual", markdown: "PRIVATE_NEW_REVISION")))
        pinned.saved(revision.saved_note, prior: note.id, include: false, snapshot: revision)
        precondition(pinned.notes.map(\.id) == [note.id])
        let pinnedReport = try await ProcessReport.compose(project, folder: folder, options: pinned)
        precondition(!pinnedReport.text.contains("PRIVATE_NEW_REVISION") && pinnedReport.pictures.count == 1)
        pinned.screenshots.insert(project.frames[0].id)
        do {
            _ = try await ProcessReport.compose(project, folder: folder, options: pinned)
            preconditionFailure("unmasked original included without a separate selection")
        } catch { precondition(!error.localizedDescription.isEmpty) }
        pinned.approvedOriginals.insert(project.frames[0].id)
        let explicit = try await ProcessReport.compose(project, folder: folder, options: pinned)
        precondition(explicit.pictures.count == 2)
        print("Pinned revisions and duplicate original exclusion passed")
        let location = ProcessInfo.processInfo.environment["ESSAY_PDF_OUTPUT"].map { URL(fileURLWithPath: $0) } ?? root
        try FileManager.default.createDirectory(at: location, withIntermediateDirectories: true)
        for (key, text, pictures) in [("words",true,false),("screens",false,true),("both",true,true)] {
            var options = ReportSelection(alias: "河流与城市", author: "林同学", redactions: "TEST_HIDE")
            options.notes = [ReportChoice(id: note.id, text: text, version: text, excerpt: text, images: pictures ? Set(note.images) : [])]
            let pair = try await ProcessReport.pair(project, folder: folder, options: options)
            let data = pair.chinese
            let bothURLs = try pair.save(location.appendingPathComponent("mac-\(key)-pair.pdf"))
            let englishFile = try Data(contentsOf: bothURLs[1])
            let englishText = PDFDocument(data: englishFile)?.string ?? ""
            precondition(englishFile == pair.english && !englishText.contains("Student selection") && englishText.contains("Writing process"))
            precondition(englishText.contains("取舍") == text && englishText.contains("Chat screenshot") == pictures)
            let url = location.appendingPathComponent("mac-\(key).pdf")
            try ExportDestination.save(data, to: url)
            let fromFile = try Data(contentsOf: url)
            let pdf = PDFDocument(data: fromFile)!
            let visible = pdf.string ?? ""
            precondition(fromFile == data && pdf.pageCount >= (pictures ? 3 : 1))
            precondition(visible.contains("取舍") == text && visible.contains("你平时怎样去河边") == text && visible.contains("聊天截图") == pictures)
            for secret in ["DRAFT_PRIVATE","OTHER_PRIVATE","PRIVATE_NEW_REVISION","SECRET_LINK","TEST_HIDE","SECRET_ALT","PRIVATE_FILE","初稿.md","未使用自动续写","暂停次数","未分享"] {
                precondition(!visible.contains(secret) && fromFile.range(of: Data(secret.utf8)) == nil, "unselected material")
            }
        }
        var pair = ReportSelection(alias: "河流与城市")
        pair.versions = Set(snapshot.entries.filter(\.version).map(\.id))
        pair.diffs = true
        let both = try await ProcessReport.preview(project, folder: folder, options: pair)
        try ExportDestination.save(both, to: location.appendingPathComponent("mac-diff.pdf"))
        do {
            _ = try await ProcessReport.preview(project, folder: folder, options: ReportSelection())
            preconditionFailure("empty PDF")
        } catch { precondition(!error.localizedDescription.isEmpty) }
        print("Searchable teacher PDF, pictures, exact preview, redactions and empty-selection guard passed")
    }

    static func reviewReport(root: URL) async throws {
        let engine = HistoryEngine.shared
        let storage = WritingProcessStorage(rootDirectory: root)
        let sid = UUID()
        let start = Date(timeIntervalSince1970: 1_797_746_400)
        var project = WritingProject(title: "PRIVATE_PROJECT")
        try storage.ensureDirectories(for: project.id)
        let folder = storage.projectDirectory(for: project.id)
        func at(_ seconds: Int) -> Date { start.addingTimeInterval(Double(seconds)) }
        func signal(_ seconds: Int, _ kind: String, _ detail: String = "") -> ProjectEvent {
            ProjectEvent(time: at(seconds), kind: kind, detail: detail, session: sid)
        }
        project.events = [signal(0,"session.started"), signal(0,"scope.changed","display,apps,ai,web,masked"),
                          signal(2,"activity.app","Pages"), signal(31,"activity.app","Cursor"),
                          signal(104,"session.paused","PRIVATE_REASON"),signal(140,"session.resumed"),
                          signal(160,"activity.app","Safari"), signal(224,"ai.gap","PRIVATE_URL"),
                          signal(265,"ai.gapEnded"),signal(285,"session.ended")]
        project.deletedTimestamps = [at(71),at(275)]
        func sample(_ title: String, _ body: String) throws -> Data {
            let c = CGContext(data: nil, width: 940, height: 280, bitsPerComponent: 8, bytesPerRow: 0,
                              space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
            c.setFillColor(CGColor(gray: 0.955, alpha: 1))
            c.fill(CGRect(x: 0, y: 0, width: c.width, height: c.height))
            for (s,y,weight) in [(title,190,NSFont.Weight.semibold),(body,117,.regular),("示例材料    Sample",48,.regular)] {
                c.textPosition = CGPoint(x: 44, y: y)
                CTLineDraw(CTLineCreateWithAttributedString(NSAttributedString(string: s,
                    attributes: [.font: NSFont.systemFont(ofSize: y == 48 ? 21 : 31, weight: weight),
                                 .foregroundColor: NSColor.black])), c)
            }
            return NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!
        }
        let screen = try sample("河流与城市", "我们走访了两岸的居民，记录通勤路线和出行时间。")
        let chat = try sample("如何避免带有预设结论的问题？", "把“改善了多少”改成“有什么变化”。")
        func digest(_ data: Data) -> String { SHA256.hash(data:data).map { String(format: "%02x",$0) }.joined() }
        for (i,data) in [screen,chat,chat].enumerated() {
            var frame = WritingFrame(fileName: "record-\(i).png", capturedAt: at(15 + i*30), width:940, height:280,
                                     byteSize:Int64(data.count), isIncluded:false)
            frame.sha256 = digest(data)
            frame.session = sid
            project.frames.append(frame)
            try data.write(to:storage.frameURL(projectID: project.id,fileName:frame.fileName))
        }
        try storage.saveProject(project)
        let workspace = root.deletingLastPathComponent().appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: workspace, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: workspace) }
        let file = workspace.appendingPathComponent("沿河访谈.md")
        try "我们走访了两岸的居民，记录每天的通勤路线。".write(to:file, atomically:true, encoding:.utf8)
        _ = try await engine.run(folder,"bind",workspace.path)
        try "我们走访了两岸的居民，记录通勤路线和出行时间。".write(to:file, atomically:true, encoding:.utf8)
        let state = try await engine.run(folder,"open","")
        _ = try await engine.run(folder,"link","https://example.org/research")
        let rule = AIToolCatalog.shared.revision
        var cursor: Int64 = 0
        for (name, source, a, b) in [("Cursor","desktop",31,91),("ChatGPT","web",160,216)] {
            let json = """
            {"session":"\(sid.uuidString)","observation":{"tool":"\(name)","source":"\(source)","started":"\(at(a).ISO8601Format())","ended":"\(at(b).ISO8601Format())","ms":\((b-a)*1000),"rule":"\(rule)"}}
            """
            let s = try await engine.run(folder,"ai-visit",json)
            if name == "Cursor" { cursor = s.activity.visits[0].id }
        }
        let md = """
        ## 我问了什么
        > 怎样让关于河边道路的采访问题更中立？
        ## 得到了什么回答
        把“改善了多少”改为“有什么变化”。
        ## 我如何核实和取舍
        - 我重新看了采访提纲，保留地点，删去预设的结论。
        - [最终问题](https://example.invalid/PRIVATE_LINK)  你平时怎样去河边？
        """
        let statement = AIStatement(visit:cursor,tool:"Cursor",status:"used",purpose:"论文写作",markdown:md,version:state.files[0].latest)
        let masked = AIPicture(data: chat, origin: digest(chat), masks:[[0.0,0.77,0.42,1]])
        let saved = try await engine.request(folder,"ai-note", AIDraft(statement:statement,pictures:[masked],include:true))
        let snapshot = try await engine.request(folder,"ai-note", AIDraft(prior:saved.saved_note,
            statement:AIStatement(visit:cursor,tool:"Cursor",status:"browsed",markdown:"PRIVATE_REVISION")))
        var plan = ReportSelection.all(project,snapshot:snapshot)
        plan.alias = "河流与城市"
        plan.author = "林同学"
        precondition(plan.screenshots == [project.frames[0].id] && plan.notes.map(\.id) == [saved.saved_note])
        precondition(plan.versions.count == 2 && plan.appendix.count == 2 && plan.sources.count == 1)
        let location = ProcessInfo.processInfo.environment["ESSAY_PDF_OUTPUT"].map { URL(fileURLWithPath:$0) } ?? root
        try FileManager.default.createDirectory(at: location, withIntermediateDirectories:true)
        for example in ["complete", "exceptions"] {
            let exceptions = example == "exceptions"
            if exceptions {
                plan.screenshots.removeAll()
                plan.appendix.removeAll { $0.first != cursor }
                plan.redactions = "沿河访谈"
                let rows = try await engine.request(folder, "report-scope", plan.material(project)).omissions
                precondition(rows.count == 3)
                do {
                    _ = try await ProcessReport.pair(project, folder:folder, options:plan)
                    preconditionFailure("Empty reasons must block both reports")
                } catch { precondition(!error.localizedDescription.isEmpty) }
                for row in rows {
                    plan.reasons[row.key] = row.key.hasPrefix("frame:") ? "截图包含私人联系方式" :
                        row.key.hasPrefix("visit:") ? "与本次采访无关的个人事务" : "文件名包含研究对象姓名"
                }
                for gap in RecordingEvidence.gapRows(project, entries: snapshot.entries) where gap.needs_reason {
                    plan.reasons["gap:" + gap.key] = "测试已核实的覆盖说明"
                }
            }
            let scope = try await engine.request(folder,"report-scope",plan.material(project))
            precondition(scope.omissions.count == (exceptions ? 3 : 0))
            let pair = try await ProcessReport.pair(project,folder:folder,options:plan)
            let output = try pair.save(location.appendingPathComponent("review-\(example).pdf"))
            for (index,url) in output.enumerated() {
                let data = try Data(contentsOf:url)
                precondition(data == (index == 0 ? pair.chinese : pair.english))
                let doc = PDFDocument(data:data)!
                let text = doc.string ?? ""
                precondition(doc.pageCount > 1 && text.contains("Cursor"))
                precondition(text.contains("ChatGPT") != exceptions)
                precondition(text.contains("私人联系方式") == exceptions)
                precondition(text.contains(index == 0 ? "未说明理由" : "Reason not provided") != exceptions)
                precondition(text.contains(index == 0 ? "时间重合" : "Time overlap"))
                precondition(text.contains(index == 0 ? "记录范围与缺口" : "Coverage and gaps"))
                if exceptions { precondition(text.contains(index == 0 ? "录制时间轴" : "Recording timeline")) }
                for secret in ["PRIVATE_", "学生节选", "Student selection", "• "] { precondition(!text.contains(secret)) }
                for n in 0..<doc.pageCount {
                    let page = doc.page(at:n)!
                    precondition(page.annotations.isEmpty)
                    let bounds = page.bounds(for:.mediaBox)
                    let footer = page.selection(for:CGRect(x:245,y:17,width:105,height:27))?.string?.trimmingCharacters(in:.whitespacesAndNewlines)
                    precondition(bounds.width == 595 && bounds.height == 842 && footer == String(n + 1))
                }
            }
        }
        print("Full and exception teacher reports, bilingual privacy, real PDF footers and link-free pages passed")
    }

    static func main() async throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let storage = WritingProcessStorage(rootDirectory: root)
        var project = WritingProject(title: "测试 Essay")
        try storage.ensureDirectories(for: project.id)
        for i in 0..<6 {
            let frame = WritingFrame(fileName: "\(i).jpg", width: 640, height: 360, isIncluded: i != 1, note: "Test \(i)")
            let ctx = CGContext(data: nil, width: 640, height: 360, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
            ctx.setFillColor(red: CGFloat(i)/6, green: 0.4, blue: 0.75, alpha: 1)
            ctx.fill(CGRect(x: 0, y: 0, width: 640, height: 360))
            let jpeg = NSBitmapImageRep(cgImage: ctx.makeImage()!).representation(using: .jpeg, properties: [:])!
            try jpeg.write(to: storage.frameURL(projectID: project.id, fileName: frame.fileName))
            project.frames.append(frame)
        }
        project.intervalSeconds = 83
        project.events.append(ProjectEvent(kind: "session.started", detail: ""))
        project.deletedTimestamps = [.now]
        try storage.saveProject(project)
        let loaded = storage.loadProjects()[0]
        precondition(loaded.intervalSeconds == 83 && loaded.timeline.count == 8)
        precondition(WritingProject.clampedInterval(0) == 5 && WritingProject.clampedInterval(3601) == 3600)
        let dir = storage.projectDirectory(for: loaded.id)
        let engine = HistoryEngine.shared
        let summary = try await engine.run(dir, "declare", "翻译摘要")
        precondition(summary.entries.first?.date != nil)
        var basic = ReportSelection()
        basic.notes = [ReportChoice(id: summary.entries[0].id, text: true)]
        let document = try await ProcessReport.compose(loaded, folder: dir, options: basic)
        precondition(document.text.contains("翻译摘要") && !document.text.contains("Test 1"))
        let pdf = root.appendingPathComponent("report.pdf")
        try ExportDestination.save(try await ProcessReport.preview(loaded, folder: dir, options: basic), to: pdf)
        precondition(PDFDocument(url: pdf)?.string?.contains("翻译摘要") == true)

        let archive = root.appendingPathComponent("project.zip")
        _ = try await engine.run(dir, "archive", archive.path)
        let restored = try await engine.run(root, "import-mac", archive.path)
        let copy = storage.loadProjects().first { $0.id.uuidString == restored.message }!
        precondition(copy.id != loaded.id && copy.frames.map(\.note) == loaded.frames.map(\.note))
        let windowsRoot = root.appendingPathComponent("windows")
        try fm.createDirectory(at: windowsRoot, withIntermediateDirectories: true)
        let win = try await engine.run(windowsRoot, "import-windows", archive.path)
        let winArchive = root.appendingPathComponent("windows.zip")
        _ = try await engine.run(windowsRoot.appendingPathComponent(win.message), "archive", winArchive.path)
        let roundTrip = try await engine.run(root, "import-mac", winArchive.path)
        let back = storage.loadProjects().first { $0.id.uuidString == roundTrip.message }!
        precondition(back.intervalSeconds == 83 && back.frames.map(\.isIncluded) == loaded.frames.map(\.isIncluded))
        let original = NSImage(contentsOf: storage.frameURL(projectID: loaded.id, fileName: "0.jpg"))!.cgImage(forProposedRect: nil, context: nil, hints: nil)!
        let sample = CapturePixels.sample(original)
        precondition(CapturePixels.similar(sample, sample))
        for mode in 1...3 {
            let masked = try CapturePixels.redacted(original, mask: mode)
            let changed = CapturePixels.sample(masked)
            precondition(!CapturePixels.similar(changed, sample))
            precondition(changed[mode == 1 ? 20 : mode == 2 ? 90 : changed.count - 1] == 0)
        }
        print("Archive, cross-platform schema, process report and privacy masks passed")
        let frames = loaded.frames.filter(\.isIncluded)
        // legacy exports
        precondition(frames.count == 5)
        for format in [WritingStoryboardFormat.pdf, .png] {
            let output = try await WritingProcessExporter.exportStoryboard(project: project, frames: frames, storage: storage, options: .init(format: format, layout: .grid2x2), outputURL: root.appendingPathComponent("story.\(format.fileExtension)"))
            precondition(output.pageCount == 2 && output.byteSize > 0)
            if format == .pdf { precondition(PDFDocument(url: output.primaryURL)?.pageCount == 2) }
            print(format, output.byteSize)
        }
        let video = try await WritingProcessExporter.exportHEVCVideo(project: project, frames: frames, storage: storage, options: .init(), outputURL: root.appendingPathComponent("test.mp4"))
        precondition(video.frameCount == 5 && video.byteSize > 0)
        let asset = AVURLAsset(url: root.appendingPathComponent("test.mp4"))
        let duration = try await asset.load(.duration)
        precondition(abs(duration.seconds - 5.0) < 0.05)
        let tracks = try await asset.loadTracks(withMediaType: .video)
        precondition(tracks.count == 1)
        print("Video", video.byteSize)
        try await testExistingExports(root: root, storage: storage, project: project, frames: frames)
        try await testPortableArchive(root: root, storage: storage, image: original)
        await testDisplayChange(root: root)
    }

    static func testExistingExports(root: URL, storage: WritingProcessStorage, project: WritingProject, frames: [WritingFrame]) async throws {
        let fm = FileManager.default
        let bytes = Data("leave intact".utf8)
        let first = root.appendingPathComponent("presentation.png")
        let second = root.appendingPathComponent("presentation-page2.png")
        try bytes.write(to: second)
        let pages = Array(repeating: frames, count: 4).flatMap { $0 }
        do {
            _ = try await WritingProcessExporter.exportStoryboard(project: project, frames: pages, storage: storage,
                options: .init(format: .png, layout: .grid2x2), outputURL: first)
            preconditionFailure("An existing page must stop the entire export")
        } catch CocoaError.fileWriteFileExists {}
        let untouched = try Data(contentsOf: second)
        precondition(untouched == bytes && !fm.fileExists(atPath: first.path))
        let movie = root.appendingPathComponent("test.mp4")
        let before = try Data(contentsOf: movie)
        do {
            _ = try await WritingProcessExporter.exportHEVCVideo(project: project, frames: frames, storage: storage,
                options: .init(), outputURL: movie)
            preconditionFailure("The original video must survive a name collision")
        } catch CocoaError.fileWriteFileExists {}
        let after = try Data(contentsOf: movie)
        precondition(before == after)
        let output = try await WritingProcessExporter.exportStoryboard(project: project, frames: pages, storage: storage,
            options: .init(format: .png, layout: .grid2x2), outputURL: root.appendingPathComponent("new.png"))
        precondition(output.outputURLs.count == 5 && output.outputURLs.allSatisfy { NSImage(contentsOf: $0) != nil })
        let report = root.appendingPathComponent("report.pdf")
        do {
            try ExportDestination.save(bytes, to: report)
            preconditionFailure("Report overwrote an existing file")
        } catch CocoaError.fileWriteFileExists {}
        precondition(PDFDocument(url: report) != nil)
        let remaining = try fm.contentsOfDirectory(atPath: root.path)
        precondition(!remaining.contains { $0.hasPrefix(".essay-export-") })
        print("Video, report and multi-page PNG collision protection passed")
    }

    @MainActor static func testDisplayChange(root: URL) async {
        let controller = WritingProcessController(storage: WritingProcessStorage(rootDirectory: root.appendingPathComponent("display-test")))
        let project = controller.createProject(title: "Display test")
        controller.availableDisplays = [.init(id: 42, name: "Test", width: 1440, height: 900, scaleFactor: 2, isPrimary: true)]
        controller.selectedDisplayID = 42
        controller.scope = 1
        controller.recordingState = .recording(projectID: project.id)
        controller.displaySetChanged([42])
        precondition(controller.recordingState.isRecording)
        controller.displaySetChanged([42, 77])
        precondition(controller.recordingState.isPaused && controller.selectedDisplayID == nil && controller.scope == 0)
        precondition(controller.activeProject?.events.last?.kind == "session.paused")
        controller.stopRecording()
        precondition(controller.activeProject?.frames.isEmpty == true)
        print("Display changes require reconfirmation before resuming")
    }

    static func testPortableArchive(root: URL, storage: WritingProcessStorage, image: CGImage) async throws {
        let engine = HistoryEngine.shared
        let session = UUID()
        var project = WritingProject(title: "城市与河流", intervalSeconds: 83, appUsageTrackingAuthorized: true)
        project.events = [
            ProjectEvent(kind: "session.started", detail: "", session: session),
            ProjectEvent(kind: "session.ended", detail: "", session: session)
        ]
        let dir = storage.projectDirectory(for: project.id)
        try storage.ensureDirectories(for: project.id)
        let name = "river.heic"
        let url = storage.frameURL(projectID: project.id, fileName: name)
        let output = CGImageDestinationCreateWithURL(url as CFURL, UTType.heic.identifier as CFString, 1, nil)!
        CGImageDestinationAddImage(output, image, nil)
        precondition(CGImageDestinationFinalize(output))
        let original = try Data(contentsOf: url)
        let digest = SHA256.hash(data: original).map { String(format: "%02x", $0) }.joined()
        for included in [true, false] {
            var frame = WritingFrame(fileName: name, width: image.width, height: image.height, byteSize: Int64(original.count), isIncluded: included, note: "草稿", displayName: "屏幕")
            frame.session = session
            frame.sha256 = digest
            project.frames.append(frame)
        }
        precondition(project.totalBytes == Int64(original.count))
        try storage.saveProject(project)
        let linked = root.deletingLastPathComponent().appendingPathComponent("essay-sample-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: linked, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: linked) }
        let draft = linked.appendingPathComponent("初稿.md")
        try "关于河流的观察".write(to: draft, atomically: true, encoding: .utf8)
        _ = try await engine.run(dir, "bind", linked.path)
        try "调查覆盖了三个班级，共 86 名学生。".write(to: draft, atomically: true, encoding: .utf8)
        let scanned = try await engine.run(dir, "scan", session.uuidString)
        precondition(scanned.usage.versions == 2 && scanned.entries.first?.session == session.uuidString)
        _ = try await engine.run(dir, "link", "https://example.org/rivers")
        _ = try await engine.run(dir, "declare", "未使用自动续写")
        let portable = root.appendingPathComponent("cross-platform.zip")
        _ = try await engine.run(dir, "archive", portable.path)
        let windows = try await engine.run(root, "import-windows", portable.path)
        let win = root.appendingPathComponent(windows.message)
        let metadata = try JSONSerialization.jsonObject(with: Data(contentsOf: win.appendingPathComponent("project.json"))) as! [String: Any]
        let frames = metadata["frames"] as! [[String: Any]]
        precondition(frames[0]["session"] as? String == session.uuidString)
        precondition(frames[0]["file"] as? String == frames[1]["file"] as? String)
        let preview = win.appendingPathComponent(frames[0]["preview"] as! String)
        precondition(NSImage(contentsOf: preview) != nil)
        let returned = root.appendingPathComponent("returned.zip")
        _ = try await engine.run(win, "archive", returned.path)
        let restored = try await engine.run(root, "import-mac", returned.path)
        let copy = storage.loadProjects().first { $0.id.uuidString == restored.message }!
        let bytes = try Data(contentsOf: storage.frameURL(projectID: copy.id, fileName: copy.frames[0].fileName))
        precondition(bytes == original && copy.frames[1].session == session && !copy.appUsageTrackingAuthorized)
        var privateSelection = ReportSelection(alias: "公开版")
        privateSelection.versions = [scanned.files[0].latest]
        let privateReport = try await ProcessReport.compose(project, folder: dir, options: privateSelection).text
        precondition(!privateReport.contains(project.title) && !privateReport.contains("初稿.md") && !privateReport.contains("草稿"))
        precondition(privateReport.contains("第 2 版") && !privateReport.contains("三个班级") && !privateReport.contains("未使用自动续写"))
        try await teacherPDF(project, folder: dir, snapshot: scanned, root: root)
        try await reviewReport(root:root)
        let avatar = try Product.profileImage(original)
        let thumb = CGImageSourceCreateImageAtIndex(CGImageSourceCreateWithData(avatar as CFData, nil)!, 0, nil)!
        precondition(thumb.width == 256 && thumb.height == 256)
        if let exchange = ProcessInfo.processInfo.environment["ESSAY_EXCHANGE"] {
            let folder = URL(fileURLWithPath: exchange)
            let back = folder.appendingPathComponent("from-windows.zip")
            if FileManager.default.fileExists(atPath: back.path) {
                let imported = try await engine.run(root, "import-mac", back.path)
                let copy = storage.loadProjects().first { $0.id.uuidString == imported.message }!
                let actual = try Data(contentsOf: storage.frameURL(projectID: copy.id, fileName: copy.frames[0].fileName))
                let info = try await engine.run(storage.projectDirectory(for: copy.id), "verify", "")
                let expected = try String(contentsOf: folder.appendingPathComponent("original.sha256"), encoding: .utf8)
                precondition(SHA256.hash(data: actual).map { String(format: "%02x", $0) }.joined() == expected)
                precondition(info.root.isEmpty && info.entries.contains { $0.detail == "Windows 11 round trip" })
                precondition(copy.frames[0].session?.uuidString == info.entries.first(where: { $0.kind == "version.saved" })?.session)
                print("Windows return archive verified on Mac")
            } else {
                try FileManager.default.copyItem(at: portable, to: folder.appendingPathComponent("from-mac.zip"))
                try digest.write(to: folder.appendingPathComponent("original.sha256"), atomically: true, encoding: .utf8)
            }
        }
        print("HEIC originals, Windows JPEG previews, frame sharing, sessions, report privacy and profile passed")
    }
}
