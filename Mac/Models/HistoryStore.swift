import SwiftUI
import UniformTypeIdentifiers

@MainActor @Observable
final class HistoryStore {
    var folder: URL?
    var snapshot = HistorySnapshot()
    var searched = ""
    var matches = Set<Int64>()
    var busy = false
    private(set) var archiving = false
    var message = ""
    var reader: ReadingCopy?
    var policyEditor = false
    var showStorage = false
    var openVersion: HistoryItem?
    var selectedReference: HistoryItem?
    var focusEvent: Int64?
    var editingCitation: HistoryItem?
    var linking: HistoryItem?
    var removing: HistoryItem?
    var comparing = [LineChange]()
    var baseID: Int64 = -1
    var pageToOpen = 1
    var reportProject: WritingProject?
    var activeSession = ""
    var recording = false

    func source(_ item: HistoryItem) -> SourceInfo? { snapshot.sources.first { $0.id == item.id } }
    func versions(_ resource: String) -> [HistoryItem] { snapshot.entries.filter { $0.resource == resource && $0.version } }
    func show(_ item: HistoryItem) {
        if item.reference { selectedReference = item }
        else if item.kind.hasPrefix("reference."), let record = snapshot.entries.first(where: { $0.resource == item.resource && $0.reference }) {
            if let annotation = item.annotation { pageToOpen = annotation.page; open(record) }
            else { selectedReference = record }
        } else if item.version || !item.hash.isEmpty { openVersion = item }
    }
    func submit<T: Encodable>(_ action: String, _ value: T, id: Int64? = nil) {
        do {
            let json = try JSONEncoder().encode(value)
            send(action, (id.map { "\($0)\n" } ?? "") + String(decoding: json, as: UTF8.self))
        } catch { message = error.localizedDescription }
    }
    func copyCitation(_ source: SourceInfo) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(source.formatted, forType: .string)
        message = "引用已复制"
    }
    func pickManaged() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = true
        panel.prompt = "复制到工作空间"
        panel.message = "可选择文件夹或多个文件。原件保持不变，已有文件不会被覆盖。"
        guard panel.runModal() == .OK, !panel.urls.isEmpty else { return }
        let files = expandSelectedFiles(panel.urls)
        guard !files.isEmpty else {
            message = "所选位置没有可复制的本地文件。"
            return
        }
        let bytes = files.reduce(Int64(0)) { sum, url in
            sum + Int64((try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0)
        }
        let confirm = NSAlert()
        confirm.messageText = files.count == 1 ? "复制「\(files[0].lastPathComponent)」？" : "复制 \(files.count) 个文件到托管工作空间？"
        confirm.informativeText = "托管副本约 \(fileSize(bytes))。原文件保持不变，已有文件不会被覆盖。"
        confirm.addButton(withTitle: "复制")
        confirm.addButton(withTitle: "取消")
        if confirm.runModal() == .alertFirstButtonReturn {
            Task {
                for url in files {
                    await perform("add-managed", url.path)
                }
            }
        }
    }

    func chooseResearch() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = true
        panel.prompt = "添加资料"
        panel.message = "可选择资料文件夹或多个文档、图片。"
        panel.allowedContentTypes = [.pdf, .plainText, .image, .rtf] + ["docx", "md"].compactMap { UTType(filenameExtension: $0) }
        guard panel.runModal() == .OK, !panel.urls.isEmpty else { return }
        let allowedExtensions: Set<String> = ["pdf", "txt", "md", "markdown", "rtf", "docx", "png", "jpg", "jpeg", "heic", "webp", "tiff", "bmp"]
        let files = expandSelectedFiles(panel.urls).filter { url in
            allowedExtensions.contains(url.pathExtension.lowercased())
        }
        guard !files.isEmpty else {
            message = "所选位置没有可添加的资料文件。"
            return
        }
        Task {
            for url in files {
                await perform("reference", url.path)
            }
        }
    }

    private func expandSelectedFiles(_ urls: [URL]) -> [URL] {
        let manager = FileManager.default
        var results = [URL]()
        for url in urls {
            guard let values = try? url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey]),
                  values.isSymbolicLink != true else { continue }
            if values.isDirectory == true {
                guard let enumerator = manager.enumerator(
                    at: url,
                    includingPropertiesForKeys: [.isRegularFileKey, .isSymbolicLinkKey, .isHiddenKey],
                    options: [.skipsHiddenFiles, .skipsPackageDescendants]
                ) else { continue }
                for case let child as URL in enumerator {
                    guard results.count < 200 else { break }
                    if let info = try? child.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey]),
                       info.isSymbolicLink != true, info.isRegularFile == true {
                        results.append(child)
                    }
                }
            } else {
                results.append(url)
            }
        }
        return results
    }
    func index(_ item: HistoryItem) {
        guard let folder, !busy else { return }
        busy = true
        Task {
            defer { if self.folder == folder { busy = false } }
            do {
                let indexed = try await HistoryEngine.shared.indexPDF(folder, item)
                guard self.folder == folder else { return }
                if let indexed { snapshot = indexed; message = indexed.message }
                else { message = "此文档没有可索引的文字层，请在阅读时按页识别。" }
            } catch { message = error.localizedDescription }
        }
    }

    func open(_ item: HistoryItem) {
        guard let folder else { return }
        let ext = (item.name as NSString).pathExtension.lowercased()
        guard ["jpg","jpeg","heic","png","webp","pdf","tiff"].contains(ext) else {
            openVersion = item
            return
        }
        Task {
            do {
                let data = try await HistoryEngine.shared.contents(folder, item.id)
                if self.folder == folder { reader = ReadingCopy(item: item, data: data, page: pageToOpen); pageToOpen = 1 }
            } catch { message = error.localizedDescription }
        }
    }
    var detail: HistoryItem?
    var preview = ""
    var prompt: String?
    var draft = ""
    var pendingFolder: URL?
    var archiveConfirmation = false
    var noteID: Int64?

    func load(_ folder: URL) async {
        self.folder = folder
        snapshot = HistorySnapshot()
        searched = ""; matches = []
        message = ""
        detail = nil; openVersion = nil; selectedReference = nil; focusEvent = nil
        reportProject = nil; reader = nil; pendingFolder = nil; prompt = nil; draft = ""
        busy = false
        if FileManager.default.fileExists(atPath: folder.appendingPathComponent("history.sqlite").path) {
            await perform("list", "")
        }
    }

    func send(_ action: String, _ argument: String = "") {
        Task { await perform(action, argument) }
    }

    func perform(_ action: String, _ argument: String) async {
        guard let folder else { return }
        if action == "scan" && busy { return }
        while busy {
            do { try await Task.sleep(for: .milliseconds(50)) } catch { return }
            if self.folder != folder { return }
        }
        guard action != "archive" || !recording else {
            message = "请先停止录制，再导出项目归档。"
            return
        }
        busy = true
        archiving = action == "archive"
        defer {
            archiving = false
            if self.folder == folder { busy = false }
        }
        do {
            var updated = try await HistoryEngine.shared.run(folder, action, argument)
            if action == "reference", let item = updated.entries.first, item.name.lowercased().hasSuffix(".pdf") {
                if let indexed = try? await HistoryEngine.shared.indexPDF(folder, item) { updated = indexed }
            }
            guard self.folder == folder else { return }
            if action == "search" { searched = argument; matches = Set(updated.hits) }
            snapshot = updated
            if action != "scan" || !updated.message.isEmpty { message = updated.message }
            if action == "diff" {
                preview = updated.preview
                comparing = updated.changes
                detail = updated.entries.first { String($0.id) == argument }
            }
            if action == "managed" { NSWorkspace.shared.open(URL(fileURLWithPath: updated.root)) }
        } catch {
            if self.folder == folder { message = error.localizedDescription }
        }
    }

    func choose(_ directory: Bool) {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = directory
        panel.canChooseFiles = !directory
        if !directory { panel.allowedContentTypes = [.pdf, .plainText, .image, .rtf] + ["docx","md"].compactMap { UTType(filenameExtension: $0) } }
        guard panel.runModal() == .OK, let url = panel.url else { return }
        if directory { pendingFolder = url; policyEditor = true } else { send("reference", url.path) }
    }

    func save(_ item: HistoryItem?) {
        let panel = NSSavePanel()
        panel.nameFieldStringValue = item.map { "副本-" + ($0.name as NSString).lastPathComponent } ?? "创作记录.zip"
        panel.message = "请选择新的文件名。已有文件不会被覆盖。"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        if let item { send("restore", "\(item.id)\n" + url.path) }
        else { send("archive", url.path) }
    }
}


func fileSize(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
}
