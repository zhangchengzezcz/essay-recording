import SwiftUI

private func text(_ en: String, _ zh: String) -> String {
    WritingProcessController.localized(en, zh)
}

struct ProjectBrowser: View {
    let controller: WritingProcessController
    let archived: Bool
    let open: (UUID) -> Void
    let create: () -> Void
    @State private var query = ""
    @State private var stats = [UUID:HistorySnapshot]()

    var body: some View {
        let projects = controller.projects.filter {
            $0.archived == archived && (query.isEmpty || $0.title.localizedCaseInsensitiveContains(query))
        }.sorted { $0.updatedAt > $1.updatedAt }
        VStack(spacing: 16) {
            HStack {
                Text(archived ? text("Archive", "已归档") : text("All Projects", "所有项目")).font(.title.bold())
                Spacer()
                TextField(text("Find a project", "搜索项目"), text: $query).frame(maxWidth: 200)
                Button(action: create) { Label(text("New Project", "新建项目"), systemImage: "plus") }
                    .modifier(PrimaryRecordingButton())
                    .disabled(controller.recordingState.isActive)
                ProfileButton()
            }.padding(.horizontal, 22).padding(.top, 20)
            if projects.isEmpty {
                ContentUnavailableView(query.isEmpty ? text("No projects", "暂无项目") : text("No matches", "没有匹配的项目"), systemImage: "folder")
            } else {
                List(projects) { project in
                    let info = stats[project.id]
                    HStack(spacing: 16) {
                        Button { open(project.id) } label: {
                            HStack(spacing: 14) {
                                Image(systemName: "folder.fill").font(.title).foregroundStyle(Color.accentColor)
                                VStack(alignment: .leading, spacing: 5) {
                                    Text(project.title).font(.headline).lineLimit(1)
                                    Text("\(project.frames.count) 张截图 · \(info?.usage.versions ?? 0) 个版本 · \(info?.usage.sources ?? 0) 项资料 · \(fileSize(project.totalBytes + (info?.bytes ?? 0)))")
                                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                    if let files = info?.files, !files.isEmpty {
                                        Text("最近  " + files.prefix(3).map(\.title).joined(separator: "  ·  "))
                                            .font(.callout).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                                    }
                                }
                                Spacer()
                                if controller.recordingState.projectID == project.id {
                                    Text(controller.recordingState.isRecording ? text("Recording", "录制中") : text("Paused", "已暂停"))
                                }
                                Text(max(project.updatedAt, (try? Date(info?.usage.recent ?? "", strategy: Date.ISO8601FormatStyle(includingFractionalSeconds: true))) ?? .distantPast).formatted(date: .abbreviated, time: .shortened)).foregroundStyle(.secondary).lineLimit(1)
                            }.contentShape(Rectangle())
                        }.buttonStyle(.plain)
                            .disabled(controller.recordingState.isActive && controller.recordingState.projectID != project.id)
                        Button(archived ? text("Restore", "取消归档") : text("Archive", "归档")) { controller.toggleArchive(project.id) }
                            .disabled(controller.recordingState.isActive)
                    }.padding(.vertical, 9)
                        .task(id: project.id) {
                            let dir = controller.storage.projectDirectory(for: project.id)
                            if FileManager.default.fileExists(atPath: dir.appendingPathComponent("history.sqlite").path) {
                                stats[project.id] = try? await HistoryEngine.shared.run(dir,"summary","")
                            }
                        }
                }.listStyle(.inset).scrollContentBackground(.hidden)
            }
        }
    }
}

struct ProjectTimeline: View {
    let project: WritingProject
    let storage: WritingProcessStorage
    let store: HistoryStore
    let preview: (UUID) -> Void
    @State private var query = ""
    @State private var kind = ""
    @State private var session = ""
    @State private var showNoise = false
    @State private var expanded: String?
    @State private var inline = [LineChange]()
    @State private var loading = false
    @State private var summary = ""
    @State private var limit = 250

    private struct DisplayRow: Identifiable {
        let id: String
        let time: Date
        let kind: String
        let title: String
        let detail: String
        let frame: WritingFrame?
        let entry: HistoryItem?
        let batchItems: [HistoryItem]
        var session: String
    }

    private var rows: [DisplayRow] {
        var raw = project.timeline
        for item in store.snapshot.entries {
            guard let date = item.date else { continue }
            raw.append(TimelineEntry(id: "event-\(item.id)", time: date, kind: item.kind,
                detail: [item.name, item.description].filter { !$0.isEmpty }.joined(separator: " · "),
                frame: nil, session: item.session, entry: item))
        }
        let filtered = raw.filter { e in
            if !showNoise && kind.isEmpty && e.kind == "file.modified" { return false }
            let match = kind.isEmpty || e.kind.hasPrefix(kind) || (kind == "file." && e.kind.hasPrefix("version."))
            return match && (session.isEmpty || e.session.lowercased() == session.lowercased())
                && (query.isEmpty || e.detail.localizedCaseInsensitiveContains(query) || label(e).localizedCaseInsensitiveContains(query))
        }.sorted { $0.time > $1.time }

        // Coalesce same-file add+version events and batch file additions within the same scan window.
        var consumed = Set<String>()
        var result = [DisplayRow]()
        for (index, item) in filtered.enumerated() {
            if consumed.contains(item.id) { continue }
            if let entry = item.entry, entry.kind == "version.saved", !entry.resource.isEmpty {
                if let pair = filtered[(index + 1)...].first(where: {
                    !consumed.contains($0.id)
                        && $0.entry?.kind == "file.added"
                        && $0.entry?.resource == entry.resource
                        && abs($0.time.timeIntervalSince(item.time)) <= 3
                }) {
                    consumed.insert(pair.id)
                    result.append(DisplayRow(
                        id: item.id,
                        time: item.time,
                        kind: "version.saved",
                        title: text("Added & saved", "新增并保存"),
                        detail: entry.displayName,
                        frame: nil,
                        entry: entry,
                        batchItems: [],
                        session: item.session
                    ))
                    continue
                }
            }
            if let entry = item.entry, entry.kind == "file.added", query.isEmpty {
                var group = [entry]
                for other in filtered[(index + 1)...] {
                    guard !consumed.contains(other.id),
                          let otherEntry = other.entry,
                          otherEntry.kind == "file.added",
                          other.session == item.session,
                          abs(other.time.timeIntervalSince(item.time)) <= 2 else { continue }
                    group.append(otherEntry)
                }
                if group.count >= 3 {
                    for g in group { consumed.insert("event-\(g.id)") }
                    let names = group.prefix(3).map(\.displayName).joined(separator: "、")
                    let suffix = group.count > 3 ? " 等" : ""
                    result.append(DisplayRow(
                        id: "batch-\(entry.id)",
                        time: item.time,
                        kind: "file.added",
                        title: text("Added \(group.count) files", "新增 \(group.count) 个文件"),
                        detail: names + suffix,
                        frame: nil,
                        entry: nil,
                        batchItems: group,
                        session: item.session
                    ))
                    continue
                }
            }
            result.append(DisplayRow(
                id: item.id,
                time: item.time,
                kind: item.kind,
                title: label(item),
                detail: item.entry.map { $0.version ? $0.displayName : item.detail } ?? item.detail,
                frame: item.frame,
                entry: item.entry,
                batchItems: [],
                session: item.session
            ))
        }
        return result
    }

    var body: some View {
        let events = rows
        let groups = Dictionary(grouping: events.prefix(limit)) { Calendar.current.startOfDay(for: $0.time) }
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                TextField(text("Search events and notes", "搜索事件和备注"), text: $query)
                Picker("类别", selection: $kind) {
                    Text("全部事件").tag("")
                    Text("文件版本").tag("file.")
                    Text("截图").tag("capture.")
                    Text("资料").tag("reference.")
                    Text("AI 声明").tag("ai.")
                    Text("记录缺口").tag("coverage.")
                }.labelsHidden().frame(width: 112)
                Picker("会话", selection: $session) {
                    Text("全部会话").tag("")
                    ForEach(project.events.reversed().filter { $0.kind == "session.started" && $0.session != nil }) { event in
                        Text(event.time.formatted(date: .numeric, time: .standard)).tag(event.session?.uuidString ?? "")
                    }
                }.labelsHidden().frame(width: 146)
                Toggle("含索引", isOn: $showNoise)
                    .toggleStyle(.checkbox)
                    .font(.caption)
                    .fixedSize()
                Button("AI 声明…") { store.prompt = "declare" }.fixedSize()
            }.padding(.horizontal, 18).padding(.vertical, 12)
            Divider()
            if groups.isEmpty {
                ContentUnavailableView(text("No events", "暂无记录"), systemImage: "clock")
            } else {
                ScrollViewReader { scroll in
                    List {
                        ForEach(groups.keys.sorted(by: >), id: \.self) { day in
                            Section(day.formatted(date: .long, time: .omitted)) {
                                ForEach(groups[day] ?? []) { entry in
                                    row(entry).id(entry.id)
                                }
                            }
                        }
                        if limit < events.count { Button("载入更早的记录") { limit += 250 } }
                    }.listStyle(.inset).scrollContentBackground(.hidden)
                        .task(id: store.focusEvent) {
                            guard let target = store.focusEvent else { return }
                            let id = "event-\(target)"
                            if let i = events.firstIndex(where: { $0.id == id || $0.batchItems.contains { $0.id == target } }) {
                                limit = max(limit, i + 1)
                            }
                            await Task.yield()
                            if let entry = events.first(where: { $0.id == id || $0.batchItems.contains { $0.id == target } }) {
                                scroll.scrollTo(entry.id, anchor: .center)
                                expand(entry)
                            }
                            store.focusEvent = nil
                        }
                }
            }
        }
    }

    private func expand(_ e: DisplayRow) {
        if let frame = e.frame { preview(frame.id); return }
        if expanded == e.id { expanded = nil; return }
        expanded = e.id
        inline = []; summary = ""; loading = false
        guard let item = e.entry, item.version, let dir = store.folder else { return }
        loading = true
        Task {
            do {
                let reply = try await HistoryEngine.shared.run(dir, "diff", String(item.id))
                guard expanded == e.id else { return }
                inline = Array(reply.changes.prefix(8))
                if inline.isEmpty { summary = reply.preview }
                else if reply.changes.count > 8 { summary = "另有 \(reply.changes.count - 8) 行变动" }
            } catch { if expanded == e.id { summary = error.localizedDescription } }
            if expanded == e.id { loading = false }
        }
    }

    private func row(_ entry: DisplayRow) -> some View {
        let iconName = entry.kind.hasPrefix("session.") ? "clock"
            : entry.kind.hasPrefix("reference.") ? "books.vertical"
            : entry.kind == "coverage.gap" ? "exclamationmark.triangle"
            : entry.kind == "ai.declared" ? "sparkles"
            : !entry.batchItems.isEmpty ? "folder"
            : "doc.text"
        let hasExpandable = entry.frame != nil || entry.entry != nil || !entry.batchItems.isEmpty
        return VStack(alignment: .leading, spacing: 8) {
            Button { expand(entry) } label: {
                HStack(spacing: 14) {
                    Text(entry.time.formatted(date: .omitted, time: .standard)).font(.callout.monospacedDigit())
                        .foregroundStyle(.secondary).frame(width: 78, alignment: .trailing)
                    if let frame = entry.frame {
                        TimelineImage(url: storage.frameURL(projectID: project.id, fileName: frame.fileName))
                    } else {
                        Image(systemName: iconName)
                            .font(.title3).foregroundStyle(.tint).frame(width: 56)
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        Text(entry.title).font(.subheadline.weight(.semibold))
                        if !entry.detail.isEmpty {
                            Text(entry.detail)
                                .font(.callout)
                                .foregroundStyle(.secondary)
                                .lineLimit(expanded == entry.id ? nil : 2)
                        }
                    }
                    Spacer()
                    if hasExpandable {
                        Image(systemName: expanded == entry.id ? "chevron.down" : "chevron.right")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }.padding(.vertical, 6).contentShape(.rect)
            }.buttonStyle(.plain)
            if expanded == entry.id && !entry.batchItems.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(entry.batchItems) { item in
                        HStack {
                            Image(systemName: "doc.text").foregroundStyle(.secondary)
                            Text(item.displayName).lineLimit(1)
                            Spacer()
                            if item.version {
                                Button("查看版本") { store.show(item) }.buttonStyle(.borderless).font(.caption)
                            }
                        }
                    }
                }
                .padding(12)
                .background(StudioSurface.group, in: .rect(cornerRadius: 12))
                .padding(.leading, 92)
            } else if expanded == entry.id, let item = entry.entry {
                VStack(alignment: .leading, spacing: 7) {
                    if loading { ProgressView().controlSize(.small) }
                    ForEach(Array(inline.enumerated()), id: \.offset) { _, change in DiffLine(line: change, plain: item.parent.isEmpty) }
                    if !summary.isEmpty { Text(summary).foregroundStyle(.secondary).lineLimit(4).textSelection(.enabled) }
                    HStack {
                        if item.kind.hasPrefix("reference.") && item.kind != "reference.removed" {
                            Button("查看资料") { store.show(item) }
                        } else if !item.hash.isEmpty {
                            Button("比较版本…") { store.show(item) }
                            Button("恢复为副本…") { store.save(item) }
                        } else if item.kind == "ai.declared" {
                            Button("补充或修订…") { store.draft = item.detail; store.noteID = item.id; store.prompt = "revise" }
                        }
                    }
                }.frame(maxWidth: .infinity, alignment: .leading).padding(12).background(StudioSurface.group, in: .rect(cornerRadius: 12)).padding(.leading, 92)
            }
        }
    }

    private func label(_ entry: TimelineEntry) -> String {
        if let item = entry.entry { return item.title }
        return switch entry.kind {
        case "session.interrupted": "上次记录意外结束"
        case "capture.excluded": text("Skipped for privacy", "隐私保护 · 已跳过画面")
        case "capture.failed": text("Capture failed", "截图失败")
        case "capture.skipped": text("Similar frame skipped", "已跳过相似画面")
        case "capture.saved": entry.frame?.isIncluded == true ? text("Screenshot", "已保存截图") : text("Excluded screenshot", "截图 · 已排除")
        case "capture.removedOriginalTime": text("Deleted screenshot · original capture time", "已删除截图 · 原截图时间")
        case "session.started": text("Started recording", "开始录制")
        case "session.ended": text("Stopped recording", "停止录制")
        case "session.paused": text("Paused", "已暂停")
        case "session.resumed": text("Resumed", "继续录制")
        case "project.archived": text("Archived", "已归档")
        case "project.restored": text("Restored", "取消归档")
        case "ai.declared": text("AI disclosure", "AI 使用声明")
        default: entry.kind
        }
    }
}

private struct TimelineImage: View {
    let url: URL
    @State private var image: NSImage?
    var body: some View {
        Group {
            if let image { Image(nsImage: image).resizable().scaledToFit() }
            else { Image(systemName: "photo") }
        }.frame(width: 76, height: 44).clipShape(.rect(cornerRadius: 5))
            .task(id: url) { image = await WritingThumbnailCache.shared.thumbnail(for: url, maxPixelSize: 160) }
    }
}
