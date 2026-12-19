import SwiftUI

struct WorkspaceView: View {
    @Bindable var store: HistoryStore
    let research: Bool
    let startFiles: () -> Void
    let timeline: (Int64) -> Void
    @State private var query = ""
    @State private var selected: String?
    @State private var selectedSource: Int64?
    @State private var showHistory = false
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
                if research { library }
                else if showHistory || state.root.isEmpty { allVersions }
                else if files.isEmpty {
                    ContentUnavailableView(query.isEmpty ? "文件夹中暂无可记录的文件" : "没有匹配的文件", systemImage: "folder",
                        description: Text(query.isEmpty ? "将文档保存到所选文件夹，录制时会自动检查。" : "请尝试其他文件名。"))
                } else {
                    fileBrowser
                }
            }
        }
        .onAppear {
            if research, let item = store.selectedReference { selectedSource = item.id; store.selectedReference = nil }
        }
        .onChange(of: research) { query = ""; selected = nil; selectedSource = nil }
        .onChange(of: state.root) { selected = nil; showHistory = false }
        .confirmationDialog("解除当前工作空间？", isPresented: $disconnect) {
            Button("解除关联，保留已有版本") { store.send("unbind") }
        } message: { Text("原文件不会被修改，录制时将停止检查此文件夹。") }
        .confirmationDialog("使用托管工作空间？", isPresented: $managing) {
            Button("创建或打开托管文件夹") { store.send("managed") }
        } message: { Text("在项目内使用单独的文件夹，可以选择要复制的文件。切换后保留原工作空间的历史。") }
    }

    private var unbound: some View {
        VStack(spacing: 14) {
            Spacer(minLength: 20)
            Image(systemName: "folder.badge.plus").font(.system(size: 45, weight: .light))
                .symbolRenderingMode(.hierarchical).foregroundStyle(.tint)
            Text("从写作文件夹开始").font(.title2.weight(.semibold))
            Text("继续在 Word、Pages 或 WPS 中写作。\n在这里对比已保存的版本，原件留在原处。")
                .multilineTextAlignment(.center).foregroundStyle(.secondary).lineSpacing(4)
            HStack(spacing: 12) {
                Button("关联本地文件夹…") { store.choose(true) }.modifier(PrimaryRecordingButton())
                Button("使用托管文件夹") { managing = true }.modifier(QuietControl())
            }.controlSize(.large).disabled(store.busy || store.recording).padding(.top, 6)
            Spacer()
        }.frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private var header: some View {
        HStack(spacing: 10) {
            if !research {
                Menu {
                    Button("关联本地文件夹…") { store.choose(true) }.disabled(store.recording)
                    Button("使用托管文件夹") { managing = true }.disabled(store.recording || state.managed)
                    if !state.root.isEmpty {
                        if state.managed { Button("添加文件夹或文件…") { store.pickManaged() } }
                        Button("在访达中打开") { NSWorkspace.shared.open(URL(fileURLWithPath: state.root)) }
                        Button("记录范围与容量…") { store.pendingFolder = nil; store.policyEditor = true }
                        Divider()
                        Button("解除关联…") { disconnect = true }.disabled(store.recording)
                    }
                    Button("管理存储空间…") { store.showStorage = true }
                } label: {
                    Label(state.root.isEmpty ? "关联文件夹" : (state.root as NSString).lastPathComponent, systemImage: "folder")
                        .lineLimit(1).truncationMode(.middle)
                }.frame(maxWidth: 160).help(state.root)
                if !state.root.isEmpty {
                    Button { showHistory.toggle() } label: {
                        Label(showHistory ? "当前文件" : "全部历史", systemImage: showHistory ? "folder" : "clock.arrow.circlepath")
                    }.fixedSize()
                    Button { store.send("rescan", store.activeSession) } label: {
                        Image(systemName: "arrow.clockwise")
                    }.help("重新检查全部文件")
                }
            } else {
                Text("资料库").font(.headline)
                Text("\(state.sources.count)").foregroundStyle(.secondary).monospacedDigit()
            }
            Spacer(minLength: 2)
            HStack(spacing: 5) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField(research ? "搜索资料与正文" : "搜索文件", text: $query)
                    .textFieldStyle(.plain)
                    .onSubmit { if research { store.send("search", query) } }
                if !query.isEmpty { Button { query = "" } label: { Image(systemName: "xmark.circle.fill") }.buttonStyle(.plain).foregroundStyle(.secondary) }
            }.padding(.horizontal, 10).padding(.vertical, 6).frame(minWidth: 100, maxWidth: 190)
                .background(.quinary, in: .capsule)
            if research {
                Menu {
                    Button("添加文件夹或文件…") { store.chooseResearch() }
                    Button("添加网页链接…") { store.prompt = "link" }
                } label: { Label("添加资料", systemImage: "plus") }.fixedSize()
            } else if !state.root.isEmpty && !store.recording {
                Button("仅记录文件", action: startFiles).modifier(QuietControl()).fixedSize()
            }
        }.disabled(store.busy).padding(.horizontal, 18).padding(.vertical, 13)
        .task(id: query) {
            guard research && !query.isEmpty else { return }
            do { try await Task.sleep(for: .milliseconds(360)) } catch { return }
            if !Task.isCancelled { await store.perform("search", query) }
        }
    }

    private var fileBrowser: some View {
        GeometryReader { area in
            let current = files.first { $0.id == selected } ?? files.first
            HStack(spacing: 0) {
                List(selection: Binding(get: { current?.id }, set: { selected = $0 })) {
                    Section("\(state.managed ? "托管" : "关联") · \(files.count) 个文件") {
                        ForEach(files) { file in
                            DocumentRow(name: file.title, subtitle: file.pending ? "等待快照" : file.hash.isEmpty ? "仅索引" : "\(file.versions) 个版本",
                                        accessory: fileSize(file.bytes), link: false)
                                .tag(file.id)
                                .help(file.name)
                                .contextMenu {
                                    Button("在时间线中显示") { timeline(file.latest) }
                                    Button("在访达中显示") { reveal(file) }
                                }
                        }
                    }
                }.listStyle(.inset).scrollContentBackground(.hidden)
                if let current {
                    Divider()
                    InlineFileHistoryPanel(store: store, file: current, timeline: timeline) { reveal(current) }
                        .frame(width: min(410, max(308, area.size.width * 0.45)))
                }
            }
        }
    }

    private func reveal(_ file: WorkspaceFile) {
        let url = URL(fileURLWithPath: state.root).appendingPathComponent(file.name)
        NSWorkspace.shared.activateFileViewerSelecting([url])
    }

    private func versionRow(_ item: HistoryItem, number: Int?) -> some View {
        HStack {
            Button { store.openVersion = item } label: {
                HStack(spacing: 10) {
                    Image(systemName: item.pinned ? "pin.fill" : "doc.text").foregroundStyle(.tint)
                    VStack(alignment: .leading, spacing: 4) {
                        Text(number.map { "第 \($0) 版" } ?? item.name).fontWeight(.medium).lineLimit(1)
                        Text(item.date?.formatted(date: .abbreviated, time: .standard) ?? item.time)
                            .font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                    }
                    Spacer()
                }.contentShape(.rect)
            }.buttonStyle(.plain)
            Menu {
                Button("对比版本…") { store.openVersion = item }
                Button("恢复为副本…") { store.save(item) }
                Button(item.pinned ? "取消固定" : "固定此版本") { store.send(item.pinned ? "unpin" : "pin", String(item.id)) }
                Button("加入资料库") { store.send("collect", String(item.id)) }
                Button("在时间线中显示") { timeline(item.id) }
            } label: { Image(systemName: "ellipsis.circle") }.menuStyle(.borderlessButton).fixedSize()
        }.padding(.vertical, 10)
    }

    private var allVersions: some View {
        List(versions) { item in versionRow(item, number: nil) }.listStyle(.inset).scrollContentBackground(.hidden)
            .overlay { if versions.isEmpty { ContentUnavailableView("暂无已保存版本", systemImage: "clock") } }
    }

    @ViewBuilder private var library: some View {
        if references.isEmpty {
            VStack(spacing: 14) {
                Image(systemName: "books.vertical").font(.system(size: 43, weight: .light)).foregroundStyle(.tint)
                Text(query.isEmpty ? "收集写作资料" : "没有匹配的资料").font(.title2.weight(.semibold))
                if query.isEmpty {
                    Text("保存文章、图片和网页链接，将引用关联到写作版本。").foregroundStyle(.secondary)
                    HStack {
                        Button("添加文件夹或文件…") { store.chooseResearch() }.modifier(PrimaryRecordingButton())
                        Button("添加链接…") { store.prompt = "link" }.modifier(QuietControl())
                    }.controlSize(.large)
                }
            }.frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            GeometryReader { area in
                let current = references.first { $0.id == selectedSource } ?? references.first
                HStack(spacing: 0) {
                    List(selection: Binding(get: { current?.id }, set: { selectedSource = $0 })) {
                        ForEach(references) { item in
                            let info = store.source(item)
                            DocumentRow(name: info?.citation.title.isEmpty == false ? info!.citation.title : item.displayName,
                                        subtitle: "\(info?.notes ?? 0) 条笔记 · \(info?.related.count ?? 0) 个关联",
                                        accessory: item.date?.formatted(date: .numeric, time: .omitted) ?? "", link: item.kind == "reference.link")
                                .tag(item.id)
                                .contextMenu {
                                    Button("在时间线中显示") { timeline(item.id) }
                                    Button("移除资料…", role: .destructive) { store.removing = item }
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

    @State private var selectedVersionID: Int64?
    @State private var changes = [LineChange]()
    @State private var preview = ""
    @State private var loading = false
    @State private var showDetails = false

    private var items: [HistoryItem] { store.versions(file.id) }
    private var current: HistoryItem? {
        items.first { $0.id == selectedVersionID } ?? items.first
    }
    private var addedCount: Int { changes.filter { $0.kind == "add" }.count }
    private var removedCount: Int { changes.filter { $0.kind == "remove" }.count }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                Text(file.title).font(.headline).lineLimit(1).truncationMode(.middle)
                Spacer()
                Button(action: reveal) { Image(systemName: "folder") }
                    .buttonStyle(.borderless)
                    .help("在访达中显示")
            }
            let parent = (file.name as NSString).deletingLastPathComponent
            if !parent.isEmpty {
                Text(parent).foregroundStyle(.secondary).font(.caption).lineLimit(1).truncationMode(.middle)
            }
            HStack {
                Picker("记录方式", selection: Binding(get: { file.policy }, set: {
                    store.send("file-policy", file.id + "\n" + $0)
                })) {
                    Text("跟随项目").tag("")
                    Text("仅索引").tag("index")
                    Text("保存版本").tag("versions")
                }
                .labelsHidden()
                .frame(width: 112)
                .disabled(store.busy)
                Spacer()
                Text(items.isEmpty ? "无快照" : "\(items.count) 个版本")
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            Divider()
            if let current {
                HStack(spacing: 8) {
                    Picker("版本", selection: Binding(
                        get: { current.id },
                        set: { selectedVersionID = $0 }
                    )) {
                        ForEach(Array(items.enumerated()), id: \.element.id) { index, item in
                            Text("第 \(items.count - index) 版 · \(item.date?.formatted(date: .numeric, time: .shortened) ?? item.time)")
                                .tag(item.id)
                        }
                    }
                    .labelsHidden()
                    Menu {
                        Button("对比任意两版…") { store.openVersion = current }
                        Button("恢复为副本…") { store.save(current) }
                        Button(current.pinned ? "取消固定" : "固定此版本") { store.send(current.pinned ? "unpin" : "pin", String(current.id)) }
                        Button("加入资料库") { store.send("collect", String(current.id)) }
                        Button("在时间线中显示") { timeline(current.id) }
                    } label: { Image(systemName: "ellipsis.circle") }
                        .menuStyle(.borderlessButton)
                        .fixedSize()
                }
                if !changes.isEmpty && !current.parent.isEmpty {
                    HStack(spacing: 10) {
                        Text("+\(addedCount)").font(.caption.monospacedDigit().weight(.semibold)).foregroundStyle(.green)
                        Text("−\(removedCount)").font(.caption.monospacedDigit().weight(.semibold)).foregroundStyle(.red)
                        Text("较上一版").font(.caption).foregroundStyle(.secondary)
                        Spacer()
                    }
                }
                Group {
                    if loading {
                        ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                    } else if !changes.isEmpty {
                        ScrollView {
                            LazyVStack(alignment: .leading, spacing: 3) {
                                ForEach(Array(changes.prefix(16).enumerated()), id: \.offset) { _, line in
                                    DiffLine(line: line, plain: current.parent.isEmpty)
                                }
                                if changes.count > 16 {
                                    Button("查看全部 \(changes.count) 行变动…") { store.openVersion = current }
                                        .buttonStyle(.borderless)
                                        .font(.caption)
                                        .padding(.top, 4)
                                }
                            }
                            .textSelection(.enabled)
                        }
                    } else if !preview.isEmpty {
                        ScrollView {
                            Text(preview)
                                .font(.callout)
                                .foregroundStyle(.secondary)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .textSelection(.enabled)
                        }
                    } else {
                        Text("此版本无文本差异预览，可打开完整对比或恢复副本。")
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    }
                }
                .padding(10)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .background(StudioSurface.canvas, in: .rect(cornerRadius: 12))

                DisclosureGroup("校验与详情", isExpanded: $showDetails) {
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
                    Button("完整对比…") { store.openVersion = current }
                    Spacer()
                    Button("恢复副本…") { store.save(current) }
                        .modifier(QuietControl())
                }
            } else {
                Text("没有已保存的版本").font(.headline)
                Text("仅索引会记录文件名、大小和变动时间。切换为「保存版本」后，这里将直接显示修改摘要和差异预览。")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                Spacer()
            }
        }
        .padding(17)
        .background(StudioSurface.group, ignoresSafeAreaEdges: [])
        .onChange(of: file.id) { selectedVersionID = nil }
        .task(id: "\(file.id)-\(current?.id ?? 0)") {
            guard let folder = store.folder, let current else {
                changes = []
                preview = ""
                loading = false
                return
            }
            loading = true
            let keyID = current.id
            do {
                let reply = try await HistoryEngine.shared.run(folder, "diff", String(keyID))
                guard !Task.isCancelled else { return }
                changes = reply.changes
                preview = reply.preview
            } catch {
                guard !Task.isCancelled else { return }
                changes = []
                preview = error.localizedDescription
            }
            loading = false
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
