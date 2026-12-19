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
            return "第 \(annotation.page) 页 · " + annotation.text
        case "file.renamed", "file.moved": return "原位置 · " + detail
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
        switch kind {
        case "file.added": "新增文件"
        case "version.saved": "保存版本"
        case "file.deleted": "移除文件"
        case "file.renamed": "重命名"
        case "file.moved": "移动文件"
        case "version.restoredCopy": "已恢复副本"
        case "reference.added": "添加资料"
        case "reference.note": "资料笔记"
        case "reference.link": "网页资料"
        case "workspace.bound": "关联工作空间"
        case "workspace.unbound": "解除关联"
        case "ai.declared": "AI 使用声明"
        case "file.modified": "文件变动"
        case "workspace.policy": "更新记录范围"
        case "version.expired": "快照已清理"
        case "storage.cleaned": "清理历史"
        case "coverage.gap": "记录不完整"
        case "coverage.resumed": "恢复检查"
        case "reference.citation": "编辑引用"
        case "reference.annotation": "页面批注"
        case "reference.associated": "关联文件版本"
        case "reference.detached": "解除版本关联"
        case "reference.removed": "资料已移除"
        default: kind
        }
    }
}

nonisolated struct WorkspacePolicy: Codable, Sendable {
    var mode = "versions"
    var exclude = ""
    var quota: Int64 = 0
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

nonisolated struct LineChange: Decodable, Sendable {
    let kind, prefix, text, suffix: String
    let line: Int
}

nonisolated struct HistorySnapshot: Decodable, Sendable {
    var root = ""
    var policy = WorkspacePolicy()
    var files = [WorkspaceFile]()
    var sources = [SourceInfo]()
    var changes = [LineChange]()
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
            throw NSError(domain: "History", code: 1, userInfo: [NSLocalizedDescriptionKey: error])
        }
        return try JSONDecoder().decode(HistorySnapshot.self, from: data)
    }
}

final class FolderMonitor {
    private let handle: UnsafeMutableRawPointer?
    private var checked = Date.distantPast
    init(folder: String) { handle = essay_watch_start(folder) }
    deinit { essay_watch_stop(handle) }
    func needsScan() -> Bool {
        if let handle { return essay_watch_due(handle) }
        guard Date.now.timeIntervalSince(checked) > 5 else { return false }
        checked = .now
        return true
    }
}
