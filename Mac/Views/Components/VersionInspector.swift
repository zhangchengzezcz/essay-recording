import SwiftUI

struct VersionInspector: View {
    @Bindable var store: HistoryStore
    let initial: HistoryItem
    @State private var currentID: Int64?
    @State private var base: Int64 = -1
    @State private var result: VersionPreview?
    @State private var mode: ParagraphChange.Mode = .edits
    @State private var expanded = false
    @State private var readError = ""
    @State private var showReader: ReadingCopy?
    @Environment(\.dismiss) private var close

    private var items: [HistoryItem] {
        let snapshots = store.versions(initial.resource)
        return snapshots.contains { $0.id == initial.id } ? snapshots : [initial] + snapshots
    }
    private var current: HistoryItem { items.first { $0.id == (currentID ?? initial.id) } ?? initial }
    private var key: String { String(current.id) + (base >= 0 ? "\n\(base)" : "") }
    private var query: VersionQuery { VersionQuery(folder: store.folder, key: key) }
    private var plain: Bool { initial.reference || base == 0 || (current.parent.isEmpty && base < 0) }
    private var readable: Bool {
        ["pdf","jpg","jpeg","heic","webp","png","tiff"].contains((current.name as NSString).pathExtension.lowercased())
    }

    var body: some View {
        let preview = result?.query == query ? result : nil
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Image(systemName: "doc.on.doc").font(.title2).foregroundStyle(.tint)
                Text(current.displayName).font(.title2.bold()).lineLimit(1)
                Spacer()
                if !initial.reference {
                    Button { store.send(current.pinned ? "unpin" : "pin", String(current.id)) } label: {
                        Label(current.pinned ? L10n.text("Unpin") : L10n.text("Pin Version"), systemImage: current.pinned ? "pin.fill" : "pin")
                    }.disabled(store.busy)
                }
                Button(L10n.text("Done")) { close() }.keyboardShortcut(.defaultAction)
            }
            if !initial.reference {
                HStack {
                    Picker(L10n.text("Compare with"), selection: $base) {
                        Text(L10n.text("Previous Version")).tag(Int64(-1))
                        Text(L10n.text("Show All Text")).tag(Int64(0))
                        ForEach(items.filter { $0.id != current.id }) { item in
                            Text(label(item)).tag(item.id)
                        }
                    }
                    Image(systemName: "arrow.right").foregroundStyle(.secondary)
                    Picker(L10n.text("View"), selection: Binding(get: { current.id }, set: { value in
                        if base == value { base = -1 }
                        currentID = value
                    })) {
                        ForEach(items) { item in Text(label(item)).tag(item.id) }
                    }
                }
            }
            if let preview, !plain, !preview.rows.isEmpty {
                HStack(spacing: 12) {
                    Picker(L10n.text("Changed paragraphs"), selection: $mode) {
                        ForEach(ParagraphChange.Mode.allCases, id: \.self) { value in
                            Text(value.title).tag(value)
                        }
                    }.labelsHidden().pickerStyle(.segmented).frame(width: 174)
                    ChangeCounts(totals: preview.totals)
                    Spacer(minLength: 0)
                    if preview.totals.shortened {
                        Toggle(L10n.text("Full paragraphs"), isOn: $expanded).toggleStyle(.checkbox)
                    }
                }
            }
            Group {
                if let preview {
                    if preview.rows.isEmpty {
                        VStack(alignment: .leading, spacing: 18) {
                            Text(readError.isEmpty ? preview.summary : readError).lineSpacing(6).textSelection(.enabled)
                            if readable { Button(L10n.text("Preview this version"), action: read) }
                        }.frame(maxWidth: .infinity, maxHeight: .infinity)
                    } else {
                        let visible = preview.rows.filter { $0.number(in: mode) != 0 }
                        if visible.isEmpty {
                            Text(mode == .before ? L10n.text("These paragraphs were added in this version.") : L10n.text("These paragraphs were removed in this version."))
                                .foregroundStyle(.secondary).frame(maxWidth: .infinity, maxHeight: .infinity)
                        } else {
                            ScrollView {
                                LazyVStack(alignment: .leading, spacing: 3) {
                                    ForEach(Array(visible.enumerated()), id: \.offset) { _, row in
                                        ParagraphView(row: row, mode: mode, expanded: expanded)
                                    }
                                }.textSelection(.enabled)
                            }.id(key)
                        }
                    }
                } else {
                    ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }.padding(12).background(StudioSurface.group, in: .rect(cornerRadius: 14))
            HStack {
                VStack(alignment: .leading, spacing: 3) {
                    if current.name.lowercased().hasSuffix(".docx") { Text(L10n.text("Compares body text and tables. Skips tracked deletions, headers, comments and formatting.")) }
                    if preview?.summary.contains(L10n.text("Partial preview")) == true { Text(L10n.text("Partial preview. Save a copy to see the complete original.")) }
                    Text("SHA-256   " + String(current.hash.prefix(16)) + "…").monospaced().help(current.hash)
                }.font(.caption).foregroundStyle(.secondary)
                Spacer()
                if !initial.reference { Button(L10n.text("Add to Research")) { store.send("collect", String(current.id)) }.disabled(store.busy) }
                Button(L10n.text("Restore a Copy…")) { store.save(current) }.modifier(PrimaryRecordingButton())
            }
            if !store.message.isEmpty { Text(store.message).font(.caption).foregroundStyle(.secondary) }
        }.padding(22).frame(width: 738, height: 528)
        .presentationBackground(StudioSurface.canvas)
            .task(id: query) {
                let request = query
                mode = .edits; expanded = false; readError = ""
                if let next = await request.load(), request == query { result = next }
            }
            .sheet(item: $showReader) { copy in ResearchReader(copy: copy, store: store) }
    }

    private func read() {
        guard let folder = store.folder else { return }
        let item = current
        Task {
            do {
                let data = try await HistoryEngine.shared.contents(folder,item.id)
                if item.id == current.id, store.folder == folder { showReader = ReadingCopy(item: item, data: data) }
            } catch { if item.id == current.id { readError = error.localizedDescription } }
        }
    }

    private func label(_ item: HistoryItem) -> String {
        item.versionTimestamp
    }
}

private enum ChangeColor {
    static func added(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(red: 0.36, green: 0.87, blue: 0.57) : Color(red: 0.02, green: 0.43, blue: 0.22)
    }
    static func removed(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(red: 1, green: 0.48, blue: 0.46) : Color(red: 0.73, green: 0.14, blue: 0.16)
    }
}

struct ChangeCounts: View {
    let totals: ChangeSummary
    @Environment(\.colorScheme) private var scheme
    var body: some View {
        HStack(spacing: 9) {
            if totals.added > 0 { Text(L10n.text("Added %@", totals.added)).foregroundStyle(ChangeColor.added(scheme)) }
            if totals.replacements > 0 { Text(L10n.text("Revised %@", totals.replacements)).foregroundStyle(.secondary) }
            if totals.removed > 0 { Text(L10n.text("Deleted %@", totals.removed)).foregroundStyle(ChangeColor.removed(scheme)) }
            if totals.added + totals.replacements + totals.removed == 0 { Text(L10n.text("Paragraph spacing changed")).foregroundStyle(.secondary) }
        }.font(.caption.monospacedDigit().weight(.medium)).accessibilityElement(children: .combine)
    }
}

struct ParagraphView: View {
    let row: ParagraphChange
    var mode: ParagraphChange.Mode = .edits
    var expanded = false
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityDifferentiateWithoutColor) private var differentiate

    private var paragraph: AttributedString {
        var result = AttributedString()
        for (kind, value) in row.fragments(mode: mode, expanded: expanded) {
            var part = AttributedString(value)
            switch kind {
            case .same: break
            case .add, .replace:
                part.foregroundColor = ChangeColor.added(scheme)
                part.font = .body.weight(.semibold)
                if differentiate { part.underlineStyle = .single }
            case .remove:
                part.foregroundColor = ChangeColor.removed(scheme)
                part.strikethroughStyle = .single
            }
            result.append(part)
        }
        if result.characters.isEmpty {
            result = AttributedString(L10n.text("Empty paragraph"))
            result.foregroundColor = .secondary
            result.font = .callout.italic()
        }
        return result
    }

    var body: some View {
        let number = row.number(in: mode)
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(String(number)).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                .accessibilityLabel(L10n.text("Paragraph %@", number))
                .frame(minWidth: 22, alignment: .trailing)
            Text(paragraph).lineSpacing(5).fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }.padding(.vertical, 6).padding(.trailing, 4)
    }
}

struct WorkspaceSettings: View {
    @Bindable var store: HistoryStore
    @State private var settings: WorkspacePolicy
    @Environment(\.dismiss) var close
    init(store: HistoryStore) {
        self.store = store
        _settings = State(initialValue: store.snapshot.policy)
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            Text(store.pendingFolder == nil ? L10n.text("Tracking and Storage") : L10n.text("Link workspace")).font(.title2.bold())
            Label(store.pendingFolder?.path ?? store.snapshot.root, systemImage: "folder")
                .foregroundStyle(.secondary).lineLimit(2).truncationMode(.middle)
            Picker(L10n.text("Default mode"), selection: $settings.mode) {
                Text(L10n.text("Index only")).tag("index")
                Text(L10n.text("Save versions")).tag("versions")
            }.pickerStyle(.segmented)
            Text(settings.mode == "versions" ? L10n.text("Reads supported documents and images up to 64 MiB each. Saves copies for comparison and recovery. Originals stay in place.") : L10n.text("Records only file name, size, time and identifier. Per-file version settings still apply."))
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Toggle(L10n.text("Check files when recording is off"), isOn: $settings.automatic)
            Text(L10n.text("Checks history when the app opens. Only the latest saved version can be recovered after time away. This won’t start screen capture or AI detection."))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            TextField(L10n.text("Exclusions"), text: $settings.exclude, prompt: Text(L10n.text("Example: Personal, *.jpg, Draft/Attachments")))
                .textFieldStyle(.roundedBorder)
            HStack {
                Text(L10n.text("Version storage limit"))
                Spacer()
                TextField("0", value: $settings.quota, format: .number.grouping(.never)).frame(width: 86)
                Text("MiB").foregroundStyle(.secondary)
            }
            Text(L10n.text("Set 0 for no limit. At the limit, only changes are logged. Previous versions are kept."))
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button(L10n.text("Cancel")) { close() }.keyboardShortcut(.cancelAction)
                Button(store.pendingFolder == nil ? L10n.text("Apply") : L10n.text("Linked")) {
                    if let url = store.pendingFolder {
                        store.submit("connect", WorkspaceConnection(path: url.path, policy: settings))
                    } else { store.submit("policy", settings) }
                    close()
                }.modifier(PrimaryRecordingButton()).keyboardShortcut(.defaultAction)
                    .disabled(!(0...1_048_576).contains(settings.quota))
            }
        }.padding(24).frame(width: 488)
        .presentationBackground(StudioSurface.canvas)
    }
}

struct ProjectStorage: View {
    @Bindable var store: HistoryStore
    @State private var keep = 10
    @State private var confirm = false
    @State private var token = ""
    @State private var preview = ""
    @Environment(\.dismiss) private var close
    var body: some View {
        let stats = store.snapshot.usage
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Text(L10n.text("Project Storage")).font(.title2.bold())
                Spacer()
                Button(L10n.text("Done")) { close() }.keyboardShortcut(.defaultAction)
            }
            let total = stats.database + stats.screenshots + stats.managed + stats.exports
            Text(fileSize(total)).font(.largeTitle.weight(.medium)).monospacedDigit()
            VStack(spacing: 10) {
                metric(L10n.text("Screenshots"), stats.screenshots)
                metric(L10n.text("History and index"), stats.database)
                metric(L10n.text("Managed files"), stats.managed)
                metric(L10n.text("Other project files"), stats.exports)
                Divider()
                metric(L10n.text("Original versions and sources"), stats.logical)
                metric(L10n.text("Compressed unique objects"), stats.stored)
                Text(L10n.text("Versions %@ · Unique objects %@ · Deltas %@", stats.versions, stats.objects, stats.deltas))
                    .font(.caption).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading)
            }.padding(16).background(StudioSurface.group, in: .rect(cornerRadius: 14))
            HStack {
                Button(L10n.text("Verify Versions")) { store.send("verify") }
                Button(L10n.text("Clear Cache · %@", fileSize(stats.cache))) { store.send("clear-cache") }
                Spacer()
                if store.busy { ProgressView().controlSize(.small) }
            }.disabled(store.busy)
            HStack {
                Stepper(L10n.text("Versions to keep per file · %@", keep), value: $keep, in: 1...1000)
                Spacer()
                Button(L10n.text("Review Cleanup…")) {
                    Task {
                        await store.perform("estimate", String(keep))
                        let u = store.snapshot.usage
                        guard !store.snapshot.token.isEmpty else { return }
                        token = store.snapshot.token
                        preview = L10n.text("Removing %@ older snapshots can free about %@. Pinned and linked versions and required recovery data will be kept. This can’t be undone.", u.expiring, fileSize(u.reclaimable))
                        confirm = u.expiring > 0
                        if !confirm { store.message = L10n.text("There are no versions to remove with these settings.") }
                    }
                }
            }.disabled(store.busy || store.recording)
            Text(store.message.isEmpty ? L10n.text("Adjust the storage limit in workspace tracking settings.") : store.message).font(.callout).foregroundStyle(.secondary)
        }.frame(width: 460).padding(24)
        .presentationBackground(StudioSurface.canvas)
            .task { await store.perform("storage", "") }
            .alert(L10n.text("Remove older versions?"), isPresented: $confirm) {
                Button(L10n.text("Cancel"), role: .cancel) {}
                Button(L10n.text("Remove Versions"), role: .destructive) { store.send("prune", "\(keep)\n" + token) }
            } message: { Text(preview) }
    }

    private func metric(_ title: String, _ size: Int64) -> some View {
        HStack { Text(title); Spacer(); Text(fileSize(size)).monospacedDigit().foregroundStyle(.secondary) }
    }
}
