#if os(macOS)
import AppKit
import Foundation
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

enum WritingFrameFilter: String, CaseIterable, Identifiable {
    case all
    case selected
    case excluded

    var id: String { rawValue }

    var title: String {
        switch self {
        case .all: WritingProcessController.localized("All", "全部")
        case .selected: WritingProcessController.localized("Selected", "已选")
        case .excluded: WritingProcessController.localized("Excluded", "未选")
        }
    }
}

struct MacWritingProcessView: View {
    @Bindable private var controller: WritingProcessController

    init(controller: WritingProcessController) {
        self.controller = controller
    }

    @State private var history = HistoryStore()
    @State private var hub: Bool?
    @State private var section = 0
    @State private var filter: WritingFrameFilter = .all
    @State private var isShowingNewProject = false
    @State private var renamingProject: WritingProject?
    @State private var projectToDelete: WritingProject?
    @State private var previewFrameID: UUID?
    @State private var isShowingVideoExport = false
    @State private var isShowingStoryboardExport = false
    @State private var frameToDelete: WritingFrame?
    @State private var isConfirmingDeleteExcluded = false

    private let gridColumns = [
        GridItem(.adaptive(minimum: 205, maximum: 260), spacing: 14, alignment: .top)
    ]

    private func t(_ en: String, _ zh: String) -> String {
        WritingProcessController.localized(en, zh)
    }

    var body: some View {
        HStack(spacing: 0) {
            projectsSidebar.frame(width: 232)
                .modifier(ProjectSidebarSurface())
                .padding(.leading, 11).padding(.vertical, 11)
                .padding(.trailing, 10)
            Group {
                if let archived = hub {
                    ProjectBrowser(controller: controller, archived: archived, open: { id in
                        guard !controller.recordingState.isActive || controller.recordingState.projectID == id else { return }
                        controller.activeProjectID = id
                        filter = .all
                        hub = nil
                        section = 0
                    }, create: { isShowingNewProject = true })
                } else {
                    detailWorkspace
                }
            }.frame(maxWidth: .infinity, maxHeight: .infinity)
                .clipShape(.rect(cornerRadius: 23))
                .padding(.trailing, 11).padding(.vertical, 11)
        }
        .disabled(history.archiving)
        .overlay {
            if history.archiving {
                ProgressView(t("Exporting project…", "正在导出项目…"))
                    .padding(24).background(.regularMaterial, in: .rect(cornerRadius: 18))
            }
        }
        .background(StudioSurface.canvas)
        .modifier(HistoryPanels(store: history, timeline: goToEvent))
        .onChange(of: history.selectedReference?.id) { if history.selectedReference != nil { section = 3 } }
        .onChange(of: controller.recordingState, initial: true) {
            history.recording = controller.recordingState.isActive
            history.activeSession = controller.recordingState.isRecording ? controller.sessionID?.uuidString ?? "" : ""
        }
        .task(id: controller.activeProject?.id) {
            guard let id = controller.activeProject?.id else { return }
            await history.load(controller.storage.projectDirectory(for: id))
        }
        .task(id: controller.recordingState.isRecording ? history.snapshot.root : "") {
            guard !history.snapshot.root.isEmpty, controller.recordingState.isRecording else { return }
            let monitor = FolderMonitor(folder: history.snapshot.root)
            while !Task.isCancelled {
                do { try await Task.sleep(for: .milliseconds(500)) } catch { return }
                if controller.recordingState.isRecording && !history.busy && (history.snapshot.more || monitor.needsScan()) {
                    await history.perform("scan", controller.sessionID?.uuidString ?? "")
                }
            }
        }
        .task {
            await controller.refreshDisplays()
        }
        .sheet(isPresented: $isShowingNewProject) {
            NewWritingProjectSheet { title, interval in
                guard !controller.recordingState.isActive else { return }
                hub = nil
                filter = .all
                section = 0
                _ = controller.createProject(
                    title: title,
                    intervalSeconds: interval
                )
            }
        }
        .sheet(item: $renamingProject) { project in
            RenameWritingProjectSheet(project: project) { newTitle in
                controller.renameProject(id: project.id, newTitle: newTitle)
            }
        }
        .sheet(isPresented: Binding(
            get: { previewFrameID != nil },
            set: { if !$0 { previewFrameID = nil } }
        )) {
            if let project = controller.activeProject, previewFrameID != nil {
                WritingFrameLightboxSheet(
                    project: project,
                    selectedFrameID: $previewFrameID,
                    storage: controller.storage,
                    onToggleInclude: { id in controller.toggleFrameIncluded(projectID: project.id, frameID: id) },
                    onSaveNote: { id, note in controller.updateFrameNote(projectID: project.id, frameID: id, note: note) },
                    onDelete: { id in controller.deleteFrame(projectID: project.id, frameID: id) }
                )
            }
        }
        .sheet(isPresented: $isShowingVideoExport) {
            if let project = controller.activeProject {
                WritingVideoExportSheet(project: project, storage: controller.storage)
            }
        }
        .sheet(isPresented: $isShowingStoryboardExport) {
            if let project = controller.activeProject {
                WritingStoryboardExportSheet(project: project, storage: controller.storage)
            }
        }
        .alert(
            t("Delete Writing Project?", "删除写作项目？"),
            isPresented: Binding(
                get: { projectToDelete != nil },
                set: { if !$0 { projectToDelete = nil } }
            ),
            presenting: projectToDelete
        ) { project in
            Button(t("Delete", "删除"), role: .destructive) {
                controller.deleteProject(id: project.id)
                projectToDelete = nil
            }
            Button(t("Cancel", "取消"), role: .cancel) {
                projectToDelete = nil
            }
        } message: { project in
            Text(t(
                "This removes \(project.frames.count) screenshots, version history, sources and local exports. Linked originals stay in place.",
                "将删除「\(project.title)」中的 \(project.frames.count) 张截图、版本、资料与项目内导出文件。关联目录中的原件不受影响。"
            ))
        }
        .alert(
            t("Delete Screenshot?", "确认删除截图？"),
            isPresented: Binding(
                get: { frameToDelete != nil },
                set: { if !$0 { frameToDelete = nil } }
            ),
            presenting: frameToDelete
        ) { frame in
            Button(t("Delete", "删除"), role: .destructive) {
                if let projectID = controller.activeProject?.id {
                    controller.deleteFrame(projectID: projectID, frameID: frame.id)
                }
                frameToDelete = nil
            }
            Button(t("Cancel", "取消"), role: .cancel) {
                frameToDelete = nil
            }
        } message: { _ in
            Text(t(
                "The image file will be permanently removed, but its timestamp will remain recorded in the exported Storyboard audit trail.",
                "将永久删除这张截图，分镜仍会保留截图时间。"
            ))
        }
        .alert(
            t("Delete All Excluded Screenshots?", "删除全部未选截图？"),
            isPresented: $isConfirmingDeleteExcluded
        ) {
            Button(t("Delete Excluded", "确认删除"), role: .destructive) {
                if let projectID = controller.activeProject?.id {
                    _ = controller.deleteExcludedFrames(projectID: projectID)
                }
            }
            Button(t("Cancel", "取消"), role: .cancel) {}
        } message: {
            Text(t(
                "Excluded image files will be permanently removed, but their timestamps will remain recorded in the exported Storyboard audit trail.",
                "将永久删除未选的截图，分镜仍会保留截图时间。"
            ))
        }
    }

    // MARK: - Left Pane: Projects List

    private func goToEvent(_ id: Int64) {
        history.focusEvent = id
        section = 1
    }

    private func importProject() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.zip]
        panel.message = "导入为独立项目。Windows 旧记录如未标注时区，将按本机时区解释。"
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let root = controller.storage.rootDirectory
        history.busy = true
        Task {
            defer { history.busy = false }
            do {
                try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
                let reply = try await HistoryEngine.shared.run(root, "import-mac", url.path)
                guard let id = UUID(uuidString: reply.message),
                      let project = controller.storage.loadProjects().first(where: { $0.id == id }) else {
                    throw CocoaError(.fileReadCorruptFile)
                }
                controller.projects.insert(project, at: 0)
                controller.activeProjectID = id
                section = 0
                hub = nil
            } catch { NSApp.presentError(error) }
        }
    }

    private var projectsSidebar: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Text(Product.name).font(.headline)
                Spacer()
                Button(action: importProject) { Image(systemName: "square.and.arrow.down") }
                    .buttonStyle(.borderless).help("导入项目归档")
                Button { isShowingNewProject = true } label: { Image(systemName: "plus") }
                    .modifier(QuietControl()).help("新建项目").keyboardShortcut("n")
            }.disabled(controller.recordingState.isActive || history.busy)
                .padding(.horizontal, 16).padding(.top, 16)
            sidebarDestination(t("All Projects", "所有项目"), icon: "square.grid.2x2", archived: false)
            Text(t("Recent", "最近项目")).font(.subheadline.weight(.medium))
                .foregroundStyle(.secondary).padding(.leading, 19).padding(.top, 10)
            if controller.projects.allSatisfy(\.archived) {
                Text(t("No recent projects", "还没有最近项目")).foregroundStyle(.secondary).padding(.horizontal, 19)
                Spacer()
            } else {
                List(selection: Binding(
                    get: { hub == nil ? controller.activeProject?.id : nil },
                    set: { id in
                        if let id { controller.activeProjectID = id; hub = nil; section = 0; filter = .all }
                    }
                )) {
                    ForEach(controller.projects.filter { !$0.archived }.sorted { $0.updatedAt > $1.updatedAt }) { project in
                        projectRow(project).tag(project.id)
                            .contextMenu {
                                Button(t("Rename", "重命名")) { renamingProject = project }
                                Button(t("Archive", "归档")) { controller.toggleArchive(project.id); hub = false }
                                Divider()
                                Button(t("Delete", "删除"), role: .destructive) { projectToDelete = project }
                            }
                    }
                }.listStyle(.sidebar).scrollContentBackground(.hidden)
                    .disabled(controller.recordingState.isActive || history.busy)
            }
            if controller.activeProject != nil && hub == nil {
                Divider().padding(.horizontal, 14).padding(.top, 6)
                Text(t("Current Project", "当前项目"))
                    .font(.caption.weight(.medium))
                    .foregroundStyle(.secondary)
                    .padding(.leading, 19)
                    .padding(.top, 4)
                ProjectSidebarSections(
                    selection: $section,
                    versionCount: history.snapshot.usage.versions,
                    sourceCount: history.snapshot.sources.count
                )
            }
            if let project = controller.recordingProject {
                Button {
                    controller.activeProjectID = project.id
                    hub = nil
                } label: {
                    Label(controller.recordingState.isPaused ? "已暂停 · \(project.title)" : "记录中 · \(project.title)",
                          systemImage: controller.recordingState.isPaused ? "pause.circle" : "record.circle")
                        .foregroundStyle(controller.recordingState.isPaused ? .orange : .red)
                        .lineLimit(1)
                }.buttonStyle(.plain).padding(.horizontal, 18)
            }
            sidebarDestination(t("Archive", "已归档"), icon: "archivebox", archived: true)
                .padding(.bottom, 10)
        }
    }

    private func sidebarDestination(_ name: String, icon: String, archived: Bool) -> some View {
        Button { hub = archived } label: {
            Label(name, systemImage: icon)
                .fontWeight(hub == archived ? .semibold : .regular)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 12).padding(.vertical, 9)
                .background(hub == archived ? Color.primary.opacity(0.11) : .clear, in: .rect(cornerRadius: 11))
                .contentShape(.rect)
        }.buttonStyle(.plain).padding(.horizontal, 9)
            .disabled(history.busy && !controller.recordingState.isActive)
    }

    private func projectRow(_ project: WritingProject) -> some View {
        let isRecordingThis = controller.recordingState == .recording(projectID: project.id)
        let isPausedThis = controller.recordingState == .paused(projectID: project.id)
        return VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                if isRecordingThis {
                    Circle().fill(.red).frame(width: 8, height: 8)
                } else if isPausedThis {
                    Circle().fill(.orange).frame(width: 8, height: 8)
                }
                Text(project.title)
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
            if let taskTitle = project.linkedTaskTitle, !taskTitle.isEmpty {
                Text(taskTitle)
                    .font(.caption2)
                    .foregroundStyle(Color.accentColor)
                    .lineLimit(1)
            }
            HStack(spacing: 8) {
                Text(t("\(project.frames.count) shots", "\(project.frames.count) 张"))
                Text("·")
                Text("\(project.intervalSeconds)s")
                if project.totalActiveSeconds > 0 {
                    Text("·")
                    Text(formatCompactDuration(project.totalActiveSeconds))
                }
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .padding(.vertical, 3)
    }

    // MARK: - Right Pane: Project Detail

    @ViewBuilder
    private var detailWorkspace: some View {
        if let project = controller.activeProject {
            let sorted = project.sortedFrames
            let indexMap = Dictionary(uniqueKeysWithValues: sorted.enumerated().map { ($0.element.id, $0.offset + 1) })
            let visibleFrames: [WritingFrame] = switch filter {
            case .all: sorted
            case .selected: sorted.filter(\.isIncluded)
            case .excluded: sorted.filter { !$0.isIncluded }
            }

            VStack(spacing: 0) {
                VStack(spacing: 12) {
                    HStack(spacing: 10) {
                        VStack(alignment: .leading, spacing: 3) {
                            Text(project.title).font(.title2.bold()).lineLimit(1)
                            HStack(spacing: 6) {
                                Text(formatCompactDuration(project.totalActiveSeconds + (controller.recordingState.isRecording ? controller.sessionElapsedSeconds : 0)))
                                Text("·")
                                Text("\(project.frames.count) 张截图")
                                if history.snapshot.usage.versions > 0 { Text("· \(history.snapshot.usage.versions) 个版本") }
                                if history.busy { ProgressView().controlSize(.mini) }
                            }.font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                        }
                        Spacer(minLength: 4)
                    if project.archived {
                        Button(t("Restore", "取消归档")) { controller.toggleArchive(project.id) }
                    }
                    Menu {
                        Button("AI 使用声明…") { history.prompt = "declare" }
                        Button("管理存储空间…") { history.showStorage = true }
                        Button("重命名…") { renamingProject = project }
                        Button("校验版本完整性") { history.send("verify") }
                        Button(project.appUsageTrackingAuthorized ? "停止统计应用时长" : "统计应用时长") {
                            controller.setAppUsageConsent(projectID: project.id, authorized: !project.appUsageTrackingAuthorized)
                        }.disabled(controller.recordingState.isActive)
                    } label: { Image(systemName: "ellipsis.circle") }.fixedSize().disabled(history.busy)
                        ProfileButton().padding(.leading, 4)
                    }
                    recordingControlHeader(for: project)
                }
                .padding(.horizontal, 22).padding(.top, 18).padding(.bottom, 13)
                Divider()
                if !history.message.isEmpty {
                    HStack {
                        Text(history.message).font(.caption)
                        Spacer()
                        Button("关闭") { history.message = "" }.buttonStyle(.borderless)
                    }.padding(.horizontal, 18).padding(.vertical, 8)
                }
                if section == 0 && !project.frames.isEmpty { selectionActionBar(for: project) }
                if section == 4 {
                    ProjectExportView(
                        project: project,
                        store: history,
                        isRecording: controller.recordingState.isActive,
                        isCapturing: controller.isCapturingFrame,
                        exportStoryboard: {
                            controller.flushActiveSessionMetrics()
                            isShowingStoryboardExport = true
                        },
                        exportVideo: { isShowingVideoExport = true },
                        exportReport: {
                            controller.flushActiveSessionMetrics()
                            history.reportProject = controller.activeProject ?? project
                        }
                    )
                } else if section == 1 {
                    ProjectTimeline(project: project, storage: controller.storage, store: history) { previewFrameID = $0 }
                } else if section == 2 || section == 3 {
                    WorkspaceView(store: history, research: section == 3, startFiles: {
                        Task { await controller.startRecording(projectID: project.id, onlyFiles: true) }
                    }, timeline: goToEvent).id(section)
                } else if visibleFrames.isEmpty {
                    emptyFramesView(project: project)
                } else {
                    ScrollView {
                        LazyVGrid(columns: gridColumns, spacing: 14) {
                            ForEach(visibleFrames) { frame in
                                WritingFrameCard(
                                    frame: frame,
                                    sequenceNumber: indexMap[frame.id] ?? 1,
                                    imageURL: controller.storage.frameURL(projectID: project.id, fileName: frame.fileName),
                                    onOpenPreview: { previewFrameID = frame.id },
                                    onToggleInclude: {
                                        controller.toggleFrameIncluded(projectID: project.id, frameID: frame.id)
                                    },
                                    onDelete: {
                                        frameToDelete = frame
                                    }
                                )
                            }
                        }
                        .padding(18)
                    }
                }
            }
        } else {
            VStack(spacing: 18) {
                HStack { Spacer(); ProfileButton() }
                Spacer()
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 100, height: 100)
                BrandLine()
                HStack {
                    Button(t("New Project", "新建项目")) { isShowingNewProject = true }
                        .modifier(PrimaryRecordingButton()).keyboardShortcut(.defaultAction)
                    Button(t("Import Archive", "导入归档"), action: importProject).modifier(QuietControl())
                }.controlSize(.large).padding(.top, 6)
                Spacer()
                Spacer()
            }.frame(maxWidth: .infinity, maxHeight: .infinity).padding(20)
        }
    }

    private func recordingControlHeader(for project: WritingProject) -> some View {
        let active = controller.recordingState.isActive
        let paused = controller.recordingState.isPaused
        return VStack(alignment: .leading, spacing: 9) {
            HStack(spacing: 9) {
                if active {
                    Button {
                        if paused { controller.resumeRecording() } else { controller.pauseRecording() }
                    } label: { Label(paused ? "继续" : "暂停", systemImage: paused ? "play.fill" : "pause.fill") }
                        .modifier(QuietControl())
                    Button { controller.stopRecording() } label: { Label("停止", systemImage: "stop.fill") }.modifier(QuietControl())
                } else {
                    Button {
                        Task { await controller.startRecording(projectID: project.id) }
                    } label: {
                        HStack(spacing: 7) { RecordButtonIcon(); Text(t("Start Recording", "开始录制")).fontWeight(.medium) }
                    }.modifier(QuietControl()).controlSize(.large).fixedSize()
                        .disabled(project.archived || controller.isCapturingFrame)
                }
                if !controller.filesOnly {
                    CaptureOptions(controller: controller)
                    if !active || paused {
                        if controller.scope == 0 {
                            Picker("显示器", selection: Binding(
                                get: { controller.selectedDisplayID ?? 0 }, set: { controller.selectedDisplayID = $0 }
                            )) {
                                if controller.selectedDisplayID == nil { Text("选择显示器").tag(CGDirectDisplayID(0)) }
                                ForEach(controller.availableDisplays) { d in Text(d.name).tag(d.id) }
                            }.labelsHidden().frame(maxWidth: 155).disabled(controller.isCapturingFrame)
                        } else {
                            Text(controller.scope == 1 ? "所有屏幕" : controller.windowChoice?.name ?? "选择窗口").lineLimit(1).frame(maxWidth: 150)
                        }
                        CaptureIntervalPicker(seconds: Binding(
                            get: { project.intervalSeconds },
                            set: { controller.updateInterval(projectID: project.id, intervalSeconds: $0) }
                        )).labelsHidden().frame(maxWidth: 110)
                    } else {
                        Text(targetName).lineLimit(1).foregroundStyle(.secondary)
                    }
                }
                Spacer(minLength: 2)
                if active {
                    HStack(spacing: 6) {
                        Circle().fill(paused ? Color.orange : Color.red).frame(width: 7, height: 7)
                        Text(paused ? "已暂停" : controller.filesOnly ? "仅记录文件" : "\(controller.secondsUntilNextCapture) 秒后截图")
                    }.font(.caption.monospacedDigit()).fixedSize()
                }
                if !controller.filesOnly && !paused {
                    Button { Task { await controller.captureNow(projectID: project.id) } } label: {
                        Label(t("Capture Now", "立即截图"), systemImage: "camera")
                    }.modifier(QuietControl()).disabled(controller.isCapturingFrame || project.archived)
                }
            }
            if let error = controller.lastError {
                HStack {
                    Label(error, systemImage: "exclamationmark.circle").foregroundStyle(.red)
                    Spacer()
                    Button("关闭") { controller.lastError = nil }.buttonStyle(.borderless)
                }.font(.caption)
            }
            if !controller.hasScreenPermission && section == 0 && !controller.filesOnly {
                HStack {
                    Label("截图需要屏幕录制权限。仅记录文件可直接使用。", systemImage: "lock")
                    Spacer()
                    Button("打开设置") { controller.openScreenRecordingSettings() }
                    Button("刷新") { Task { await controller.refreshDisplays() } }
                }.buttonStyle(.borderless).font(.caption).foregroundStyle(.secondary)
            }
            if controller.trackInput && !controller.hasInputPermission && !controller.filesOnly {
                Button("允许输入监控以记录键盘次数…") {
                    if !controller.requestInputPermission() { controller.openInputMonitoringSettings() }
                }.buttonStyle(.borderless).font(.caption)
            }
            if section == 0 && !controller.filesOnly && (project.hasInputStats || controller.trackInput || !project.appUsageSeconds.isEmpty || project.appUsageTrackingAuthorized) {
                DisclosureGroup("活动统计") {
                    Text(project.formattedAppUsageSummary(isChinese: true, extraAppUsage: controller.sessionAppUsageSeconds, includePrefix: true))
                    Text(project.formattedInputStats(isChinese: true, extraKeyPresses: controller.sessionKeyPresses,
                        extraMouseClicks: controller.sessionMouseClicks, extraMouseScrolls: controller.sessionMouseScrolls,
                        extraMouseDistancePx: controller.sessionMouseDistancePx, extraTrackedSeconds: controller.trackInput ? controller.sessionElapsedSeconds : 0,
                        keyboardAuthorizedOverride: nil, includePrefix: false))
                }.font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    private var targetName: String {
        if controller.scope == 2 { return controller.windowChoice?.name ?? "指定窗口" }
        if controller.scope == 1 { return "所有屏幕" }
        return controller.availableDisplays.first { $0.id == controller.selectedDisplayID }?.name ?? "显示器"
    }

    private func selectionActionBar(for project: WritingProject) -> some View {
        let selectedCount = project.selectedFrames.count
        let totalCount = project.frames.count
        let excludedCount = totalCount - selectedCount

        return HStack(spacing: 10) {
            Picker("", selection: $filter) {
                ForEach(WritingFrameFilter.allCases) { item in
                    Text(item.title).tag(item)
                }
            }.pickerStyle(.segmented).labelsHidden().frame(width: 210)

            Text(t("Selected \(selectedCount) / \(totalCount)", "已选 \(selectedCount) / 共 \(totalCount) 张"))
                .font(.caption.monospacedDigit().weight(.medium))
                .foregroundStyle(.secondary)

            Button(t("Select All", "全选")) { controller.selectAllFrames(projectID: project.id) }
                .buttonStyle(.borderless)
                .disabled(selectedCount == totalCount)

            Button(t("Deselect", "全不选")) { controller.deselectAllFrames(projectID: project.id) }
                .buttonStyle(.borderless)
                .disabled(selectedCount == 0)

            Button(t("Invert", "反选")) { controller.invertFrameSelection(projectID: project.id) }
                .buttonStyle(.borderless)
                .disabled(totalCount == 0)

            if excludedCount > 0 {
                Button(t("Delete Excluded (\(excludedCount))", "删除未选 (\(excludedCount))")) {
                    isConfirmingDeleteExcluded = true
                }
                .buttonStyle(.borderless)
                .foregroundStyle(.red)
            }

            Spacer()

        }
        .padding(.horizontal, 18)
        .padding(.vertical, 10)
    }

    private func emptyFramesView(project: WritingProject) -> some View {
        VStack(spacing: 10) {
            Spacer()
            Image(systemName: "photo.on.rectangle.angled")
                .font(.system(size: 32))
                .foregroundStyle(.secondary)
            Text(
                project.frames.isEmpty
                    ? t("No screenshots captured yet", "暂无截图")
                    : t("No screenshots match this filter", "当前筛选条件下没有截图")
            )
            .font(.headline)
            .foregroundStyle(.secondary)
            if project.frames.isEmpty {
                Text(t(
                    "Click \"Start Recording\" to sample the selected source every \(project.intervalSeconds) seconds.",
                    "点击「开始录制」后，每 \(project.intervalSeconds) 秒检查一次所选范围。"
                ))
                .font(.caption)
                .foregroundStyle(.secondary)
            }
            Spacer()
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }



    private func formatCompactDuration(_ seconds: Int) -> String {
        let mins = seconds / 60
        let hrs = mins / 60
        let remMins = mins % 60
        let remSecs = seconds % 60
        if hrs > 0 { return "\(hrs)h \(remMins)m" }
        if mins > 0 { return "\(mins)m \(remSecs)s" }
        return "\(remSecs)s"
    }
}

#endif
