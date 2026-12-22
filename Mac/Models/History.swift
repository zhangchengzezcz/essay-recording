import Foundation
import ImageIO
import UniformTypeIdentifiers

nonisolated struct HistoryItem: Decodable, Identifiable, Sendable {
    let id: Int64
    let time: String
    let kind: String
    let name: String
    let hash: String
    let detail: String
    let parent, resource, session: String
    let related: Int64
    let pinned: Bool
    let ordinal: Int?
    var versionLabel: String { ordinal.map { L10n.text("Version %@", $0) } ?? L10n.text("File Version") }
    var versionTimestamp: String { versionLabel + " · " + (date?.formatted(date: .numeric, time: .standard) ?? time) }
    var version: Bool { !hash.isEmpty && (kind == "file.added" || kind == "version.saved") }
    var reference: Bool { kind == "reference.added" || kind == "reference.link" }
    var displayName: String { kind == "reference.link" ? name : (name as NSString).lastPathComponent }
    var description: String {
        switch kind {
        case "reference.citation":
            guard let metadata = try? JSONDecoder().decode(CitationInfo.self, from: Data(detail.utf8)) else { return "" }
            return [metadata.author, metadata.title, metadata.publisher].filter { !$0.isEmpty }.joined(separator: " · ")
        case "reference.annotation":
            guard let annotation = annotation else { return "" }
            return L10n.text("Page %@ · ", annotation.page) + annotation.text
        case "file.renamed", "file.moved": return L10n.text("Previous location · ") + detail
        case "file.added", "file.modified", "version.saved", "file.deleted",
             "workspace.bound", "workspace.policy", "storage.cleaned", "coverage.gap", "coverage.resumed",
             "ai.gap", "ai.resumed": return L10n.history(detail)
        default: return detail
        }
    }
    var annotation: PageText? {
        guard kind == "reference.annotation" else { return nil }
        return try? JSONDecoder().decode(PageText.self, from: Data(detail.utf8))
    }

    var date: Date? {
        (try? Date(time, strategy: .iso8601)) ?? (try? Date(time, strategy: Date.ISO8601FormatStyle(includingFractionalSeconds: true)))
    }
    var title: String {
        if let label = RecordingEvidence.label(kind) { return label }
        return switch kind {
        case "file.added": L10n.text("File added")
        case "version.saved": L10n.text("Save versions")
        case "file.deleted": L10n.text("File removed")
        case "file.renamed": L10n.text("Rename")
        case "file.moved": L10n.text("File moved")
        case "version.restoredCopy": L10n.text("Copy restored")
        case "reference.added": L10n.text("Add sources")
        case "reference.note": L10n.text("Source note")
        case "reference.link": L10n.text("Web source")
        case "workspace.bound": L10n.text("Link workspace")
        case "workspace.unbound": L10n.text("Unlink")
        case "ai.declared", "ai.note": L10n.text("AI notes")
        case "ai.visit": L10n.text("AI tool in foreground")
        case "ai.gap": L10n.text("Website detection interrupted")
        case "ai.resumed": L10n.text("Website detection resumed")
        case "file.modified": L10n.text("File changed")
        case "workspace.policy": L10n.text("Tracking settings changed")
        case "version.expired": L10n.text("Snapshot removed")
        case "storage.cleaned": L10n.text("Clear history")
        case "coverage.gap": L10n.text("Incomplete record")
        case "coverage.resumed": L10n.text("Checking resumed")
        case "reference.citation": L10n.text("Edit citation")
        case "reference.annotation": L10n.text("Page annotation")
        case "reference.associated": L10n.text("Link file version")
        case "reference.detached": L10n.text("Unlink version")
        case "reference.removed": L10n.text("Source removed")
        default: kind
        }
    }
}

nonisolated struct WorkspacePolicy: Codable, Sendable {
    var mode = "versions"
    var exclude = ""
    var quota: Int64 = 0
    var automatic = true
}

nonisolated struct WorkspaceConnection: Encodable, Sendable {
    var path: String
    var policy: WorkspacePolicy
}

nonisolated struct WorkspaceFile: Identifiable, Decodable, Sendable {
    let name, hash, resource, policy, time: String
    let latest, bytes: Int64
    let pending: Bool
    let versions: Int
    var id: String { resource }
    var title: String { (name as NSString).lastPathComponent }
    var date: Date? { try? Date(time, strategy: Date.ISO8601FormatStyle(includingFractionalSeconds: true)) }
}

nonisolated struct StorageUsage: Decodable, Sendable {
    var objects: Int64 = 0, logical: Int64 = 0, files: Int64 = 0, versions: Int64 = 0, sources: Int64 = 0
    var indexed: Int64 = 0, stored: Int64 = 0, cache: Int64 = 0, database: Int64 = 0, screenshots: Int64 = 0
    var managed: Int64 = 0, exports: Int64 = 0, deltas: Int64 = 0, reclaimable: Int64 = 0, expiring: Int64 = 0, pending: Int64 = 0
    var recent = "", last_check = ""
}

nonisolated struct CitationInfo: Codable, Sendable {
    var title = "", author = "", date = "", location = "", publisher = "", url = ""
}

nonisolated struct SourceInfo: Identifiable, Decodable, Sendable {
    let id: Int64
    let resource: String
    let citation: CitationInfo
    let formatted: String
    let notes, pages: Int
    let related: [Int64]
}

nonisolated struct PageText: Codable, Sendable {
    var id: Int64 = 0
    var page: Int
    var source = "text"
    var text: String
    var selected = ""
}

nonisolated struct ParagraphChange: Decodable, Sendable {
    struct Run: Decodable, Sendable {
        enum Kind: String, Decodable, Sendable { case same, add, remove, replace }
        let kind: Kind
        let text: String
        let before, compact: String?
    }
    let original, current, added, removed, replacements: Int
    let runs: [Run]

    enum Mode: String, CaseIterable {
        case edits, before, after
        var title: String {
            switch self {
            case .edits: L10n.text("Changes")
            case .before: L10n.text("Before")
            case .after: L10n.text("After")
            }
        }
    }

    func number(in mode: Mode) -> Int {
        switch mode {
        case .edits: current == 0 ? original : current
        case .before: original
        case .after: current
        }
    }

    func fragments(mode: Mode, expanded: Bool) -> [(Run.Kind, String)] {
        runs.compactMap { run in
            if mode == .before && run.kind == .add || mode == .after && run.kind == .remove { return nil }
            let text = expanded ? run.text : run.compact ?? run.text
            if mode == .before { return (.same, run.before ?? text) }
            return (mode == .edits ? run.kind : .same, text)
        }
    }
}

nonisolated struct ChangeSummary: Sendable {
    var added = 0, removed = 0, replacements = 0
    var shortened = false
    init(_ rows: [ParagraphChange] = []) {
        for row in rows {
            added += row.added
            removed += row.removed
            replacements += row.replacements
            shortened = shortened || row.runs.contains { $0.compact != nil }
        }
    }
}

// Bind results to both the project and the version pair. A newly selected
// version must never briefly display another file's text or change counts.
nonisolated struct VersionQuery: Equatable, Sendable {
    let folder: URL?
    let key: String

    func load() async -> VersionPreview? {
        guard let folder, !Task.isCancelled else { return nil }
        do {
            let reply = try await HistoryEngine.shared.run(folder, "diff", key)
            guard !Task.isCancelled else { return nil }
            return VersionPreview(query: self, rows: reply.changes, summary: reply.changes.isEmpty ? L10n.history(reply.preview) : (reply.preview.hasSuffix("预览已截断") ? L10n.text("Partial preview") : ""), totals: ChangeSummary(reply.changes))
        } catch {
            guard !Task.isCancelled else { return nil }
            return VersionPreview(query: self, rows: [], summary: error.localizedDescription, totals: ChangeSummary())
        }
    }
}

nonisolated struct VersionPreview: Sendable {
    let query: VersionQuery
    let rows: [ParagraphChange]
    let summary: String
    let totals: ChangeSummary
}

nonisolated struct HistorySnapshot: Decodable, Sendable {
    var activity = AIActivity()
    var omissions = [ReportOmission]()
    var report = ReportDocument()
    var english = ReportDocument()
    var prepared = [Int64]()
    var saved_note: Int64 = 0
    var root = ""
    var workspace_issue = ""
    var policy = WorkspacePolicy()
    var files = [WorkspaceFile]()
    var sources = [SourceInfo]()
    var changes = [ParagraphChange]()
    var pages = [PageText]()
    var usage = StorageUsage()
    var managed = false
    var more = false
    var token = ""
    var entries = [HistoryItem]()
    var hits = [Int64]()
    var bytes: Int64 = 0
    var preview = ""
    var message = ""
}

actor HistoryEngine {
    static let shared = HistoryEngine()
    func run(_ directory: URL, _ action: String, _ argument: String) throws -> HistorySnapshot {
        if action == "archive" {
            let metadata = try Data(contentsOf: directory.appendingPathComponent("project.json"))
            if let project = try? WritingProcessStorage.makeDecoder().decode(WritingProject.self, from: metadata) {
                let names = Set(project.frames.map(\.fileName).filter { $0.lowercased().hasSuffix(".heic") })
                if !names.isEmpty {
                    let manager = FileManager.default
                    let temporary = manager.temporaryDirectory.appendingPathComponent("essay-export-" + UUID().uuidString)
                    try manager.createDirectory(at: temporary, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
                    defer { try? manager.removeItem(at: temporary) }
                    for name in names {
                        try Task.checkCancellation()
                        try autoreleasepool {
                            guard (name as NSString).lastPathComponent == name, !name.hasPrefix(".") else { throw CocoaError(.fileReadInvalidFileName) }
                            let input = directory.appendingPathComponent("frames").appendingPathComponent(name)
                            let destination = temporary.appendingPathComponent(name + ".jpg")
                            let info = try input.resourceValues(forKeys: [.isSymbolicLinkKey, .isRegularFileKey])
                            guard info.isSymbolicLink != true, info.isRegularFile == true,
                                  let src = CGImageSourceCreateWithURL(input as CFURL, nil),
                                  let image = CGImageSourceCreateThumbnailAtIndex(src, 0, [
                                    kCGImageSourceCreateThumbnailFromImageAlways: true,
                                    kCGImageSourceCreateThumbnailWithTransform: true,
                                    kCGImageSourceThumbnailMaxPixelSize: 1920
                                  ] as CFDictionary),
                                  let out = CGImageDestinationCreateWithURL(destination as CFURL, UTType.jpeg.identifier as CFString, 1, nil)
                            else { throw CocoaError(.fileReadCorruptFile) }
                            CGImageDestinationAddImage(out, image, [kCGImageDestinationLossyCompressionQuality: 0.86] as CFDictionary)
                            guard CGImageDestinationFinalize(out) else { throw CocoaError(.fileWriteUnknown) }
                        }
                    }
                    return try run(directory, "archive-previews", temporary.path + "\n" + argument)
                }
            }
        }
        guard let buffer = essay_history_run(directory.path, action, argument) else { throw CocoaError(.fileReadUnknown) }
        defer { essay_history_free(buffer) }
        let data = Data(String(cString: buffer).utf8)
        if let reply = try? JSONDecoder().decode([String:String].self, from: data), let error = reply["error"] {
            throw NSError(domain: "History", code: 1, userInfo: [NSLocalizedDescriptionKey: L10n.history(error)])
        }
        var reply = try JSONDecoder().decode(HistorySnapshot.self, from: data)
        if action != "import" { reply.message = L10n.history(reply.message) }
        return reply
    }
}
