import AVFoundation
import AppKit
import PDFKit
import UniformTypeIdentifiers
import CryptoKit
@main
struct RecordingExportTests {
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
        let report = ProcessReport.summary(loaded, summary)
        precondition(report.contains("翻译摘要") && !report.contains("Test 1"))
        let pdf = root.appendingPathComponent("report.pdf")
        try ProcessReport.pdf(report, to: pdf)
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
        let privateReport = ProcessReport.summary(project, scanned, options: ReportSelection(alias: "公开版", includeAI: false))
        precondition(!privateReport.contains(project.title) && !privateReport.contains("初稿.md") && !privateReport.contains("草稿"))
        let sanitized = ReportSelection(redactions: "学生\n河流").sanitized("河流与学生")
        precondition(sanitized == "•••与•••")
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
