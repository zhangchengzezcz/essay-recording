import Foundation

nonisolated enum RecordingEvidence {
    static func label(_ kind: String, flags: String = "") -> String? {
        guard let p = essay_event_label(kind, flags, !WritingProcessController.isChinese) else { return nil }
        defer { essay_history_free(p) }
        return String(cString: p)
    }
    static func isGap(_ kind: String) -> Bool { essay_event_gap(kind) }
    struct GapRow: Decodable, Identifiable, Sendable {
        let key, label, detail: String
        let needs_reason: Bool
        var id: String { key }
    }
    private static func pairJSON(_ project: WritingProject, entries: [HistoryItem]) -> Data? {
        let events = project.events.map { [$0.time.ISO8601Format(), $0.kind] } + entries.map { [$0.time, $0.kind] }
        return try? JSONEncoder().encode(events)
    }
    static func overview(_ project: WritingProject, entries: [HistoryItem]) -> String? {
        guard let data = pairJSON(project, entries: entries),
              let result = essay_coverage_overview(String(decoding: data, as: UTF8.self), !WritingProcessController.isChinese) else { return nil }
        defer { essay_history_free(result) }
        return String(cString: result)
    }
    static func gapRows(_ project: WritingProject, entries: [HistoryItem]) -> [GapRow] {
        guard let data = pairJSON(project, entries: entries),
              let result = essay_gap_rows(String(decoding: data, as: UTF8.self), !WritingProcessController.isChinese),
              let bytes = String(cString: result).data(using: .utf8) else { return [] }
        essay_history_free(result)
        return (try? JSONDecoder().decode([GapRow].self, from: bytes)) ?? []
    }
    @discardableResult
    static func savedGapReasons(_ folder: URL, updating updates: [String: String]? = nil) -> [String: String] {
        func decode(_ ptr: UnsafeMutablePointer<CChar>?) -> [String: String] {
            guard let ptr else { return [:] }
            defer { essay_history_free(ptr) }
            return (try? JSONDecoder().decode([String: String].self, from: Data(String(cString: ptr).utf8))) ?? [:]
        }
        guard let updates, let data = try? JSONEncoder().encode(updates) else {
            return decode(essay_gap_reasons(folder.path, nil))
        }
        return String(decoding: data, as: UTF8.self).withCString { decode(essay_gap_reasons(folder.path, $0)) }
    }
}

nonisolated struct ProjectEvent: Codable, Equatable, Identifiable, Sendable {
    var id = UUID()
    var time = Date.now
    var kind: String
    var detail: String
    var session: UUID?
}

nonisolated struct TimelineEntry: Identifiable {
    let id: String
    let time: Date
    let kind: String
    let detail: String
    let frame: WritingFrame?
    var session = ""
    var entry: HistoryItem?
}

extension WritingProject {
    nonisolated var timeline: [TimelineEntry] {
        var items = events.map {
            TimelineEntry(id: $0.id.uuidString, time: $0.time, kind: $0.kind, detail: $0.kind == "scope.changed" ? (RecordingEvidence.label("scope.flags", flags: $0.detail) ?? "") : $0.detail, frame: nil, session: $0.session?.uuidString ?? "")
        }
        items += frames.map {
            TimelineEntry(id: $0.id.uuidString, time: $0.capturedAt, kind: "capture.saved", detail: $0.note, frame: $0, session: $0.session?.uuidString ?? "")
        }
        items += deletedTimestamps.enumerated().map {
            TimelineEntry(id: "removed-\($0.offset)", time: $0.element, kind: "capture.removedOriginalTime", detail: "", frame: nil)
        }
        return items.sorted { $0.time > $1.time }
    }
}
