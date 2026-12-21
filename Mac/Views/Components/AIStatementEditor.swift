import SwiftUI
import CryptoKit
import UniformTypeIdentifiers

struct AIStatementEditor: View {
    let store: HistoryStore
    let project: WritingProject
    let target: AIEditorTarget
    let didSave: (Int64, Int64, Bool) -> Void
    @State private var draft: AIDraft
    @State private var work = false
    @State private var preview = false
    @State private var page = 0
    @State private var rendered = ReportDocument()
    @State private var error = ""
    @State private var crop: Crop?
    @State private var showFrames = false
    @State private var showParagraphs = false
    @State private var discard = false
    @Environment(\.dismiss) private var dismiss
    private struct Crop: Identifiable { let id: Int }
    private var s: AIStatement { draft.statement }
    private var versions: [HistoryItem] { store.snapshot.entries.filter(\.version) }
    private var visit: AIVisit? { target.visit ?? store.snapshot.activity.visit(s.visit) }
    private var valid: Bool {
        s.visit != 0 || s.status == "none" || !draft.pictures.isEmpty ||
            (!s.markdown.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && s.markdown != AIStatement.template)
    }

    init(store: HistoryStore, project: WritingProject, target: AIEditorTarget,
         didSave: @escaping (Int64, Int64, Bool) -> Void = { _, _, _ in }) {
        self.didSave = didSave
        self.store = store
        self.project = project
        self.target = target
        var value = target.draft
        if value.statement.source != 0 && !store.snapshot.sources.contains(where: { $0.id == value.statement.source }) { value.statement.source = 0 }
        _draft = State(initialValue: value)
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(target.note == nil ? L10n.text("Add AI Use Note") : L10n.text("Edit AI Use Note")).font(.title2.bold())
                Spacer()
                if work { ProgressView().controlSize(.small) }
                Button(L10n.text("Cancel")) { if draft == target.draft { dismiss() } else { discard = true } }
                    .keyboardShortcut(.cancelAction).disabled(work)
                Button(L10n.text("Save Only")) { save(false) }.disabled(work || !valid)
                if s.status != "mistake" {
                    Button(L10n.text("Save and Add to Report")) { save(true) }.modifier(PrimaryRecordingButton()).disabled(work || !valid)
                }
            }
            if let visit {
                HStack {
                    Text(visit.observation.tool).font(.headline)
                    Text(visit.observation.channel + " · " + visit.observation.interval + L10n.text(" · Foreground ") + AIVisit.duration(visit.observation.ms))
                        .font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                }
            }
            HStack {
                if s.visit == 0 {
                    TextField(L10n.text("Tool name (optional)"), text: $draft.statement.tool)
                        .disabled(s.status == "none")
                }
                Picker(L10n.text("Status"), selection: $draft.statement.status) {
                    ForEach(s.visit == 0 ? ["manual","used","none"] : ["pending","used","browsed","mistake"], id: \.self) {
                        Text(AIVisit.state($0)).tag($0)
                    }
                }.labelsHidden().frame(width: 145)
                Picker(L10n.text("Purpose"), selection: $draft.statement.purpose) {
                    Text(L10n.text("Unspecified")).tag("")
                    ForEach(AIStatement.purposes, id: \.self) { Text(AIStatement.purposeName($0)).tag($0) }
                }.frame(width: 183).disabled(s.status == "none" || s.status == "mistake")
            }
            if s.status == "mistake" {
                Text(L10n.text("Incorrect matches stay on this device for correction in Activity. This visit, note and its pictures will be excluded from reports."))
                    .foregroundStyle(.secondary).font(.callout)
            } else if s.status == "none" {
                Text(L10n.text("Only you can make this statement. Remove the tool, purpose and chat pictures first.")).font(.callout).foregroundStyle(.secondary)
                if !s.tool.isEmpty || !s.purpose.isEmpty {
                    Button(L10n.text("Clear Tool and Purpose")) { draft.statement.tool = ""; draft.statement.purpose = "" }
                }
            }
            Picker("", selection: $page) {
                Text(L10n.text("Student note")).tag(0)
                Text(draft.pictures.isEmpty ? L10n.text("Chat Screenshots") : L10n.text("Chat Screenshots  %@", draft.pictures.count)).tag(1)
                Text(L10n.text("Work and Sources")).tag(2)
            }.pickerStyle(.segmented).labelsHidden()
            Group {
                switch page {
                case 1: screenshots
                case 2: related
                default: markdown
                }
            }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading).disabled(work)
            if !error.isEmpty { Text(error).font(.callout).foregroundStyle(.red).textSelection(.enabled) }
            Text(L10n.text("Adding to the report includes this note, its pictures, excerpts and linked details. Save Only keeps it private.")).font(.caption).foregroundStyle(.secondary)
        }
        .padding(22).frame(minWidth: 660, idealWidth: 745, minHeight: 492, idealHeight: 568)
        .presentationBackground(StudioSurface.canvas)
        .interactiveDismissDisabled(work || draft != target.draft)
        .alert(L10n.text("Discard your changes?"), isPresented: $discard) {
            Button(L10n.text("Keep Editing"), role: .cancel) {}
            Button(L10n.text("Discard"), role: .destructive) { dismiss() }
        }
        .sheet(item: $crop) { index in
            if let folder = store.folder, draft.pictures.indices.contains(index.id) {
                AIChatCrop(folder: folder, update: { draft.pictures[index.id] = $0 }, item: draft.pictures[index.id])
            }
        }
        .sheet(isPresented: $showFrames) { frames }
        .sheet(isPresented: $showParagraphs) {
            if let folder = store.folder {
                AIParagraphPicker(folder: folder, version: s.version) { part in
                    if !draft.statement.excerpt.isEmpty { draft.statement.excerpt += "\n" }
                    draft.statement.excerpt += part
                }
            }
        }
    }

    private var markdown: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                Button(L10n.text("Insert Outline")) { draft.statement.markdown += (s.markdown.isEmpty ? "" : "\n\n") + AIStatement.template; preview = false }
                    .disabled(s.markdown.contains(AIStatement.template))
                Button(L10n.text("Import .md…"), action: openMarkdown)
                Spacer()
                Button(preview ? L10n.text("Edit Markdown") : L10n.text("Preview"), action: togglePreview)
                Button(L10n.text("Save as .md…"), action: exportMarkdown).disabled(!s.hasText)
            }
            if preview {
                ScrollView {
                    VStack(alignment: .leading, spacing: 8) {
                        if rendered.blocks.isEmpty { Text(L10n.text("No text to preview")).foregroundStyle(.secondary) }
                        ForEach(rendered.blocks.indices, id: \.self) { index in
                            StatementBlock(block: rendered.blocks[index])
                        }
                    }.lineSpacing(4).frame(maxWidth: .infinity, alignment: .leading).padding(12).textSelection(.enabled)
                }
            } else {
                TextEditor(text: $draft.statement.markdown)
                    .font(.body).lineSpacing(4).scrollContentBackground(.hidden).padding(8)
                    .background(StudioSurface.group, in: .rect(cornerRadius: 10))
                    .overlay(alignment: .topLeading) {
                        if s.markdown.isEmpty {
                            Text(L10n.text("Describe what you asked, the reply, how you checked it and what changed in your work. You can also paste Markdown."))
                                .foregroundStyle(.secondary).padding(13).allowsHitTesting(false)
                        }
                    }.accessibilityLabel(L10n.text("Markdown note"))
            }
        }
    }
    private var related: some View {
        VStack(alignment: .leading, spacing: 12) {
            Picker(L10n.text("File Version"), selection: $draft.statement.version) {
                Text(L10n.text("None [alternate]")).tag(Int64(0))
                ForEach(versions) { item in Text(item.displayName + " · " + item.versionTimestamp).tag(item.id) }
            }
            Picker(L10n.text("References"), selection: $draft.statement.source) {
                Text(L10n.text("None [alternate]")).tag(Int64(0))
                ForEach(store.snapshot.sources) { source in Text(source.formatted).tag(source.id) }
            }
            HStack {
                Text(L10n.text("Selected excerpt")).font(.headline)
                Spacer()
                Button(L10n.text("Choose Paragraphs…")) { showParagraphs = true }.disabled(s.version == 0)
            }
            TextEditor(text: $draft.statement.excerpt).scrollContentBackground(.hidden).padding(8)
                .background(StudioSurface.group, in: .rect(cornerRadius: 10)).accessibilityLabel(L10n.text("Selected excerpt"))
            Text(L10n.text("Linking a version shares its details only. You can select or paste an excerpt and review it separately before sharing.")).font(.caption).foregroundStyle(.secondary)
        }
    }
    private var screenshots: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Button(L10n.text("Choose Files…"), action: addPictures)
                Button(L10n.text("Choose Project Screenshots…")) { showFrames = true }.disabled(project.frames.isEmpty)
                Button(L10n.text("Paste Image"), action: pastePicture)
            }.disabled(s.status == "none" || draft.pictures.count >= 20)
            if draft.pictures.isEmpty {
                ContentUnavailableView(L10n.text("No chat screenshots"), systemImage: "photo.on.rectangle",
                    description: Text(L10n.text("Add only the pictures you choose. Crop or mask personal details before saving.")))
            } else if let folder = store.folder {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 9) {
                        ForEach(draft.pictures.indices, id: \.self) { i in
                            HStack(spacing: 10) {
                                AIThumbnail(folder: folder, picture: draft.pictures[i])
                                Text(L10n.text("Screenshot %@", i + 1))
                                Spacer()
                                Button(L10n.text("Crop and Mask…")) { crop = Crop(id: i) }
                                Button { draft.pictures.swapAt(i, i-1) } label: { Image(systemName: "arrow.up") }.disabled(i == 0).help(L10n.text("Move Up"))
                                Button { draft.pictures.swapAt(i, i+1) } label: { Image(systemName: "arrow.down") }.disabled(i == draft.pictures.count-1).help(L10n.text("Move Down"))
                                Button { draft.pictures.remove(at: i) } label: { Image(systemName: "minus.circle") }.help(L10n.text("Remove from this note"))
                            }
                            Divider()
                        }
                    }
                }
            }
            Text(L10n.text("Only edited copies are saved here. Full backups still include original project screenshots and previous revisions.")).font(.caption).foregroundStyle(.secondary)
        }
    }
    private var frames: some View {
        VStack(alignment: .leading) {
            HStack { Text(L10n.text("Choose Project Screenshots")).font(.title2.bold()); Spacer(); Button(L10n.text("Cancel")) { showFrames = false } }
            if let folder = store.folder {
                List(project.sortedFrames) { frame in
                    Button {
                        showFrames = false
                        operation {
                            let bytes = try ProcessReport.frameBytes(frame, folder: folder)
                            var copy = try await HistoryEngine.shared.prepareChatImage(bytes)
                            copy.origin = frame.sha256.flatMap { $0.isEmpty ? nil : $0 } ?? Self.digest(bytes)
                            draft.pictures.append(copy)
                        }
                    } label: {
                        HStack(spacing: 12) {
                            AIThumbnail(folder: folder, frame: frame)
                            Text(frame.capturedAt.formatted(date: .numeric, time: .standard))
                            if !frame.isIncluded { Text(L10n.text("Excluded from video")).foregroundStyle(.secondary) }
                            Spacer()
                        }.contentShape(.rect)
                    }.buttonStyle(.plain)
                }
            }
        }.padding(16).frame(width: 515, height: 425).presentationBackground(StudioSurface.canvas)
    }
    private func operation(_ action: @escaping @MainActor () async throws -> Void) {
        guard !work else { return }
        work = true; error = ""
        Task {
            defer { work = false }
            do { try await action() } catch { self.error = error.localizedDescription }
        }
    }
    private func save(_ include: Bool) {
        guard let folder = store.folder, !store.busy else { error = L10n.text("The project is updating. Try saving again shortly."); return }
        var value = draft
        value.include = include
        operation {
            store.busy = true
            defer { if store.folder == folder { store.busy = false } }
            let reply = try await HistoryEngine.shared.request(folder, "ai-note", value)
            guard store.folder == folder else { return }
            store.snapshot = reply
            store.message = reply.message
            didSave(reply.saved_note, value.prior, include)
            dismiss()
        }
    }
    private func togglePreview() {
        if preview { preview = false; return }
        guard let folder = store.folder else { return }
        operation {
            rendered = try await HistoryEngine.shared.run(folder, "ai-preview", s.document).report
            preview = true
        }
    }
    private func openMarkdown() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [UTType(filenameExtension: "md") ?? .plainText, .plainText]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            guard (try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0) <= 100_000 else { throw ReportError(L10n.text("Choose a Markdown file up to 100 KB.")) }
            let value = try String(contentsOf: url, encoding: .utf8)
            draft.statement.markdown += (s.markdown.isEmpty ? "" : "\n\n") + value
            preview = false
        } catch { self.error = error.localizedDescription }
    }
    private func exportMarkdown() {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [UTType(filenameExtension: "md") ?? .plainText]
        panel.nameFieldStringValue = L10n.text("AI use note.md")
        panel.message = L10n.text("Save your Markdown and excerpts with their original links. Pictures are excluded.")
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do { try ExportDestination.save(Data(s.document.utf8), to: url) }
        catch { self.error = error.localizedDescription }
    }
    private func appendPicture(_ data: Data) async throws {
        var picture = try await HistoryEngine.shared.prepareChatImage(data)
        let hash = Self.digest(data)
        if project.frames.contains(where: { $0.sha256 == hash }) { picture.origin = hash }
        draft.pictures.append(picture)
    }
    private static func digest(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }
    private func pastePicture() {
        guard let image = NSImage(pasteboard: .general), let data = image.tiffRepresentation else { error = L10n.text("No usable image on the clipboard."); return }
        operation { try await appendPicture(data) }
    }
    private func addPictures() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        panel.allowsMultipleSelection = true
        guard panel.runModal() == .OK else { return }
        let urls = panel.urls
        guard urls.count + draft.pictures.count <= 20 else { error = L10n.text("Add up to 20 screenshots per note."); return }
        operation {
            let known = Set(project.frames.compactMap(\.sha256))
            for url in urls {
                draft.pictures.append(try await HistoryEngine.shared.prepareChatFile(url, matching: known))
            }
        }
    }
}

private struct AIParagraphPicker: View {
    let folder: URL
    let version: Int64
    let add: (String) -> Void
    @Environment(\.dismiss) private var close
    @State private var lines = [String]()
    @State private var message = L10n.text("Reading text…")
    var body: some View {
        VStack(alignment: .leading) {
            HStack {
                Text(L10n.text("Choose a Paragraph")).font(.title2.bold())
                Spacer()
                Button(L10n.text("Cancel")) { close() }
            }
            if !message.isEmpty { Text(message).foregroundStyle(.secondary) }
            List(lines.indices, id: \.self) { index in
                Button { add(lines[index]); close() } label: {
                    Text(verbatim: lines[index]).frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 4).contentShape(.rect)
                }.buttonStyle(.plain)
            }
        }.padding(18).frame(width: 570, height: 430).presentationBackground(StudioSurface.canvas)
        .task {
            do {
                let result = try await HistoryEngine.shared.run(folder, "excerpt", String(version))
                lines = result.preview.components(separatedBy: .newlines).filter { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
                message = result.more ? L10n.text("Showing the first 200,000 characters. You can paste additional text manually.") : ""
            } catch { message = L10n.text("Text extraction is unavailable for this version. Go back and paste an excerpt.") }
        }
    }
}

/// Uses the same sanitized, non-interactive blocks as the teacher’s PDF.
struct StatementBlock: View {
    let block: ReportDocument.Block
    var body: some View {
        let label = Text(verbatim: block.text)
        switch block.style {
        case "question":
            label.font(.title3.bold()).padding(.top, 8).accessibilityAddTraits(.isHeader)
        case "subheading":
            label.font(.headline).padding(.top, 6).accessibilityAddTraits(.isHeader)
        case "code", "quote":
            label.font(block.style == "code" ? .system(.body, design: .monospaced) : .body)
                .padding(12).frame(maxWidth: .infinity, alignment: .leading)
                .background(StudioSurface.group, in: .rect(cornerRadius: 8))
        case "bullet", "nested":
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                if block.text.hasPrefix("• ") {
                    Text(verbatim: "•").foregroundStyle(.tint)
                    Text(verbatim: String(block.text.dropFirst(2)))
                } else { label }
            }.padding(.leading, block.style == "nested" ? 28 : 12)
        default: label
        }
    }
}
