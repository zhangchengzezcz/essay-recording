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
    @State private var language = WritingProcessController.isChinese ? 0 : 1
    @State private var details = false
    @State private var loaded = false
    @State private var working = false
    @State private var error = ""
    @State private var chooser = 4
    @State private var omissionRows = [ReportOmission]()
    @State private var explaining = false
    @State private var explainingGaps = false
    @State private var includeHistory = false
    @State private var focused: Int64?
    @State private var feedback = ""
    @State private var editor: AIEditorTarget?
    @AppStorage("local.author") private var author = ""
    @Environment(\.dismiss) private var close

    private var activity: AIActivity { store.snapshot.activity }
    private var chosen: [ReportChoice] { options.notes.filter(\.selected) }
    private var ready: Bool {
        loaded && (!project.deletedTimestamps.isEmpty || !project.events.isEmpty ||
         !project.frames.isEmpty || !store.snapshot.entries.isEmpty)
    }
    private var pair: Bool {
        var seen = Set<String>()
        return store.snapshot.entries.contains { $0.version && options.versions.contains($0.id) &&
            !$0.resource.isEmpty && !seen.insert($0.resource).inserted }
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

                }
                Spacer()
                if working { ProgressView().controlSize(.small) }
                if data == nil {
                    Button(L10n.text("Cancel")) { close() }.keyboardShortcut(.cancelAction).disabled(working)
                    Button(L10n.text("Preview Both Languages")) { preview() }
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
                    if chooser == 4 {
                        Text(L10n.text("Sharing scope")).font(.headline)
                    } else {
                        Button { chooser = 4 } label: {
                            Label(L10n.text("Back to overview"), systemImage: "chevron.left")
                        }.buttonStyle(.borderless)
                    }
                    Spacer()
                    if chooser == 4 && hasExceptions {
                        Button(L10n.text("Restore All")) { restoreAll() }.buttonStyle(.borderless)
                    }
                    Button {
                        details.toggle()
                    } label: {
                        Label(L10n.text("Report Details"), systemImage: "slider.horizontal.3")
                    }.popover(isPresented: $details, arrowEdge: .bottom) {
                        settings.padding(18).frame(width: 332, height: 425)
                    }
                }.disabled(working)
                Group {
                    if chooser == 4 { overview }
                    else if chooser == 0 { review }
                    else {
                        if chooser == 1 {
                            HStack {
                                Text(L10n.text("Choose File Changes")).font(.headline)
                                Spacer()
                                Button(L10n.text("Select All")) { options.versions = Set(store.snapshot.entries.filter(\.version).map(\.id)) }.buttonStyle(.borderless)
                                Button(L10n.text("Clear Selection")) { options.versions.removeAll() }.buttonStyle(.borderless)
                            }
                        }
                        writing
                    }
                }.disabled(working)
                if (hasExceptions || !options.redactions.isEmpty), !options.reasons.isEmpty {
                    Button(L10n.text("Review omission reasons")) { preview(review: true) }
                        .buttonStyle(.borderless).disabled(working)
                }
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
            options = .all(project, snapshot: store.snapshot)
            focused = chosen.first?.id
            if let folder = store.folder {
                for (key, value) in RecordingEvidence.savedGapReasons(folder) {
                    let full = "gap:" + key
                    if options.reasons[full]?.isEmpty != false { options.reasons[full] = value }
                }
            }
            loaded = true
        }
        .sheet(isPresented: $explaining) {
            OmissionReasons(rows: omissionRows, reasons: $options.reasons) {
                explaining = false
                preview()
            }
        }
        .sheet(isPresented: $explainingGaps) {
            GapReasonSheet(rows: gapRows, reasons: $options.reasons) {
                if let folder = store.folder {
                    var updates = [String: String]()
                    for (key, value) in options.reasons where key.hasPrefix("gap:") {
                        updates[String(key.dropFirst(4))] = value
                    }
                    RecordingEvidence.savedGapReasons(folder, updating: updates)
                }
                explainingGaps = false
                preview()
            }
        }
        .onChange(of: activity.protected) { options.reviewSources(project, activity) }
        .onChange(of: activity.appendix) { previous, current in
            options.notes.removeAll { item in
                guard let note = activity.note(item.id) else { return true }
                return !activity.eligible(note)
            }
            if previous != current {
                let included = Set(options.appendix.compactMap(\.first))
                options.appendix = current.filter { included.contains($0[0]) }
                error = L10n.text("Activity changed. Review the updated intervals.")
            }
        }
    }

    private var gapRows: [RecordingEvidence.GapRow] {
        RecordingEvidence.gapRows(project, entries: store.snapshot.entries).filter {
            $0.needs_reason || !(options.reasons["gap:" + $0.key] ?? "").isEmpty
        }
    }

    private var footnote: String {
        if !feedback.isEmpty && chooser == 0 { return feedback }
        if chooser == 3 && project.frames.contains(where: { activity.protects($0) }) {
            return L10n.text("Protected originals and duplicate frames stay private. Only the masked copies are included.")
        }
        return L10n.text("All shareable evidence starts selected. Explain each omission before preview. Gaps are always listed.")
    }

    private var hasExceptions: Bool {
        let snapshot = store.snapshot
        if !options.includeApps || !options.sessions || !options.names || !options.diffs ||
            options.appendix != activity.appendix || options.versions.count != snapshot.entries.filter(\.version).count ||
            options.sources.count != snapshot.sources.count ||
            options.screenshots.count != project.frames.filter({ !activity.protects($0) }).count { return true }
        return snapshot.prepared.contains { id in
            guard let n = activity.note(id), activity.eligible(n) else { return false }
            guard let item = options.notes.first(where: { $0.id == id }) else { return true }
            let s = n.statement
            return (s.hasText && !item.text) ||
                (s.source > 0 && !item.source) || (s.version > 0 && !item.version) ||
                (!s.excerpt.isEmpty && !item.excerpt) || item.images.count < n.images.count
        }
    }

    private func restoreAll() {
        let previous = options
        options = .all(project, snapshot: store.snapshot)
        options.author = previous.author
        options.alias = previous.alias
        // Restoring a selection never cancels text masks or publishes a private revision.
        options.redactions = previous.redactions
        options.reasons = previous.reasons
        omissionRows.removeAll()
        error = ""
    }

    private var overview: some View {
        let gaps = project.events.filter { RecordingEvidence.isGap($0.kind) }.count +
            store.snapshot.entries.filter { RecordingEvidence.isGap($0.kind) }.count
        let missing = activity.visits.filter { $0.needsReason }.count
        let protected = project.frames.filter { activity.protects($0) }.count
        return ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                VStack(spacing: 0) {
                    reviewSection("text.bubble", L10n.text("AI activity and notes"),
                        L10n.text("%@ intervals, %@ notes", options.appendix.count, chosen.count), 0)
                    Divider().padding(.leading, 46)
                    reviewSection("doc.on.doc", L10n.text("File Edits"),
                        L10n.text("%@ of %@ versions", options.versions.count, store.snapshot.entries.filter(\.version).count), 1)
                    Divider().padding(.leading, 46)
                    reviewSection("photo.on.rectangle", L10n.text("Project Screenshots"),
                        L10n.text("%@ included, %@ protected, %@ deleted", options.screenshots.count, protected, project.deletedTimestamps.count), 3)
                    Divider().padding(.leading, 46)
                    reviewSection("books.vertical", L10n.text("References"),
                        L10n.text("%@ of %@ references", options.sources.count, store.snapshot.sources.count), 2)
                }.background(StudioSurface.group, in: .rect(cornerRadius: 13))
                HStack {
                    Label(L10n.text("Coverage and gaps"), systemImage: "clock.badge.exclamationmark").font(.headline)
                }.padding(.top, 4)
                if missing > 0 {
                    Button {
                        if let v = activity.visits.first(where: { $0.needsReason }) {
                            focused = activity.review.first { $0.visit == v.id && $0.current }?.id
                        }
                        chooser = 0
                    } label: {
                        Label(L10n.text("Reason not provided for %@ visits", missing), systemImage: "exclamationmark.circle")
                            .foregroundStyle(.red)
                    }.buttonStyle(.plain)
                }
                HStack {
                    Text(L10n.text("%@ recording sessions, %@ gap notices", project.events.filter { $0.kind == "session.started" }.count, gaps))
                    if !options.sessions || !options.includeApps { Text(L10n.text("Some details excluded")).foregroundStyle(.orange) }
                }.font(.callout)
                if let overview = RecordingEvidence.overview(project, entries: store.snapshot.entries) {
                    Text(overview).font(.callout.monospacedDigit()).fixedSize(horizontal: false, vertical: true)
                }
                if !gapRows.isEmpty {
                    Button { explainingGaps = true } label: {
                        Label(L10n.text("Gap reasons"), systemImage: "text.badge.plus")
                    }.buttonStyle(.borderless)
                }
                Text(L10n.text("Foreground time is context only. An unrecorded interval says nothing about AI use. Private drafts stay local."))
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }.padding(4).frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private func reviewSection(_ icon: String, _ title: String, _ detail: String, _ index: Int) -> some View {
        Button { chooser = index } label: {
            HStack(spacing: 10) {
                Image(systemName: icon).frame(width: 24).foregroundStyle(Color.accentColor)
                Text(title).fontWeight(.medium)
                Spacer()
                Text(detail).foregroundStyle(.secondary).monospacedDigit()
                Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
            }.padding(.horizontal, 14).padding(.vertical, 13).contentShape(.rect)
        }.buttonStyle(.plain)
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
                Toggle(L10n.text("Session details"), isOn: $options.sessions)
                Toggle(L10n.text("Foreground app switches"), isOn: $options.includeApps)
                Toggle(L10n.text("All identified foreground intervals"), isOn: Binding(get: { !options.appendix.isEmpty && options.appendix == activity.appendix }, set: {
                    options.appendix = $0 ? activity.appendix : []
                })).disabled(activity.appendix.isEmpty)
                if !activity.appendix.isEmpty {
                    Text(L10n.text("%@ of %@ intervals. Review individual visits in AI activity and notes.", options.appendix.count, activity.appendix.count))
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
                    Text(L10n.text("AI activity and notes")).font(.headline)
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
                    if let visit {
                        Toggle(L10n.text("Include this foreground interval"), isOn: Binding(
                            get: { options.appendix.contains([visit.id, visit.note]) },
                            set: { enabled in
                                var ids = Set(options.appendix.compactMap(\.first))
                                if enabled { ids.insert(visit.id) } else { ids.remove(visit.id) }
                                options.appendix = activity.appendix.filter { ids.contains($0[0]) }
                            }))
                    }
                    if let note {
                        ScrollView {
                            ReportNoteRow(store: store, note: note, choice: choice(note.id))
                                .frame(maxWidth: .infinity, alignment: .leading).padding(.trailing, 8)
                        }.id(row.id)
                    } else {
                        VStack(spacing: 12) {
                            Spacer()
                            Text(L10n.text("Potentially relevant, not a conclusion")).font(.headline)
                            Text(L10n.text("Reason not provided")).foregroundStyle(.red)
                            Spacer()
                        }.frame(maxWidth: .infinity)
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
                    if marked || options.appendix.contains(where: { $0.first == visit?.id }) {
                        Image(systemName: "checkmark.circle.fill").foregroundStyle(Color.accentColor)
                            .accessibilityLabel(L10n.text("Selected"))
                    }
                }
                HStack(spacing: 6) {
                    if let visit {
                        Text(visit.observation.channel)
                        Text(AIVisit.duration(visit.observation.ms)).lineLimit(1)
                        Spacer(minLength: 2)
                        Text(row.current ? (visit.needsReason ? L10n.text("Reason not provided") : AIVisit.state(note?.statement.status ?? "pending")) : L10n.text("Earlier revision"))
                            .foregroundStyle(visit.needsReason ? Color.red : Color.secondary)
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
            Toggle(L10n.text("Show text changes between selected versions"), isOn: $options.diffs).disabled(!pair)
            Text(pair ? L10n.text("Each file is compared in version order.") : L10n.text("Select at least two versions of a file to compare changes."))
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
                                if original { Text(L10n.text("Protected original")).font(.caption).foregroundStyle(.orange) }
                            }
                        }.disabled(original)
                        Spacer()
                        if !original, let folder = store.folder {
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
    private func preview(review: Bool = false) {
        guard let folder = store.folder else { return }
        error = ""
        working = true
        let settings = options
        Task {
            defer { working = false }
            do {
                let scope = try await HistoryEngine.shared.request(folder, "report-scope", settings.material(project))
                omissionRows = scope.omissions
                if (review && !omissionRows.isEmpty) || omissionRows.contains(where: { !OmissionReasons.valid(settings.reasons[$0.key] ?? "") }) {
                    explaining = true
                    return
                }
                data = try await ProcessReport.pair(project, folder: folder, options: settings)
            }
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

private struct GapReasonSheet: View {
    let rows: [RecordingEvidence.GapRow]
    @Binding var reasons: [String: String]
    let save: () -> Void
    @Environment(\.dismiss) private var dismiss
    private func binding(_ key: String) -> Binding<String> {
        let full = "gap:" + key
        return Binding(get: { reasons[full] ?? "" }, set: { reasons[full] = $0 })
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L10n.text("Gap reasons")).font(.title2.bold())
            Text(L10n.text("Observed gaps and recovery times stay in the report. Explanations are added beside them; required missing reasons are marked in red."))
                .foregroundStyle(.secondary).font(.callout).fixedSize(horizontal: false, vertical: true)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 14) {
                    ForEach(rows) { row in
                        let value = reasons["gap:" + row.key] ?? ""
                        VStack(alignment: .leading, spacing: 5) {
                            Text(row.label).font(.headline)
                            Text(row.detail).font(.caption).foregroundStyle(.secondary)
                            if row.needs_reason && value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                Text(L10n.text("Reason not provided")).font(.caption.weight(.semibold)).foregroundStyle(.red)
                            }
                            TextField(L10n.text("Reason for this gap"), text: binding(row.key), axis: .vertical)
                                .lineLimit(1...4).textFieldStyle(.roundedBorder)
                        }
                    }
                }.padding(4)
            }
            HStack {
                Button(L10n.text("Done")) { dismiss() }.keyboardShortcut(.cancelAction)
                Spacer()
                Button(L10n.text("Save and Preview"), action: save).modifier(PrimaryRecordingButton())
                    .disabled(rows.contains { (reasons["gap:" + $0.key] ?? "").unicodeScalars.count > 500 })
            }
        }.padding(22).frame(width: 600, height: 490)
    }
}

private struct OmissionReasons: View {
    let rows: [ReportOmission]
    @Binding var reasons: [String:String]
    let proceed: () -> Void
    @Environment(\.dismiss) private var dismiss
    static func valid(_ value: String) -> Bool {
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.unicodeScalars.count <= 500 && trimmed.rangeOfCharacter(from: .alphanumerics) != nil
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(L10n.text("Omission reasons")).font(.title2.bold())
            Text(L10n.text("Write a separate reason for each omission. Teachers see these reasons in both PDFs. Leave out confidential details."))
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 14) {
                    ForEach(rows) { row in
                        VStack(alignment: .leading, spacing: 6) {
                            Text(row.title).font(.headline)
                            TextField(L10n.text("Reason for omitting this item"), text: Binding(
                                get: { reasons[row.key] ?? "" }, set: { reasons[row.key] = $0 }
                            ), axis: .vertical).lineLimit(2...5).textFieldStyle(.roundedBorder)
                            if (reasons[row.key] ?? "").unicodeScalars.count > 500 {
                                Text(L10n.text("Use up to 500 characters.")).foregroundStyle(.red).font(.caption)
                            }
                        }
                    }
                }.padding(4)
            }
            HStack {
                Button(L10n.text("Edit Selection")) { dismiss() }.keyboardShortcut(.cancelAction)
                Spacer()
                Button(L10n.text("Preview Both Languages"), action: proceed)
                    .modifier(PrimaryRecordingButton()).disabled(rows.contains { !Self.valid(reasons[$0.key] ?? "") })
            }
        }.padding(22).frame(width: 570, height: 440)
    }
}
