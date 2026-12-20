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

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(data == nil ? L10n.text("Project Report") : L10n.text("Teacher’s PDF Preview")).font(.title2.bold())
                if data != nil {
                    Picker(L10n.text("Language"), selection: $language) {
                        Text("中文").tag(0)
                        Text("English").tag(1)
                    }.labelsHidden().pickerStyle(.segmented).frame(width: 172)
                }
                Spacer()
                if working { ProgressView().controlSize(.small) }
                Button(L10n.text("Cancel")) { close() }.keyboardShortcut(.cancelAction).disabled(working)
                if data == nil {
                    Button(L10n.text("Preview Both Languages"), action: preview).modifier(PrimaryRecordingButton()).disabled(working || !ready)
                } else {
                    Button(L10n.text("Edit Selection")) { data = nil }
                    Button(L10n.text("Save Both PDFs…"), action: save).modifier(PrimaryRecordingButton())
                }
            }
            if let data {
                ReportPreview(data: language == 0 ? data.chinese : data.english).id(language).clipShape(.rect(cornerRadius: 12))
                Text(L10n.text("Both reports share the same material. Notes, excerpts and pictures stay in their original language.")).font(.caption).foregroundStyle(.secondary)
            } else {
                HStack {
                    VStack(alignment: .leading, spacing: 5) {
                        Text(project.title).font(.headline).lineLimit(1)
                        Text(L10n.text("Screenshots %@/%@   ·   Deleted %@   ·   AI notes %@", options.screenshots.count, project.frames.count, project.deletedTimestamps.count, chosen.count))
                            .font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button(details ? L10n.text("Back to File Edits") : L10n.text("Other Materials and Privacy…")) { details.toggle(); chooser = details ? 0 : 1 }
                }.padding(14).background(StudioSurface.group, in: .rect(cornerRadius: 12))
                if details {
                    HStack(alignment: .top, spacing: 16) {
                        settings.frame(width: 235)
                        Divider()
                        VStack(alignment: .leading, spacing: 10) {
                            Picker(L10n.text("Optional Materials"), selection: $chooser) {
                                Text(L10n.text("AI notes in report")).tag(0)
                                Text(L10n.text("References")).tag(2)
                                Text(L10n.text("Project Screenshots")).tag(3)
                            }.labelsHidden().pickerStyle(.segmented)
                            if chooser == 0 { notes }
                            else { writing }
                        }.frame(maxWidth: .infinity)
                    }.disabled(working)
                } else {
                    HStack {
                        Text(L10n.text("Choose File Changes")).font(.headline)
                        Spacer()
                        if !options.versions.isEmpty { Button(L10n.text("Clear Selection")) { options.versions.removeAll() }.buttonStyle(.borderless) }
                    }
                    writing.disabled(working)
                }
                Divider()
                Text(ready ? L10n.text("All remaining screenshots are selected by default. The report lists deletions, original capture times and overlaps with AI tool activity.") : L10n.text("Choose a note, screenshot, version or source. You can also share just the writing process."))
                    .foregroundStyle(.secondary).font(.callout)
            }
            if !error.isEmpty { Text(error).font(.callout).foregroundStyle(.red) }
        }
        .padding(22).frame(minWidth: 740, idealWidth: 855, maxWidth: 1160, minHeight: 490, idealHeight: 616, maxHeight: 960)
        .presentationBackground(StudioSurface.canvas)
        .sheet(item: $editor) { AIStatementEditor(store: store, project: project, target: $0) }
        .onAppear {
            if !loaded {
                options.screenshots = Set(project.frames.map(\.id))
                appendPrepared(store.snapshot.prepared)
                loaded = true
            }
        }
        .onChange(of: store.snapshot.prepared) { old, new in
            let removed = Set(old).subtracting(new)
            options.notes.removeAll { removed.contains($0.id) }
            appendPrepared(new.filter { !old.contains($0) })
        }
        .onChange(of: options.versions) { if !pair { options.diffs = false } }
        .onChange(of: activity.appendix) {
            if !options.appendix.isEmpty && options.appendix != activity.appendix {
                options.appendix = []
                error = L10n.text("Activity changed. Review the intervals again to include the appendix.")
            }
        }
    }

    private func appendPrepared(_ ids: [Int64]) {
        for id in ids where !options.notes.contains(where: { $0.id == id }) {
            guard let note = activity.note(id), activity.eligible(note) else { continue }
            let s = note.statement
            options.notes.append(ReportChoice(id: id, text: s.hasText, time: s.visit > 0, version: s.version > 0,
                source: store.snapshot.sources.contains { $0.id == s.source }, excerpt: !s.excerpt.isEmpty, images: Set(note.images)))
        }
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
    private var notes: some View {
        let displayed = activity.notes.filter { n in
            activity.eligible(n) && (n.current || includeHistory || chosen.contains { $0.id == n.id })
        }
        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Toggle(L10n.text("Show previous revisions"), isOn: $includeHistory).controlSize(.small)
                Spacer()
                Button(L10n.text("Add Note…")) { editor = AIEditorTarget() }
            }
            if displayed.isEmpty {
                ContentUnavailableView(L10n.text("No notes to choose from"), systemImage: "text.bubble",
                    description: Text(L10n.text("Write a Markdown note or just add chat screenshots.")))
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 12) {
                        ForEach(displayed) { note in
                            ReportNoteRow(store: store, note: note, choice: choice(note.id), edit: {
                                editor = AIEditorTarget(visit: activity.visit(note.statement.visit), note: note)
                            })
                            Divider()
                        }
                    }
                }
            }
        }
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
                Button(L10n.text("Select All")) { options.screenshots = Set(project.frames.map(\.id)) }
                Button(L10n.text("Deselect")) { options.screenshots.removeAll() }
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
                        Toggle(f.capturedAt.formatted(date: .numeric, time: .standard), isOn: member(f.id, in: $options.screenshots))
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
    let edit: () -> Void
    var body: some View {
        let s = note.statement
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                Text(note.name).font(.headline)
                Text(note.current ? note.stamp : L10n.text("Previous revision · ") + note.stamp).font(.caption).foregroundStyle(.secondary)
                Spacer()
                Button(L10n.text("Revise…"), action: edit).buttonStyle(.borderless)
            }
            if s.hasText {
                Toggle(L10n.text("Student note") + (s.purpose.isEmpty ? "" : " · " + AIStatement.purposeName(s.purpose)), isOn: $choice.text)
                Text(s.markdown.isEmpty ? AIVisit.state(s.status) : s.markdown).lineLimit(3)
                    .font(.callout).foregroundStyle(.secondary).padding(.leading, 21)
            }
            if let visit = store.snapshot.activity.visit(s.visit) {
                Toggle(L10n.text("Foreground interval · ") + visit.observation.interval, isOn: $choice.time)
            }
            if let v = store.snapshot.entries.first(where: { $0.id == s.version }) {
                Toggle(L10n.text("Linked version · ") + v.versionTimestamp, isOn: $choice.version)
            }
            if !s.excerpt.isEmpty {
                Toggle(L10n.text("Selected excerpt"), isOn: $choice.excerpt)
                Text(s.excerpt).font(.callout).lineLimit(3).foregroundStyle(.secondary).padding(.leading, 21)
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
