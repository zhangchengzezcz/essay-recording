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
    var trackInput = false
    var smart = false
    var mask = 0
    var customMask = CGRect(x: 0.68, y: 0.05, width: 0.29, height: 0.25)
    var previewImages = [CGImage]()
    private(set) var filesOnly = false
    @ObservationIgnored let observerAI = AIObserver()
    var aiConsent = AIConsent()
    var aiRevision = 0
    var aiFeedback = AIFeedback()
    var aiMode = false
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
    var hasInputPermission: Bool = CGPreflightListenEventAccess()
    var lastCaptureDate: Date?
    var sessionElapsedSeconds: Int = 0
    var sessionKeyPresses: Int = 0
    var sessionMouseClicks: Int = 0
    var sessionMouseScrolls: Int = 0
    var sessionMouseDistancePx: Int = 0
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
    @ObservationIgnored private var globalInputMonitor: Any?
    @ObservationIgnored private var localInputMonitor: Any?
    @ObservationIgnored private var lastMousePoint: NSPoint?
    @ObservationIgnored private var distanceRemainder: Double = 0
    @ObservationIgnored private var scrollRemainderPt: Double = 0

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
        if let globalInputMonitor { NSEvent.removeMonitor(globalInputMonitor) }
        if let localInputMonitor { NSEvent.removeMonitor(localInputMonitor) }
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
        hasInputPermission = CGPreflightListenEventAccess()
    }

    @discardableResult
    func requestPermission() -> Bool {
        let granted = CGRequestScreenCaptureAccess()
        hasScreenPermission = granted || CGPreflightScreenCaptureAccess()
        return hasScreenPermission
    }

    @discardableResult
    func requestInputPermission() -> Bool {
        let granted = CGRequestListenEventAccess()
        hasInputPermission = granted || CGPreflightListenEventAccess()
        if recordingState.isRecording {
            startInputMonitoring()
        }
        return hasInputPermission
    }

    func openScreenRecordingSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture") {
            NSWorkspace.shared.open(url)
        }
    }

    func openInputMonitoringSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent") {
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
        if includeWindows && hasScreenPermission && !filesOnly {
            do {
                let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
                windowOptions = content.windows.compactMap { window in
                    guard let app = window.owningApplication, window.windowLayer == 0,
                          let title = window.title, !title.isEmpty else { return nil }
                    return WindowChoice(id: window.windowID, pid: app.processID, name: app.applicationName + " · " + title)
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

    func setAppUsageConsent(projectID: UUID, authorized: Bool) {
        guard let index = projects.firstIndex(where: { $0.id == projectID }) else { return }
        if projects[index].appUsageTrackingAuthorized != authorized {
            projects[index].appUsageTrackingAuthorized = authorized
            projects[index].updatedAt = .now
            persist(projects[index])
        }
    }

    // MARK: - Recording Controls

    func recordEvent(_ id: UUID, _ kind: String, detail: String = "") {
        guard let i = projects.firstIndex(where: { $0.id == id }) else { return }
        projects[i].events.append(ProjectEvent(kind: kind, detail: detail, session: recordingState.projectID == id ? sessionID : nil))
        projects[i].updatedAt = .now
        persist(projects[i])
    }

    func toggleArchive(_ id: UUID) {
        guard recordingState.projectID != id, let i = projects.firstIndex(where: { $0.id == id }) else { return }
        projects[i].archived.toggle()
        recordEvent(id, projects[i].archived ? "project.archived" : "project.restored")
    }

    func startRecording(projectID: UUID, onlyFiles: Bool = false, withAI: Bool = false) async {
        guard !recordingState.isActive, activeProjectID == projectID, !isScreenLockedOrAsleep,
              let project = projects.first(where: { $0.id == projectID }), !project.archived else { return }
        if onlyFiles {
            do {
                let summary = try await HistoryEngine.shared.run(storage.projectDirectory(for: projectID), "summary", "")
                guard !summary.root.isEmpty, FileManager.default.isReadableFile(atPath: summary.root) else {
                    lastError = L10n.text("Link a readable workspace first.")
                    return
                }
            } catch { lastError = error.localizedDescription; return }
        } else {
            refreshPermission()
            guard hasScreenPermission || requestPermission() else {
                lastError = L10n.text("Screen Recording permission is required to capture full-screen writing frames.")
                return
            }
            if availableDisplays.isEmpty { await refreshDisplays() }
            guard scope == 2 ? windowChoice != nil : selectedDisplayID != nil else {
                lastError = L10n.text("Choose what to capture.")
                return
            }
        }
        guard !recordingState.isActive, activeProjectID == projectID, !isScreenLockedOrAsleep else { return }
        aiConsent = AIConsent.load(projectID)
        if onlyFiles && withAI && !aiConsent.enabled {
            lastError = L10n.text("Turn on app or website detection in AI Use first.")
            return
        }
        aiMode = !onlyFiles || withAI
        filesOnly = onlyFiles
        repeatFiles.removeAll()
        activeProjectID = projectID
        lastError = nil
        sessionElapsedSeconds = 0
        resetSessionInputCounters()
        secondsUntilNextCapture = project.intervalSeconds
        captureEpoch = UUID()
        samples.removeAll()
        boundScreens = Set(availableDisplays.map(\.id))
        sessionID = UUID()
        recordingState = .recording(projectID: projectID)
        recordEvent(projectID, "session.started", detail: onlyFiles ? (withAI ? L10n.text("Files and AI activity") : L10n.text("Files only")) : L10n.text("Screen capture"))
        startInputMonitoring()
        startTickTimer()
        sampleAI()
        if !onlyFiles { await captureFrame(for: projectID) }
    }

    func pauseRecording(reason: String = "") {
        guard case .recording(let projectID) = recordingState else { return }
        endAI()
        stopInputMonitoring()
        flushSessionElapsed(for: projectID)
        captureEpoch = UUID()
        recordingState = .paused(projectID: projectID)
        recordEvent(projectID, "session.paused", detail: reason)
    }

    func resumeRecording() {
        guard case .paused(let projectID) = recordingState else { return }
        refreshPermission()
        guard (filesOnly || (hasScreenPermission && (scope == 2 ? windowChoice != nil : selectedDisplayID != nil))), !isScreenLockedOrAsleep else {
            lastError = L10n.text("Check your display and permission.")
            return
        }
        captureEpoch = UUID()
        recordingState = .recording(projectID: projectID)
        samples.removeAll()
        boundScreens = Set(availableDisplays.map(\.id))
        recordEvent(projectID, "session.resumed")
        if secondsUntilNextCapture <= 0 {
            let interval = projects.first(where: { $0.id == projectID })?.intervalSeconds ?? 60
            secondsUntilNextCapture = interval
        }
        startInputMonitoring()
        startTickTimer()
        sampleAI()
        if !filesOnly {
            let epoch = captureEpoch
            Task { if epoch == captureEpoch { await captureNow(projectID: projectID) } }
        }
    }

    func stopRecording() {
        endAI()
        aiMode = false
        captureEpoch = UUID()
        stopInputMonitoring()
        if let projectID = recordingState.projectID {
            flushSessionElapsed(for: projectID)
            recordEvent(projectID, "session.ended")
            sessionID = nil
        }
        tickTimer?.invalidate()
        tickTimer = nil
        recordingState = .idle
        filesOnly = false
        repeatFiles.removeAll()
        sessionElapsedSeconds = 0
        resetSessionInputCounters()
        secondsUntilNextCapture = 0
    }

    func captureNow(projectID: UUID) async {
        guard !filesOnly else { return }
        refreshPermission()
        if !hasScreenPermission {
            _ = requestPermission()
            if !hasScreenPermission {
                lastError = L10n.text("Screen Recording permission is required to capture screenshots.")
                return
            }
        }
        if availableDisplays.isEmpty {
            await refreshDisplays()
        }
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
        sessionElapsedSeconds += delta
        sampleAI()
        guard recordingState.isRecording else { return }
        if filesOnly {
            if sessionElapsedSeconds >= 30 { flushSessionElapsed(for: projectID) }
            return
        }
        secondsUntilNextCapture -= delta

        if let project = projects.first(where: { $0.id == projectID }), project.appUsageTrackingAuthorized {
            if let appName = Self.activeForegroundAppName() {
                currentForegroundAppName = appName
                sessionAppUsageSeconds[appName, default: 0] += delta
            }
        } else {
            currentForegroundAppName = nil
        }

        if secondsUntilNextCapture <= 0 {
            let interval = projects.first(where: { $0.id == projectID })?.intervalSeconds ?? 60
            secondsUntilNextCapture = interval
            if !isCapturingFrame {
                let epoch = captureEpoch
                Task { @MainActor [weak self] in
                    guard self?.captureEpoch == epoch else { return }
                    await self?.captureFrame(for: projectID, automatic: true)
                }
            }
        }
    }

    private func resetSessionInputCounters() {
        sessionKeyPresses = 0
        sessionMouseClicks = 0
        sessionMouseScrolls = 0
        sessionMouseDistancePx = 0
        sessionAppUsageSeconds = [:]
        currentForegroundAppName = nil
        lastMousePoint = nil
        distanceRemainder = 0
        scrollRemainderPt = 0
    }

    private static func activeForegroundAppName() -> String? {
        guard let app = NSWorkspace.shared.frontmostApplication else { return nil }
        let raw = app.localizedName?.trimmingCharacters(in: .whitespacesAndNewlines)
        if let raw, !raw.isEmpty { return raw }
        let bundle = app.bundleURL?.deletingPathExtension().lastPathComponent.trimmingCharacters(in: .whitespacesAndNewlines)
        if let bundle, !bundle.isEmpty { return bundle }
        return app.bundleIdentifier
    }

    private func startInputMonitoring() {
        stopInputMonitoring()
        guard trackInput && !filesOnly else { return }
        hasInputPermission = CGPreflightListenEventAccess()
        if let pid = recordingState.projectID,
           let idx = projects.firstIndex(where: { $0.id == pid }),
           hasInputPermission,
           !projects[idx].keyboardTelemetryAuthorized {
            projects[idx].keyboardTelemetryAuthorized = true
        }
        lastMousePoint = NSEvent.mouseLocation
        distanceRemainder = 0
        scrollRemainderPt = 0

        var mask: NSEvent.EventTypeMask = [
            .leftMouseDown, .rightMouseDown, .otherMouseDown,
            .scrollWheel, .mouseMoved,
            .leftMouseDragged, .rightMouseDragged, .otherMouseDragged,
        ]
        if hasInputPermission {
            mask.insert(.keyDown)
        }

        globalInputMonitor = NSEvent.addGlobalMonitorForEvents(matching: mask) { [weak self] event in
            self?.handleInputEvent(event)
        }
        localInputMonitor = NSEvent.addLocalMonitorForEvents(matching: mask) { [weak self] event in
            self?.handleInputEvent(event)
            return event
        }
    }

    private func stopInputMonitoring() {
        if let monitor = globalInputMonitor {
            NSEvent.removeMonitor(monitor)
            globalInputMonitor = nil
        }
        if let monitor = localInputMonitor {
            NSEvent.removeMonitor(monitor)
            localInputMonitor = nil
        }
        lastMousePoint = nil
        distanceRemainder = 0
        scrollRemainderPt = 0
    }

    private func handleInputEvent(_ event: NSEvent) {
        guard recordingState.isRecording, !isScreenLockedOrAsleep else { return }
        switch event.type {
        case .keyDown:
            if !event.isARepeat {
                sessionKeyPresses += 1
            }
        case .leftMouseDown, .rightMouseDown, .otherMouseDown:
            sessionMouseClicks += 1
        case .scrollWheel:
            guard event.momentumPhase.isEmpty else { return }
            if event.hasPreciseScrollingDeltas {
                if event.phase == .began {
                    sessionMouseScrolls += 1
                    scrollRemainderPt = 0
                } else {
                    scrollRemainderPt += abs(event.scrollingDeltaY) + abs(event.scrollingDeltaX)
                    while scrollRemainderPt >= 45.0 {
                        scrollRemainderPt -= 45.0
                        sessionMouseScrolls += 1
                    }
                }
            } else if abs(event.deltaY) + abs(event.deltaX) > 0 {
                sessionMouseScrolls += 1
            }
        case .mouseMoved, .leftMouseDragged, .rightMouseDragged, .otherMouseDragged:
            let pt = NSEvent.mouseLocation
            if let prev = lastMousePoint {
                let dx = pt.x - prev.x
                let dy = pt.y - prev.y
                let dist = hypot(dx, dy)
                if dist > 0 && dist < 2000.0 {
                    distanceRemainder += dist
                    let whole = Int(distanceRemainder)
                    if whole > 0 {
                        distanceRemainder -= Double(whole)
                        sessionMouseDistancePx += whole
                    }
                }
            }
            lastMousePoint = pt
        default:
            break
        }
    }

    private func applySessionMetricsToProject(at index: Int) -> Bool {
        let hasDelta = sessionElapsedSeconds > 0
            || sessionKeyPresses > 0
            || sessionMouseClicks > 0
            || sessionMouseScrolls > 0
            || sessionMouseDistancePx > 0
            || !sessionAppUsageSeconds.isEmpty
        guard hasDelta else { return false }

        if sessionElapsedSeconds > 0 {
            projects[index].totalActiveSeconds += sessionElapsedSeconds
            if trackInput && !filesOnly { projects[index].inputTrackedSeconds += sessionElapsedSeconds }
            sessionElapsedSeconds = 0
        }
        if sessionKeyPresses > 0 {
            projects[index].inputKeyPresses += sessionKeyPresses
            projects[index].keyboardTelemetryAuthorized = true
            sessionKeyPresses = 0
        }
        if sessionMouseClicks > 0 {
            projects[index].inputMouseClicks += sessionMouseClicks
            sessionMouseClicks = 0
        }
        if sessionMouseScrolls > 0 {
            projects[index].inputMouseScrolls += sessionMouseScrolls
            sessionMouseScrolls = 0
        }
        if sessionMouseDistancePx > 0 {
            projects[index].inputMouseDistancePx += sessionMouseDistancePx
            sessionMouseDistancePx = 0
        }
        if !sessionAppUsageSeconds.isEmpty {
            for (appName, secs) in sessionAppUsageSeconds where secs > 0 {
                projects[index].appUsageSeconds[appName, default: 0] += secs
            }
            sessionAppUsageSeconds = [:]
        }
        if !filesOnly && trackInput && hasInputPermission {
            projects[index].keyboardTelemetryAuthorized = true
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

    func previewCapture() async {
        guard let projectID = activeProjectID, !recordingState.isActive else { return }
        previewImages = []
        if !CGPreflightScreenCaptureAccess(), !requestPermission() { openScreenRecordingSettings(); return }
        await captureFrame(for: projectID, preview: true)
    }

    private func captureFrame(for projectID: UUID, automatic: Bool = false, preview: Bool = false) async {
        guard !isCapturingFrame, !isScreenLockedOrAsleep else { return }
        guard activeProjectID == projectID, !recordingState.isActive || recordingState == .recording(projectID: projectID) else { return }
        let epoch = captureEpoch
        isCapturingFrame = true
        defer { isCapturingFrame = false }

        do {
            let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
            guard epoch == captureEpoch else { return }
            var targets: [(SCContentFilter, String, String)] = []
            if scope == 2 {
                guard let choice = windowChoice, let window = content.windows.first(where: {
                    $0.windowID == choice.id && $0.owningApplication?.processID == choice.pid
                }) else {
                    pauseRecording(reason: L10n.text("Window unavailable"))
                    lastError = L10n.text("Choose an available window.")
                    return
                }
                targets.append((SCContentFilter(desktopIndependentWindow: window), "window-\(choice.id)", L10n.text("Specific window")))
            } else {
                let ids = scope == 1 ? (recordingState.isActive ? boundScreens : Set(availableDisplays.map(\.id))) : Set([selectedDisplayID].compactMap { $0 })
                let displays = content.displays.filter { ids.contains($0.displayID) }
                guard !ids.isEmpty, displays.count == ids.count else {
                    pauseRecording(reason: L10n.text("Display disconnected"))
                    await refreshDisplays()
                    selectedDisplayID = nil
                    scope = 0
                    lastError = L10n.text("The display was disconnected. Choose a display again.")
                    return
                }
                let excluded = content.applications.filter { !blockedBundle.isEmpty && $0.bundleIdentifier == blockedBundle }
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
                if preview { previewImages.append(cgImage); continue }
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
        guard !filesOnly, ids != Set(availableDisplays.map(\.id)) else { return }
        captureEpoch = UUID()
        previewImages.removeAll()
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
                    self?.captureEpoch = UUID()
                    self?.pauseRecording(reason: L10n.text("Screen locked or asleep"))
                    self?.isScreenLockedOrAsleep = true
                    self?.lastMousePoint = nil
                }
            }
        )
        workspaceObservers.append(
            wsCenter.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.captureEpoch = UUID()
                    self?.pauseRecording(reason: L10n.text("Screen locked or asleep"))
                    self?.isScreenLockedOrAsleep = true
                    self?.lastMousePoint = nil
                }
            }
        )
        workspaceObservers.append(
            wsCenter.addObserver(forName: NSWorkspace.screensDidWakeNotification, object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.isScreenLockedOrAsleep = false
                    self?.checkWorkspaces = true
                    self?.lastMousePoint = NSEvent.mouseLocation
                }
            }
        )

        let distCenter = DistributedNotificationCenter.default()
        distributedObservers.append(
            distCenter.addObserver(forName: NSNotification.Name("com.apple.screenIsLocked"), object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.captureEpoch = UUID()
                    self?.pauseRecording(reason: L10n.text("Screen locked or asleep"))
                    self?.isScreenLockedOrAsleep = true
                    self?.lastMousePoint = nil
                }
            }
        )
        distributedObservers.append(
            distCenter.addObserver(forName: NSNotification.Name("com.apple.screenIsUnlocked"), object: nil, queue: .main) { [weak self] _ in
                Task { @MainActor [weak self] in
                    self?.isScreenLockedOrAsleep = false
                    self?.checkWorkspaces = true
                    self?.lastMousePoint = NSEvent.mouseLocation
                }
            }
        )

        let appCenter = NotificationCenter.default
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
                    let hadInput = self.hasInputPermission
                    self.refreshPermission()
                    if !hadInput && self.hasInputPermission && self.recordingState.isRecording {
                        self.startInputMonitoring()
                    }
                }
            }
        )
    }

    nonisolated static var isChinese: Bool { Bundle.main.preferredLocalizations.first?.hasPrefix("zh") == true }

}
#endif
