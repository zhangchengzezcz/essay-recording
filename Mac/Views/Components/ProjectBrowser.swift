import SwiftUI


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
                Text(archived ? L10n.text("Archived") : L10n.text("All Projects")).font(.title.bold())
                Spacer()
                TextField(L10n.text("Find a project"), text: $query).frame(maxWidth: 200)
                Button(action: create) { Label(L10n.text("New Project"), systemImage: "plus") }
                    .modifier(PrimaryRecordingButton())
                    .disabled(controller.recordingState.isActive)
                ProfileButton()
            }.padding(.horizontal, 22).padding(.top, 20)
            if projects.isEmpty {
                ContentUnavailableView(query.isEmpty ? L10n.text("No projects") : L10n.text("No matches"), systemImage: "folder")
            } else {
                List(projects) { project in
                    let info = stats[project.id]
                    HStack(spacing: 16) {
                        Button { open(project.id) } label: {
                            HStack(spacing: 14) {
                                Image(systemName: "folder.fill").font(.title).foregroundStyle(Color.accentColor)
                                VStack(alignment: .leading, spacing: 5) {
                                    Text(project.title).font(.headline).lineLimit(1)
                                    Text(L10n.text("Screenshots %@ · Versions %@ · Sources %@ · %@", project.frames.count, info?.usage.versions ?? 0, info?.usage.sources ?? 0, fileSize(project.totalBytes + (info?.bytes ?? 0))))
                                        .font(.caption).foregroundStyle(.secondary).lineLimit(1)
                                    if let files = info?.files, !files.isEmpty {
                                        Text(L10n.text("Recent  ") + files.prefix(3).map(\.title).joined(separator: "  ·  "))
                                            .font(.callout).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                                    }
                                }
                                Spacer()
                                if controller.recordingState.projectID == project.id {
                                    Text(controller.recordingState.isRecording ? L10n.text("Recording") : L10n.text("Paused"))
                                }
                                Text(max(project.updatedAt, (try? Date(info?.usage.recent ?? "", strategy: Date.ISO8601FormatStyle(includingFractionalSeconds: true))) ?? .distantPast).formatted(date: .abbreviated, time: .shortened)).foregroundStyle(.secondary).lineLimit(1)
                            }.contentShape(Rectangle())
                        }.buttonStyle(.plain)
                            .disabled(controller.recordingState.isActive && controller.recordingState.projectID != project.id)
                        Button(archived ? L10n.text("Restore") : L10n.text("Archive")) { controller.toggleArchive(project.id) }
                            .disabled(controller.recordingState.isActive)
                    }.padding(.vertical, 9)
                        .task(id: controller.workspaceRevision) {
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
    @Bindable var store: HistoryStore
    let preview: (UUID) -> Void
    private var query: String { store.position.eventQuery }
    private var session: String { store.position.session }
    private var kind: String { store.position.eventKind }
    private var showNoise: Bool { store.position.showIndex }
    private var expanded: String? {
        get { store.position.expanded }
        nonmutating set { store.position.expanded = newValue }
    }
    @State private var result: VersionPreview?
    private var limit: Int {
        get { store.position.limit }
        nonmutating set { store.position.limit = newValue }
    }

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
            guard let date = item.date, item.kind != "ai.image" else { continue }

            let detail: String
            if item.kind == "ai.visit" { detail = store.snapshot.activity.visit(item.id)?.description ?? "" }
            else if item.kind == "ai.note" { detail = store.snapshot.activity.note(item.id)?.summary ?? "" }
            else { detail = item.description }
            raw.append(TimelineEntry(id: "event-\(item.id)", time: date, kind: item.kind,
                detail: [item.name, detail].filter { !$0.isEmpty }.joined(separator: " · "),
                frame: nil, session: item.session, entry: item))
        }
        let filtered = raw.filter { e in
            if !showNoise && kind.isEmpty && e.kind == "file.modified" { return false }
            let match = kind.isEmpty || (kind == "coverage." && RecordingEvidence.isGap(e.kind)) || e.kind.hasPrefix(kind) || (kind == "file." && e.kind.hasPrefix("version."))
            return match && (session.isEmpty || e.session.lowercased() == session.lowercased())
                && (query.isEmpty || e.detail.localizedCaseInsensitiveContains(query) || label(e).localizedCaseInsensitiveContains(query))
        }.sorted {
            if $0.time == $1.time { return ($0.entry?.id ?? 0) > ($1.entry?.id ?? 0) }
            return $0.time > $1.time
        }

        // Coalesce same-file add+version events and batch file additions within the same scan window.
        var consumed = Set<String>()
        var result = [DisplayRow]()
        for (index, item) in filtered.enumerated() {
            if consumed.contains(item.id) { continue }
            if let entry = item.entry, entry.kind == "version.saved", entry.parent.isEmpty, !entry.resource.isEmpty {
                if let pair = filtered[(index + 1)...].prefix(while: { item.time.timeIntervalSince($0.time) <= 3 }).first(where: {
                    !consumed.contains($0.id)
                        && $0.entry?.kind == "file.added"
                        && $0.entry?.resource == entry.resource
                        && $0.entry?.hash.isEmpty == true
                        && $0.session == item.session
                        && Calendar.current.isDate($0.time, inSameDayAs: item.time)
                }) {
                    consumed.insert(pair.id)
                    result.append(DisplayRow(
                        id: item.id,
                        time: item.time,
                        kind: "version.saved",
                        title: L10n.text("Added & saved"),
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
                    guard item.time.timeIntervalSince(other.time) <= 2 else { break }
                    guard !consumed.contains(other.id),
                          let otherEntry = other.entry,
                          otherEntry.kind == "file.added",
                          other.session == item.session,
                          Calendar.current.isDate(other.time, inSameDayAs: item.time) else { continue }
                    group.append(otherEntry)
                }
                if group.count >= 3 {
                    for g in group { consumed.insert("event-\(g.id)") }
                    let names = group.prefix(3).map(\.displayName).joined(separator: "、")
                    let suffix = group.count > 3 ? L10n.text(" and others") : ""
                    result.append(DisplayRow(
                        id: "batch-\(entry.id)",
                        time: item.time,
                        kind: "file.added",
                        title: L10n.text("Added %@ files", group.count),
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
                detail: item.entry.map { $0.version ? [$0.displayName, $0.description].filter { !$0.isEmpty }.joined(separator: " · ") : item.detail } ?? item.detail,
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
                TextField(L10n.text("Search events and notes"), text: $store.position.eventQuery)
                Picker(L10n.text("Category"), selection: $store.position.eventKind) {
                    Text(L10n.text("All Events")).tag("")
                    Text(L10n.text("File Version")).tag("file.")
                    Text(L10n.text("Screenshots")).tag("capture.")
                    Text(L10n.text("Sources")).tag("reference.")
                    Text(L10n.text("AI Activity and Notes")).tag("ai.")
                    Text(L10n.text("Gaps")).tag("coverage.")
                }.labelsHidden().frame(width: 112)
                Picker(L10n.text("Session"), selection: $store.position.session) {
                    Text(L10n.text("All Sessions")).tag("")
                    ForEach(project.events.reversed().filter { $0.kind == "session.started" && $0.session != nil }) { event in
                        Text(event.time.formatted(date: .numeric, time: .standard)).tag(event.session?.uuidString ?? "")
                    }
                }.labelsHidden().frame(width: 146)
                Toggle(L10n.text("Include index entries"), isOn: $store.position.showIndex)
                    .toggleStyle(.checkbox)
                    .font(.caption)
                    .fixedSize()
                Button(L10n.text("AI Use…")) { store.openActivity() }.fixedSize()
            }.padding(.horizontal, 18).padding(.vertical, 12)
            Divider()
            if groups.isEmpty {
                ContentUnavailableView(L10n.text("No events"), systemImage: "clock")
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
                        if limit < events.count { Button(L10n.text("Load Earlier Events")) { limit += 250 } }
                    }.listStyle(.inset).scrollContentBackground(.hidden)
                        .task(id: store.focusEvent) {
                            guard let target = store.focusEvent else {
                                if let expanded { scroll.scrollTo(expanded, anchor: .center) }
                                return
                            }
                            let id = "event-\(target)"
                            if let i = events.firstIndex(where: { $0.id == id || $0.batchItems.contains { $0.id == target } }) {
                                limit = max(limit, i + 1)
                            }
                            await Task.yield()
                            guard !Task.isCancelled, store.focusEvent == target else { return }
                            if let entry = events.first(where: { $0.id == id || $0.batchItems.contains { $0.id == target } }) {
                                scroll.scrollTo(entry.id, anchor: .center)
                                if expanded != entry.id { expand(entry) }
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
        result = nil
    }

    @ViewBuilder private func inlinePreview(_ item: HistoryItem) -> some View {
        let request = VersionQuery(folder: store.folder, key: String(item.id))
        Group {
            if let result, result.query == request {
                if result.rows.isEmpty {
                    Text(result.summary).foregroundStyle(.secondary).lineLimit(4).textSelection(.enabled)
                } else {
                    if !item.parent.isEmpty { ChangeCounts(totals: result.totals) }
                    ForEach(Array(result.rows.prefix(8).enumerated()), id: \.offset) { _, row in
                        ParagraphView(row: row).lineLimit(6).textSelection(.enabled)
                    }
                    if result.rows.count > 8 {
                        Text(L10n.text("More paragraphs · %@", result.rows.count - 8)).font(.caption).foregroundStyle(.secondary)
                    }
                }
            } else {
                ProgressView().controlSize(.small)
            }
        }.task(id: request) {
            if let next = await request.load(), expanded == "event-\(item.id)", request.folder == store.folder { result = next }
        }
    }

    private func row(_ entry: DisplayRow) -> some View {
        let iconName = entry.kind.hasPrefix("session.") ? "clock"
            : entry.kind.hasPrefix("reference.") ? "books.vertical"
            : RecordingEvidence.isGap(entry.kind) ? "exclamationmark.triangle"
            : entry.kind.hasPrefix("ai.") ? "sparkles"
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
                                Button(L10n.text("Show Version")) { store.show(item) }.buttonStyle(.borderless).font(.caption)
                            }
                        }
                    }
                }
                .padding(12)
                .background(StudioSurface.group, in: .rect(cornerRadius: 12))
                .padding(.leading, 92)
            } else if expanded == entry.id, let item = entry.entry {
                VStack(alignment: .leading, spacing: 7) {
                    if item.version { inlinePreview(item) }
                    HStack {
                        if item.kind.hasPrefix("reference.") && item.kind != "reference.removed" {
                            Button(L10n.text("Show Source")) { store.show(item) }
                        } else if !item.hash.isEmpty {
                            Button(item.parent.isEmpty ? L10n.text("Show Version…") : L10n.text("Compare Versions…")) { store.show(item) }
                            Button(L10n.text("Restore a Copy…")) { store.save(item) }
                        } else if ["ai.declared", "ai.note", "ai.visit"].contains(item.kind) {
                            Button(item.kind == "ai.visit" ? L10n.text("View and Explain…") : L10n.text("View and Edit…")) { store.editAI(item.id) }
                            if let id = item.kind == "ai.visit" ? item.id : store.snapshot.activity.note(item.id)?.statement.visit, id > 0 {
                                Button(L10n.text("Show Foreground Activity")) { store.openActivity(id) }
                            }
                        }
                    }
                }.frame(maxWidth: .infinity, alignment: .leading).padding(12).background(StudioSurface.group, in: .rect(cornerRadius: 12)).padding(.leading, 92)
            }
        }
    }

    private func label(_ entry: TimelineEntry) -> String {
        if let item = entry.entry { return item.title }
        if let label = RecordingEvidence.label(entry.kind) { return label }
        return switch entry.kind {
        case "session.interrupted": L10n.text("Last recording ended unexpectedly")
        case "capture.excluded": L10n.text("Skipped for privacy")
        case "capture.failed": L10n.text("Capture failed")
        case "capture.skipped": L10n.text("Similar frame skipped")
        case "capture.saved": entry.frame?.isIncluded == true ? L10n.text("Screenshot") : L10n.text("Excluded screenshot")
        case "capture.removedOriginalTime": L10n.text("Deleted screenshot · original capture time")
        case "session.started": L10n.text("Started recording")
        case "session.ended": L10n.text("Stopped recording")
        case "session.paused": L10n.text("Paused")
        case "session.resumed": L10n.text("Resumed")
        case "project.archived": L10n.text("Archived")
        case "project.restored": L10n.text("Restore")
        case "ai.declared", "ai.note": L10n.text("AI notes")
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
