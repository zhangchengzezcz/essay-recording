import SwiftUI
import PDFKit
import UniformTypeIdentifiers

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
    @State private var options = ReportSelection()
    @State private var data: ProcessReport.Pair?
    @State private var language = 0
    @State private var details = false
    @State private var loaded = false
    @State private var working = false
    @State private var error = ""
    @State private var chooser = 1
    @State private var includeHistory = false
    @State private var focused: Int64?
    @State private var feedback = ""
    @State private var editor: AIEditorTarget?
    @AppStorage("local.author") private var author = ""
    @Environment(\.dismiss) private var close

    private var activity: AIActivity { store.snapshot.activity }
    private var chosen: [ReportChoice] { options.notes.filter(\.selected) }
    private var extra: Int {
        let disclosed = Set(chosen.filter(\.time).compactMap { activity.note($0.id)?.statement.visit })
        return activity.appendix.filter { !disclosed.contains($0[0]) }.count
    }
    private var ready: Bool {
        !project.deletedTimestamps.isEmpty || !chosen.isEmpty || !options.versions.isEmpty || !options.sources.isEmpty || !options.screenshots.isEmpty ||
        !options.appendix.isEmpty || (options.sessions && (project.events.contains { $0.kind.hasPrefix("session.") }
            || store.snapshot.entries.contains { $0.kind.hasPrefix("coverage.") || ["ai.gap","ai.resumed"].contains($0.kind) }))
    }
    private var pair: Bool {
        let selected = store.snapshot.entries.filter { $0.version && options.versions.contains($0.id) }
        return selected.count == 2 && !selected[0].resource.isEmpty && selected[0].resource == selected[1].resource
    }

    private var selectedIDs: Set<Int64> { Set(chosen.map(\.id)) }
    private var reviewRows: [AIReviewRow] {
        let ids = selectedIDs
        return activity.review.filter { $0.current || includeHistory || ids.contains($0.note) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(data == nil ? project.title : L10n.text("Teacher’s PDF Preview"))
                        .font(.title2.bold()).lineLimit(1)
                    if data == nil {
                        Text(L10n.text("Screenshots %@/%@   ·   Deleted %@   ·   AI notes %@", options.screenshots.count, project.frames.count, project.deletedTimestamps.count, chosen.count))
                            .font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                    }
                }
                Spacer()
                if working { ProgressView().controlSize(.small) }
                if data == nil {
                    Button(L10n.text("Cancel")) { close() }.keyboardShortcut(.cancelAction).disabled(working)
                    Button(L10n.text("Preview Both Languages"), action: preview)
                        .modifier(PrimaryRecordingButton()).disabled(working || !ready)
                } else {
                    Picker(L10n.text("Language"), selection: $language) {
                        Text(verbatim: "中文").tag(0)
                        Text(verbatim: "English").tag(1)
                    }.labelsHidden().pickerStyle(.segmented).frame(width: 158)
                    Button(L10n.text("Edit Selection")) { data = nil }.keyboardShortcut(.cancelAction)
                    Button(L10n.text("Save Both PDFs…"), action: save).modifier(PrimaryRecordingButton())
                }
            }
            if let data {
                ReportPreview(data: language == 0 ? data.chinese : data.english).id(language).clipShape(.rect(cornerRadius: 12))
                Text(L10n.text("Both reports share the same material. Notes, excerpts and pictures stay in their original language."))
                    .font(.caption).foregroundStyle(.secondary)
            } else {
                HStack {
                    Picker(L10n.text("Student selection"), selection: $chooser) {
                        Text(L10n.text("AI Use")).tag(0)
                        Text(L10n.text("File Edits")).tag(1)
                        Text(L10n.text("Project Screenshots")).tag(3)
                        Text(L10n.text("References")).tag(2)
                    }.pickerStyle(.segmented).labelsHidden().frame(maxWidth: 530)
                    Spacer()
                    Button {
                        details.toggle()
                    } label: {
                        Label(L10n.text("Report Details"), systemImage: "slider.horizontal.3")
                    }.popover(isPresented: $details, arrowEdge: .bottom) {
                        settings.padding(18).frame(width: 332, height: 425)
                    }
                }.disabled(working)
                Group {
                    if chooser == 0 { review }
                    else {
                        if chooser == 1 && !options.versions.isEmpty {
                            HStack {
                                Text(L10n.text("Choose File Changes")).font(.headline)
                                Spacer()
                                Button(L10n.text("Clear Selection")) { options.versions.removeAll() }.buttonStyle(.borderless)
                            }
                        }
                        writing
                    }
                }.disabled(working)
                Divider()
                Text(footnote).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            if !error.isEmpty { Text(error).font(.callout).foregroundStyle(.red) }
        }
        .padding(22).frame(minWidth: 760, idealWidth: 870, maxWidth: 1160, minHeight: 500, idealHeight: 620, maxHeight: 960)
        .presentationBackground(StudioSurface.canvas)
        .sheet(item: $editor) { target in
            AIStatementEditor(store: store, project: project, target: target) { id, prior, include in
                options.saved(id, prior: prior, include: include, snapshot: store.snapshot)
                options.reviewSources(project, activity)
                focused = id
                if !include && prior > 0 && selectedIDs.contains(prior) {
                    feedback = L10n.text("The new revision is private. The earlier selection hasn’t changed.")
                } else { feedback = "" }
            }
        }
        .onAppear {
            guard !loaded else { return }
            options.selectSafeFrames(project, activity)
            for id in store.snapshot.prepared {
                options.saved(id, prior: 0, include: true, snapshot: store.snapshot)
            }
            chooser = activity.review.isEmpty ? 1 : 0
            focused = chosen.first?.id
            loaded = true
        }
        .onChange(of: options.versions) { if !pair { options.diffs = false } }
        .onChange(of: activity.protected) { options.reviewSources(project, activity) }
        .onChange(of: activity.appendix) {
            options.notes.removeAll { item in
                guard let note = activity.note(item.id) else { return true }
                return !activity.eligible(note)
            }
            if !options.appendix.isEmpty && options.appendix != activity.appendix {
                options.appendix = []
                error = L10n.text("Activity changed. Review the intervals again to include the appendix.")
            }
        }
    }

    private var footnote: String {
        if !feedback.isEmpty && chooser == 0 { return feedback }
        if !project.frames.isEmpty && activity.legacy_pictures {
            return L10n.text("Older notes don’t identify their original screenshots. Review project screenshots before sharing.")
        }
        if project.frames.contains(where: { activity.protects($0) }) {
            return L10n.text("Originals of chat pictures and their duplicates are off by default. Check each unmasked original separately.")
        }
        if !ready { return L10n.text("Choose a note, screenshot, version or source. You can also share just the writing process.") }
        if project.frames.isEmpty && project.deletedTimestamps.isEmpty {
            return L10n.text("Only selected material is shared. Foreground time alone does not establish AI use.")
        }
        return L10n.text("All remaining screenshots are selected by default. The report lists deletions, original capture times and overlaps with AI tool activity.")
    }

    private var settings: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 11) {
                Text(L10n.text("Report Details")).font(.headline)
                TextField(L10n.text("Work title (original name hidden)"), text: $options.alias)
                TextField(L10n.text("Byline (optional)"), text: $options.author)
                if !author.isEmpty { Button(L10n.text("Use My Name")) { options.author = author }.buttonStyle(.borderless) }
                Divider().padding(.vertical, 3)
                Text(L10n.text("Include")).font(.headline)
                Toggle(L10n.text("File names without paths"), isOn: $options.names)
                Toggle(L10n.text("Session times and gaps"), isOn: $options.sessions)
                Toggle(L10n.text("All identified foreground intervals"), isOn: Binding(get: { !options.appendix.isEmpty }, set: {
                    options.appendix = $0 ? activity.appendix : []
                })).disabled(activity.appendix.isEmpty)
                if !activity.appendix.isEmpty {
                    Text(L10n.text("Additional visits shown · %@. Includes tool names, times and confirmation status. Incorrect matches are excluded.", extra))
                        .font(.caption).foregroundStyle(options.appendix.isEmpty ? Color.secondary : Color.accentColor)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Divider().padding(.vertical, 3)
                Text(L10n.text("Hide text")).font(.headline)
                TextField(L10n.text("One term per line"), text: $options.redactions, axis: .vertical).lineLimit(2...5)
                Text(L10n.text("Redactions apply to report text only. Mask images in the note first.")).font(.caption).foregroundStyle(.secondary)
            }.padding(2).frame(maxWidth: .infinity, alignment: .leading)
        }
    }
    private var review: some View {
        let rows = reviewRows
        let current = rows.first { $0.id == focused } ?? rows.first { selectedIDs.contains($0.id) } ?? rows.first
        return HStack(alignment: .top, spacing: 18) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text(L10n.text("Student selection")).font(.headline)
                    Spacer()
                    Button { editor = AIEditorTarget() } label: { Image(systemName: "plus") }
                        .help(L10n.text("Add a Note Manually…")).accessibilityLabel(L10n.text("Add a Note Manually…"))
                }
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 5) {
                            ForEach(Array(rows.enumerated()), id: \.element.id) { i, row in
                                let previous = i > 0 ? rows[i - 1] : nil
                                if previous == nil || (row.visit == 0) != (previous?.visit == 0) ||
                                    (row.visit != 0 && previous?.tool != row.tool) {
                                    HStack {
                                        Text(row.visit == 0 ? L10n.text("Manual notes") : row.tool).font(.headline).lineLimit(1)
                                        Spacer()
                                        if row.visit != 0 {
                                            Text(AIVisit.duration(row.total_ms)).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                                        }
                                    }.padding(.top, 8).padding(.horizontal, 8)
                                }
                                visitButton(row, selected: row.id == current?.id).id(row.id)
                            }
                        }.padding(.trailing, 5)
                    }
                    .onAppear { if let id = current?.id { proxy.scrollTo(id) } }
                    .onChange(of: current?.id) { if let id = current?.id { proxy.scrollTo(id) } }
                }
                if activity.review.contains(where: { !$0.current }) {
                    Toggle(L10n.text("Show previous revisions"), isOn: $includeHistory).controlSize(.small)
                }
            }.frame(width: 228)
            Divider()
            if let row = current {
                let visit = activity.visit(row.visit)
                let note = activity.note(row.note)
                VStack(alignment: .leading, spacing: 12) {
                    HStack {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(row.name).font(.title3.bold()).lineLimit(1)
                            if let visit {
                                Text(visit.observation.interval + " · " + visit.observation.channel)
                                    .font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                            }
                        }
                        Spacer()
                        Button(note == nil ? L10n.text("Add Note…") : L10n.text("Revise…")) {
                            editor = AIEditorTarget(visit: visit, note: note)
                        }
                    }
                    if let note {
                        ScrollView {
                            ReportNoteRow(store: store, note: note, choice: choice(note.id))
                                .frame(maxWidth: .infinity, alignment: .leading).padding(.trailing, 8)
                        }.id(row.id)
                    } else {
                        ContentUnavailableView(L10n.text("Unconfirmed"), systemImage: "text.bubble",
                            description: Text(L10n.text("Confirm this visit or add a note. It won’t be shared automatically.")))
                    }
                }.frame(maxWidth: .infinity, alignment: .leading)
            } else {
                ContentUnavailableView {
                    Label(L10n.text("No notes to choose from"), systemImage: "text.bubble")
                } description: {
                    Text(L10n.text("Write a Markdown note or just add chat screenshots."))
                } actions: {
                    Button(L10n.text("Add a Note Manually…")) { editor = AIEditorTarget() }
                }
            }
        }
    }

    private func visitButton(_ row: AIReviewRow, selected: Bool) -> some View {
        let visit = activity.visit(row.visit)
        let note = activity.note(row.note)
        let marked = selectedIDs.contains(row.note)
        return Button {
            focused = row.id
            feedback = ""
        } label: {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 4) {
                    Text(visit?.observation.startLabel ?? row.name).font(.callout.weight(.medium)).lineLimit(1)
                    Spacer(minLength: 2)
                    if marked {
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(Color.accentColor)
                            .accessibilityLabel(L10n.text("Selected"))
                    }
                }
                HStack(spacing: 6) {
                    if let visit {
                        Text(visit.observation.channel)
                        Text(AIVisit.duration(visit.observation.ms)).lineLimit(1)
                        Spacer(minLength: 2)
                        Text(row.current ? AIVisit.state(note?.statement.status ?? "pending") : L10n.text("Earlier revision"))
                            .lineLimit(1).layoutPriority(1)
                    } else if let note {
                        Text(note.stamp).lineLimit(2)
                    }
                }.font(.caption).foregroundStyle(.secondary)
            }.padding(9).frame(maxWidth: .infinity, alignment: .leading)
                .background(selected ? Color.accentColor.opacity(0.13) : .clear, in: .rect(cornerRadius: 9))
                .contentShape(.rect)
        }.buttonStyle(.plain).accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func choice(_ id: Int64) -> Binding<ReportChoice> {
        Binding(get: { options.notes.first { $0.id == id } ?? ReportChoice(id: id) }, set: { value in
            if let i = options.notes.firstIndex(where: { $0.id == id }) { options.notes[i] = value }
            else { options.notes.append(value) }
        })
    }
    @ViewBuilder private var writing: some View {
        if chooser == 1 {
            Toggle(L10n.text("Show text changes between these two versions"), isOn: $options.diffs).disabled(!pair)
            Text(pair ? L10n.text("Shows additions, replacements and deletions between the selected versions.") : L10n.text("Lists the original version number and time. Choose two versions of one file to show text changes."))
                .font(.caption).foregroundStyle(.secondary)
        }
        if chooser == 3 {
            HStack {
                Button(L10n.text("Select All")) { options.selectSafeFrames(project, activity) }
                Button(L10n.text("Deselect")) { options.screenshots.removeAll(); options.approvedOriginals.removeAll() }
                Spacer()
                Text(L10n.text("Independent of video and storyboard selections")).font(.caption).foregroundStyle(.secondary)
            }
        }
        let versions = store.snapshot.entries.filter(\.version)
        List {
            if chooser == 1 {
                ForEach(versions) { v in
                    Toggle(v.displayName + "  ·  " + v.versionTimestamp, isOn: member(v.id, in: $options.versions))
                }
            } else if chooser == 2 {
                ForEach(store.snapshot.sources) { s in Toggle(s.formatted, isOn: member(s.id, in: $options.sources)) }
            } else {
                ForEach(project.sortedFrames) { f in
                    HStack {
                        let original = activity.protects(f)
                        Toggle(isOn: Binding(get: { options.screenshots.contains(f.id) }, set: { include in
                            if include {
                                options.screenshots.insert(f.id)
                                if original { options.approvedOriginals.insert(f.id) }
                            } else {
                                options.screenshots.remove(f.id)
                                options.approvedOriginals.remove(f.id)
                            }
                        })) {
                            VStack(alignment: .leading) {
                                Text(f.capturedAt.formatted(date: .numeric, time: .standard))
                                if original { Text(L10n.text("Share original without chat masks")).font(.caption).foregroundStyle(.orange) }
                            }
                        }
                        Spacer()
                        if let folder = store.folder {
                            AIThumbnail(folder: folder, frame: f)
                        }
                    }
                }
            }
        }.listStyle(.inset).scrollContentBackground(.hidden)
        .overlay {
            if (chooser == 1 && versions.isEmpty) || (chooser == 2 && store.snapshot.sources.isEmpty) || (chooser == 3 && project.sortedFrames.isEmpty) {
                ContentUnavailableView(["",L10n.text("No document versions"),L10n.text("No references"),L10n.text("No selected screenshots")][chooser], systemImage: "doc")
            }
        }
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
        let settings = options
        Task {
            defer { working = false }
            do { data = try await ProcessReport.pair(project, folder: folder, options: settings) }
            catch { self.error = error.localizedDescription }
        }
    }
    private func save() {
        guard let data else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.pdf]
        panel.nameFieldStringValue = chosen.isEmpty && options.appendix.isEmpty ? L10n.text("Writing process report.pdf") : L10n.text("Writing process and AI use.pdf")
        panel.message = L10n.text("Two files will use this name with “-中文.pdf” and “-English.pdf”. Existing files are kept.")
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do { let urls = try data.save(url); close(); NSWorkspace.shared.activateFileViewerSelecting(urls) }
        catch { self.error = error.localizedDescription }
    }
}

private struct ReportNoteRow: View {
    let store: HistoryStore
    let note: AINote
    @Binding var choice: ReportChoice
    @State private var preview: ReportDocument?
    @State private var previewError = ""

    var body: some View {
        let s = note.statement
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                Text(AIVisit.state(s.status)).font(.headline)
                Text(note.current ? note.stamp : L10n.text("Previous revision · ") + note.stamp).font(.caption).foregroundStyle(.secondary)
                Spacer()
            }
            if s.hasText {
                Toggle(L10n.text("Student note") + (s.purpose.isEmpty ? "" : " · " + AIStatement.purposeName(s.purpose)), isOn: $choice.text)
                if !s.markdown.isEmpty {
                    LazyVStack(alignment: .leading, spacing: 6) {
                        if let preview {
                            if preview.blocks.isEmpty { Text(L10n.text("No text to preview")).foregroundStyle(.secondary) }
                            ForEach(preview.blocks.indices, id: \.self) { index in
                                StatementBlock(block: preview.blocks[index])
                            }
                        } else if !previewError.isEmpty {
                            Text(previewError).foregroundStyle(.secondary)
                        } else {
                            ProgressView().controlSize(.small)
                        }
                    }.font(.callout).lineSpacing(3).padding(.leading, 21).textSelection(.enabled)
                        .task(id: note.id) {
                            guard let folder = store.folder else { previewError = L10n.text("No text to preview"); return }
                            do {
                                let report = try await HistoryEngine.shared.run(folder, "ai-preview", s.markdown).report
                                if !Task.isCancelled { preview = report }
                            } catch { previewError = error.localizedDescription }
                        }
                }
            }
            if let visit = store.snapshot.activity.visit(s.visit) {
                Toggle(L10n.text("Foreground interval · ") + visit.observation.interval, isOn: $choice.time)
            }
            if let v = store.snapshot.entries.first(where: { $0.id == s.version }) {
                Toggle(L10n.text("Linked version · ") + v.versionTimestamp, isOn: $choice.version)
            }
            if !s.excerpt.isEmpty {
                Toggle(L10n.text("Selected excerpt"), isOn: $choice.excerpt)
                Text(verbatim: s.excerpt).font(.callout).fixedSize(horizontal: false, vertical: true).foregroundStyle(.secondary).padding(.leading, 21)
            }
            if let source = store.snapshot.sources.first(where: { $0.id == s.source }) {
                Toggle(L10n.text("Linked source · ") + source.formatted, isOn: $choice.source)
            }
            if !note.images.isEmpty, let folder = store.folder {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 126), alignment: .leading)], alignment: .leading, spacing: 8) {
                    ForEach(Array(note.images.enumerated()), id: \.element) { index, id in
                        Toggle(isOn: Binding(get: { choice.images.contains(id) }, set: { included in
                            if included { choice.images.insert(id) } else { choice.images.remove(id) }
                        })) {
                            VStack(alignment: .leading, spacing: 3) {
                                AIThumbnail(folder: folder, imageID: id)
                                Text(L10n.text("Chat screenshot %@", index+1)).font(.caption)
                            }
                        }
                    }
                }
            }
        }.padding(.vertical, 5)
    }
}
