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
                            Link("访问网页", destination: url)
                        }
                    } else {
                        Button("阅读") { store.open(item) }.modifier(PrimaryRecordingButton())
                    }
                    Button("复制引用") { store.copyCitation(source) }
                    Menu {
                        Button("编辑引用…") { store.editingCitation = item }
                        Button("在时间线中显示") { timeline(item.id) }
                        if !item.hash.isEmpty {
                            Button("另存副本…") { store.save(item) }
                            if item.name.lowercased().hasSuffix(".pdf") {
                                Button("重新索引 PDF") { store.index(item) }
                            }
                        }
                        Divider()
                        Button("移除资料…", role: .destructive) { store.removing = item }
                    } label: { Image(systemName: "ellipsis.circle") }.fixedSize()
                }
                if source.pages > 0 { Text("已索引 \(source.pages) 页").font(.caption).foregroundStyle(.secondary) }
                Divider()
                HStack {
                    Text("关联版本").font(.headline)
                    Spacer()
                    Button("关联…") { store.linking = item }.buttonStyle(.borderless)
                }
                if source.related.isEmpty { hint("可将资料关联到引用它的文档版本。") }
                ForEach(store.snapshot.entries.filter { source.related.contains($0.id) }) { version in
                    HStack {
                        Button { store.openVersion = version } label: {
                            VStack(alignment: .leading, spacing: 3) {
                                Text(version.displayName).lineLimit(1)
                                Text(version.date?.formatted() ?? version.time).font(.caption).foregroundStyle(.secondary)
                            }
                        }.buttonStyle(.plain)
                        Spacer()
                        Button { store.send("detach", "\(item.id)\n\(version.id)") } label: { Image(systemName: "link.badge.minus") }
                            .buttonStyle(.borderless).help("解除关联")
                    }
                }
                Divider()
                HStack {
                    Text("笔记与批注").font(.headline)
                    Spacer()
                    Button("新建笔记") { store.noteID = item.id; store.prompt = "note" }.buttonStyle(.borderless)
                }
                if source.notes == 0 { hint("阅读时可记录页码、摘录和想法。") }
                ForEach(store.snapshot.entries.filter { $0.resource == item.resource && ["reference.note","reference.annotation"].contains($0.kind) }) { note in
                    VStack(alignment: .leading, spacing: 6) {
                        if let annotation = note.annotation {
                            Button("第 \(annotation.page) 页" + (annotation.source == "ocr" ? " · OCR" : "")) {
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
            Text("编辑引用").font(.title2.bold())
            Form {
                TextField("标题", text: $info.title)
                TextField("作者", text: $info.author)
                TextField("日期或年份", text: $info.date)
                TextField("刊物或出版社", text: $info.publisher)
                TextField("页码或章节", text: $info.location)
                TextField("来源网址", text: $info.url)
            }
            HStack {
                Spacer()
                Button("取消") { close() }.keyboardShortcut(.cancelAction)
                Button("保存") { store.submit("citation", info, id: item.id); close() }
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
            Text("关联到文档版本").font(.title2.bold())
            TextField("搜索文件", text: $query)
            List(versions) { version in
                Button {
                    store.send("associate", "\(item.id)\n\(version.id)")
                    close()
                } label: {
                    DocumentRow(name: version.name, subtitle: version.date?.formatted(date: .abbreviated, time: .standard) ?? version.time, accessory: "关联", link: false)
                }.buttonStyle(.plain)
            }.overlay { if versions.isEmpty { ContentUnavailableView("没有可关联的版本", systemImage: "doc.on.doc") } }
            HStack { Spacer(); Button("取消") { close() }.keyboardShortcut(.cancelAction) }
        }.padding(22).frame(width: 490, height: 420)
        .presentationBackground(StudioSurface.canvas)
    }
}

struct HistoryPanels: ViewModifier {
    @Bindable var store: HistoryStore
    let timeline: (Int64) -> Void
    func body(content: Content) -> some View {
        content
            .alert("移除这条资料与批注？", isPresented: Binding(get: { store.removing != nil }, set: { if !$0 { store.removing = nil } }), presenting: store.removing) { item in
                Button("取消", role: .cancel) {}
                Button("移除", role: .destructive) { store.send("remove-reference", "\(item.id)\n") }
            } message: { item in Text("「\(item.displayName)」将从本项目的资料库和搜索索引中移除，保留其他版本仍在使用的内容。") }
            .alert("导出项目归档？", isPresented: $store.archiveConfirmation) {
                Button("选择位置…") { store.save(nil) }
                Button("取消", role: .cancel) {}
            } message: {
                Text("包含已保存版本、资料、未选截图、备注及统计，不含仅索引的原件或文件夹授权。ZIP 未加密，请妥善保管。")
            }
            .sheet(isPresented: $store.policyEditor, onDismiss: { store.pendingFolder = nil }) { WorkspaceSettings(store: store) }
            .sheet(isPresented: $store.showStorage) { ProjectStorage(store: store) }
            .sheet(item: $store.openVersion) { item in VersionInspector(store: store, initial: item) }
            .sheet(item: $store.detail) { item in VersionInspector(store: store, initial: item) }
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
            Text(link ? "添加网页链接" : note ? "添加资料笔记" : "AI 使用声明 · 用户自述").font(.title2.bold())
            if !link && !note { Text("可记录使用的工具、用途和涉及的段落，分享时自行选择是否纳入。").foregroundStyle(.secondary) }
            TextField(link ? "https://" : "输入内容", text: $store.draft, axis: .vertical).lineLimit(1...8)
            HStack {
                Spacer()
                Button("取消") { store.prompt = nil; store.draft = "" }.keyboardShortcut(.cancelAction)
                Button("保存") {
                    if let action = store.prompt {
                        store.send(action, (note || action == "revise" ? "\(store.noteID ?? 0)\n" : "") + store.draft)
                    }
                    store.prompt = nil
                    store.draft = ""
                }.disabled(store.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty).modifier(PrimaryRecordingButton())
            }
        }.padding(22).frame(width: 460)
        .presentationBackground(StudioSurface.canvas)
    }
}
