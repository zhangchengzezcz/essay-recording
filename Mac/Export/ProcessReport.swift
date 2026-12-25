import AppKit
import CoreText
import CryptoKit
import ImageIO

nonisolated struct ReportChoice: Encodable, Sendable {
    var id: Int64
    var text = false, time = false, version = false, source = false, excerpt = false
    var images = Set<Int64>()
    var selected: Bool { text || time || version || source || excerpt || !images.isEmpty }
}

nonisolated struct ReportOmission: Decodable, Identifiable, Sendable {
    let key, zh, en: String
    var id: String { key }
    var title: String { WritingProcessController.isChinese ? zh : en }
}

nonisolated struct ReportAudit: Encodable, Sendable {
    var signals = [[String]]()
    var withheld = [[String]]()
    var reasons = [String:String]()
    var apps = true
}

nonisolated struct ReportSelection: Encodable, Sendable {
    var audit: ReportAudit?
    var includeApps = true
    var reasons = [String:String]()
    static func all(_ project: WritingProject, snapshot: HistorySnapshot) -> Self {
        var plan = Self()
        plan.audit = ReportAudit()
        plan.sessions = true
        plan.names = true
        plan.diffs = true
        plan.appendix = snapshot.activity.appendix
        plan.versions = Set(snapshot.entries.filter(\.version).map(\.id))
        plan.sources = Set(snapshot.sources.map(\.id))
        plan.selectSafeFrames(project, snapshot.activity)
        // The permission boundary is the student's explicitly shareable revision.
        // A private edit cannot replace a pinned note or unmask an original.
        for id in snapshot.prepared {
            plan.saved(id, prior: 0, include: true, snapshot: snapshot)
        }
        return plan
    }
    var alias = "", author = "", redactions = ""
    var notes = [ReportChoice]()
    var appendix = [[Int64]]()
    var versions = Set<Int64>()
    var sources = Set<Int64>()
    var names = false, diffs = false, sessions = false
    var events = [[String]]()
    var frames = [String]()
    var deleted = [String]()
    var retained: Int?
    var screenshots = Set<UUID>()
    var approvedOriginals = Set<UUID>()
    var frame_hashes = [String]()
    var originals = [Int]()
    enum CodingKeys: CodingKey {
        case audit, alias, author, redactions, notes, appendix, versions, sources, names, diffs, sessions, events, frames, frame_hashes, originals, retained, deleted
    }

    mutating func selectSafeFrames(_ project: WritingProject, _ activity: AIActivity) {
        approvedOriginals.removeAll()
        screenshots = Set(project.frames.filter { !activity.protects($0) }.map(\.id))
    }

    mutating func reviewSources(_ project: WritingProject, _ activity: AIActivity) {
        for frame in project.frames where activity.protects(frame) && !approvedOriginals.contains(frame.id) {
            screenshots.remove(frame.id)
        }
    }

    /// Only an explicit "Save and Add" can replace a previously selected revision.
    /// Reloading activity, switching tabs and saving a private draft never do so.
    mutating func saved(_ id: Int64, prior: Int64, include: Bool, snapshot: HistorySnapshot) {
        let activity = snapshot.activity
        notes.removeAll { item in
            guard let note = activity.note(item.id), activity.eligible(note) else { return true }
            return include && (item.id == prior || item.id == id)
        }
        guard include, let note = activity.note(id), activity.eligible(note) else { return }
        let s = note.statement
        notes.append(ReportChoice(id: id, text: s.hasText, time: audit == nil && s.visit > 0, version: s.version > 0,
                                  source: snapshot.sources.contains { $0.id == s.source },
                                  excerpt: !s.excerpt.isEmpty, images: Set(note.images)))
    }

    func selectedFrames(_ project: WritingProject) throws -> [WritingFrame] {
        let frames = project.sortedFrames.filter { screenshots.contains($0.id) }
        guard frames.count == screenshots.count else { throw ReportError(L10n.text("The selected screenshots changed. Choose them again.")) }
        return frames
    }
    func material(_ project: WritingProject) throws -> ReportSelection {
        var copy = self
        copy.retained = project.frames.count
        copy.deleted = project.deletedTimestamps.map { $0.ISO8601Format() }
        let selected = try selectedFrames(project)
        copy.frames = selected.map { $0.capturedAt.ISO8601Format() }
        copy.frame_hashes = selected.map { $0.sha256 ?? "" }
        copy.originals = selected.indices.filter { approvedOriginals.contains(selected[$0].id) }
        if audit != nil {
            var plan = ReportAudit()
            plan.apps = includeApps
            plan.reasons = reasons
            plan.signals = project.events.compactMap { event in
                guard RecordingEvidence.label(event.kind) != nil else { return nil }
                let share = event.kind == "scope.changed" || (includeApps && event.kind == "activity.app")
                return [event.time.ISO8601Format(), event.kind, share ? event.detail : ""]
            }
            plan.withheld = project.sortedFrames.filter { !screenshots.contains($0.id) }.map {
                [$0.id.uuidString, $0.capturedAt.ISO8601Format(), $0.sha256 ?? ""]
            }
            copy.audit = plan
        }
        copy.events = audit == nil && sessions ? project.events.filter { $0.kind.hasPrefix("session.") }.map { [$0.time.ISO8601Format(), $0.kind] } : []
        copy.notes = notes.filter(\.selected)
        return copy
    }
}

nonisolated struct ReportDocument: Decodable, Sendable {
    struct Fragment: Decodable, Sendable {
        let text: String
        let kind: ParagraphChange.Run.Kind
    }
    struct TimelineBar: Decodable, Sendable {
        let start_ms: Int64
        let end_ms: Int64
        let tone: String
    }
    struct TimelineLane: Decodable, Sendable {
        let label: String
        let bars: [TimelineBar]
    }
    struct TimelineSpec: Decodable, Sendable {
        let start_ms: Int64
        let end_ms: Int64
        let lanes: [TimelineLane]
    }
    struct Block: Decodable, Sendable {
        let style, text: String
        let marks: [Fragment]
        let timeline: TimelineSpec?
    }
    struct ImageReference: Decodable, Sendable {
        let id: Int64
        let caption: String
    }
    var english = false
    var blocks = [Block]()
    var pictures = [ImageReference]()
    var text: String { blocks.map(\.text).joined(separator: "\n") }
}

nonisolated struct ReportError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

nonisolated enum ProcessReport {
    static func compose(_ project: WritingProject, folder: URL, options: ReportSelection) async throws -> ReportDocument {
        try await HistoryEngine.shared.request(folder, "report", options.material(project)).report
    }

    static func preview(_ project: WritingProject, folder: URL, options: ReportSelection) async throws -> Data {
        try await pair(project, folder: folder, options: options).chinese
    }
    nonisolated struct Pair: Sendable {
        let chinese: Data
        let english: Data
        func save(_ url: URL) throws -> [URL] {
            let stem = url.deletingPathExtension()
            let outputs = ["-中文.pdf", "-English.pdf"].map { stem.deletingLastPathComponent().appendingPathComponent(stem.lastPathComponent + $0) }
            let dest = try ExportDestination(outputs: outputs)
            defer { dest.discardStaging() }
            try chinese.write(to: dest.staged[0], options: .withoutOverwriting)
            try english.write(to: dest.staged[1], options: .withoutOverwriting)
            try dest.publish()
            return outputs
        }
    }
    static func pair(_ project: WritingProject, folder: URL, options: ReportSelection) async throws -> Pair {
        let state = try await HistoryEngine.shared.request(folder, options.audit == nil ? "report-pair" : "teacher-pair", options.material(project))
        let zh = state.report, en = state.english
        guard zh.pictures.map(\.id) == en.pictures.map(\.id) else { throw ReportError(L10n.text("The two reports contain different pictures. Preview them again.")) }
        return try await Task.detached(priority: .userInitiated) {
            let first = try ReportWriter(english: false)
            let second = try ReportWriter(english: true)
            try first.write(zh.blocks)
            try second.write(en.blocks)
            var frames = try options.selectedFrames(project).makeIterator()
            for (picture, translated) in zip(zh.pictures, en.pictures) {
                try Task.checkCancellation()
                let data: Data
                if picture.id > 0 {
                    data = try await HistoryEngine.shared.contents(folder, picture.id)
                } else {
                    guard let frame = frames.next() else { throw ReportError(L10n.text("This screenshot is no longer available.")) }
                    data = try frameBytes(frame, folder: folder)
                }
                try autoreleasepool {
                    try first.picture(data, caption: picture.caption)
                    try second.picture(data, caption: translated.caption)
                }
            }
            return Pair(chinese: try first.finish(), english: try second.finish())
        }.value
    }

    static func frameBytes(_ frame: WritingFrame, folder: URL) throws -> Data {
        let name = frame.fileName
        guard (name as NSString).lastPathComponent == name, !name.hasPrefix(".") else { throw CocoaError(.fileReadInvalidFileName) }
        let base = folder.appendingPathComponent("frames")
        let url = base.appendingPathComponent(name)
        let attributes = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard attributes.isRegularFile == true, attributes.isSymbolicLink != true, (attributes.fileSize ?? 0) <= 64 * 1024 * 1024,
              try base.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink != true else { throw CocoaError(.fileReadCorruptFile) }
        let data = try Data(contentsOf: url)
        if let digest = frame.sha256, !digest.isEmpty,
           SHA256.hash(data: data).map({ String(format: "%02x", $0) }).joined() != digest {
            throw ReportError(L10n.text("A screenshot failed verification. Check the file and choose it again."))
        }
        return data
    }
}

/// Draw from the disclosure manifest alone. Native fonts, measured line breaks
/// and real PDF text keep CJK and Latin copyable at every zoom level.
private nonisolated final class ReportWriter {
    private let output = NSMutableData()
    private let context: CGContext
    private let left: CGFloat = 46, width: CGFloat = 503, bottom: CGFloat = 56
    private var baseline: CGFloat = 0
    private var page = 0
    private let ink = NSColor(srgbRed: 0.07, green: 0.09, blue: 0.12, alpha: 1)
    private let secondary = NSColor(srgbRed: 0.29, green: 0.33, blue: 0.38, alpha: 1)
    private let editKey = NSAttributedString.Key("StudentEdit")
    private let english: Bool
    init(english: Bool) throws {
        self.english = english
        var paper = CGRect(x: 0, y: 0, width: 595, height: 842)
        guard let consumer = CGDataConsumer(data: output),
              let pdf = CGContext(consumer: consumer, mediaBox: &paper, nil) else { throw CocoaError(.fileWriteUnknown) }
        context = pdf
    }
    private func nextPage() {
        if page > 0 { context.endPDFPage() }
        page += 1
        context.beginPDFPage(nil)
        context.textMatrix = .identity
        let footer = CTLineCreateWithAttributedString(NSAttributedString(string: String(page),
            attributes: [.font: NSFont.monospacedDigitSystemFont(ofSize: 10, weight: .regular), .foregroundColor: NSColor.black]))
        let w = CGFloat(CTLineGetTypographicBounds(footer, nil, nil, nil))
        context.textPosition = CGPoint(x: left + (width - w) / 2, y: 27)
        CTLineDraw(footer, context)
        baseline = 797
    }
    func write(_ blocks: [ReportDocument.Block]) throws {
        guard !blocks.isEmpty else { throw ReportError(L10n.text("Choose what to share first.")) }
        for block in blocks {
            try Task.checkCancellation()
            if let spec = block.timeline { try timeline(spec, caption: block.text) }
            else { try paragraph(block) }
        }
    }

    private func axisLabel(_ text: String, x: CGFloat, y: CGFloat, color: NSColor) {
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [
            .font: NSFont.monospacedDigitSystemFont(ofSize: 9.5, weight: .regular), .foregroundColor: color
        ]))
        context.textPosition = CGPoint(x: x, y: y)
        CTLineDraw(line, context)
    }
    private func toneColor(_ tone: String) -> NSColor {
        switch tone {
        case "active": return NSColor(srgbRed: 0.16, green: 0.55, blue: 0.36, alpha: 1)
        case "pause": return NSColor(srgbRed: 0.58, green: 0.62, blue: 0.67, alpha: 1)
        case "web": return NSColor(srgbRed: 0.82, green: 0.49, blue: 0.10, alpha: 1)
        case "capture": return NSColor(srgbRed: 0.78, green: 0.28, blue: 0.18, alpha: 1)
        case "files": return NSColor(srgbRed: 0.22, green: 0.46, blue: 0.78, alpha: 1)
        default: return NSColor(srgbRed: 0.46, green: 0.38, blue: 0.68, alpha: 1)
        }
    }
    private func timeline(_ spec: ReportDocument.TimelineSpec, caption: String) throws {
        try paragraph(ReportDocument.Block(style: "label", text: caption, marks: [], timeline: nil))
        let trackX = left + 122
        let trackW = width - 122
        let span = CGFloat(max(1, spec.end_ms - spec.start_ms))
        let fmt = DateFormatter()
        fmt.dateFormat = "yyyy-MM-dd HH:mm"
        let startText = fmt.string(from: Date(timeIntervalSince1970: Double(spec.start_ms) / 1000))
        let endText = fmt.string(from: Date(timeIntervalSince1970: Double(spec.end_ms) / 1000))
        if baseline - 26 < bottom { nextPage() }
        axisLabel(startText, x: trackX, y: baseline - 10, color: secondary)
        let endLine = CTLineCreateWithAttributedString(NSAttributedString(string: endText, attributes: [
            .font: NSFont.monospacedDigitSystemFont(ofSize: 9.5, weight: .regular), .foregroundColor: secondary
        ]))
        let endW = CGFloat(CTLineGetTypographicBounds(endLine, nil, nil, nil))
        axisLabel(endText, x: max(trackX, trackX + trackW - endW), y: baseline - 10, color: secondary)
        baseline -= 26
        for lane in spec.lanes {
            if baseline - 28 < bottom { nextPage() }
            axisLabel(lane.label, x: left, y: baseline - 13, color: ink)
            context.setFillColor(NSColor(srgbRed: 0.93, green: 0.94, blue: 0.95, alpha: 1).cgColor)
            context.fill(CGRect(x: trackX, y: baseline - 21, width: trackW, height: 15))
            for bar in lane.bars {
                let offset = CGFloat(max(0, bar.start_ms - spec.start_ms)) / span
                let bx = trackX + offset * trackW
                let duration = max(0, bar.end_ms - bar.start_ms)
                let bw = duration == 0 ? 2.5 : max(2.5, CGFloat(duration) / span * trackW)
                context.setFillColor(toneColor(bar.tone).cgColor)
                context.fill(CGRect(x: min(bx, trackX + trackW - bw), y: baseline - 19, width: bw, height: 11))
            }
            baseline -= 27
        }
        baseline -= 6
    }

    private func paragraph(_ block: ReportDocument.Block) throws {
        let style = block.style
        let (size, weight, color, gap, step): (CGFloat, NSFont.Weight, NSColor, CGFloat, CGFloat) = switch style {
        case "missing": (12, .semibold, NSColor(srgbRed: 0.73, green: 0.09, blue: 0.09, alpha: 1), 4, 19)
        case "gap": (10.5, .medium, NSColor(srgbRed: 0.53, green: 0.27, blue: 0.03, alpha: 1), 4, 17)
        case "highlight": (12.5, .bold, NSColor(srgbRed: 0.61, green: 0.30, blue: 0.02, alpha: 1), 8, 20)
        case "title": (24, .bold, ink, 0, 35)
        case "heading": (17, .bold, ink, 16, 27)
        case "label": (11.5, .semibold, secondary, 10, 20)
        case "question": (14, .bold, ink, 13, 23)
        case "subheading": (12, .semibold, ink, 10, 20)
        case "meta": (10.5, .regular, secondary, 4, 17)
        case "bullet", "nested": (11.5, .regular, ink, 3, 18)
        case "quote": (11.8, .regular, ink, 5, 19)
        case "code": (11, .regular, ink, 5, 18)
        default: (12, .regular, ink, 3, 19.5)
        }
        let isBox = ["quote", "code"].contains(style)
        let bullet = ["bullet", "nested"].contains(style)
        let inset: CGFloat = isBox ? 12 : (bullet ? (style == "nested" ? 37 : 21) : 0)
        let font = style == "code" ? NSFont.monospacedSystemFont(ofSize: size, weight: weight) : NSFont.systemFont(ofSize: size, weight: weight)
        var visible = block.text
        var marker = "•"
        if bullet {
            if visible.hasPrefix("• ") { visible.removeFirst(2) }
            else if let space = visible.firstIndex(of: " "), visible[..<space].last == ".",
                Int(visible[..<space].dropLast()) != nil {
                marker = String(visible[..<space])
                visible.removeSubrange(...space)
            }
        }
        let body = NSMutableAttributedString(string: visible, attributes: [.font: font, .foregroundColor: color])
        var offset = 0
        for mark in block.marks {
            let n = mark.text.utf16.count
            defer { offset += n }
            guard mark.kind != .same else { continue }
            let paint = mark.kind == .remove ? NSColor(srgbRed: 0.72, green: 0.10, blue: 0.10, alpha: 1) : NSColor(srgbRed: 0.02, green: 0.38, blue: 0.19, alpha: 1)
            body.addAttributes([.foregroundColor: paint, editKey: mark.kind.rawValue], range: NSRange(location: offset, length: n))
        }
        let setter = CTTypesetterCreateWithAttributedString(body)
        let pad: CGFloat = isBox ? 9 : 0
        let keepWithNext: CGFloat = ["title","heading","label","question","subheading"].contains(style) ? 36 : 0
        if baseline - gap - step - keepWithNext - pad * 2 < bottom { nextPage() }
        else { baseline -= gap }
        var index = 0
        while index < body.length {
            if baseline - step - pad * 2 < bottom { nextPage() }
            let limit = max(1, Int((baseline - bottom - pad * 2) / step))
            var rows = [(Int, Int)]()
            while index < body.length && rows.count < limit {
                let count = CTTypesetterSuggestLineBreak(setter, index, width - inset - (isBox ? 12 : 0))
                guard count > 0 else { throw ReportError(L10n.text("This text couldn’t be laid out. Check the original and try again.")) }
                rows.append((index, count))
                index += count
            }
            if isBox {
                let height = step * CGFloat(rows.count) + pad * 2
                let area = CGRect(x: left, y: baseline - height, width: width, height: height)
                context.setFillColor(CGColor(gray: 0.956, alpha: 1))
                context.addPath(CGPath(roundedRect: area, cornerWidth: 6, cornerHeight: 6, transform: nil))
                context.fillPath()
                baseline -= pad
            }
            for (startIndex, count) in rows {
                if bullet && startIndex == 0 {
                    let token = CTLineCreateWithAttributedString(NSAttributedString(string: marker, attributes: [
                        .font: NSFont.systemFont(ofSize: 10, weight: .medium), .foregroundColor: secondary
                    ]))
                    let length = CGFloat(CTLineGetTypographicBounds(token, nil, nil, nil))
                    context.textPosition = CGPoint(x: left + inset - 6 - length, y: baseline - size)
                    CTLineDraw(token, context)
                }
                let line = CTTypesetterCreateLine(setter, CFRange(location: startIndex, length: count))
                let y = baseline - size
                context.textPosition = CGPoint(x: left + inset, y: y)
                CTLineDraw(line, context)
                if !block.marks.isEmpty {
                    for run in CTLineGetGlyphRuns(line) as! [CTRun] {
                        let attributes = CTRunGetAttributes(run) as NSDictionary
                        guard let kind = attributes[editKey] as? String, let color = attributes[NSAttributedString.Key.foregroundColor] as? NSColor else { continue }
                        let range = CTRunGetStringRange(run)
                        let start = CTLineGetOffsetForStringIndex(line, range.location, nil)
                        let end = CTLineGetOffsetForStringIndex(line, range.location + range.length, nil)
                        context.setFillColor(color.cgColor)
                        context.fill(CGRect(x: left + min(start, end), y: y + (kind == "remove" ? 4 : -2.3), width: abs(end - start), height: 0.8))
                    }
                }
                baseline -= step
            }
            baseline -= pad
        }
    }
    func picture(_ data: Data, caption: String) throws {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: 32768, kCGImageSourceShouldCacheImmediately: true
              ] as CFDictionary) else { throw ReportError(L10n.text("The selected picture couldn’t be read. Remove it or choose it again.")) }
        let scale = min(width / CGFloat(image.width), 1)
        // Long phone chats are sliced at the native pixel boundary. The PDF
        // only embeds the flattened strip drawn on each page.
        var top = 0, part = 1
        while top < image.height {
            try Task.checkCancellation()
            let remaining = CGFloat(image.height - top) * scale
            if baseline - bottom < min(remaining, 360) + 56 { nextPage() }
            let suffix = part == 1 ? "" : (english ? " · continued \(part)" : " · 续 \(part)")
            try paragraph(.init(style: "label", text: caption + suffix, marks: [], timeline: nil))
            if baseline - bottom < 50 { nextPage() }
            let rows = min(image.height - top, Int((baseline - bottom - 6) / scale))
            guard rows > 0, let strip = image.cropping(to: CGRect(x: 0, y: top, width: image.width, height: rows)),
                  let bitmap = CGContext(data: nil, width: strip.width, height: strip.height, bitsPerComponent: 8, bytesPerRow: 0,
                    space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
            else { throw ReportError(L10n.text("This picture couldn’t be placed on the page.")) }
            let area = CGRect(x: 0, y: 0, width: strip.width, height: strip.height)
            bitmap.setFillColor(CGColor(gray: 1, alpha: 1))
            bitmap.fill(area)
            bitmap.draw(strip, in: area)
            guard let clean = bitmap.makeImage() else { throw CocoaError(.fileReadCorruptFile) }
            let height = CGFloat(rows) * scale
            baseline -= height + 4
            context.draw(clean, in: CGRect(x: left, y: baseline, width: CGFloat(image.width) * scale, height: height))
            baseline -= 14
            top += rows
            part += 1
        }
    }
    func finish() throws -> Data {
        guard page > 0 else { throw ReportError(L10n.text("There’s nothing to export.")) }
        context.endPDFPage()
        context.closePDF()
        return output as Data
    }
}
