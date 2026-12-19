import Foundation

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
            TimelineEntry(id: $0.id.uuidString, time: $0.time, kind: $0.kind, detail: $0.detail, frame: nil, session: $0.session?.uuidString ?? "")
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
