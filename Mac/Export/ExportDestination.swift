import Foundation

/// Prepare every page beside its destination. Never overwrite an unrelated file
/// such as an existing "-page2.png" that wasn't shown in the save panel.
nonisolated struct ExportDestination {
    let outputs: [URL]
    let staged: [URL]
    private let directory: URL

    init(_ first: URL, pages: Int = 1) throws {
        let parent = first.deletingLastPathComponent()
        let stem = first.deletingPathExtension().lastPathComponent
        let targets = (0..<pages).map { index in
            index == 0 ? first : parent.appendingPathComponent("\(stem)-page\(index + 1).png")
        }
        try self.init(outputs: targets)
    }

    init(outputs targets: [URL]) throws {
        guard let parent = targets.first?.deletingLastPathComponent(),
              targets.allSatisfy({ $0.deletingLastPathComponent() == parent }) else { throw CocoaError(.fileWriteUnknown) }
        try Self.check(targets)
        let scratch = parent.appendingPathComponent(".essay-export-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: scratch, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        directory = scratch
        outputs = targets
        staged = targets.map { scratch.appendingPathComponent($0.lastPathComponent) }
    }

    private static func check(_ targets: [URL]) throws {
        for file in targets where FileManager.default.fileExists(atPath: file.path) {
            throw CocoaError(.fileWriteFileExists, userInfo: [NSFilePathErrorKey: file.path])
        }
    }

    func publish() throws {
        try Task.checkCancellation()
        try Self.check(outputs)
        for file in staged {
            let info = try file.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey])
            guard info.isRegularFile == true, (info.fileSize ?? 0) > 0 else { throw CocoaError(.fileWriteUnknown) }
        }
        var published = [(URL,URL)]()
        do {
            for (source, destination) in zip(staged, outputs) {
                try FileManager.default.moveItem(at: source, to: destination)
                published.append((source, destination))
            }
        } catch {
            for (source,destination) in published.reversed() { try? FileManager.default.moveItem(at: destination, to: source) }
            throw error
        }
    }

    func discardStaging() {
        try? FileManager.default.removeItem(at: directory)
    }

    static func save(_ data: Data, to url: URL) throws {
        let target = try ExportDestination(url)
        defer { target.discardStaging() }
        try data.write(to: target.staged[0], options: .withoutOverwriting)
        try target.publish()
    }
}
