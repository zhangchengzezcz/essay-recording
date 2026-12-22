import Foundation

nonisolated struct AIObservation: Codable, Sendable {
    var tool, source, started, ended: String
    var ms: Int
    var rule: String
    var channel: String { source == "web" ? L10n.text("Web") : L10n.text("Desktop") }

    private func date(_ s: String) -> Date? {
        (try? Date(s, strategy: .iso8601)) ?? (try? Date(s, strategy: .iso8601.time(includingFractionalSeconds: true)))
    }
    var startLabel: String { date(started)?.formatted(date: .numeric, time: .standard) ?? started }

    var interval: String {
        guard let a = date(started), let b = date(ended) else { return started + " – " + ended }
        let sameDay = Calendar.current.isDate(a, inSameDayAs: b)
        return a.formatted(date: .numeric, time: .standard) + " – " + b.formatted(date: sameDay ? .omitted : .numeric, time: .standard)
    }
}

nonisolated struct AIVisit: Identifiable, Decodable, Sendable {
    let id: Int64
    let session: String
    let observation: AIObservation
    let status, purpose: String
    let note: Int64
    var isPotential: Bool { !["used", "browsed", "mistake"].contains(status) }
    let explained: Bool
    var needsReason: Bool { status != "mistake" && !explained }
    var description: String {
        [observation.channel, Self.duration(observation.ms), Self.state(status), AIStatement.purposeName(purpose)].filter { !$0.isEmpty }.joined(separator: " · ")
    }
    static func state(_ status: String) -> String {
        switch status {
        case "used": L10n.text("Used AI")
        case "browsed": L10n.text("Browsed only")
        case "mistake": L10n.text("Incorrect match")
        case "manual": L10n.text("Manual note")
        case "none": L10n.text("I didn’t use AI")
        default: L10n.text("Unconfirmed")
        }
    }
    static func duration(_ ms: Int) -> String {
        let seconds = ms / 1000
        if ms == 0 { return L10n.text("0 sec") }
        if seconds < 1 { return L10n.text("Under 1 sec") }
        let h = seconds / 3600, m = (seconds / 60) % 60, s = seconds % 60
        return [h > 0 ? L10n.text("%@ hr", h) : "", m > 0 ? L10n.text("%@ min", m) : "", s > 0 ? L10n.text("%@ sec", s) : ""]
            .filter { !$0.isEmpty }.joined(separator: " ")
    }
}

nonisolated struct AIStatement: Codable, Sendable, Equatable {
    var visit: Int64 = 0
    var tool = "", status = "manual", purpose = "", markdown = ""
    var version: Int64 = 0, source: Int64 = 0
    var excerpt = ""

    var document: String {
        var sections = [String]()
        if !tool.isEmpty { sections.append("# " + tool) }
        if status != "manual" { sections.append(AIVisit.state(status)) }
        if !purpose.isEmpty { sections.append(L10n.text("Purpose · ") + Self.purposeName(purpose)) }
        if !markdown.isEmpty { sections.append(markdown) }
        if !excerpt.isEmpty { sections.append(L10n.text("## Selected excerpt\n\n") + excerpt) }
        return sections.joined(separator: "\n\n")
    }
    var hasText: Bool {
        !markdown.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !purpose.isEmpty || ["none", "browsed", "used"].contains(status)
    }
    static let template = L10n.text("## What I asked\n\n\n## The answer I received\n\n\n## How I checked it and what I kept\n\n\n## What I changed in my work\n\n")
    // Purpose identifiers are shared with existing Windows archives.
    static func purposeName(_ raw: String) -> String {
        switch raw {
        case "论文写作": L10n.text("Essay writing")
        case "文档编辑": L10n.text("Document editing")
        case "表格制作": L10n.text("Spreadsheet work")
        case "资料检索": L10n.text("Research and search")
        case "核实信息": L10n.text("Fact-checking")
        case "语言润色": L10n.text("Language editing")
        case "编程": L10n.text("Programming")
        case "其他": L10n.text("Other")
        default: raw
        }
    }
    static let purposes = ["论文写作", "文档编辑", "表格制作", "资料检索", "核实信息", "语言润色", "编程", "其他"]
}

nonisolated struct AINote: Identifiable, Decodable, Sendable {
    let id, prior: Int64
    let time: String
    let revision: Int
    let current: Bool
    let statement: AIStatement
    let images: [Int64]
    var name: String { statement.tool.isEmpty ? L10n.text("Student note") : statement.tool }
    var summary: String {
        [AIVisit.state(statement.status), AIStatement.purposeName(statement.purpose), statement.markdown, images.isEmpty ? "" : L10n.text("Chat screenshots · %@", images.count)]
            .filter { !$0.isEmpty }.joined(separator: " · ")
    }
    var stamp: String {
        let date = (try? Date(time, strategy: Date.ISO8601FormatStyle(includingFractionalSeconds: true))) ?? (try? Date(time, strategy: .iso8601))
        return (date?.formatted(date: .numeric, time: .standard) ?? time) + L10n.text(" · Revision %@", revision)
    }
}

nonisolated struct AITotal: Identifiable, Decodable, Sendable {
    let tool: String
    let ms, desktop, web, count: Int
    var id: String { tool }
}

nonisolated struct AIReviewRow: Identifiable, Decodable, Sendable {
    let id, visit, note: Int64
    let tool: String
    let current: Bool
    let total_ms: Int
    var name: String { tool.isEmpty ? L10n.text("Student note") : tool }
}

nonisolated struct AIActivity: Decodable, Sendable {
    var review = [AIReviewRow]()
    var protected = Set<String>()
    var legacy_pictures = false
    func protects(_ frame: WritingFrame) -> Bool {
        if legacy_pictures { return true }
        guard !protected.isEmpty else { return false }
        guard let digest = frame.sha256?.lowercased(), digest.count == 64 else { return true }
        return protected.contains(digest)
    }
    var visits = [AIVisit]()
    var notes = [AINote]()
    var totals = [AITotal]()
    var appendix: [[Int64]] { visits.filter { $0.status != "mistake" }.map { [$0.id, $0.note] } }
    func visit(_ id: Int64) -> AIVisit? { visits.first { $0.id == id } }
    func note(_ id: Int64) -> AINote? { notes.first { $0.id == id } }
    func eligible(_ n: AINote) -> Bool {
        n.statement.status != "mistake" && (n.statement.visit == 0 || visits.contains { $0.id == n.statement.visit && $0.status != "mistake" })
    }
}

nonisolated struct AIPicture: Codable, Sendable, Equatable {
    var id: Int64 = 0
    var data = Data()
    var origin = ""
    var crop: [Double]?
    var masks = [[Double]]()
}

nonisolated struct AIDraft: Encodable, Sendable, Equatable {
    var prior: Int64 = 0
    var statement = AIStatement()
    var pictures = [AIPicture]()
    var include = false
}

nonisolated struct AIEditorTarget: Identifiable, Sendable {
    let id = UUID()
    var visit: AIVisit?
    var note: AINote?
    var draft: AIDraft {
        if let note {
            return AIDraft(prior: note.id, statement: note.statement, pictures: note.images.map { AIPicture(id: $0) })
        }
        if let visit {
            return AIDraft(statement: AIStatement(visit: visit.id, tool: visit.observation.tool, status: visit.status))
        }
        return AIDraft()
    }
}

extension HistoryEngine {
    func request<T: Encodable & Sendable>(_ directory: URL, _ action: String, _ input: T) throws -> HistorySnapshot {
        let data = try JSONEncoder().encode(input)
        return try run(directory, action, String(decoding: data, as: UTF8.self))
    }
}
