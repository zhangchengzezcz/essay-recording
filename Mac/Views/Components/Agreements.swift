import AppKit
import SwiftUI
import UniformTypeIdentifiers

nonisolated struct Agreement: Decodable, Identifiable, Sendable {
    struct Paragraph: Decodable, Sendable {
        let level: Int
        let text: String
        let kind: String?
        let cells: [String]?
        let emphasis: Bool?
    }
    struct Document: Decodable, Sendable {
        let id, version, revision, title: String
        let paragraphs: [Paragraph]
    }
    let document: Document
    let accepted: String?
    var id: String { document.id }
    static func read(_ folder: URL, english: Bool, accept item: Agreement? = nil) -> [Agreement] {
        guard let bytes = essay_agreements(folder.path, item?.id ?? "", item?.document.revision ?? "", english) else { return [] }
        defer { essay_history_free(bytes) }
        return (try? JSONDecoder().decode([Agreement].self, from: Data(String(cString: bytes).utf8))) ?? []
    }
}

/// Kept outside the project controller. An old onboarding flag can never
/// activate file monitoring, browser sampling or updates before consent.
@MainActor @Observable final class AgreementGate {
    static let shared = AgreementGate()
    enum Stage { case review, restricted, permissions, ready }
    private(set) var documents: [Agreement]
    private(set) var stage: Stage
    private(set) var index = 0
    private(set) var problem = false
    private(set) var backupRunning = false
    let storage: WritingProcessStorage
    let defaults: UserDefaults
    let folder: URL
    let english: Bool
    var complete: Bool { documents.count == 3 && documents.allSatisfy { $0.accepted != nil } }
    var current: Agreement? { documents.indices.contains(index) ? documents[index] : nil }

    init(storage: WritingProcessStorage = WritingProcessStorage(), defaults: UserDefaults = .standard,
         english: Bool = !WritingProcessController.isChinese) {
        self.storage = storage
        self.defaults = defaults
        self.english = english
        folder = storage.rootDirectory.deletingLastPathComponent().appendingPathComponent("Agreements")
        let items = Agreement.read(folder, english: english)
        documents = items
        let missing = items.firstIndex { $0.accepted == nil }
        index = missing ?? 0
        if items.count != 3 { stage = .restricted; problem = true }
        else if missing != nil { stage = defaults.bool(forKey: "policy.declined") ? .restricted : .review }
        else { stage = .ready }
    }

    func accept() {
        guard stage == .review, let current else { return }
        let items = Agreement.read(folder, english: english, accept: current)
        guard items.count == 3, items[index].accepted != nil else { problem = true; return }
        documents = items
        problem = false
        if let next = items.firstIndex(where: { $0.accepted == nil }) {
            index = next
        } else {
            defaults.removeObject(forKey: "policy.declined")
            stage = .permissions
        }
    }
    func decline() {
        guard !complete else { return }
        defaults.set(true, forKey: "policy.declined")
        stage = .restricted
    }
    func review() {
        guard !backupRunning else { return }
        documents = Agreement.read(folder, english: english)
        guard documents.count == 3 else { problem = true; return }
        problem = false
        index = documents.firstIndex { $0.accepted == nil } ?? 0
        stage = .review
    }
    func enter() {
        guard stage == .permissions, complete else { return }
        stage = .ready
    }
    func backup(_ destination: URL) async -> Bool {
        guard stage == .restricted, !backupRunning else { return false }
        backupRunning = true
        defer { backupRunning = false }
        let values = ["local.author", "local.symbol", "local.portrait"].reduce(into: [String:String]()) { result,key in
            if let photo = defaults.data(forKey:key) { result[key] = photo.base64EncodedString() }
            else if let text = defaults.string(forKey:key) { result[key] = text }
        }
        let profile = values.isEmpty ? "" : String(decoding: (try? JSONEncoder().encode(values)) ?? Data(), as: UTF8.self)
        let source = storage.rootDirectory
        return await Task.detached(priority: .userInitiated) {
            essay_backup_local(source.path, destination.path, profile)
        }.value
    }
}

private struct AgreementText: View {
    let item: Agreement
    private func isTable(_ part: Agreement.Paragraph) -> Bool {
        part.kind == "table_header" || part.kind == "table_row"
    }
    @ViewBuilder private func textRow(_ part: Agreement.Paragraph) -> some View {
        let kind = part.kind ?? "text"
        Text(verbatim: part.text)
            .font(part.level == 2 ? .title3.weight(.semibold)
                  : part.level == 3 ? .headline
                  : kind == "subtitle" ? .subheadline.weight(.semibold)
                  : part.emphasis == true ? .body.weight(.semibold)
                  : kind == "meta" ? .callout : .body)
            .foregroundStyle(kind == "meta" || kind == "subtitle" ? .secondary : .primary)
            .lineSpacing(4).fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(kind == "notice" ? 11 : 0)
            .background(kind == "notice" ? Color.accentColor.opacity(0.09) : Color.clear,
                        in: .rect(cornerRadius: 9))
            .padding(.horizontal, 22)
            .padding(.top, part.level == 2 ? 18 : part.level == 3 ? 10 : kind == "meta" ? 3 : 6)
            .padding(.bottom, kind == "meta" ? 2 : 8)
            .accessibilityAddTraits(part.level > 0 ? .isHeader : [])
    }
    @ViewBuilder private func tableRow(_ part: Agreement.Paragraph) -> some View {
        let cells = part.cells ?? []
        let header = part.kind == "table_header"
        HStack(alignment: .top, spacing: 12) {
            ForEach(Array(cells.enumerated()), id: \.offset) { index, cell in
                Text(verbatim: cell)
                    .font(header ? .callout.weight(.semibold) : .callout)
                    .lineSpacing(3).fixedSize(horizontal: false, vertical: true)
                    .frame(width: index == 0 ? 132 : nil, alignment: .topLeading)
                    .frame(maxWidth: index == 0 ? nil : .infinity, alignment: .topLeading)
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(header ? Color.secondary.opacity(0.11) : Color(nsColor: .textBackgroundColor))
        .overlay(alignment: .bottom) { Divider() }
        .padding(.horizontal, 22)
        .padding(.top, header ? 6 : 0)
    }
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(item.document.paragraphs.enumerated()), id: \.offset) { _, part in
                    if isTable(part) { tableRow(part) } else { textRow(part) }
                }
            }.textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 14)
        }
        .id(item.id)
        .background(StudioSurface.group, in: .rect(cornerRadius: 15))
    }
}

struct AgreementSetup: View {
    @Bindable var gate: AgreementGate
    var body: some View {
        ZStack {
            Rectangle().fill(StudioSurface.canvas).ignoresSafeArea()
            switch gate.stage {
            case .review:
                if let item = gate.current {
                    VStack(alignment: .leading, spacing: 16) {
                        HStack(alignment: .center, spacing: 15) {
                            Image(systemName: ["doc.text","hand.raised","rectangle.inset.filled.and.person.filled"][gate.index])
                                .font(.system(size: 34, weight: .regular)).foregroundStyle(Color.accentColor)
                                .accessibilityHidden(true)
                            VStack(alignment: .leading, spacing: 4) {
                                Text(verbatim: item.document.title).font(.title.bold()).accessibilityAddTraits(.isHeader)
                                Text(L10n.text("Agreement %@ of 3", gate.index+1)).font(.callout).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Text(Product.name).font(.headline).foregroundStyle(.secondary)
                        }
                        AgreementText(item: item)
                        if gate.problem { Text(L10n.text("Consent could not be saved. Check local storage.")).foregroundStyle(.red) }
                        HStack {
                            Button(L10n.text("Decline")) { gate.decline() }.keyboardShortcut(.cancelAction)
                            Spacer()
                            Button(L10n.text("Agree and Continue")) { gate.accept() }
                                .modifier(PrimaryRecordingButton())
                                .accessibilityLabel(L10n.text("Agree to %@", item.document.title))
                        }.controlSize(.large)
                    }.frame(maxWidth: 762, maxHeight: 756).padding(36)
                }
            case .restricted: RestrictedDataView(gate: gate)
            case .permissions: PermissionGuide { gate.enter() }
            case .ready: EmptyView()
            }
        }.frame(minWidth: 810, minHeight: 580)
    }
}

struct AgreementLibrary: View {
    @Environment(\.dismiss) private var dismiss
    let gate: AgreementGate
    @State private var index = 0
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Picker(L10n.text("Agreements"), selection: $index) {
                    ForEach(Array(gate.documents.enumerated()), id: \.element.id) { i, item in
                        Text(verbatim: item.document.title).tag(i)
                    }
                }.labelsHidden().fixedSize()
                Spacer()
                Button(L10n.text("Done")) { dismiss() }.keyboardShortcut(.cancelAction)
            }
            if gate.documents.indices.contains(index) {
                let item = gate.documents[index]
                AgreementText(item: item)
                if let time = item.accepted {
                    Text(L10n.text("Agreed on %@", (try? Date(time, strategy: .iso8601.time(includingFractionalSeconds: true)))?.formatted() ?? time))
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
        }.padding(24).frame(width: 670, height: 544).presentationBackground(StudioSurface.canvas)
    }
}

private struct RestrictedDataView: View {
    @Bindable var gate: AgreementGate
    @State private var projects: [WritingProject] = []
    @State private var showingData = false
    @State private var permissions = false
    @State private var pending: WritingProject?
    @State private var result = ""
    private var hasProfile: Bool {
        ["local.author","local.portrait","local.symbol"].contains { gate.defaults.object(forKey:$0) != nil }
    }
    private var hasData: Bool { !projects.isEmpty || hasProfile }
    var body: some View {
        VStack(spacing: 18) {
            Image(systemName: "nosign").font(.system(size: 56, weight: .light)).accessibilityHidden(true)
            Text(L10n.text("Agreements not accepted")).font(.largeTitle.bold())
            Text(gate.problem ? L10n.text("Agreements could not be loaded.") :
                    hasData ? L10n.text("Your local data is still available. Recording and file checks are off.") :
                    L10n.text("There is no local data to export."))
                .multilineTextAlignment(.center).foregroundStyle(.secondary)
            HStack(spacing: 12) {
                Button(L10n.text("Export My Data…"), action: export).disabled(!hasData)
                Button(L10n.text("Review the Three Agreements")) { gate.review() }.modifier(PrimaryRecordingButton())
                Button(L10n.text("Quit")) { NSApp.terminate(nil) }
            }.controlSize(.large)
            HStack(spacing: 20) {
                if hasData { Button(L10n.text("Manage Local Data…")) { showingData = true } }
                Button(L10n.text("Manage Permissions…")) { permissions = true }
            }.buttonStyle(.borderless)
            if gate.backupRunning { ProgressView() }
            if !result.isEmpty { Text(result).font(.callout) }
        }.padding(30).disabled(gate.backupRunning)
            .onAppear { projects = gate.storage.loadProjects() }
            .sheet(isPresented: $permissions) { PermissionGuide(manage: true) { permissions = false } }
            .sheet(isPresented: $showingData) {
                VStack(alignment: .leading, spacing: 12) {
                    Text(L10n.text("Manage local data")).font(.title2.bold())
                    Text(L10n.text("Only the local project goes to Trash. Linked originals are left in place.")).foregroundStyle(.secondary)
                    List(projects) { project in
                        HStack {
                            Text(verbatim:project.title).lineLimit(1)
                            Spacer()
                            Button(L10n.text("Move to Trash…")) { pending = project }.disabled(gate.backupRunning)
                        }.padding(.vertical,4)
                    }
                    if !result.isEmpty { Text(result).font(.caption) }
                    HStack {
                        if hasProfile {
                            Button(L10n.text("Remove Local Profile…")) {
                                let alert = NSAlert()
                                alert.messageText = L10n.text("Remove your byline and picture from this device?")
                                alert.addButton(withTitle:L10n.text("Cancel"))
                                alert.addButton(withTitle:L10n.text("Delete"))
                                if alert.runModal() == .alertSecondButtonReturn {
                                    for key in ["local.author","local.portrait","local.symbol"] { gate.defaults.removeObject(forKey:key) }
                                    result = L10n.text("Local profile removed.")
                                    showingData = false
                                }
                            }
                        }
                        Spacer()
                        Button(L10n.text("Done")) { showingData = false }.keyboardShortcut(.cancelAction)
                    }
                }.padding(22).frame(width: 580,height: 420)
                    .confirmationDialog(L10n.text("Move this project to Trash?"), isPresented: Binding(
                        get: { pending != nil }, set: { if !$0 { pending = nil } }
                    ), presenting: pending) { item in
                        Button(L10n.text("Move to Trash"),role:.destructive) { remove(item) }
                        Button(L10n.text("Cancel"),role:.cancel) {}
                    } message: { item in Text(verbatim: item.title) }
            }
    }
    private func remove(_ item: WritingProject) {
        let url = gate.storage.projectDirectory(for:item.id)
        let managed = url.appendingPathComponent("Managed")
        do {
            guard try url.resourceValues(forKeys:[.isSymbolicLinkKey]).isSymbolicLink != true else { throw CocoaError(.fileReadInvalidFileName) }
            if FileManager.default.fileExists(atPath:managed.path) {
                guard try FileManager.default.contentsOfDirectory(atPath:managed.path).isEmpty else {
                    result = L10n.text("Move managed documents before deleting this project.")
                    return
                }
            }
            try FileManager.default.trashItem(at:url,resultingItemURL:nil)
            projects = gate.storage.loadProjects()
        } catch { result = error.localizedDescription }
    }
    private func export() {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.zip]
        panel.nameFieldStringValue = "Essay Recording.zip"
        panel.message = L10n.text("Private local backup including original screenshots. Keep this unencrypted ZIP private.")
        guard panel.runModal() == .OK, let dest = panel.url else { return }
        Task {
            result = await gate.backup(dest) ? L10n.text("Local backup saved.") :
                L10n.text("Backup failed. Use a new name outside the project folder and check available space.")
        }
    }
}
