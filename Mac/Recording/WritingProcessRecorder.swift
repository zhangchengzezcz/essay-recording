#if os(macOS)
import AppKit
import CoreGraphics
import CryptoKit
import Foundation
import ImageIO
import Observation
import ScreenCaptureKit
import UniformTypeIdentifiers

struct WritingDisplayOption: Identifiable, Hashable {
    let id: CGDirectDisplayID
    let name: String
    let width: Int
    let height: Int
    let scaleFactor: CGFloat
    let isPrimary: Bool

    var pixelWidth: Int {
        Int((Double(width) * Double(max(1.0, scaleFactor))).rounded())
    }

    var pixelHeight: Int {
        Int((Double(height) * Double(max(1.0, scaleFactor))).rounded())
    }
}

enum WritingRecordingState: Equatable {
    case idle
    case recording(projectID: UUID)
    case paused(projectID: UUID)

    var projectID: UUID? {
        switch self {
        case .idle: nil
        case .recording(let id), .paused(let id): id
        }
    }

    var isRecording: Bool {
        if case .recording = self { return true }
        return false
    }

    var isPaused: Bool {
        if case .paused = self { return true }
        return false
    }

    var isActive: Bool {
        self != .idle
    }
}

@MainActor
@Observable
final class WritingProcessController {
    static let shared = WritingProcessController()

    let storage: WritingProcessStorage
    var projects: [WritingProject] = []
    var activeProjectID: UUID?
    var recordingState: WritingRecordingState = .idle
    var availableDisplays: [WritingDisplayOption] = []
    var scope = 0
    var windowOptions = [WindowChoice]()
    var bundleOptions = [String:String]()
    var blockedBundle = ""
    var windowChoice: WindowChoice?
    var smart = false
    var mask = 0
    var customMask = CGRect(x: 0.68, y: 0.05, width: 0.29, height: 0.25)
    @ObservationIgnored let observerAI = AIObserver()
    var aiConsent = AIConsent()
    var browserGateOverrideForTests = false
    var aiRevision = 0
    var aiFeedback = AIFeedback()
    private var repeatFiles = [Data: (fileName: String, byteSize: Int64)]()
    private var tickStart = ContinuousClock.now
    private var tickCount = 0
    private var samples = [String:[UInt8]]()
    private var boundScreens = Set<CGDirectDisplayID>()
    private var captureEpoch = UUID()
    private(set) var sessionID: UUID?
    var selectedDisplayID: CGDirectDisplayID? {
        didSet { if oldValue != selectedDisplayID { captureEpoch = UUID() } }
    }
    var hasScreenPermission: Bool = CGPreflightScreenCaptureAccess()
    var lastCaptureDate: Date?
    var sessionElapsedSeconds: Int = 0
    var sessionAppUsageSeconds: [String: Int] = [:]
    var currentForegroundAppName: String?
    var secondsUntilNextCapture: Int = 0
    var isCapturingFrame: Bool = false
    var isScreenLockedOrAsleep: Bool = false
    var lastError: String?
    var workspaceRevision = 0
    var checkWorkspaces = false

    @ObservationIgnored private var tickTimer: Timer?
    @ObservationIgnored private var workspaceObservers: [NSObjectProtocol] = []
    @ObservationIgnored private var distributedObservers: [NSObjectProtocol] = []
    @ObservationIgnored private var appObservers: [NSObjectProtocol] = []
    @ObservationIgnored private var pendingSaveWork: Task<Void, Never>?
    var foregroundIssue = ""
    @ObservationIgnored private var statusIndicator: NSStatusItem?
    @ObservationIgnored private var activityToken: NSObjectProtocol?
    @ObservationIgnored let windowAccess = RecordingWindow()
    private(set) var lastCaptureIssue = ""
    var isRecordingInMenu: Bool { statusIndicator?.button != nil }
    var hasForegroundGap: Bool { !foregroundIssue.isEmpty || aiFeedback.gap == true }
    var menuDescription: String {
        if recordingState.isPaused { return L10n.text("Paused") }
        if hasForegroundGap || !lastCaptureIssue.isEmpty { return L10n.text("Recording · Check coverage") }
        return L10n.text("Recording")
    }

    init(storage: WritingProcessStorage = WritingProcessStorage()) {
        self.storage = storage
        self.projects = storage.loadProjects()
        self.activeProjectID = projects.first { !$0.archived }?.id
        for i in projects.indices {
            if let last = projects[i].events.last(where: { $0.kind.hasPrefix("session.") }),
               ["session.started", "session.resumed", "session.paused"].contains(last.kind), last.session != nil {
                projects[i].events.append(ProjectEvent(kind: "session.interrupted", detail: L10n.text("The last recording ended unexpectedly. The end time is unknown."), session: last.session))
                persist(projects[i])
            }
        }
        installSystemObservers()
    }

    deinit {
        tickTimer?.invalidate()
        let wsCenter = NSWorkspace.shared.notificationCenter
        for observer in workspaceObservers { wsCenter.removeObserver(observer) }
        let distCenter = DistributedNotificationCenter.default()
        for observer in distributedObservers { distCenter.removeObserver(observer) }
        let appCenter = NotificationCenter.default
        for observer in appObservers { appCenter.removeObserver(observer) }
    }

    var activeProject: WritingProject? {
        guard let activeProjectID else { return projects.first }
        return projects.first { $0.id == activeProjectID } ?? projects.first
    }

    var recordingProject: WritingProject? {
        guard let id = recordingState.projectID else { return nil }
        return projects.first { $0.id == id }
    }

    func refreshPermission() {
        hasScreenPermission = CGPreflightScreenCaptureAccess()
    }

    @discardableResult
    func requestPermission() -> Bool {
        let granted = CGRequestScreenCaptureAccess()
        hasScreenPermission = granted || CGPreflightScreenCaptureAccess()
        return hasScreenPermission
    }

    func openScreenRecordingSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture") {
            NSWorkspace.shared.open(url)
        }
    }

    // Enumerating shareable windows can trigger system capture prompts.
    // At launch and on display changes, NSScreen alone provides the picker.
    func refreshDisplays(includeWindows: Bool = false) async {
        refreshPermission()
        let screensByID: [CGDirectDisplayID: NSScreen] = Dictionary(
            NSScreen.screens.compactMap { screen in
                guard let number = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber else {
                    return nil
                }
                return (CGDirectDisplayID(number.uint32Value), screen)
            },
            uniquingKeysWith: { first, _ in first }
        )
        let mainDisplayID = CGMainDisplayID()

        if !hasScreenPermission {
            windowOptions = []
            windowChoice = nil
            bundleOptions = blockedBundle.isEmpty ? [:] : [blockedBundle: blockedBundle]
        }
        if includeWindows && hasScreenPermission {
            do {
                let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
                windowOptions = content.windows.compactMap { window in
                    guard let app = window.owningApplication, window.windowLayer == 0,
                          !Self.protectedApplication(app.bundleIdentifier) else { return nil }
                    return WindowChoice(id: window.windowID, pid: app.processID, name: app.applicationName + " · " + String(window.windowID))
                }
                if let old = windowChoice {
                    windowChoice = windowOptions.first { $0.id == old.id && $0.pid == old.pid }
                }
                bundleOptions = Dictionary(content.applications.filter { !$0.bundleIdentifier.isEmpty }.map { ($0.bundleIdentifier, $0.applicationName) }, uniquingKeysWith: { old, _ in old })
                if !blockedBundle.isEmpty && bundleOptions[blockedBundle] == nil { bundleOptions[blockedBundle] = blockedBundle }
                let options = content.displays.map { display in
                    let screen = screensByID[display.displayID]
                    let isMain = display.displayID == mainDisplayID
                    let fallbackName = isMain
                        ? L10n.text("Main Display")
                        : L10n.text("Display %@", display.displayID)
                    return WritingDisplayOption(
                        id: display.displayID,
                        name: screen?.localizedName ?? fallbackName,
                        width: max(64, display.width),
                        height: max(64, display.height),
                        scaleFactor: screen?.backingScaleFactor ?? 2.0,
                        isPrimary: isMain
                    )
                }.sorted { lhs, rhs in
                    if lhs.isPrimary != rhs.isPrimary { return lhs.isPrimary }
                    return lhs.id < rhs.id
                }
                if !options.isEmpty {
                    availableDisplays = options
                    if selectedDisplayID == nil && !recordingState.isActive {
                        selectedDisplayID = options.first?.id
                    }
                    return
                }
            } catch {
                lastError = error.localizedDescription
            }
        }

        let fallback = NSScreen.screens.compactMap { screen -> WritingDisplayOption? in
            guard let number = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber else {
                return nil
            }
            let displayID = CGDirectDisplayID(number.uint32Value)
            return WritingDisplayOption(
                id: displayID,
                name: screen.localizedName,
                width: max(64, Int(screen.frame.width)),
                height: max(64, Int(screen.frame.height)),
                scaleFactor: screen.backingScaleFactor,
                isPrimary: displayID == mainDisplayID
            )
        }.sorted { lhs, rhs in
            if lhs.isPrimary != rhs.isPrimary { return lhs.isPrimary }
            return lhs.id < rhs.id
        }
        availableDisplays = fallback
        if selectedDisplayID == nil && !recordingState.isActive {
            selectedDisplayID = fallback.first?.id
        }
    }

    // MARK: - Project & Frame Management

    @discardableResult
    func createProject(
        title: String,
        linkedTaskID: UUID? = nil,
        linkedTaskTitle: String? = nil,
        intervalSeconds: Int = 60
    ) -> WritingProject {
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let project = WritingProject(
            title: trimmed.isEmpty ? L10n.text("Untitled Essay") : trimmed,
            linkedTaskID: linkedTaskID,
            linkedTaskTitle: linkedTaskTitle,
            intervalSeconds: intervalSeconds
        )
        projects.insert(project, at: 0)
        activeProjectID = project.id
        persist(project)
        return project
    }

    func renameProject(id: UUID, newTitle: String) {
        let trimmed = newTitle.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let index = projects.firstIndex(where: { $0.id == id }) else { return }
        projects[index].title = trimmed
        projects[index].updatedAt = .now
        persist(projects[index])
    }

    func updateInterval(projectID: UUID, intervalSeconds: Int) {
        guard let index = projects.firstIndex(where: { $0.id == projectID }) else { return }
        let clamped = WritingProject.clampedInterval(intervalSeconds)
        projects[index].intervalSeconds = clamped
        projects[index].updatedAt = .now
        if recordingState.projectID == projectID {
            secondsUntilNextCapture = clamped
        }
        persist(projects[index])
    }

    func deleteProject(id: UUID) {
        let managed = storage.projectDirectory(for: id).appendingPathComponent("Managed")
        if FileManager.default.fileExists(atPath: managed.path),
           (try? FileManager.default.contentsOfDirectory(atPath: managed.path).isEmpty) != true {
            lastError = L10n.text("Move managed documents before deleting this project.")
            NSWorkspace.shared.open(managed)
            return
        }
        if recordingState.projectID == id {
            stopRecording()
        }
        projects.removeAll { $0.id == id }
        try? storage.deleteProject(id: id)
        if activeProjectID == id {
            activeProjectID = projects.first?.id
        }
    }

    func toggleFrameIncluded(projectID: UUID, frameID: UUID) {
        guard let pIndex = projects.firstIndex(where: { $0.id == projectID }),
              let fIndex = projects[pIndex].frames.firstIndex(where: { $0.id == frameID }) else { return }
        projects[pIndex].frames[fIndex].isIncluded.toggle()
        projects[pIndex].updatedAt = .now
        persist(projects[pIndex])
    }

    func setFrameIncluded(projectID: UUID, frameID: UUID, included: Bool) {
        guard let pIndex = projects.firstIndex(where: { $0.id == projectID }),
              let fIndex = projects[pIndex].frames.firstIndex(where: { $0.id == frameID }) else { return }
        projects[pIndex].frames[fIndex].isIncluded = included
        projects[pIndex].updatedAt = .now
        persist(projects[pIndex])
    }

    func updateFrameNote(projectID: UUID, frameID: UUID, note: String) {
        guard let pIndex = projects.firstIndex(where: { $0.id == projectID }),
              let fIndex = projects[pIndex].frames.firstIndex(where: { $0.id == frameID }) else { return }
        projects[pIndex].frames[fIndex].note = note
        projects[pIndex].updatedAt = .now
        persist(projects[pIndex])
    }

    func selectAllFrames(projectID: UUID) {
        guard let index = projects.firstIndex(where: { $0.id == projectID }) else { return }
        if WritingProcessStorage.selectAllFrames(in: &projects[index]) > 0 {
            persist(projects[index])
        }
    }

    func deselectAllFrames(projectID: UUID) {
        guard let index = projects.firstIndex(where: { $0.id == projectID }) else { return }
        if WritingProcessStorage.deselectAllFrames(in: &projects[index]) > 0 {
            persist(projects[index])
        }
    }

    func invertFrameSelection(projectID: UUID) {
        guard let index = projects.firstIndex(where: { $0.id == projectID }) else { return }
        if WritingProcessStorage.invertSelection(in: &projects[index]) > 0 {
            persist(projects[index])
        }
    }

    func deleteFrame(projectID: UUID, frameID: UUID) {
        guard let pIndex = projects.firstIndex(where: { $0.id == projectID }),
              let fIndex = projects[pIndex].frames.firstIndex(where: { $0.id == frameID }) else { return }
        let previous = projects[pIndex]
        let removed = projects[pIndex].frames.remove(at: fIndex)
        projects[pIndex].deletedTimestamps.append(removed.capturedAt)
        projects[pIndex].deletedTimestamps.sort()
        projects[pIndex].updatedAt = .now
        do { try storage.saveProject(projects[pIndex]) }
        catch { projects[pIndex] = previous; lastError = error.localizedDescription; return }
        if !projects[pIndex].frames.contains(where: { $0.fileName == removed.fileName }) {
            storage.deleteFrameFile(projectID: projectID, fileName: removed.fileName)
        }
    }

    @discardableResult
    func deleteExcludedFrames(projectID: UUID) -> Int {
        guard let index = projects.firstIndex(where: { $0.id == projectID }) else { return 0 }
        let previous = projects[index]
        let omitted = previous.frames.filter { !$0.isIncluded }
        guard !omitted.isEmpty else { return 0 }
        projects[index].frames.removeAll { !$0.isIncluded }
        projects[index].deletedTimestamps += omitted.map(\.capturedAt)
        projects[index].deletedTimestamps.sort()
        projects[index].updatedAt = .now
        do { try storage.saveProject(projects[index]) }
        catch { projects[index] = previous; lastError = error.localizedDescription; return 0 }
        for name in Set(omitted.map(\.fileName)).subtracting(projects[index].frames.map(\.fileName)) {
            storage.deleteFrameFile(projectID: projectID, fileName: name)
        }
        return omitted.count
    }

    static func isBrowser(_ bundle: String) -> Bool {
        ["com.apple.safari","com.google.chrome","com.microsoft.edgemac","org.mozilla.firefox"].contains(bundle.lowercased())
    }

    static func protectedApplication(_ bundle: String) -> Bool {
        let lower = bundle.lowercased()
        return ["com.apple.safari", "com.apple.passwords", "com.apple.keychainaccess", "com.apple.securityagent",
                "com.google.chrome", "org.mozilla.firefox", "com.microsoft.edgemac", "com.brave.browser",
                "com.operasoftware.opera", "com.vivaldi.vivaldi", "company.thebrowser.browser", "com.duckduckgo.macos",
                "org.chromium.chromium", "app.zen-browser.zen", "com.agilebits", "com.1password", "com.bitwarden"].contains { lower.hasPrefix($0) }
    }

    var currentScope: String {
        var flags = [scope == 2 ? "window" : scope == 1 ? "all" : "display", "apps", "ai", "web"]
        if mask != 0 { flags.append("masked") }
        if !blockedBundle.isEmpty || !aiConsent.excluded.isEmpty { flags.append("filtered") }
        if smart { flags.append("smart") }
        return flags.joined(separator: ",")
    }

    func recordScope() {
        guard let id = recordingState.projectID, recordingState.isRecording else { return }
        recordEvent(id, "scope.changed", detail: currentScope)
    }

    private func confirmScope(_ value: String, projectID: UUID) -> Bool {
        let key = "scope.v3." + projectID.uuidString + "." + value
        guard !UserDefaults.standard.bool(forKey: key) else { return true }
        let alert = NSAlert()
        alert.messageText = L10n.text("Before recording")
        alert.informativeText = (RecordingEvidence.label("scope.flags", flags: value) ?? "") + "\n\n" +
            L10n.text("Recording notice") + "\n\n" + storage.projectDirectory(for: projectID).path
        alert.addButton(withTitle: L10n.text("Start recording"))
        alert.addButton(withTitle: L10n.text("Cancel"))
        guard alert.runModal() == .alertFirstButtonReturn else { return false }
        UserDefaults.standard.set(true, forKey: key)
        return true
    }

    func showRecordingStatus() {
        if recordingState.isRecording {
            if activityToken == nil {
                activityToken = ProcessInfo.processInfo.beginActivity(options: [.userInitiatedAllowingIdleSystemSleep],
                    reason: "Scheduled screen capture during an active writing session")
            }
        } else if let token = activityToken {
            ProcessInfo.processInfo.endActivity(token)
            activityToken = nil
        }
        guard recordingState.isActive else {
            if let item = statusIndicator { NSStatusBar.system.removeStatusItem(item) }
            statusIndicator = nil
            return
        }
        if statusIndicator == nil { statusIndicator = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength) }
        let paused = recordingState.isPaused
        let title = menuDescription
        let symbol = paused ? "pause.circle" : hasForegroundGap || !lastCaptureIssue.isEmpty ? "exclamationmark.circle" : "record.circle"
        statusIndicator?.button?.image = NSImage(systemSymbolName: symbol, accessibilityDescription: title)
        statusIndicator?.button?.title = " " + title
        statusIndicator?.button?.toolTip = RecordingEvidence.label("scope.flags", flags: currentScope)
        let menu = NSMenu()
        func item(_ label: String, _ action: Selector?) {
            let m = NSMenuItem(title: label, action: action, keyEquivalent: "")
            m.target = self
            menu.addItem(m)
        }
        item(recordingProject?.title ?? Product.name, nil)
        item(RecordingEvidence.label("scope.flags", flags: currentScope) ?? "", nil)
        if let issue = liveWarning { item(issue, nil) }
        menu.addItem(.separator())
        item(L10n.text("Open essay recording"), #selector(openFromMenu))
        item(paused ? L10n.text("Continue") : L10n.text("Pause"), #selector(pauseFromMenu))
        item(L10n.text("Stop"), #selector(stopFromMenu))
        menu.addItem(.separator())
        item(L10n.text("Stop and Quit"), #selector(quitFromMenu))
        statusIndicator?.menu = menu
    }
    var liveWarning: String? {
        if !foregroundIssue.isEmpty { return RecordingEvidence.label(foregroundIssue) }
        if aiFeedback.gap == true { return RecordingEvidence.label(aiFeedback.issue ?? "ai.gap") }
        if !lastCaptureIssue.isEmpty { return RecordingEvidence.label(lastCaptureIssue) }
        return nil
    }
    func updateMenuIfNeeded(previousWarning: String?) {
        if previousWarning != liveWarning, recordingState.isActive { showRecordingStatus() }
    }
    @objc private func openFromMenu() { windowAccess.reveal() }
    @objc private func pauseFromMenu() {
        if recordingState.isPaused {
            Task { @MainActor in
                await resumeRecording()
                if recordingState.isPaused { openFromMenu() }
            }
        } else { pauseRecording() }
    }
    @objc private func stopFromMenu() { stopRecording(); openFromMenu() }
    @objc private func quitFromMenu() { stopRecording(); NSApp.terminate(nil) }

    // A public Window Services snapshot provides geometry only. Do not access
    // titles, accessibility contents, tabs, text fields or keyboard events.
    static func acceptsForeground(pid: pid_t, choice: WindowChoice?, scope: Int, bounds: [CGRect],
                                  windows: [[String: Any]]) -> Bool? {
        guard let first = windows.first(where: {
            ($0[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value == pid &&
            ($0[kCGWindowLayer as String] as? NSNumber)?.intValue == 0 &&
            ($0[kCGWindowAlpha as String] as? NSNumber)?.doubleValue != 0
        }) else { return nil }
        if scope == 2 {
            return choice?.pid == pid && choice?.id == (first[kCGWindowNumber as String] as? NSNumber)?.uint32Value
        }
        guard let raw = first[kCGWindowBounds as String] as? NSDictionary,
              let rect = CGRect(dictionaryRepresentation: raw) else { return nil }
        return bounds.contains { $0.intersects(rect) }
    }

    func permittedForeground(for id: UUID, appTime: Bool) -> NSRunningApplication? {
        let front = NSWorkspace.shared.frontmostApplication
        let bundle = front?.bundleIdentifier ?? ""
        var issue = ""
        if let front, !bundle.isEmpty {
            if bundle == blockedBundle || (Self.protectedApplication(bundle) && !Self.isBrowser(bundle)) || aiConsent.excluded.contains(where: { excluded in
                AIToolCatalog.shared.tools.contains { tool in tool.name == excluded && tool.mac?.contains { $0.first == bundle } == true }
            }) {
                issue = "activity.excluded"
            } else {
                let screens = scope == 1 ? Array(boundScreens) : [selectedDisplayID].compactMap { $0 }
                let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements], kCGNullWindowID) as? [[String:Any]]
                let allowed = Self.acceptsForeground(pid: front.processIdentifier, choice: windowChoice, scope: scope,
                                                     bounds: screens.map(CGDisplayBounds), windows: windows ?? [])
                if allowed != true { issue = allowed == nil ? "activity.unavailable" : "activity.excluded" }
            }
        } else { issue = "activity.unavailable" }
        if issue != foregroundIssue {
            foregroundIssue = issue
            recordEvent(id, issue.isEmpty ? "activity.resumed" : issue)
        }
        // Browser identity is handled separately by an authorized extension.
        let displayName = appTime && issue.isEmpty && !Self.protectedApplication(bundle) && AIObserver.idleTime() < 300_000 ?
            front?.localizedName?.trimmingCharacters(in: .whitespacesAndNewlines) : nil
        if currentForegroundAppName != displayName {
            currentForegroundAppName = displayName
            if let name = displayName, !name.isEmpty { recordEvent(id, "activity.app", detail: String(name.prefix(128))) }
        }
        return issue.isEmpty ? front : nil
    }

    // MARK: - Recording Controls

    func recordEvent(_ id: UUID, _ kind: String, detail: String = "") {
        guard let i = projects.firstIndex(where: { $0.id == id }) else { return }
        if kind.hasPrefix("capture."), recordingState.isRecording, RecordingEvidence.isGap(kind) {
            let previous = liveWarning
            lastCaptureIssue = kind
            updateMenuIfNeeded(previousWarning: previous)
        }
        projects[i].events.append(ProjectEvent(kind: kind, detail: detail, session: recordingState.projectID == id ? sessionID : nil))
        projects[i].updatedAt = .now
        persist(projects[i])
    }

    func toggleArchive(_ id: UUID) {
        guard recordingState.projectID != id, let i = projects.firstIndex(where: { $0.id == id }) else { return }
        projects[i].archived.toggle()
        recordEvent(id, projects[i].archived ? "project.archived" : "project.restored")
    }

    func enforceBrowserGate(projectID: UUID) async -> Bool {
        if browserGateOverrideForTests { return true }
        let blockers = BrowserCoverageGate.blockers(await BrowserCoverageGate.probe())
        guard blockers.isEmpty else {
            let names = blockers.joined(separator: ", ")
            recordEvent(projectID, "capture.browser_gate", detail: names)
            lastError = L10n.text("Browser AI monitoring is not ready (%@). Enable/install each browser extension, connect the native helper and grant all catalogued AI sites before recording.", names)
            return false
        }
        return true
    }

    func startRecording(projectID: UUID) async {
        guard !recordingState.isActive, activeProjectID == projectID, !isScreenLockedOrAsleep,
              let project = projects.first(where: { $0.id == projectID }), !project.archived else { return }
        aiConsent = AIConsent.load(projectID)
        if availableDisplays.isEmpty { await refreshDisplays() }
        guard scope == 2 ? windowChoice != nil : scope == 1 ? !availableDisplays.isEmpty : selectedDisplayID != nil else {
            lastError = L10n.text("Choose what to capture.")
            return
        }
        guard confirmScope(currentScope, projectID: projectID) else { return }
        guard await enforceBrowserGate(projectID: projectID) else { return }
        refreshPermission()
        guard hasScreenPermission || requestPermission() else {
            recordEvent(projectID, "capture.permission")
            lastError = L10n.text("Screen Recording permission is required to capture full-screen writing frames.")
            return
        }
        guard !recordingState.isActive, activeProjectID == projectID, !isScreenLockedOrAsleep else { return }
        lastCaptureIssue = ""
        repeatFiles.removeAll()
        activeProjectID = projectID
        lastError = nil
        sessionElapsedSeconds = 0
        resetActivity()
        secondsUntilNextCapture = project.intervalSeconds
        captureEpoch = UUID()
        samples.removeAll()
        boundScreens = Set(availableDisplays.map(\.id))
        sessionID = UUID()
        recordingState = .recording(projectID: projectID)
        recordEvent(projectID, "session.started", detail: L10n.text("Screen capture"))
        recordScope()
        showRecordingStatus()
        startTickTimer()
        sampleAI()
        await captureFrame(for: projectID)
    }

    func pauseRecording(reason: String = "") {
        guard case .recording(let projectID) = recordingState else { return }
        tickTimer?.invalidate()
        tickTimer = nil
        endAI()
        flushSessionElapsed(for: projectID)
        captureEpoch = UUID()
        recordingState = .paused(projectID: projectID)
        recordEvent(projectID, "session.paused", detail: reason)
        resetActivity()
        showRecordingStatus()
    }

    func resumeRecording() async {
        guard case .paused(let projectID) = recordingState else { return }
        guard await enforceBrowserGate(projectID: projectID) else { return }
        guard case .paused(let projectID) = recordingState else { return }
        refreshPermission()
        guard hasScreenPermission, (scope == 2 ? windowChoice != nil : scope == 1 ? !availableDisplays.isEmpty : selectedDisplayID != nil), !isScreenLockedOrAsleep else {
            recordEvent(projectID, !hasScreenPermission ? "capture.permission" : "capture.unavailable")
            lastError = L10n.text("Check your display and permission.")
            return
        }
        guard confirmScope(currentScope, projectID: projectID) else { return }
        captureEpoch = UUID()
        recordingState = .recording(projectID: projectID)
        samples.removeAll()
        boundScreens = Set(availableDisplays.map(\.id))
        lastError = nil
        lastCaptureIssue = ""
        recordEvent(projectID, "session.resumed")
        if secondsUntilNextCapture <= 0 {
            let interval = projects.first(where: { $0.id == projectID })?.intervalSeconds ?? 60
            secondsUntilNextCapture = interval
        }
        recordScope()
        showRecordingStatus()
        startTickTimer()
        sampleAI()
        let epoch = captureEpoch
        Task { if epoch == captureEpoch { await captureNow(projectID: projectID) } }
    }

    func stopRecording() {
        endAI()
        captureEpoch = UUID()
        if let projectID = recordingState.projectID {
            flushSessionElapsed(for: projectID)
            recordEvent(projectID, "session.ended")
            sessionID = nil
        }
        tickTimer?.invalidate()
        tickTimer = nil
        recordingState = .idle
        showRecordingStatus()
        lastCaptureIssue = ""
        repeatFiles.removeAll()
        sessionElapsedSeconds = 0
        resetActivity()
        secondsUntilNextCapture = 0
    }

    func captureNow(projectID: UUID) async {
        guard recordingState == .recording(projectID: projectID), sessionID != nil else { return }
        await captureFrame(for: projectID)
        if case .recording(let activeID) = recordingState, activeID == projectID {
            let interval = projects.first(where: { $0.id == projectID })?.intervalSeconds ?? 60
            secondsUntilNextCapture = interval
        }
    }

    private func startTickTimer() {
        tickTimer?.invalidate()
        tickStart = .now
        tickCount = 0
        let timer = Timer(timeInterval: 1.0, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.handleTick()
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        tickTimer = timer
    }

    private func handleTick() {
        guard case .recording(let projectID) = recordingState else { return }
        guard !isScreenLockedOrAsleep else { return }

        let elapsed = Int(tickStart.duration(to: .now).components.seconds)
        let delta = max(0, elapsed - tickCount)
        tickCount = elapsed
        if delta > 3 {
            recordEvent(projectID, "activity.delayed")
            if delta >= secondsUntilNextCapture { recordEvent(projectID, "capture.dropped") }
        }
        if !CGPreflightScreenCaptureAccess() {
            hasScreenPermission = false
            recordEvent(projectID, "capture.permission")
            pauseRecording(reason: L10n.text("Screen Recording permission is required to capture screenshots."))
            return
        }
        sessionElapsedSeconds += delta
        sampleAI()
        guard recordingState.isRecording else { return }
        if sessionElapsedSeconds >= 30 { flushSessionElapsed(for: projectID) }
        secondsUntilNextCapture -= delta

        if let name = currentForegroundAppName, delta <= 3, AIObserver.idleTime() < 300_000 {
            sessionAppUsageSeconds[name, default: 0] += delta
        }
        if secondsUntilNextCapture <= 0 {
            let interval = projects.first(where: { $0.id == projectID })?.intervalSeconds ?? 60
            secondsUntilNextCapture = interval
            if isCapturingFrame {
                recordEvent(projectID, "capture.dropped")
            } else {
                let epoch = captureEpoch
                Task { @MainActor [weak self] in
                    guard self?.captureEpoch == epoch else { return }
                    await self?.captureFrame(for: projectID, automatic: true)
                }
            }
        }
    }

    private func resetActivity() {
        sessionAppUsageSeconds = [:]
        currentForegroundAppName = nil
        foregroundIssue = ""
    }

    private func applySessionMetricsToProject(at index: Int) -> Bool {
        guard sessionElapsedSeconds > 0 || !sessionAppUsageSeconds.isEmpty else { return false }
        projects[index].totalActiveSeconds += sessionElapsedSeconds
        sessionElapsedSeconds = 0
        if !sessionAppUsageSeconds.isEmpty {
            for (appName, secs) in sessionAppUsageSeconds where secs > 0 {
                projects[index].appUsageSeconds[appName, default: 0] += secs
            }
            sessionAppUsageSeconds = [:]
        }
        return true
    }

    func flushActiveSessionMetrics() {
        if let projectID = recordingState.projectID {
            flushSessionElapsed(for: projectID)
        }
    }

    private func flushSessionElapsed(for projectID: UUID) {
        guard let index = projects.firstIndex(where: { $0.id == projectID }) else { return }
        if applySessionMetricsToProject(at: index) {
            projects[index].updatedAt = .now
            persist(projects[index])
        }
    }

    private func captureFrame(for projectID: UUID, automatic: Bool = false) async {
        guard recordingState == .recording(projectID: projectID), sessionID != nil,
              !isCapturingFrame, !isScreenLockedOrAsleep, activeProjectID == projectID else { return }
        guard CGPreflightScreenCaptureAccess() else {
            hasScreenPermission = false
            recordEvent(projectID, "capture.permission")
            pauseRecording(reason: L10n.text("Screen Recording permission is required to capture screenshots."))
            return
        }
        let epoch = captureEpoch
        isCapturingFrame = true
        defer { isCapturingFrame = false }

        do {
            let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
            guard epoch == captureEpoch else { return }
            let previous = liveWarning
            lastCaptureIssue = ""
            defer { updateMenuIfNeeded(previousWarning: previous) }
            var targets: [(SCContentFilter, String, String)] = []
            if scope == 2 {
                guard let choice = windowChoice, let window = content.windows.first(where: {
                    $0.windowID == choice.id && $0.owningApplication?.processID == choice.pid &&
                    $0.owningApplication.map { !Self.protectedApplication($0.bundleIdentifier) && (blockedBundle.isEmpty || $0.bundleIdentifier != blockedBundle) } == true
                }) else {
                    recordEvent(projectID, "capture.unavailable")
                    pauseRecording(reason: L10n.text("Window unavailable"))
                    lastError = L10n.text("Choose an available window.")
                    return
                }
                targets.append((SCContentFilter(desktopIndependentWindow: window), "window-\(choice.id)", L10n.text("Specific window")))
            } else {
                let ids = scope == 1 ? (recordingState.isActive ? boundScreens : Set(availableDisplays.map(\.id))) : Set([selectedDisplayID].compactMap { $0 })
                let displays = content.displays.filter { ids.contains($0.displayID) }
                guard !ids.isEmpty, displays.count == ids.count else {
                    recordEvent(projectID, "capture.unavailable")
                    pauseRecording(reason: L10n.text("Display disconnected"))
                    await refreshDisplays()
                    selectedDisplayID = nil
                    scope = 0
                    lastError = L10n.text("The display was disconnected. Choose a display again.")
                    return
                }
                // Screens have no dependable public "private tab" bit. Keep known
                // browser windows and credential managers out of screen pixels.
                let excluded = content.applications.filter {
                    Self.protectedApplication($0.bundleIdentifier) || (!blockedBundle.isEmpty && $0.bundleIdentifier == blockedBundle)
                }
                let protectedPIDs = Set(excluded.filter { Self.protectedApplication($0.bundleIdentifier) }.map(\.processID))
                if content.windows.contains(where: { w in
                    w.windowLayer == 0 && protectedPIDs.contains(w.owningApplication?.processID ?? -1)
                        && displays.contains(where: { $0.frame.intersects(w.frame) })
                }) { recordEvent(projectID, "capture.protected") }
                if !blockedBundle.isEmpty, content.windows.contains(where: { w in
                    w.windowLayer == 0 && w.owningApplication?.bundleIdentifier == blockedBundle &&
                        displays.contains(where: { $0.frame.intersects(w.frame) })
                }) { recordEvent(projectID, "capture.excluded") }
                for display in displays {
                    let filter = SCContentFilter(display: display, excludingApplications: excluded, exceptingWindows: [])
                    let name = availableDisplays.first { $0.id == display.displayID }?.name ?? L10n.text("Display")
                    targets.append((filter, "display-\(display.displayID)", name))
                }
            }
            for (filter, key, name) in targets {
                guard epoch == captureEpoch else { return }
                let scale = CGFloat(filter.pointPixelScale)
                let targetSize = WritingProcessStorage.evenDimensions(sourceWidth: Int(filter.contentRect.width * scale), sourceHeight: Int(filter.contentRect.height * scale), maxWidth: 1920)
                let config = SCStreamConfiguration()
                config.width = targetSize.width
                config.height = targetSize.height
                config.showsCursor = true
                config.scalesToFit = true

                let original = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: config)
                guard epoch == captureEpoch, activeProjectID == projectID, !isScreenLockedOrAsleep else { return }
                guard CGPreflightScreenCaptureAccess() else { throw CocoaError(.fileReadNoPermission) }
                let maskMode = mask, rectangle = customMask, compare = smart
                let (cgImage, sample) = try await Task.detached(priority: .utility) {
                    let redacted = try CapturePixels.redacted(original, mask: maskMode, custom: rectangle)
                    return (redacted, compare ? CapturePixels.sample(redacted) : [])
                }.value
                guard epoch == captureEpoch, !isScreenLockedOrAsleep, activeProjectID == projectID else { return }
                if automatic && smart && CapturePixels.similar(samples[key] ?? [], sample) {
                    recordEvent(projectID, "capture.skipped", detail: name)
                    continue
                }
                guard epoch == captureEpoch, !isScreenLockedOrAsleep else { return }
                let now = Date.now
                let frameID = UUID()
                let storage = self.storage

                let (saved, digest) = try await Task.detached(priority: .utility) {
                    let saved = try Self.writeImage(
                        cgImage,
                        projectID: projectID,
                        frameID: frameID,
                        capturedAt: now,
                        storage: storage
                    )
                    let file = storage.frameURL(projectID: projectID, fileName: saved.fileName)
                    let digest = try Data(SHA256.hash(data: Data(contentsOf: file, options: .mappedIfSafe)))
                    return (saved, digest)
                }.value

                guard epoch == captureEpoch, !isScreenLockedOrAsleep, activeProjectID == projectID, CGPreflightScreenCaptureAccess(), let index = projects.firstIndex(where: { $0.id == projectID }) else {
                    try? FileManager.default.removeItem(at: storage.frameURL(projectID: projectID, fileName: saved.fileName))
                    return
                }
                var stored = saved
                if recordingState.isRecording, let known = repeatFiles[digest],
                   FileManager.default.fileExists(atPath: storage.frameURL(projectID: projectID, fileName: known.fileName).path) {
                    stored = known
                    storage.deleteFrameFile(projectID: projectID, fileName: saved.fileName)
                } else if recordingState.isRecording { repeatFiles[digest] = saved }
                var frame = WritingFrame(
                    id: frameID,
                    fileName: stored.fileName,
                    capturedAt: now,
                    width: cgImage.width,
                    height: cgImage.height,
                    byteSize: saved.byteSize,
                    isIncluded: true,
                    note: "",
                    displayName: name
                )
                frame.session = sessionID
                frame.sha256 = digest.map { String(format: "%02x", $0) }.joined()
                samples[key] = sample
                let previous = projects[index]
                projects[index].frames.append(frame)
                if recordingState.isRecording && recordingState.projectID == projectID {
                    _ = applySessionMetricsToProject(at: index)
                }
                projects[index].updatedAt = now
                do { try storage.saveProject(projects[index]) }
                catch {
                    projects[index] = previous
                    if stored.fileName == saved.fileName { storage.deleteFrameFile(projectID: projectID, fileName: stored.fileName) }
                    throw error
                }
                lastCaptureDate = now
                lastError = nil
            }
        } catch {
            guard epoch == captureEpoch else { return }
            recordEvent(projectID, CGPreflightScreenCaptureAccess() ? "capture.failed" : "capture.permission")
            pauseRecording(reason: L10n.text("Capture failed"))
            lastError = error.localizedDescription
        }
    }

    nonisolated private static func writeImage(
        _ cgImage: CGImage,
        projectID: UUID,
        frameID: UUID,
        capturedAt: Date,
        storage: WritingProcessStorage
    ) throws -> (fileName: String, byteSize: Int64) {
        try storage.ensureDirectories(for: projectID)

        let heicName = WritingProcessStorage.makeFrameFileName(capturedAt: capturedAt, id: frameID, fileExtension: "heic")
        let heicURL = storage.frameURL(projectID: projectID, fileName: heicName)
        if let dest = CGImageDestinationCreateWithURL(heicURL as CFURL, UTType.heic.identifier as CFString, 1, nil) {
            let props: [CFString: Any] = [kCGImageDestinationLossyCompressionQuality: 0.78]
            CGImageDestinationAddImage(dest, cgImage, props as CFDictionary)
            if CGImageDestinationFinalize(dest) {
                let attrs = try? FileManager.default.attributesOfItem(atPath: heicURL.path)
                let size = (attrs?[.size] as? NSNumber)?.int64Value ?? 0
                return (heicName, size)
            }
            try? FileManager.default.removeItem(at: heicURL)
        }

        let jpgName = WritingProcessStorage.makeFrameFileName(capturedAt: capturedAt, id: frameID, fileExtension: "jpg")
        let jpgURL = storage.frameURL(projectID: projectID, fileName: jpgName)
        guard let jpgDest = CGImageDestinationCreateWithURL(jpgURL as CFURL, UTType.jpeg.identifier as CFString, 1, nil) else {
            throw NSError(domain: "EssayRecording.WritingProcess", code: 1001, userInfo: [
                NSLocalizedDescriptionKey: "Unable to create image encoder destination."
            ])
        }
        let jpgProps: [CFString: Any] = [kCGImageDestinationLossyCompressionQuality: 0.82]
        CGImageDestinationAddImage(jpgDest, cgImage, jpgProps as CFDictionary)
        guard CGImageDestinationFinalize(jpgDest) else {
            throw NSError(domain: "EssayRecording.WritingProcess", code: 1002, userInfo: [
                NSLocalizedDescriptionKey: "Failed to finalize captured screenshot."
            ])
        }
        let attrs = try? FileManager.default.attributesOfItem(atPath: jpgURL.path)
        let size = (attrs?[.size] as? NSNumber)?.int64Value ?? 0
        return (jpgName, size)
    }

    private func persist(_ project: WritingProject) {
        do {
            try storage.saveProject(project)
        } catch {
            lastError = error.localizedDescription
        }
    }

    func displaySetChanged(_ ids: Set<CGDirectDisplayID>) {
        guard ids != Set(availableDisplays.map(\.id)) else { return }
        captureEpoch = UUID()
        if recordingState.isActive {
            let reason = L10n.text("Displays changed. Check the capture target before resuming.")
            pauseRecording(reason: reason)
            lastError = reason
        }
        if scope == 1 || (selectedDisplayID.map { !ids.contains($0) } ?? false) {
            if scope == 1 { scope = 0 }
            selectedDisplayID = nil
        }
    }

    func suspendForLock() {
        isScreenLockedOrAsleep = true
        captureEpoch = UUID()
        if case .recording(let id) = recordingState {
            recordEvent(id, "capture.locked")
            pauseRecording(reason: L10n.text("Screen locked or asleep"))
        }
    }

    private func installSystemObservers() {
        let wsCenter = NSWorkspace.shared.notificationCenter
        workspaceObservers.append(
            wsCenter.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in self?.sampleAI() }
            }
        )
        workspaceObservers.append(
            wsCenter.addObserver(forName: NSWorkspace.screensDidSleepNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.suspendForLock()
                }
            }
        )
        workspaceObservers.append(
            wsCenter.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.suspendForLock()
                }
            }
        )
        workspaceObservers.append(
            wsCenter.addObserver(forName: NSWorkspace.screensDidWakeNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.isScreenLockedOrAsleep = false
                    self?.checkWorkspaces = true
                }
            }
        )

        let distCenter = DistributedNotificationCenter.default()
        distributedObservers.append(
            distCenter.addObserver(forName: NSNotification.Name("com.apple.screenIsLocked"), object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.suspendForLock()
                }
            }
        )
        distributedObservers.append(
            distCenter.addObserver(forName: NSNotification.Name("com.apple.screenIsUnlocked"), object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.isScreenLockedOrAsleep = false
                    self?.checkWorkspaces = true
                }
            }
        )

        let appCenter = NotificationCenter.default
        // Visibility is provided by the status item. A hidden window does not
        // terminate a session or suspend the native timer and workspace monitor.
        appObservers.append(
            appCenter.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    guard let self else { return }
                    let ids = Set(NSScreen.screens.compactMap {
                        ($0.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value
                    })
                    self.displaySetChanged(ids)
                    await self.refreshDisplays()
                }
            }
        )
        appObservers.append(
            appCenter.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    guard let self else { return }
                    self.checkWorkspaces = true
                    self.refreshPermission()
                    if self.recordingState.isRecording, !self.hasScreenPermission, let id = self.recordingState.projectID {
                        self.recordEvent(id, "capture.permission")
                        self.pauseRecording(reason: L10n.text("Check your display and permission."))
                    }
                }
            }
        )
    }

    nonisolated static var isChinese: Bool { Bundle.main.preferredLocalizations.first?.hasPrefix("zh") == true }

}
#endif
