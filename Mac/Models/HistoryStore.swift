import SwiftUI
import UniformTypeIdentifiers

// Page state is local to the active project and survives switching sections.
// No search strings or reading positions are written to shared project files.
struct ReadingPosition {
    var fileQuery = "", sourceQuery = "", eventQuery = ""
    var file: String?
    var source: Int64?
    var history = false, showDetails = false
    var versions = [String: Int64]()
    var paragraphs = [Int64: Int]()
    var eventKind = "", session = ""
    var showIndex = false
    var expanded: String?
    var limit = 250
}

@MainActor @Observable
final class HistoryStore {
    var position = ReadingPosition()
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
    var pageToOpen = 1
    var reportProject: WritingProject?
    var showActivity = false
    var activityVisit: Int64?
    var editor: AIEditorTarget?
    func openActivity(_ visit: Int64? = nil) {
        activityVisit = visit
        showActivity = true
    }
    func editAI(_ id: Int64) {
        if let n = snapshot.activity.note(id) {
            editor = AIEditorTarget(visit: snapshot.activity.visit(n.statement.visit), note: n)
        } else if let v = snapshot.activity.visit(id) {
            editor = AIEditorTarget(visit: v, note: snapshot.activity.note(v.note))
        }
    }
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
        message = L10n.text("Citation copied")
    }
    func pickManaged() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = true
        panel.prompt = L10n.text("Copy to Workspace")
        panel.message = L10n.text("Choose a folder or multiple files. Originals stay in place and existing files are kept.")
        guard panel.runModal() == .OK, !panel.urls.isEmpty else { return }
        let files = expandSelectedFiles(panel.urls)
        guard !files.isEmpty else {
            message = L10n.text("No local files can be copied from this location.")
            return
        }
        let bytes = files.reduce(Int64(0)) { sum, url in
            sum + Int64((try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0)
        }
        let confirm = NSAlert()
        confirm.messageText = files.count == 1 ? L10n.text("Copy “%@”?", files[0].lastPathComponent) : L10n.text("Copy %@ files into the managed workspace?", files.count)
        confirm.informativeText = L10n.text("The copies will take about %@. Originals stay in place and existing files are kept.", fileSize(bytes))
        confirm.addButton(withTitle: L10n.text("Copy"))
        confirm.addButton(withTitle: L10n.text("Cancel"))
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
        panel.prompt = L10n.text("Add sources")
        panel.message = L10n.text("Choose a folder or select documents and images.")
        panel.allowedContentTypes = [.pdf, .plainText, .image, .rtf] + ["docx", "md"].compactMap { UTType(filenameExtension: $0) }
        guard panel.runModal() == .OK, !panel.urls.isEmpty else { return }
        let allowedExtensions: Set<String> = ["pdf", "txt", "md", "markdown", "rtf", "docx", "png", "jpg", "jpeg", "heic", "webp", "tiff", "bmp"]
        let files = expandSelectedFiles(panel.urls).filter { url in
            allowedExtensions.contains(url.pathExtension.lowercased())
        }
        guard !files.isEmpty else {
            message = L10n.text("This location contains no supported sources.")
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
                else { message = L10n.text("This document has no searchable text. Recognize text one page at a time in the reader.") }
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
    var prompt: String?
    var draft = ""
    var pendingFolder: URL?
    var archiveConfirmation = false
    var noteID: Int64?

    func load(_ folder: URL, archived: Bool = false) async {
        self.folder = folder
        snapshot = HistorySnapshot()
        position = ReadingPosition()
        searched = ""; matches = []
        message = ""
        pageToOpen = 1; noteID = nil; editingCitation = nil; removing = nil; linking = nil
        policyEditor = false; showStorage = false; archiveConfirmation = false
        openVersion = nil; selectedReference = nil; focusEvent = nil
        showActivity = false; activityVisit = nil; editor = nil
        reportProject = nil; reader = nil; pendingFolder = nil; prompt = nil; draft = ""
        busy = false; archiving = false
        if FileManager.default.fileExists(atPath: folder.appendingPathComponent("history.sqlite").path) {
            await perform(archived ? "list" : "open", "")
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
        guard !Task.isCancelled else { return }
        guard action != "archive" || !recording else {
            message = L10n.text("Stop recording before exporting a project archive.")
            return
        }
        busy = true
        archiving = action == "archive"
        defer {
            if self.folder == folder { archiving = false; busy = false }
        }
        do {
            var updated = try await HistoryEngine.shared.run(folder, action, argument)
            if action == "reference", let item = updated.entries.first, item.name.lowercased().hasSuffix(".pdf") {
                if let indexed = try? await HistoryEngine.shared.indexPDF(folder, item) { updated = indexed }
            }
            guard self.folder == folder else { return }
            if action == "search" {
                guard !Task.isCancelled else { return }
                searched = argument
                matches = Set(updated.hits)
                return
            }
            snapshot = updated
            if action != "scan" || !updated.message.isEmpty { message = updated.message }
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
        panel.nameFieldStringValue = item.map { L10n.text("Copy-") + ($0.name as NSString).lastPathComponent } ?? L10n.text("Writing record.zip")
        panel.message = L10n.text("Choose a new filename. Existing files will be kept.")
        guard panel.runModal() == .OK, let url = panel.url else { return }
        if let item { send("restore", "\(item.id)\n" + url.path) }
        else { send("archive", url.path) }
    }
}


func fileSize(_ bytes: Int64) -> String {
    ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
}
