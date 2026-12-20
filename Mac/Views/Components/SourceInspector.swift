import SwiftUI

struct SourceInspector: View {
    @Bindable var store: HistoryStore
    let item: HistoryItem
    let source: SourceInfo
    let timeline: (Int64) -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Text(source.citation.title.isEmpty ? item.displayName : source.citation.title)
                    .font(.title3.weight(.semibold)).textSelection(.enabled).lineLimit(3)
                Text(source.formatted).font(.callout).foregroundStyle(.secondary).textSelection(.enabled)
                HStack {
                    if item.hash.isEmpty {
                        if let url = URL(string: item.name), ["http","https"].contains(url.scheme?.lowercased()) {
                            Link(L10n.text("Open Website"), destination: url)
                        }
                    } else {
                        Button(L10n.text("Read")) { store.open(item) }.modifier(PrimaryRecordingButton())
                    }
                    Button(L10n.text("Copy Citation")) { store.copyCitation(source) }
                    Menu {
                        Button(L10n.text("Edit Citation…")) { store.editingCitation = item }
                        Button(L10n.text("Show in Timeline")) { timeline(item.id) }
                        if !item.hash.isEmpty {
                            Button(L10n.text("Save a Copy…")) { store.save(item) }
                            if item.name.lowercased().hasSuffix(".pdf") {
                                Button(L10n.text("Reindex PDF")) { store.index(item) }
                            }
                        }
                        Divider()
                        Button(L10n.text("Remove Source…"), role: .destructive) { store.removing = item }
                    } label: { Image(systemName: "ellipsis.circle") }.fixedSize()
                }
                if source.pages > 0 { Text(L10n.text("Pages indexed · %@", source.pages)).font(.caption).foregroundStyle(.secondary) }
                Divider()
                HStack {
                    Text(L10n.text("Linked Versions")).font(.headline)
                    Spacer()
                    Button(L10n.text("Link…")) { store.linking = item }.buttonStyle(.borderless)
                }
                if source.related.isEmpty { hint(L10n.text("Link this source to a version that cites it.")) }
                ForEach(store.snapshot.entries.filter { source.related.contains($0.id) }) { version in
                    HStack {
                        Button { store.openVersion = version } label: {
                            VStack(alignment: .leading, spacing: 3) {
                                Text(version.displayName).lineLimit(1)
                                Text(version.versionTimestamp).font(.caption).foregroundStyle(.secondary)
                            }
                        }.buttonStyle(.plain)
                        Spacer()
                        Button { store.send("detach", "\(item.id)\n\(version.id)") } label: { Image(systemName: "link.badge.minus") }
                            .buttonStyle(.borderless).help(L10n.text("Unlink"))
                    }
                }
                Divider()
                HStack {
                    Text(L10n.text("Notes and Annotations")).font(.headline)
                    Spacer()
                    Button(L10n.text("New Note")) { store.noteID = item.id; store.prompt = "note" }.buttonStyle(.borderless)
                }
                if source.notes == 0 { hint(L10n.text("Save page numbers, excerpts and ideas as you read.")) }
                ForEach(store.snapshot.entries.filter { $0.resource == item.resource && ["reference.note","reference.annotation"].contains($0.kind) }) { note in
                    VStack(alignment: .leading, spacing: 6) {
                        if let annotation = note.annotation {
                            Button(L10n.text("Page %@", annotation.page) + (annotation.source == "ocr" ? " · OCR" : "")) {
                                store.pageToOpen = annotation.page
                                store.open(item)
                            }.buttonStyle(.borderless)
                            if !annotation.selected.isEmpty { Text(annotation.selected).font(.caption).foregroundStyle(.secondary).textSelection(.enabled) }
                            Text(annotation.text).textSelection(.enabled)
                        } else { Text(note.detail).textSelection(.enabled) }
                        Text(note.date?.formatted() ?? note.time).font(.caption2).foregroundStyle(.secondary)
                    }.padding(.vertical, 4)
                }
            }.padding(18).frame(maxWidth: .infinity, alignment: .leading)
        }.background(StudioSurface.group, ignoresSafeAreaEdges: [])
    }
    private func hint(_ value: String) -> some View { Text(value).font(.callout).foregroundStyle(.secondary) }
}

struct CitationEditor: View {
    let store: HistoryStore
    let item: HistoryItem
    @State private var info = CitationInfo()
    @Environment(\.dismiss) private var close
    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            Text(L10n.text("Edit citation")).font(.title2.bold())
            Form {
                TextField(L10n.text("Title"), text: $info.title)
                TextField(L10n.text("Author"), text: $info.author)
                TextField(L10n.text("Date or year"), text: $info.date)
                TextField(L10n.text("Publication or publisher"), text: $info.publisher)
                TextField(L10n.text("Page or chapter"), text: $info.location)
                TextField(L10n.text("Source URL"), text: $info.url)
            }
            HStack {
                Spacer()
                Button(L10n.text("Cancel")) { close() }.keyboardShortcut(.cancelAction)
                Button(L10n.text("Save")) { store.submit("citation", info, id: item.id); close() }
                    .modifier(PrimaryRecordingButton()).keyboardShortcut(.defaultAction)
            }
        }.padding(24).frame(width: 450)
        .presentationBackground(StudioSurface.canvas).onAppear { info = store.source(item)?.citation ?? CitationInfo() }
    }
}

struct AssociateSource: View {
    let store: HistoryStore
    let item: HistoryItem
    @State private var query = ""
    @Environment(\.dismiss) private var close
    var body: some View {
        let existing = Set(store.source(item)?.related ?? [])
        let versions = store.snapshot.entries.filter { $0.version && !existing.contains($0.id) && (query.isEmpty || $0.name.localizedCaseInsensitiveContains(query)) }
        VStack(alignment: .leading, spacing: 16) {
            Text(L10n.text("Link a Document Version")).font(.title2.bold())
            TextField(L10n.text("Search files"), text: $query)
            List(versions) { version in
                Button {
                    store.send("associate", "\(item.id)\n\(version.id)")
                    close()
                } label: {
                    DocumentRow(name: version.name, subtitle: version.date?.formatted(date: .abbreviated, time: .standard) ?? version.time, accessory: L10n.text("Linked"), link: false)
                }.buttonStyle(.plain)
            }.overlay { if versions.isEmpty { ContentUnavailableView(L10n.text("No versions available"), systemImage: "doc.on.doc") } }
            HStack { Spacer(); Button(L10n.text("Cancel")) { close() }.keyboardShortcut(.cancelAction) }
        }.padding(22).frame(width: 490, height: 420)
        .presentationBackground(StudioSurface.canvas)
    }
}

struct HistoryPanels: ViewModifier {
    @Bindable var store: HistoryStore
    let timeline: (Int64) -> Void
    func body(content: Content) -> some View {
        content
            .alert(L10n.text("Remove this source and its annotations?"), isPresented: Binding(get: { store.removing != nil }, set: { if !$0 { store.removing = nil } }), presenting: store.removing) { item in
                Button(L10n.text("Cancel"), role: .cancel) {}
                Button(L10n.text("Remove"), role: .destructive) { store.send("remove-reference", "\(item.id)\n") }
            } message: { item in Text(L10n.text("“%@” will be removed from this project’s library and search index. Content used by other versions will be kept.", item.displayName)) }
            .alert(L10n.text("Export project archive?"), isPresented: $store.archiveConfirmation) {
                Button(L10n.text("Choose Location…")) { store.save(nil) }
                Button(L10n.text("Cancel"), role: .cancel) {}
            } message: {
                Text(L10n.text("The unencrypted ZIP includes saved versions, sources, excluded screenshots, AI activity, all revisions and chat screenshots. Folder permissions are excluded. Use the PDF to share selected material with a teacher."))
            }
            .sheet(isPresented: $store.policyEditor, onDismiss: { store.pendingFolder = nil }) { WorkspaceSettings(store: store) }
            .sheet(isPresented: $store.showStorage) { ProjectStorage(store: store) }
            .sheet(item: $store.openVersion) { item in VersionInspector(store: store, initial: item) }
            .sheet(item: $store.reader) { copy in ResearchReader(copy: copy, store: store) }
            .sheet(item: $store.editingCitation) { item in CitationEditor(store: store,item: item) }
            .sheet(item: $store.linking) { item in AssociateSource(store: store,item: item) }
            .sheet(item: $store.reportProject) { project in ReportComposer(project: project, store: store) }
            .sheet(isPresented: Binding(get: { store.prompt != nil }, set: { if !$0 { store.prompt = nil; store.draft = "" } })) {
                TextPrompt(store: store)
            }
    }
}

private struct TextPrompt: View {
    @Bindable var store: HistoryStore
    var body: some View {
        let link = store.prompt == "link", note = store.prompt == "note"
        VStack(alignment: .leading, spacing: 16) {
            Text(link ? L10n.text("Add Web Link") : L10n.text("Add Source Note")).font(.title2.bold())
            TextField(link ? "https://" : L10n.text("Enter text"), text: $store.draft, axis: .vertical).lineLimit(1...8)
            HStack {
                Spacer()
                Button(L10n.text("Cancel")) { store.prompt = nil; store.draft = "" }.keyboardShortcut(.cancelAction)
                Button(L10n.text("Save")) {
                    if let action = store.prompt {
                        store.send(action, (note ? "\(store.noteID ?? 0)\n" : "") + store.draft)
                    }
                    store.prompt = nil
                    store.draft = ""
                }.disabled(store.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty).modifier(PrimaryRecordingButton())
            }
        }.padding(22).frame(width: 460)
        .presentationBackground(StudioSurface.canvas)
    }
}
