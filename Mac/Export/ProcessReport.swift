import AppKit
import CoreText
import PDFKit
import SwiftUI
import UniformTypeIdentifiers

nonisolated struct ReportSelection: Sendable {
    var alias = ""
    var author = ""
    var sessions = true
    var includeAI = true
    var sources = Set<Int64>()
    var versions = Set<Int64>()
    var screenshots = Set<UUID>()
    var includeDiff = false
    var names = false
    var redactions = ""

    func sanitized(_ value: String) -> String {
        var visible = value
        for word in redactions.components(separatedBy: .newlines) {
            let match = word.trimmingCharacters(in: .whitespacesAndNewlines)
            if !match.isEmpty { visible = visible.replacingOccurrences(of: match, with: "•••", options: .caseInsensitive) }
        }
        return visible
    }
}

nonisolated enum ProcessReport {
    static func summary(_ project: WritingProject, _ history: HistorySnapshot, options: ReportSelection = ReportSelection(), diffs: [Int64:String] = [:]) -> String {
        let versions = history.entries.filter(\.version)
        let revised = Set(history.entries.filter { $0.kind == "ai.declared" }.map(\.related))
        let declarations = history.entries.filter { $0.kind == "ai.declared" && !revised.contains($0.id) }
        let sessions = project.events.filter { $0.kind.hasPrefix("session.") }
        let labels = ["session.started":"开始记录", "session.ended":"停止记录", "session.resumed":"继续记录", "session.paused":"暂停记录", "session.interrupted":"发现未正常结束的记录"]
        let dates = (sessions.map(\.time) + project.frames.map(\.capturedAt) + history.entries.compactMap(\.date)).sorted()
        func clock(_ date: Date) -> String { date.formatted(date: .numeric, time: .standard) }
        let name = options.alias.trimmingCharacters(in: .whitespacesAndNewlines)
        let limits = "\(clock(dates.first ?? project.createdAt))   –   \(clock(dates.last ?? project.updatedAt))"
        let frames = project.selectedFrames.filter { options.screenshots.contains($0.id) }
        let selectedVersions = versions.filter { options.versions.contains($0.id) }
        let sources = history.sources.filter { options.sources.contains($0.id) }
        var lines = [
            "创作过程报告    /    " + (name.isEmpty ? "未署名项目" : name),
            Product.english, Product.chinese, ""
        ]
        if !options.author.isEmpty { lines += ["署名     \(options.author)"] }
        lines += [
            "记录范围     " + limits,
            "生成时间     " + clock(.now),
            "累计记录 \(project.totalActiveSeconds) 秒    已选截图 \(frames.count) 张",
            "分享版本 \(selectedVersions.count) 个    引用资料 \(sources.count) 项",
            "本报告汇总用户选择分享的本机记录。暂停、未授权和未保存的时段可能没有记录。",
            "", "记录覆盖与缺口"
        ]
        let gaps = history.entries.filter { $0.kind == "coverage.gap" }
        let interruptions = sessions.filter { $0.kind == "session.interrupted" }.count
        let pauses = sessions.filter { $0.kind == "session.paused" }.count
        let skipped = project.events.filter { $0.kind == "capture.skipped" }.count
        lines.append("暂停 \(pauses) 次    非正常结束 \(interruptions) 次    文件检查异常 \(gaps.count) 次")
        lines.append("跳过相似画面 \(skipped) 次    已删除 \(project.deletedTimestamps.count) 张    未分享 \(project.frames.count - frames.count) 张")
        lines.append("本次未列出 \(versions.count - selectedVersions.count) 个版本，\(history.sources.count - sources.count) 项资料。")
        if sessions.last.map({ !["session.ended","session.interrupted"].contains($0.kind) }) == true {
            lines.append("最后一次记录尚未结束，报告仅包含生成前已保存的部分。")
        }
        if !history.usage.last_check.isEmpty {
            lines.append("版本库上次本地校验    \(history.usage.last_check)")
        }
        if options.sessions {
            lines += ["","会话与文件检查"]
            var events = sessions.map { ($0.time, labels[$0.kind] ?? "记录状态变化") }
            events += history.entries.compactMap { row -> (Date,String)? in
                guard let date = row.date, row.kind.hasPrefix("coverage.") else { return nil }
                return (date, row.title)
            }
            if events.isEmpty { lines.append("没有已保存的会话边界。") }
            lines += events.sorted { $0.0 < $1.0 }.map { clock($0.0) + "    " + $0.1 }
        }
        if !selectedVersions.isEmpty {
            lines += ["","文件版本"]
            for (i, item) in selectedVersions.reversed().enumerated() {
                let title = options.names ? item.displayName : "版本 \(i + 1)"
                lines.append("\(title)    \(item.date.map(clock) ?? item.time)    SHA-256 \(item.hash.prefix(16))…")
                if options.includeDiff, let diff = diffs[item.id] { lines.append(diff) }
            }
        }
        if !sources.isEmpty {
            lines += ["","参考资料"]
            for (i, info) in sources.reversed().enumerated() { lines.append("[\(i+1)]   " + info.formatted) }
        }
        lines += ["","AI 使用声明 · 用户自述"]
        if options.includeAI { lines += declarations.isEmpty ? ["未声明"] : declarations.reversed().map { $0.detail } }
        else { lines.append("本次未分享声明。") }
        lines += ["","说明","本机记录和摘要可供核对，无法证明未使用 AI 或独立原创。报告不提供原创率评分。"]
        return options.sanitized(lines.joined(separator: "\n"))
    }

    static func pdf(_ text: String, to url: URL) throws {
        let data = try render(text)
        try ExportDestination.save(data, to: url)
    }

    static func render(_ text: String, pictures: [(URL,Date)] = []) throws -> Data {
        let body = NSMutableAttributedString()
        let headings: Set<String> = ["记录覆盖与缺口","会话与文件检查","文件版本","参考资料","AI 使用声明 · 用户自述","说明"]
        for (index, line) in text.components(separatedBy: "\n").enumerated() {
            let heading = headings.contains(line)
            let style = NSMutableParagraphStyle()
            style.lineSpacing = 3
            style.paragraphSpacing = heading ? 8 : 3
            style.lineBreakMode = .byCharWrapping
            let font = NSFont.systemFont(ofSize: index == 0 ? 21 : heading ? 14 : 11.5, weight: heading || index == 0 ? .semibold : .regular)
            let color: NSColor = line.hasPrefix("+ ") ? NSColor(srgbRed: 0.03, green: 0.37, blue: 0.21, alpha: 1) : line.hasPrefix("- ") ? .systemRed : .black
            body.append(NSAttributedString(string: line + "\n", attributes: [.font: font, .paragraphStyle: style, .foregroundColor: color]))
        }
        let framesetter = CTFramesetterCreateWithAttributedString(body)
        var rect = CGRect(x: 0, y: 0, width: 595, height: 842)
        let path = CGPath(rect: rect.insetBy(dx: 44, dy: 56), transform: nil)
        let output = NSMutableData()
        guard let consumer = CGDataConsumer(data: output), let context = CGContext(consumer: consumer, mediaBox: &rect, nil) else { throw CocoaError(.fileWriteUnknown) }
        var page = 0
        func startPage() {
            page += 1
            context.beginPDFPage(nil)
            context.setFillColor(red: 0.04, green: 0.4, blue: 0.87, alpha: 1)
            context.fill(CGRect(x: 44, y: 800, width: 34, height: 3))
            let footer = NSAttributedString(string: "essay recording     /     \(page)", attributes: [.font: NSFont.systemFont(ofSize: 9), .foregroundColor: NSColor.darkGray])
            context.textPosition = .init(x: 44, y: 27)
            CTLineDraw(CTLineCreateWithAttributedString(footer),context)
        }
        var start = 0
        while start < body.length {
            try Task.checkCancellation()
            let frame = CTFramesetterCreateFrame(framesetter, CFRange(location: start, length: 0), path, nil)
            let count = CTFrameGetVisibleStringRange(frame).length
            guard count > 0 else { throw CocoaError(.fileWriteUnknown) }
            startPage()
            CTFrameDraw(frame, context)
            context.endPDFPage()
            start += count
        }
        for index in pictures.indices {
            try Task.checkCancellation()
            if index % 2 == 0 { startPage() }
            let (url, date) = pictures[index]
            guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
                  let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                    kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                    kCGImageSourceThumbnailMaxPixelSize: 1600
                  ] as CFDictionary) else { throw CocoaError(.fileReadCorruptFile) }
            let top: CGFloat = index % 2 == 0 ? 766 : 402
            let scale = min(507 / CGFloat(image.width), 309 / CGFloat(image.height))
            let w = CGFloat(image.width) * scale, h = CGFloat(image.height) * scale
            context.draw(image, in: CGRect(x: (595 - w) / 2, y: top - 22 - h, width: w, height: h))
            context.textPosition = CGPoint(x: 44, y: top)
            let caption = NSAttributedString(string: "截图 \(index + 1)   ·   \(date.formatted(date: .numeric, time: .standard))", attributes: [.font: NSFont.systemFont(ofSize: 12), .foregroundColor: NSColor.black])
            CTLineDraw(CTLineCreateWithAttributedString(caption), context)
            if index % 2 == 1 || index == pictures.count - 1 { context.endPDFPage() }
        }
        context.closePDF()
        return output as Data
    }
}

private struct ReportPreview: NSViewRepresentable {
    let data: Data
    func makeNSView(context: Context) -> PDFView {
        let view = PDFView()
        view.autoScales = true
        view.displayMode = .singlePageContinuous
        view.document = PDFDocument(data: data)
        return view
    }
    func updateNSView(_ view: PDFView, context: Context) {}
}

struct ReportComposer: View {
    let project: WritingProject
    @Bindable var store: HistoryStore
    @State private var options = ReportSelection(includeAI: false)
    @State private var data: Data?
    @State private var working = false
    @State private var error = ""
    @State private var chooser = 0
    @AppStorage("local.author") private var author = ""
    @Environment(\.dismiss) private var close

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(data == nil ? "创作过程报告" : "分享前预览").font(.title2.bold())
                Spacer()
                if working { ProgressView().controlSize(.small) }
                Button("取消") { close() }.keyboardShortcut(.cancelAction)
                if data == nil {
                    Button("预览 PDF", action: preview).modifier(PrimaryRecordingButton()).disabled(working)
                } else {
                    Button("返回编辑") { data = nil }
                    Button("保存 PDF…", action: save).modifier(PrimaryRecordingButton())
                }
            }
            if let data { ReportPreview(data: data).clipShape(.rect(cornerRadius: 12)) }
            else {
                HStack(spacing: 16) {
                    VStack(alignment: .leading, spacing: 12) {
                        TextField("项目别名（默认隐藏名称）", text: $options.alias)
                        TextField("报告署名（选填）", text: $options.author)
                        if !author.isEmpty { Button("使用我的署名") { options.author = author }.buttonStyle(.borderless) }
                        Divider()
                        Toggle("会话时间与记录缺口", isOn: $options.sessions)
                        Toggle("AI 使用声明", isOn: $options.includeAI)
                        Toggle("文件名（不含路径）", isOn: $options.names)
                        Toggle("所选版本的正文差异", isOn: $options.includeDiff)
                        Divider()
                        Text("隐藏指定文字").font(.headline)
                        TextField("每行一项", text: $options.redactions, axis: .vertical).lineLimit(2...5)
                        Text("替换报告中的文字，不会遮挡图片。仅分享你逐张选中的画面。").font(.caption).foregroundStyle(.secondary)
                        Spacer()
                    }.frame(width: 232)
                    Divider()
                    VStack {
                        Picker("",selection: $chooser) {
                            Text("版本 \(options.versions.count)").tag(0)
                            Text("资料 \(options.sources.count)").tag(1)
                            Text("画面 \(options.screenshots.count)").tag(2)
                        }.labelsHidden().pickerStyle(.segmented)
                        List {
                            if chooser == 0 {
                                ForEach(store.snapshot.entries.filter(\.version)) { v in
                                    Toggle(v.displayName + "  ·  " + (v.date?.formatted() ?? v.time), isOn: member(v.id, in: $options.versions))
                                }
                            } else if chooser == 1 {
                                ForEach(store.snapshot.sources) { source in Toggle(source.formatted, isOn: member(source.id, in: $options.sources)) }
                            } else {
                                ForEach(project.selectedFrames) { frame in
                                    Toggle(frame.capturedAt.formatted(date: .numeric, time: .standard), isOn: member(frame.id, in: $options.screenshots))
                                }
                            }
                        }.listStyle(.inset).scrollContentBackground(.hidden)
                        Text("默认隐藏正文、截图、应用名称、私人备注和绝对路径。").font(.caption).foregroundStyle(.secondary)
                    }
                }.disabled(working)
            }
            if !error.isEmpty { Text(error).foregroundStyle(.red) }
        }.padding(20).frame(width: 802, height: 548)
        .presentationBackground(StudioSurface.canvas)
    }

    private func member<T: Hashable>(_ id: T, in set: Binding<Set<T>>) -> Binding<Bool> {
        Binding(get: { set.wrappedValue.contains(id) }, set: { value in
            if value { set.wrappedValue.insert(id) } else { set.wrappedValue.remove(id) }
        })
    }

    private func preview() {
        guard let folder = store.folder else { return }
        error = ""
        working = true
        let snapshot = store.snapshot, settings = options
        Task {
            defer { working = false }
            do {
                var diffs = [Int64:String]()
                if settings.includeDiff {
                    for v in snapshot.entries.filter({ $0.version && settings.versions.contains($0.id) }) {
                        if v.parent.isEmpty { diffs[v.id] = "首版未附全文。"; continue }
                        let result = try await HistoryEngine.shared.run(folder, "diff", String(v.id))
                        diffs[v.id] = result.preview
                    }
                }
                let lines = ProcessReport.summary(project, snapshot, options: settings, diffs: diffs)
                let pictures = project.selectedFrames.filter { settings.screenshots.contains($0.id) }.map {
                    (folder.appendingPathComponent("frames").appendingPathComponent(($0.fileName as NSString).lastPathComponent), $0.capturedAt)
                }
                data = try await Task.detached(priority: .utility) { try ProcessReport.render(lines, pictures: pictures) }.value
            } catch { self.error = error.localizedDescription }
        }
    }

    private func save() {
        guard let data else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.pdf]
        panel.nameFieldStringValue = "创作过程报告.pdf"
        panel.message = "请选择新的文件名。已有文件不会被覆盖。"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do { try ExportDestination.save(data, to: url); close(); NSWorkspace.shared.activateFileViewerSelecting([url]) }
        catch { self.error = error.localizedDescription }
    }
}
