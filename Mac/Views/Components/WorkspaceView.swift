import SwiftUI

struct WorkspaceView: View {
    @Bindable var store: HistoryStore
    let research: Bool
    let timeline: (Int64) -> Void
    private var query: String {
        get { research ? store.position.sourceQuery : store.position.fileQuery }
        nonmutating set {
            if research { store.position.sourceQuery = newValue }
            else { store.position.fileQuery = newValue }
        }
    }
    private var showHistory: Bool {
        get { store.position.history }
        nonmutating set { store.position.history = newValue }
    }
    @State private var disconnect = false
    @State private var managing = false

    private var state: HistorySnapshot { store.snapshot }
    private var files: [WorkspaceFile] {
        state.files.filter { query.isEmpty || $0.name.localizedCaseInsensitiveContains(query) }
    }
    private var references: [HistoryItem] {
        state.entries.filter {
            $0.reference && (query.isEmpty || $0.name.localizedCaseInsensitiveContains(query)
                || (store.searched == query && store.matches.contains($0.id))
                || store.source($0)?.formatted.localizedCaseInsensitiveContains(query) == true)
        }
    }
    private var versions: [HistoryItem] {
        state.entries.filter { $0.version && (query.isEmpty || $0.name.localizedCaseInsensitiveContains(query)) }
    }

    var body: some View {
        VStack(spacing: 0) {
            if !research && state.root.isEmpty && versions.isEmpty && query.isEmpty {
                unbound
            } else {
                header
                Divider()
                if !research && !state.workspace_issue.isEmpty {
                    HStack(spacing: 10) {
                        Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                        Text(L10n.history(state.workspace_issue)).font(.callout)
                            .fixedSize(horizontal: false, vertical: true)
                        Spacer()
                        Button(L10n.text("Recheck All Files")) { store.send("rescan", store.activeSession) }
                            .disabled(store.busy)
                    }.padding(.horizontal, 18).padding(.vertical, 10)
                    Divider()
                }
                if research { library }
                else if showHistory || state.root.isEmpty { allVersions }
                else if files.isEmpty {
                    ContentUnavailableView(query.isEmpty ? L10n.text("No supported files in this folder") : L10n.text("No matching files"), systemImage: "folder",
                        description: Text(query.isEmpty ? L10n.text("Save documents here. You can enable background checks in Tracking and Storage.") : L10n.text("Try another file name.")))
                } else {
                    fileBrowser
                }
            }
        }
        .onChange(of: store.selectedReference?.id, initial: true) {
            if research, let item = store.selectedReference {
                query = ""
                store.position.source = item.id
                store.selectedReference = nil
            }
        }
        .onChange(of: state.root) { store.position.file = nil; showHistory = false }
        .confirmationDialog(L10n.text("Unlink this workspace?"), isPresented: $disconnect) {
            Button(L10n.text("Unlink and Keep Versions")) { store.send("unbind") }
        } message: { Text(L10n.text("This folder will no longer be checked. Original files will stay in place.")) }
        .confirmationDialog(L10n.text("Use a managed workspace?"), isPresented: $managing) {
            Button(L10n.text("Create or Open Managed Folder")) { store.send("managed") }
        } message: { Text(L10n.text("Keep a separate folder in this project and choose what to copy. History from your previous workspace will be kept.")) }
    }

    private var unbound: some View {
        VStack(spacing: 14) {
            Spacer(minLength: 20)
            Image(systemName: "folder.badge.plus").font(.system(size: 45, weight: .light))
                .symbolRenderingMode(.hierarchical).foregroundStyle(.tint)
            Text(L10n.text("Start with a writing folder")).font(.title2.weight(.semibold))
            Text(L10n.text("Keep writing in Word, Pages or WPS.\nCompare saved versions here. Originals stay in place."))
                .multilineTextAlignment(.center).foregroundStyle(.secondary).lineSpacing(4)
            HStack(spacing: 12) {
                Button(L10n.text("Link Local Folder…")) { store.choose(true) }.modifier(PrimaryRecordingButton())
                Button(L10n.text("Use Managed Folder")) { managing = true }.modifier(QuietControl())
            }.controlSize(.large).disabled(store.busy || store.recording).padding(.top, 6)
            Spacer()
        }.frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var header: some View {
        HStack(spacing: 10) {
            if !research {
                Menu {
                    Button(L10n.text("Link Local Folder…")) { store.choose(true) }.disabled(store.recording)
                    Button(L10n.text("Use Managed Folder")) { managing = true }.disabled(store.recording || state.managed)
                    if !state.root.isEmpty {
                        if state.managed { Button(L10n.text("Add Folders or Files…")) { store.pickManaged() } }
                        Button(L10n.text("Open in Finder")) { NSWorkspace.shared.open(URL(fileURLWithPath: state.root)) }
                        Button(L10n.text("Tracking and Storage…")) { store.pendingFolder = nil; store.policyEditor = true }
                        Divider()
                        Button(L10n.text("Unlink…")) { disconnect = true }.disabled(store.recording)
                    }
                    Button(L10n.text("Manage Storage… [alternate]")) { store.showStorage = true }
                } label: {
                    Label(state.root.isEmpty ? L10n.text("Link Folder") : (state.root as NSString).lastPathComponent, systemImage: "folder")
                        .lineLimit(1).truncationMode(.middle)
                }.frame(maxWidth: 160).help(state.root).disabled(store.busy)
                if !state.root.isEmpty {
                    Button { showHistory.toggle() } label: {
                        Label(showHistory ? L10n.text("Current Files") : L10n.text("All Versions"), systemImage: showHistory ? "folder" : "clock.arrow.circlepath")
                    }.fixedSize()
                    Button { store.send("rescan", store.activeSession) } label: {
                        Image(systemName: "arrow.clockwise")
                    }.help(L10n.text("Recheck All Files")).disabled(store.busy)
                }
            } else {
                Text(L10n.text("Research")).font(.headline)
                Text("\(state.sources.count)").foregroundStyle(.secondary).monospacedDigit()
            }
            Spacer(minLength: 2)
            HStack(spacing: 5) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField(research ? L10n.text("Search sources and text") : L10n.text("Search files"), text: Binding(get: { query }, set: { query = $0 }))
                    .textFieldStyle(.plain)
                    .onSubmit { if research { store.send("search", query) } }
                if !query.isEmpty { Button { query = "" } label: { Image(systemName: "xmark.circle.fill") }.buttonStyle(.plain).foregroundStyle(.secondary) }
            }.padding(.horizontal, 10).padding(.vertical, 6).frame(minWidth: 100, maxWidth: 190)
                .background(.quinary, in: .capsule)
            if research {
                Menu {
                    Button(L10n.text("Add Folders or Files…")) { store.chooseResearch() }
                    Button(L10n.text("Add Web Link…")) { store.prompt = "link" }
                } label: { Label(L10n.text("Add sources"), systemImage: "plus") }.fixedSize().disabled(store.busy)
            }
        }.padding(.horizontal, 18).padding(.vertical, 13)
        .task(id: query) {
            guard research && !query.isEmpty else { return }
            do { try await Task.sleep(for: .milliseconds(360)) } catch { return }
            if !Task.isCancelled { await store.perform("search", query) }
        }
    }

    private var fileBrowser: some View {
        GeometryReader { area in
            let current = files.first { $0.id == store.position.file } ?? files.first
            HStack(spacing: 0) {
                List(selection: Binding(get: { current?.id }, set: { if let id = $0 { store.position.file = id } })) {
                    Section(L10n.text("%@ · Files %@", state.managed ? L10n.text("Managed") : L10n.text("Linked"), files.count)) {
                        ForEach(files) { file in
                            DocumentRow(name: file.title, subtitle: file.pending ? L10n.text("Snapshot pending") : file.hash.isEmpty ? L10n.text("Index only") : L10n.text("Versions · %@", file.versions),
                                        accessory: fileSize(file.bytes), link: false)
                                .tag(file.id)
                                .help(file.name)
                                .contextMenu {
                                    Button(L10n.text("Show in Timeline")) { timeline(file.latest) }
                                    Button(L10n.text("Reveal in Finder")) { reveal(file) }
                                }
                        }
                    }
                }.listStyle(.inset).scrollContentBackground(.hidden)
                if let current {
                    Divider()
                    InlineFileHistoryPanel(store: store, file: current, timeline: timeline) { reveal(current) }
                        .id(current.id)
                        .frame(width: min(410, max(308, area.size.width * 0.45)))
                }
            }
        }
    }

    private func reveal(_ file: WorkspaceFile) {
        let url = URL(fileURLWithPath: state.root).appendingPathComponent(file.name)
        NSWorkspace.shared.activateFileViewerSelecting([url])
    }

    private func versionRow(_ item: HistoryItem) -> some View {
        HStack {
            Button { store.openVersion = item } label: {
                HStack(spacing: 10) {
                    Image(systemName: item.pinned ? "pin.fill" : "doc.text").foregroundStyle(.tint)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(item.displayName + " · " + item.versionLabel).fontWeight(.medium).lineLimit(1)
                        Text(item.date?.formatted(date: .abbreviated, time: .standard) ?? item.time)
                            .font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                    }
                    Spacer()
                }.contentShape(.rect)
            }.buttonStyle(.plain)
            Menu {
                Button(L10n.text("Compare Versions… [alternate]")) { store.openVersion = item }
                Button(L10n.text("Restore a Copy…")) { store.save(item) }
                Button(item.pinned ? L10n.text("Unpin") : L10n.text("Pin This Version")) { store.send(item.pinned ? "unpin" : "pin", String(item.id)) }
                Button(L10n.text("Add to Research")) { store.send("collect", String(item.id)) }
                Button(L10n.text("Show in Timeline")) { timeline(item.id) }
            } label: { Image(systemName: "ellipsis.circle") }.menuStyle(.borderlessButton).fixedSize()
        }.padding(.vertical, 10)
    }

    private var allVersions: some View {
        List(versions) { item in versionRow(item) }.listStyle(.inset).scrollContentBackground(.hidden)
            .overlay { if versions.isEmpty { ContentUnavailableView(L10n.text("No saved versions yet"), systemImage: "clock") } }
    }

    @ViewBuilder private var library: some View {
        if references.isEmpty {
            VStack(spacing: 14) {
                Image(systemName: "books.vertical").font(.system(size: 43, weight: .light)).foregroundStyle(.tint)
                Text(query.isEmpty ? L10n.text("Collect your sources") : L10n.text("No matching sources")).font(.title2.weight(.semibold))
                if query.isEmpty {
                    Text(L10n.text("Save articles, pictures and links. Link citations to versions of your work.")).foregroundStyle(.secondary)
                    HStack {
                        Button(L10n.text("Add Folders or Files…")) { store.chooseResearch() }.modifier(PrimaryRecordingButton())
                        Button(L10n.text("Add Link…")) { store.prompt = "link" }.modifier(QuietControl())
                    }.controlSize(.large)
                }
            }.frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            GeometryReader { area in
                let current = references.first { $0.id == store.position.source } ?? references.first
                HStack(spacing: 0) {
                    List(selection: Binding(get: { current?.id }, set: { if let id = $0 { store.position.source = id } })) {
                        ForEach(references) { item in
                            let info = store.source(item)
                            DocumentRow(name: info?.citation.title.isEmpty == false ? info!.citation.title : item.displayName,
                                        subtitle: L10n.text("Notes %@ · Links %@", info?.notes ?? 0, info?.related.count ?? 0),
                                        accessory: item.date?.formatted(date: .numeric, time: .omitted) ?? "", link: item.kind == "reference.link")
                                .tag(item.id)
                                .contextMenu {
                                    Button(L10n.text("Show in Timeline")) { timeline(item.id) }
                                    Button(L10n.text("Remove Source…"), role: .destructive) { store.removing = item }
                                }
                        }
                    }.listStyle(.inset).scrollContentBackground(.hidden)
                    if let item = current, let info = store.source(item) {
                        Divider()
                        SourceInspector(store: store, item: item, source: info, timeline: timeline)
                            .frame(width: min(384, max(305, area.size.width * 0.46)))
                    }
                }
            }
        }
    }
}

struct InlineFileHistoryPanel: View {
    @Bindable var store: HistoryStore
    let file: WorkspaceFile
    let timeline: (Int64) -> Void
    let reveal: () -> Void

    @State private var result: VersionPreview?

    private var items: [HistoryItem] { store.versions(file.id) }
    private var current: HistoryItem? {
        items.first { $0.id == store.position.versions[file.id] } ?? items.first
    }
    private var request: VersionQuery? {
        current.map { VersionQuery(folder: store.folder, key: String($0.id)) }
    }

    var body: some View {
        let preview = result?.query == request ? result : nil
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Text(file.title).font(.headline).lineLimit(1).truncationMode(.middle)
                Spacer()
                Button(action: reveal) { Image(systemName: "folder") }
                    .buttonStyle(.borderless)
                    .help(L10n.text("Reveal in Finder"))
            }
            let parent = (file.name as NSString).deletingLastPathComponent
            if !parent.isEmpty {
                Text(parent).foregroundStyle(.secondary).font(.caption).lineLimit(1).truncationMode(.middle)
            }
            HStack {
                Picker(L10n.text("Tracking"), selection: Binding(get: { file.policy }, set: {
                    store.send("file-policy", file.id + "\n" + $0)
                })) {
                    Text(L10n.text("Project Default")).tag("")
                    Text(L10n.text("Index only")).tag("index")
                    Text(L10n.text("Save versions")).tag("versions")
                }
                .labelsHidden()
                .frame(width: 112)
                .disabled(store.busy)
                Spacer()
                Text(items.isEmpty ? L10n.text("No snapshot") : L10n.text("Versions · %@", items.count))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            Divider()
            if let current {
                HStack(spacing: 8) {
                    Picker(L10n.text("Version"), selection: Binding(
                        get: { current.id },
                        set: { store.position.versions[file.id] = $0 == items.first?.id ? nil : $0 }
                    )) {
                        ForEach(items) { item in
                            Text(item.versionTimestamp)
                                .tag(item.id)
                        }
                    }
                    .labelsHidden()
                    Menu {
                        Button(L10n.text("Compare Any Two Versions…")) { store.openVersion = current }
                        Button(L10n.text("Restore a Copy…")) { store.save(current) }
                        Button(current.pinned ? L10n.text("Unpin") : L10n.text("Pin This Version")) { store.send(current.pinned ? "unpin" : "pin", String(current.id)) }
                        Button(L10n.text("Add to Research")) { store.send("collect", String(current.id)) }
                        Button(L10n.text("Show in Timeline")) { timeline(current.id) }
                    } label: { Image(systemName: "ellipsis.circle") }
                        .menuStyle(.borderlessButton)
                        .fixedSize()
                }
                if let preview, !preview.rows.isEmpty, !current.parent.isEmpty {
                    ChangeCounts(totals: preview.totals).help(L10n.text("Since the previous version"))
                }
                Group {
                    if let preview {
                        ScrollView {
                            if preview.rows.isEmpty {
                                Text(preview.summary).font(.callout).foregroundStyle(.secondary)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .textSelection(.enabled)
                            } else {
                                LazyVStack(alignment: .leading, spacing: 3) {
                                    ForEach(Array(preview.rows.prefix(16).enumerated()), id: \.offset) { _, row in
                                        ParagraphView(row: row).lineLimit(10)
                                    }
                                    if preview.rows.count > 16 {
                                        Button(L10n.text("More paragraphs · %@. Show All…", preview.rows.count - 16)) { store.openVersion = current }
                                            .buttonStyle(.borderless).font(.caption).padding(.top, 4)
                                    }
                                    if preview.summary.contains(L10n.text("Partial preview")) {
                                        Text(L10n.text("Partial preview. Restore a copy for the full version.")).font(.caption).foregroundStyle(.secondary)
                                    }
                                }.scrollTargetLayout().textSelection(.enabled)
                            }
                        }.scrollPosition(id: Binding(
                            get: { store.position.paragraphs[current.id] },
                            set: { if let index = $0 { store.position.paragraphs[current.id] = index } }
                        ), anchor: .top).id(current.id)
                    } else {
                        ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                }
                .padding(10)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .background(StudioSurface.canvas, in: .rect(cornerRadius: 12))

                DisclosureGroup(L10n.text("Verification and Details"), isExpanded: $store.position.showDetails) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(current.date?.formatted(date: .abbreviated, time: .standard) ?? current.time)
                        Text("SHA-256  " + current.hash.prefix(24) + "…")
                            .monospaced()
                            .textSelection(.enabled)
                    }
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .padding(.top, 4)
                }
                .font(.caption)
                .foregroundStyle(.secondary)

                HStack {
                    Button(current.parent.isEmpty ? L10n.text("Show Version…") : L10n.text("Full Comparison…")) { store.openVersion = current }
                    Spacer()
                    Button(L10n.text("Restore Copy…")) { store.save(current) }
                        .modifier(QuietControl())
                }
            } else {
                Text(L10n.text("No versions saved")).font(.headline)
                Text(L10n.text("Index Only tracks names, sizes and modification times. Switch to Save Versions for summaries and a preview of changes."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                Spacer()
            }
        }
        .padding(17)
        .background(StudioSurface.group, ignoresSafeAreaEdges: [])
        .task(id: request) {
            guard let request else { result = nil; return }
            if let next = await request.load(), request == self.request { result = next }
        }
    }
}

struct DocumentRow: View {
    let name, subtitle, accessory: String
    let link: Bool
    var body: some View {
        HStack(spacing: 11) {
            Image(systemName: link ? "link" : symbol)
                .font(.system(size: 22, weight: .regular)).foregroundStyle(.tint).frame(width: 28)
            VStack(alignment: .leading, spacing: 5) {
                Text(name).font(.body.weight(.medium)).lineLimit(1).truncationMode(.middle)
                Text(subtitle).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: 4)
            Text(accessory).font(.caption.monospacedDigit()).foregroundStyle(.secondary).lineLimit(1)
        }.padding(.vertical, 9).contentShape(.rect)
    }
    private var symbol: String {
        switch (name as NSString).pathExtension.lowercased() {
        case "png", "jpg", "jpeg", "heic", "webp": "photo"
        case "pdf": "doc.richtext"
        default: "doc.text"
        }
    }
}
