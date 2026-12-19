import SwiftUI

struct VersionInspector: View {
    @Bindable var store: HistoryStore
    let initial: HistoryItem
    @State private var currentID: Int64?
    @State private var base: Int64 = -1
    @State private var changes = [LineChange]()
    @State private var summary = ""
    @State private var waiting = true
    @State private var showReader: ReadingCopy?
    @Environment(\.dismiss) private var close

    private var items: [HistoryItem] {
        let snapshots = store.versions(initial.resource)
        return snapshots.contains { $0.id == initial.id } ? snapshots : [initial] + snapshots
    }
    private var current: HistoryItem { items.first { $0.id == (currentID ?? initial.id) } ?? initial }
    private var key: String { String(current.id) + (base >= 0 ? "\n\(base)" : "") }
    private var readable: Bool {
        ["pdf","jpg","jpeg","heic","webp","png","tiff"].contains((current.name as NSString).pathExtension.lowercased())
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Image(systemName: "doc.on.doc").font(.title2).foregroundStyle(.tint)
                Text(current.displayName).font(.title2.bold()).lineLimit(1)
                Spacer()
                if !initial.reference {
                    Button { store.send(current.pinned ? "unpin" : "pin", String(current.id)) } label: {
                        Label(current.pinned ? "取消固定" : "固定版本", systemImage: current.pinned ? "pin.fill" : "pin")
                    }.disabled(store.busy)
                }
                Button("完成") { close() }.keyboardShortcut(.defaultAction)
            }
            if !initial.reference {
                HStack {
                    Picker("基准", selection: $base) {
                        Text("上一版").tag(Int64(-1))
                        Text("显示全部正文").tag(Int64(0))
                        ForEach(items.filter { $0.id != current.id }) { item in
                            Text(label(item)).tag(item.id)
                        }
                    }
                    Image(systemName: "arrow.right").foregroundStyle(.secondary)
                    Picker("查看", selection: Binding(get: { current.id }, set: { value in
                        if base == value { base = -1 }
                        currentID = value
                    })) {
                        ForEach(items) { item in Text(label(item)).tag(item.id) }
                    }
                }
            }
            Group {
                if waiting { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) }
                else if changes.isEmpty {
                    VStack(alignment: .leading, spacing: 18) {
                        Text(summary).lineSpacing(6).textSelection(.enabled)
                        if readable { Button("打开此版预览", action: read) }
                    }.frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 3) {
                            ForEach(Array(changes.enumerated()), id: \.offset) { _, line in
                                DiffLine(line: line, plain: initial.reference || base == 0 || (current.parent.isEmpty && base < 0))
                            }
                        }.textSelection(.enabled)
                    }
                }
            }.padding(12).background(StudioSurface.group, in: .rect(cornerRadius: 14))
            HStack {
                VStack(alignment: .leading, spacing: 3) {
                    if current.name.lowercased().hasSuffix(".docx") { Text("仅比较正文和表格，忽略已删除修订、页眉、批注和样式。") }
                    if summary.contains("预览已截断") { Text("预览已截断，可另存完整原件。") }
                    Text("SHA-256   " + String(current.hash.prefix(16)) + "…").monospaced().help(current.hash)
                }.font(.caption).foregroundStyle(.secondary)
                Spacer()
                if !initial.reference { Button("加入资料库") { store.send("collect", String(current.id)) }.disabled(store.busy) }
                Button("恢复为副本…") { store.save(current) }.modifier(PrimaryRecordingButton())
            }
            if !store.message.isEmpty { Text(store.message).font(.caption).foregroundStyle(.secondary) }
        }.padding(22).frame(width: 738, height: 528)
        .presentationBackground(StudioSurface.canvas)
            .task(id: key) {
                guard let folder = store.folder else { return }
                waiting = true
                let query = key
                do {
                    let reply = try await HistoryEngine.shared.run(folder,"diff",query)
                    guard !Task.isCancelled, query == key else { return }
                    changes = reply.changes
                    summary = reply.preview
                } catch {
                    guard !Task.isCancelled else { return }
                    changes = []
                    summary = error.localizedDescription
                }
                waiting = false
            }
            .sheet(item: $showReader) { copy in ResearchReader(copy: copy, store: store) }
    }

    private func read() {
        guard let folder = store.folder else { return }
        let item = current
        Task {
            do {
                let data = try await HistoryEngine.shared.contents(folder,item.id)
                showReader = ReadingCopy(item: item, data: data)
            } catch { summary = error.localizedDescription }
        }
    }

    private func label(_ item: HistoryItem) -> String {
        let versions = items.filter(\.version)
        let number = versions.firstIndex { $0.id == item.id }.map { "第 \(versions.count - $0) 版 · " } ?? ""
        return number + (item.date?.formatted(date: .numeric, time: .standard) ?? item.time)
    }
}

struct DiffLine: View {
    let line: LineChange
    var plain = false
    var body: some View {
        let deleted = line.kind == "remove"
        let color: Color = plain ? .primary : deleted ? .red : .green
        HStack(alignment: .firstTextBaseline, spacing: 9) {
            Text("\(line.line)").font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                .frame(width: 38, alignment: .trailing)
            if !plain {
                Text(deleted ? "−" : "+").font(.body.bold().monospaced()).foregroundStyle(color)
                    .accessibilityLabel(deleted ? "删除" : "新增")
            }
            Text("\(Text(line.prefix).foregroundStyle(.secondary))\(Text(line.text).foregroundStyle(color).strikethrough(deleted && !plain))\(Text(line.suffix).foregroundStyle(.secondary))")
                .lineSpacing(4).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }.padding(.vertical, 6).padding(.horizontal, 5).background(plain ? .clear : color.opacity(0.085), in: .rect(cornerRadius: 6))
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
            Text(store.pendingFolder == nil ? "记录范围与容量" : "关联工作空间").font(.title2.bold())
            Label(store.pendingFolder?.path ?? store.snapshot.root, systemImage: "folder")
                .foregroundStyle(.secondary).lineLimit(2).truncationMode(.middle)
            Picker("默认方式", selection: $settings.mode) {
                Text("仅索引").tag("index")
                Text("保存版本").tag("versions")
            }.pickerStyle(.segmented)
            Text(settings.mode == "versions" ? "读取常用文档和图片，单文件至多 64 MiB。保存副本用于比较和恢复，原件保持不变。" : "仅记录文件名、大小、时间和文件标识。已单独指定保存版本的文件沿用自己的设置。")
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            TextField("排除项目", text: $settings.exclude, prompt: Text("例如 私人, *.jpg, 草稿/附件"))
                .textFieldStyle(.roundedBorder)
            HStack {
                Text("版本库上限")
                Spacer()
                TextField("0", value: $settings.quota, format: .number.grouping(.never)).frame(width: 86)
                Text("MiB").foregroundStyle(.secondary)
            }
            Text("0 表示不设上限。达到上限后仅登记变动，已有版本不会自动删除。")
                .font(.caption).foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button("取消") { close() }.keyboardShortcut(.cancelAction)
                Button(store.pendingFolder == nil ? "应用" : "关联") {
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
                Text("项目存储空间").font(.title2.bold())
                Spacer()
                Button("完成") { close() }.keyboardShortcut(.defaultAction)
            }
            let total = stats.database + stats.screenshots + stats.managed + stats.exports
            Text(fileSize(total)).font(.largeTitle.weight(.medium)).monospacedDigit()
            VStack(spacing: 10) {
                metric("截图", stats.screenshots)
                metric("历史数据库与索引", stats.database)
                metric("托管文件", stats.managed)
                metric("其他项目文件", stats.exports)
                Divider()
                metric("版本及资料原始大小", stats.logical)
                metric("去重压缩后的对象", stats.stored)
                Text("\(stats.versions) 个版本 · \(stats.objects) 个独立对象 · \(stats.deltas) 个增量")
                    .font(.caption).foregroundStyle(.secondary).frame(maxWidth: .infinity, alignment: .leading)
            }.padding(16).background(StudioSurface.group, in: .rect(cornerRadius: 14))
            HStack {
                Button("校验完整性") { store.send("verify") }
                Button("清除缓存 · \(fileSize(stats.cache))") { store.send("clear-cache") }
                Spacer()
                if store.busy { ProgressView().controlSize(.small) }
            }.disabled(store.busy)
            HStack {
                Stepper("每个文件保留最近 \(keep) 版", value: $keep, in: 1...1000)
                Spacer()
                Button("预览清理范围…") {
                    Task {
                        await store.perform("estimate", String(keep))
                        let u = store.snapshot.usage
                        guard !store.snapshot.token.isEmpty else { return }
                        token = store.snapshot.token
                        preview = "将移除 \(u.expiring) 个旧版本快照，预计可回收 \(fileSize(u.reclaimable)) 的对象数据。固定版本、有关联的版本和还原所需的数据会保留。此操作无法撤销。"
                        confirm = u.expiring > 0
                        if !confirm { store.message = "当前策略下没有可清理的版本。" }
                    }
                }
            }.disabled(store.busy || store.recording)
            Text(store.message.isEmpty ? "容量上限可在工作空间的记录设置中调整。" : store.message).font(.callout).foregroundStyle(.secondary)
        }.frame(width: 460).padding(24)
        .presentationBackground(StudioSurface.canvas)
            .task { await store.perform("storage", "") }
            .alert("清理历史版本？", isPresented: $confirm) {
                Button("取消", role: .cancel) {}
                Button("确认清理", role: .destructive) { store.send("prune", "\(keep)\n" + token) }
            } message: { Text(preview) }
    }

    private func metric(_ title: String, _ size: Int64) -> some View {
        HStack { Text(title); Spacer(); Text(fileSize(size)).monospacedDigit().foregroundStyle(.secondary) }
    }
}
