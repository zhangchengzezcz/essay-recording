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
        case .all: L10n.text("All")
        case .selected: L10n.text("Selected")
        case .excluded: L10n.text("Excluded")
        }
    }
}

struct MacWritingProcessView: View {
    @Bindable private var controller: WritingProcessController

    init(controller: WritingProcessController) {
        self.controller = controller
    }

    @State private var history = HistoryStore()
    @ObservedObject private var updates = SoftwareUpdate.shared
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
        .onAppear {
            updates.history = history
            updates.controller = controller
        }
        .disabled(history.archiving || updates.phase == .installing)
        .overlay {
            if history.archiving {
                ProgressView(L10n.text("Exporting project…"))
                    .padding(24).background(.regularMaterial, in: .rect(cornerRadius: 18))
            }
        }
        .background(StudioSurface.canvas)
        .modifier(HistoryPanels(store: history, timeline: goToEvent))
        .sheet(isPresented: $history.showActivity) {
            if let project = controller.activeProject {
                AIActivityPanel(controller: controller, store: history, project: project, timeline: goToEvent)
            }
        }
        .sheet(item: $history.editor) { target in
            if let project = controller.activeProject { AIStatementEditor(store: history, project: project, target: target) }
        }
        .onChange(of: controller.aiRevision) {
            if let folder = history.folder, FileManager.default.fileExists(atPath: folder.appendingPathComponent("history.sqlite").path) {
                history.send("list")
            }
        }
        .onChange(of: history.selectedReference?.id) { if history.selectedReference != nil { section = 3 } }
        .onChange(of: controller.recordingState, initial: true) {
            history.recording = controller.recordingState.isActive
            history.activeSession = controller.recordingState.isRecording ? controller.sessionID?.uuidString ?? "" : ""
        }
        .task(id: controller.activeProject?.id) {
            guard let id = controller.activeProject?.id else { return }
            await history.load(controller.storage.projectDirectory(for: id))
        }
        .task {
            let observer = WorkspaceMonitor()
            while !Task.isCancelled {
                await observer.poll(controller: controller, store: history, wake: controller.checkWorkspaces)
                controller.checkWorkspaces = false
                do { try await Task.sleep(for: .milliseconds(600)) } catch { return }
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
            L10n.text("Delete Writing Project?"),
            isPresented: Binding(
                get: { projectToDelete != nil },
                set: { if !$0 { projectToDelete = nil } }
            ),
            presenting: projectToDelete
        ) { project in
            Button(L10n.text("Delete"), role: .destructive) {
                controller.deleteProject(id: project.id)
                projectToDelete = nil
            }
            Button(L10n.text("Cancel"), role: .cancel) {
                projectToDelete = nil
            }
        } message: { project in
            Text(L10n.text("This removes “%@” with %@ screenshots, its version history, sources and local exports. Linked originals stay in place.", project.title, project.frames.count))
        }
        .alert(
            L10n.text("Delete Screenshot?"),
            isPresented: Binding(
                get: { frameToDelete != nil },
                set: { if !$0 { frameToDelete = nil } }
            ),
            presenting: frameToDelete
        ) { frame in
            Button(L10n.text("Delete"), role: .destructive) {
                if let projectID = controller.activeProject?.id {
                    controller.deleteFrame(projectID: projectID, frameID: frame.id)
                }
                frameToDelete = nil
            }
            Button(L10n.text("Cancel"), role: .cancel) {
                frameToDelete = nil
            }
        } message: { _ in
            Text(L10n.text("The image file will be permanently removed, but its timestamp will remain recorded in the exported Storyboard audit trail."))
        }
        .alert(
            L10n.text("Delete All Excluded Screenshots?"),
            isPresented: $isConfirmingDeleteExcluded
        ) {
            Button(L10n.text("Delete Excluded"), role: .destructive) {
                if let projectID = controller.activeProject?.id {
                    _ = controller.deleteExcludedFrames(projectID: projectID)
                }
            }
            Button(L10n.text("Cancel"), role: .cancel) {}
        } message: {
            Text(L10n.text("Excluded image files will be permanently removed, but their timestamps will remain recorded in the exported Storyboard audit trail."))
        }
    }

    // MARK: - Left Pane: Projects List

    private func goToEvent(_ id: Int64) {
        history.position.eventQuery = ""
        history.position.session = ""
        history.position.eventKind = ""
        history.focusEvent = id
        section = 1
    }

    private func importProject() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.zip]
        panel.message = L10n.text("Import as a separate project. Older Windows times without a time zone are interpreted in local time.")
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
                    .buttonStyle(.borderless).help(L10n.text("Import Project Archive"))
                Button { isShowingNewProject = true } label: { Image(systemName: "plus") }
                    .modifier(QuietControl()).help(L10n.text("New Project")).keyboardShortcut("n")
            }.disabled(controller.recordingState.isActive || history.busy)
                .padding(.horizontal, 16).padding(.top, 16)
            sidebarDestination(L10n.text("All Projects"), icon: "square.grid.2x2", archived: false)
            Text(L10n.text("Recent")).font(.subheadline.weight(.medium))
                .foregroundStyle(.secondary).padding(.leading, 19).padding(.top, 10)
            if controller.projects.allSatisfy(\.archived) {
                Text(L10n.text("No recent projects")).foregroundStyle(.secondary).padding(.horizontal, 19)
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
                                Button(L10n.text("Rename")) { renamingProject = project }
                                Button(L10n.text("Archive")) { controller.toggleArchive(project.id); hub = false }
                                Divider()
                                Button(L10n.text("Delete"), role: .destructive) { projectToDelete = project }
                            }
                    }
                }.listStyle(.sidebar).scrollContentBackground(.hidden)
                    .disabled(controller.recordingState.isActive || history.busy)
            }
            if controller.activeProject != nil && hub == nil {
                Divider().padding(.horizontal, 14).padding(.top, 6)
                Text(L10n.text("Current Project"))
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
                    Label(controller.recordingState.isPaused ? L10n.text("Paused · %@", project.title) : L10n.text("Recording · %@", project.title),
                          systemImage: controller.recordingState.isPaused ? "pause.circle" : "record.circle")
                        .foregroundStyle(controller.recordingState.isPaused ? .orange : .red)
                        .lineLimit(1)
                }.buttonStyle(.plain).padding(.horizontal, 18)
            }
            sidebarDestination(L10n.text("Archived"), icon: "archivebox", archived: true)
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
                Text(L10n.text("%@ shots", project.frames.count))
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
                                Text(L10n.text("Screenshots · %@", project.frames.count))
                                if history.snapshot.usage.versions > 0 { Text(L10n.text("· Versions %@", history.snapshot.usage.versions)) }
                                if history.busy { ProgressView().controlSize(.mini) }
                            }.font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                        }
                        Spacer(minLength: 4)
                    if project.archived {
                        Button(L10n.text("Restore")) { controller.toggleArchive(project.id) }
                    }
                    Menu {
                        Button(L10n.text("AI Activity and Notes…")) { history.openActivity() }
                        Button(L10n.text("Add a Note Manually…")) { history.editor = AIEditorTarget() }
                        Button(L10n.text("Manage Storage… [alternate]")) { history.showStorage = true }
                        Button(L10n.text("Rename…")) { renamingProject = project }
                        Button(L10n.text("Verify Version Integrity")) { history.send("verify") }
                        Button(project.appUsageTrackingAuthorized ? L10n.text("Stop Tracking App Time") : L10n.text("Track App Time")) {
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
                        Button(L10n.text("Close")) { history.message = "" }.buttonStyle(.borderless)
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
                    ProjectTimeline(project: project, storage: controller.storage, store: history) { previewFrameID = $0 }.id(project.id)
                } else if section == 2 || section == 3 {
                    WorkspaceView(store: history, research: section == 3, startFiles: {
                        Task { await controller.startRecording(projectID: project.id, onlyFiles: true) }
                    }, timeline: goToEvent).id("\(project.id)-\(section)")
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
                    Button(L10n.text("New Project")) { isShowingNewProject = true }
                        .modifier(PrimaryRecordingButton()).keyboardShortcut(.defaultAction)
                    Button(L10n.text("Import Archive"), action: importProject).modifier(QuietControl())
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
                    } label: { Label(paused ? L10n.text("Continue") : L10n.text("Pause"), systemImage: paused ? "play.fill" : "pause.fill") }
                        .modifier(QuietControl())
                    Button { controller.stopRecording() } label: { Label(L10n.text("Stop"), systemImage: "stop.fill") }.modifier(QuietControl())
                } else {
                    Button {
                        Task { await controller.startRecording(projectID: project.id) }
                    } label: {
                        HStack(spacing: 7) { RecordButtonIcon(); Text(L10n.text("Start Capture")).fontWeight(.medium) }
                    }.modifier(QuietControl()).controlSize(.large).fixedSize()
                        .disabled(project.archived || controller.isCapturingFrame)
                }
                if !controller.filesOnly {
                    CaptureOptions(controller: controller)
                    if !active || paused {
                        if controller.scope == 0 {
                            Picker(L10n.text("Display"), selection: Binding(
                                get: { controller.selectedDisplayID ?? 0 }, set: { controller.selectedDisplayID = $0 }
                            )) {
                                if controller.selectedDisplayID == nil { Text(L10n.text("Choose Display")).tag(CGDirectDisplayID(0)) }
                                ForEach(controller.availableDisplays) { d in Text(d.name).tag(d.id) }
                            }.labelsHidden().frame(maxWidth: 155).disabled(controller.isCapturingFrame)
                        } else {
                            Text(controller.scope == 1 ? L10n.text("All displays") : controller.windowChoice?.name ?? L10n.text("Choose Window")).lineLimit(1).frame(maxWidth: 150)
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
                        Text(paused ? L10n.text("Paused") : controller.filesOnly ? (controller.aiMode ? L10n.text("Files and AI activity") : L10n.text("Files only")) : L10n.text("Next capture in %@ sec", controller.secondsUntilNextCapture))
                    }.font(.caption.monospacedDigit()).fixedSize()
                }
                if !controller.filesOnly && !paused {
                    Button { Task { await controller.captureNow(projectID: project.id) } } label: {
                        Label(L10n.text("Capture Now"), systemImage: "camera")
                    }.modifier(QuietControl()).disabled(controller.isCapturingFrame || project.archived)
                }
            }
            if let error = controller.lastError {
                HStack {
                    Label(error, systemImage: "exclamationmark.circle").foregroundStyle(.red)
                    Spacer()
                    Button(L10n.text("Close")) { controller.lastError = nil }.buttonStyle(.borderless)
                }.font(.caption)
            }
            if !controller.hasScreenPermission && section == 0 && !controller.filesOnly {
                HStack {
                    Label(L10n.text("Screenshots need Screen Recording permission. Files Only is available now."), systemImage: "lock")
                    Spacer()
                    Button(L10n.text("Open Settings")) { controller.openScreenRecordingSettings() }
                    Button(L10n.text("Refresh")) { Task { await controller.refreshDisplays() } }
                }.buttonStyle(.borderless).font(.caption).foregroundStyle(.secondary)
            }
            if controller.trackInput && !controller.hasInputPermission && !controller.filesOnly {
                Button(L10n.text("Allow Input Monitoring for Keystroke Counts…")) {
                    if !controller.requestInputPermission() { controller.openInputMonitoringSettings() }
                }.buttonStyle(.borderless).font(.caption)
            }
            if section == 0 || (active && controller.aiMode && controller.aiConsent.enabled) {
                HStack(spacing: 12) {
                    Button { history.openActivity() } label: { Label(L10n.text("Activity"), systemImage: "chart.bar") }.buttonStyle(.borderless)
                    if active && controller.aiMode && controller.aiConsent.enabled {
                        Text(paused ? L10n.text("AI detection paused") : controller.aiFeedback.tool.isEmpty ? L10n.text("AI detection on") : controller.aiFeedback.tool + " · " + AIVisit.duration(controller.aiFeedback.elapsed))
                        if controller.aiConsent.web && !controller.aiFeedback.web.isEmpty { Text(L10n.text("Website · ") + controller.aiFeedback.web) }
                    } else if !active {
                        Text(L10n.text("AI Use and Student Notes")).foregroundStyle(.secondary)
                        Spacer()
                        if !history.snapshot.root.isEmpty {
                            Button(L10n.text("Files and AI activity")) {
                                if AIConsent.load(project.id).enabled {
                                    Task { await controller.startRecording(projectID: project.id, onlyFiles: true, withAI: true) }
                                } else { history.openActivity() }
                            }.buttonStyle(.borderless).disabled(project.archived)
                        }
                    }
                }.font(.callout).lineLimit(1)
            }
        }
    }

    private var targetName: String {
        if controller.scope == 2 { return controller.windowChoice?.name ?? L10n.text("Specific window") }
        if controller.scope == 1 { return L10n.text("All displays") }
        return controller.availableDisplays.first { $0.id == controller.selectedDisplayID }?.name ?? L10n.text("Display")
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

            Text(L10n.text("Selected %@ / %@", selectedCount, totalCount))
                .font(.caption.monospacedDigit().weight(.medium))
                .foregroundStyle(.secondary)

            Button(L10n.text("Select All")) { controller.selectAllFrames(projectID: project.id) }
                .buttonStyle(.borderless)
                .disabled(selectedCount == totalCount)

            Button(L10n.text("Deselect")) { controller.deselectAllFrames(projectID: project.id) }
                .buttonStyle(.borderless)
                .disabled(selectedCount == 0)

            Button(L10n.text("Invert")) { controller.invertFrameSelection(projectID: project.id) }
                .buttonStyle(.borderless)
                .disabled(totalCount == 0)

            if excludedCount > 0 {
                Button(L10n.text("Delete Excluded (%@)", excludedCount)) {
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
                    ? L10n.text("No screenshots captured yet")
                    : L10n.text("No screenshots match this filter")
            )
            .font(.headline)
            .foregroundStyle(.secondary)
            if project.frames.isEmpty {
                Text(L10n.text("Click “Start Capture” to check the selected area every %@ seconds.", project.intervalSeconds))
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
