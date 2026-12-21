import AppKit
import Network
import Sparkle
import SwiftUI

/// Sparkle validates the feed, verifies and stages the update and relaunches
/// the app. We own the reminder timing, so background checks can present the
/// result without waiting for Sparkle's idle-time scheduling.
@MainActor
final class SoftwareUpdate: NSObject, ObservableObject {
    static let shared = SoftwareUpdate()
    enum Phase: Equatable {
        case idle, checking, current, available, downloading, preparing, ready, installing, failed
    }

    @Published private(set) var phase: Phase = .idle {
        didSet { if oldValue != phase { resizePanel() } }
    }
    @Published private(set) var version = ""
    @Published private(set) var notes = ""
    @Published private(set) var progress: Double?
    @Published private(set) var problem = ""
    @Published private(set) var lastChecked: Date?
    @Published private(set) var waitingForWork = false
    @Published var automatic: Bool {
        didSet {
            defaults.set(automatic, forKey: "updates.check")
            guard started else { return }
            if automatic { check(force: true) }
            else if !manual && phase == .available { deferUpdate(remind: false) }
            else if !manual && phase == .downloading { cancel() }
        }
    }
    @Published var downloads: Bool {
        didSet {
            defaults.set(downloads, forKey: "updates.download")
            if downloads && automatic && phase == .available && !major { download() }
            else if !downloads && automaticDownload && phase == .downloading { cancel() }
        }
    }

    private let defaults: UserDefaults
    private lazy var updater = SPUUpdater(hostBundle: .main, applicationBundle: .main, userDriver: self, delegate: self)
    private var schedule = UpdateSchedule()
    private var timer: Timer?
    private var monitor: NWPathMonitor?
    private var wasOffline = false
    private var started = false
    private var manual = false
    private var automaticDownload = false
    private var major = false
    private var build = ""
    private var expected: UInt64 = 0
    private var received: UInt64 = 0
    private var choose: ((SPUUserUpdateChoice) -> Void)?
    private var cancellation: (() -> Void)?
    private var retry: (() -> Void)?
    private var panel: NSPanel?
    weak var history: HistoryStore?
    weak var controller: WritingProcessController?

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        automatic = defaults.object(forKey: "updates.check") as? Bool ?? true
        downloads = defaults.bool(forKey: "updates.download")
        lastChecked = defaults.object(forKey: "updates.checked") as? Date
        super.init()
    }

    func start() {
        guard !started else { return }
        do {
            // Do not inherit an old debug feed or run a second scheduler.
            _ = updater.clearFeedURLFromUserDefaults()
            try updater.start()
            if updater.automaticallyChecksForUpdates { updater.automaticallyChecksForUpdates = false }
            started = true
        } catch {
            failed(error, visible: false)
            return
        }
        NotificationCenter.default.addObserver(self, selector: #selector(foreground),
            name: NSApplication.didBecomeActiveNotification, object: nil)
        NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(wake),
            name: NSWorkspace.didWakeNotification, object: nil)
        let observer = NWPathMonitor()
        observer.pathUpdateHandler = { [weak self] path in
            let available = path.status == .satisfied
            Task { @MainActor in
                guard let self else { return }
                if self.wasOffline && available { self.check(restored: true) }
                self.wasOffline = !available
            }
        }
        observer.start(queue: DispatchQueue(label: "essay.updates.network"))
        monitor = observer
        let timer = Timer.scheduledTimer(withTimeInterval: 30, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.check() }
        }
        timer.tolerance = 2
        self.timer = timer
        check()
    }

    @objc private func wake() { check(restored: true) }
    @objc private func foreground() {
        if let panel, panel.isVisible { panel.orderFront(nil) }
        check(foreground: true)
    }

    private func check(foreground: Bool = false, restored: Bool = false, force: Bool = false) {
        guard started, automatic, !updater.sessionInProgress,
              schedule.begin(at: Date(), foreground: foreground, restored: restored, force: force) else { return }
        manual = false
        updater.checkForUpdatesInBackground()
    }

    func checkNow() {
        if !started { start() }
        guard started else { present(); return }
        manual = true
        if updater.sessionInProgress {
            if !hasUpdate && phase != .installing { phase = .checking }
            present()
            return
        }
        _ = schedule.begin(at: Date(), force: true)
        phase = .checking
        version = ""
        notes = ""
        present()
        updater.checkForUpdates()
    }

    var hasUpdate: Bool {
        [.available, .downloading, .preparing, .ready].contains(phase)
    }
    var canCancel: Bool { cancellation != nil }
    var canRetry: Bool { retry != nil }
    var canRestart: Bool {
        guard let controller else { return false }
        return UpdateSchedule.mayRestart(
            recording: controller.recordingState.isActive || controller.isCapturingFrame,
            busy: history?.busy == true || history?.archiving == true,
            editing: NSApp.modalWindow != nil || NSApp.windows.contains { $0.attachedSheet != nil }
        )
    }

    private func resizePanel() {
        guard let panel else { return }
        let top = panel.frame.maxY
        panel.setContentSize(NSSize(width: 504, height: hasUpdate ? 284 : (phase == .failed ? 250 : 192)))
        panel.setFrameTopLeftPoint(NSPoint(x: panel.frame.minX, y: top))
    }

    private func present(attention: Bool = false) {
        if panel == nil {
            let window = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 454, height: 256),
                                 styleMask: [.titled, .closable], backing: .buffered, defer: false)
            window.title = L10n.text("Software Update")
            window.isReleasedWhenClosed = false
            window.isFloatingPanel = true
            window.hidesOnDeactivate = false
            window.level = .normal
            window.delegate = self
            let host = NSHostingController(rootView: UpdateStatusView(updates: self))
            host.sizingOptions = []
            window.contentViewController = host
            panel = window
            resizePanel()
            window.center()
        }
        if hasUpdate { NSApp.dockTile.badgeLabel = "1" }
        if manual && NSApp.isActive { panel?.makeKeyAndOrderFront(nil) }
        else { panel?.orderFront(nil) }
        if attention && !NSApp.isActive { NSApp.requestUserAttention(.informationalRequest) }
    }

    func hide() { panel?.orderOut(nil) }

    private func respond(_ choice: SPUUserUpdateChoice) {
        let reply = choose
        choose = nil
        reply?(choice)
    }

    private func snooze() {
        defaults.set(build, forKey: "updates.later.build")
        defaults.set(Date().addingTimeInterval(86400), forKey: "updates.later.until")
    }

    func deferUpdate(remind: Bool = true) {
        guard phase == .available else { return }
        if remind { snooze() }
        phase = .idle
        NSApp.dockTile.badgeLabel = nil
        hide()
        respond(.dismiss)
    }

    func download() {
        guard phase == .available, choose != nil else { return }
        received = 0
        progress = nil
        phase = .downloading
        respond(.install)
    }

    func cancel() {
        if phase == .ready {
            snooze()
            respond(.skip) // Abort the staged install, including installation on quit.
        } else {
            guard let cancel = cancellation else { return }
            if phase == .downloading { snooze() }
            cancellation = nil
            cancel()
        }
        phase = .idle
        NSApp.dockTile.badgeLabel = nil
        hide()
    }

    func install() {
        guard phase == .ready || retry != nil else { return }
        guard canRestart else { waitingForWork = true; return }
        waitingForWork = false
        phase = .installing
        if let action = retry { retry = nil; action() }
        else { respond(.install) }
    }

    private func checked() {
        let now = Date()
        lastChecked = now
        defaults.set(now, forKey: "updates.checked")
        schedule.complete(success: true)
    }

    private func failed(_ error: Error, visible: Bool) {
        phase = .failed
        NSApp.dockTile.badgeLabel = nil
        let issue = error as NSError
        if issue.domain == SUSparkleErrorDomain && [SUError.appcastParseError, .signatureError, .validationError].contains(where: { $0.rawValue == issue.code }) {
            problem = L10n.text("The update couldn’t be verified. Nothing was installed.")
        } else {
            problem = issue.localizedDescription
        }
        if visible { present() }
    }
}

extension SoftwareUpdate: NSWindowDelegate {
    func windowShouldClose(_ sender: NSWindow) -> Bool {
        if phase == .available { deferUpdate() }
        else { hide() }
        return false
    }
}

extension SoftwareUpdate: SPUUpdaterDelegate {
    func updater(_ updater: SPUUpdater, shouldDownloadReleaseNotesForUpdate updateItem: SUAppcastItem) -> Bool { false }

    func updaterShouldRelaunchApplication(_ updater: SPUUpdater) -> Bool {
        phase == .installing && canRestart
    }

    func updater(_ updater: SPUUpdater, didFinishUpdateCycleFor updateCheck: SPUUpdateCheck, error: Error?) {
        let issue = error as NSError?
        if issue?.domain == SUSparkleErrorDomain, issue?.code == Int(SUError.noUpdateError.rawValue) {
            checked()
            if manual { phase = .current }
            else if phase == .failed { phase = .idle }
        } else if let error {
            schedule.complete(success: false)
            if phase != .failed { failed(error, visible: manual) }
        }
        choose = nil
        cancellation = nil
        retry = nil
        automaticDownload = false
        manual = false
    }
}

extension SoftwareUpdate: SPUUserDriver {
    func show(_ request: SPUUpdatePermissionRequest, reply: @escaping (SUUpdatePermissionResponse) -> Void) {
        reply(SUUpdatePermissionResponse(automaticUpdateChecks: false, sendSystemProfile: false))
    }
    func showUserInitiatedUpdateCheck(cancellation: @escaping () -> Void) {
        self.cancellation = cancellation
        phase = .checking
        present()
    }
    func showUpdateFound(with item: SUAppcastItem, state: SPUUserUpdateState,
                         reply: @escaping (SPUUserUpdateChoice) -> Void) {
        cancellation = nil
        guard item.signingValidationStatus == .succeeded, !item.isInformationOnlyUpdate,
              item.fileURL?.pathExtension == "dmg" else {
            failed(NSError(domain: SUSparkleErrorDomain, code: Int(SUError.validationError.rawValue)), visible: manual)
            reply(.dismiss)
            return
        }
        checked()
        build = item.versionString
        let deferred = defaults.string(forKey: "updates.later.build") == build &&
            (defaults.object(forKey: "updates.later.until") as? Date ?? .distantPast) > Date()
        major = item.isMajorUpgrade
        let action = UpdateSchedule.action(manual: manual || state.userInitiated, checks: automatic,
                                           downloads: downloads, deferred: deferred,
                                           prepared: state.stage == .installing, major: major)
        guard action != .ignore else { reply(.dismiss); return }
        version = item.displayVersionString
        notes = item.itemDescription?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        expected = item.contentLength
        waitingForWork = false
        choose = reply
        phase = action == .ready ? .ready : .available
        present(attention: true)
        if action == .download {
            automaticDownload = true
            download()
        }
    }
    func showUpdateReleaseNotes(with downloadData: SPUDownloadData) {}
    func showUpdateReleaseNotesFailedToDownloadWithError(_ error: Error) {}
    func showUpdateNotFoundWithError(_ error: Error, acknowledgement: @escaping () -> Void) {
        phase = .current
        checked()
        acknowledgement()
    }
    func showUpdaterError(_ error: Error, acknowledgement: @escaping () -> Void) {
        failed(error, visible: true)
        acknowledgement()
    }
    func showDownloadInitiated(cancellation: @escaping () -> Void) {
        self.cancellation = cancellation
        phase = .downloading
    }
    func showDownloadDidReceiveExpectedContentLength(_ length: UInt64) { expected = length }
    func showDownloadDidReceiveData(ofLength length: UInt64) {
        received &+= length
        if expected > 0 { progress = min(1, Double(received) / Double(expected)) }
    }
    func showDownloadDidStartExtractingUpdate() {
        cancellation = nil
        progress = nil
        phase = .preparing
    }
    func showExtractionReceivedProgress(_ value: Double) { progress = value }
    func showReady(toInstallAndRelaunch reply: @escaping (SPUUserUpdateChoice) -> Void) {
        choose = reply
        phase = .ready
        present(attention: true)
    }
    func showInstallingUpdate(withApplicationTerminated terminated: Bool, retryTerminatingApplication: @escaping () -> Void) {
        retry = terminated ? nil : retryTerminatingApplication
        phase = .installing
    }
    func showUpdateInstalledAndRelaunched(_ relaunched: Bool, acknowledgement: @escaping () -> Void) {
        phase = .current
        acknowledgement()
    }
    func dismissUpdateInstallation() {
        if phase != .current && phase != .failed {
            phase = .idle
            hide()
        }
        NSApp.dockTile.badgeLabel = nil
    }
    func showUpdateInFocus() { present() }
}
