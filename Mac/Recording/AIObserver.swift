import AppKit
import IOKit
import SafariServices
import Security

/// Device-only preferences. Restored archives receive a new project UUID
/// and therefore never inherit an authorization from the original project.
nonisolated struct AIConsent: Codable, Equatable, Sendable {
    var excluded = Set<String>()
    static func load(_ id: UUID) -> Self {
        guard let data = UserDefaults.standard.data(forKey: "activity." + id.uuidString) else { return Self() }
        return (try? JSONDecoder().decode(Self.self, from: data)) ?? Self()
    }
    func save(_ id: UUID) {
        UserDefaults.standard.set(try? JSONEncoder().encode(self), forKey: "activity." + id.uuidString)
    }
}

nonisolated struct AIToolCatalog: Decodable, Sendable {
    struct Tool: Decodable, Identifiable, Sendable {
        let name: String
        let category: String?
        let web: [String]?
        let mac: [[String]]?
        var id: String { name }
    }
    let revision: String
    let tools: [Tool]
    static let shared: Self = {
        let empty = Self(revision: "", tools: [])
        guard let bytes = essay_activity_tools() else { return empty }
        defer { essay_history_free(bytes) }
        return (try? JSONDecoder().decode(Self.self, from: Data(String(cString: bytes).utf8))) ?? empty
    }()
}

nonisolated struct AIFeedback: Decodable, Sendable {
    var changed = false
    var gap: Bool?
    var issue: String?
    var error = "", tool = "", web = ""
    var elapsed = 0
}

@MainActor
final class AIObserver {
    private var handle: UnsafeMutableRawPointer?
    private var lastPID: pid_t?
    private var team = ""
    private var signatureValid = false
    private var identity = ""
    private static let safariGroup: URL? = {
        guard Bundle.main.builtInPlugInsURL.map({
                FileManager.default.fileExists(atPath: $0.appendingPathComponent("EssayWeb.appex").path)
            }) == true else { return nil }
        return FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: "T75ZC285FP.com.zhangchengze.essayrecording.activity")?
            .appendingPathComponent("Browser", isDirectory: true)
    }()
    private nonisolated struct Sample: Encodable {
        let apps, web, blocked: Bool
        let bundle, executable, team: String
        let sig_valid: Bool
        let idle: UInt64
        let excluded: Set<String>
    }
    static func idleTime() -> UInt64 {
        // System aggregate time only. No keyboard event taps or keystrokes.
        let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOHIDSystem"))
        guard service != 0 else { return 300_000 }
        defer { IOObjectRelease(service) }
        guard let idle = IORegistryEntryCreateCFProperty(service, "HIDIdleTime" as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue() as? NSNumber else { return 300_000 }
        return idle.uint64Value / 1_000_000
    }
    static func signingInfo(_ pid: pid_t) -> (team: String, valid: Bool) {
        var code: SecCode?
        let attr = [kSecGuestAttributePid as String: pid] as CFDictionary
        guard SecCodeCopyGuestWithAttributes(nil, attr, [], &code) == errSecSuccess, let code else { return ("", false) }
        var info: CFDictionary?
        var signing: SecStaticCode?
        guard SecCodeCopyStaticCode(code, [], &signing) == errSecSuccess, let signing,
              SecCodeCopySigningInformation(signing, SecCSFlags(rawValue: kSecCSSigningInformation), &info) == errSecSuccess,
              let dict = info as? [String: Any] else { return ("", false) }
        let valid = SecStaticCodeCheckValidity(signing, [], nil) == errSecSuccess
        let team = (dict[kSecCodeInfoTeamIdentifier as String] as? String) ?? ""
        return (team, valid && !team.isEmpty)
    }
    private func result(_ bytes: UnsafeMutablePointer<CChar>?) -> AIFeedback {
        guard let bytes else { return AIFeedback() }
        defer { essay_history_free(bytes) }
        var feedback = (try? JSONDecoder().decode(AIFeedback.self, from: Data(String(cString: bytes).utf8))) ?? AIFeedback()
        feedback.web = L10n.history(feedback.web)
        feedback.error = L10n.history(feedback.error)
        return feedback
    }
    func sample(folder: URL, session: UUID, consent: AIConsent, foreground app: NSRunningApplication?) -> AIFeedback {
        if handle == nil { handle = essay_activity_start(folder.path, session.uuidString) }
        guard let handle else { return AIFeedback(error: L10n.text("Tool detection couldn’t start.")) }
        let bundle = app?.bundleIdentifier ?? ""
        let excluded = bundle.isEmpty
        if !excluded, bundle == "com.apple.Safari", let directory = Self.safariGroup {
            essay_safari_group(directory.path)
        }
        let name = !excluded ? app?.executableURL?.lastPathComponent ?? "" : ""
        if app?.processIdentifier != lastPID || identity != bundle + name {
            identity = bundle + name
            lastPID = app?.processIdentifier
            team = ""
            signatureValid = false
            if !name.isEmpty, let pid = lastPID, AIToolCatalog.shared.tools.contains(where: { tool in
                tool.mac?.contains { ($0.count >= 2 && $0[0].caseInsensitiveCompare(bundle) == .orderedSame && $0[1].caseInsensitiveCompare(name) == .orderedSame) } == true
            }) {
                let info = Self.signingInfo(pid)
                team = info.team
                signatureValid = info.valid
            }
        }
        if team.isEmpty { signatureValid = false }
        let sample = Sample(apps: true, web: true, blocked: excluded,
                            bundle: bundle, executable: name, team: team, sig_valid: signatureValid, idle: Self.idleTime(), excluded: consent.excluded)
        guard let data = try? JSONEncoder().encode(sample) else { return stop() }
        return result(essay_activity_tick(handle, String(decoding: data, as: UTF8.self)))
    }
    func stop() -> AIFeedback {
        guard let handle else { return AIFeedback() }
        self.handle = nil
        lastPID = nil
        team = ""; identity = ""; signatureValid = false
        return result(essay_activity_stop(handle))
    }
    deinit {
        if let handle { essay_history_free(essay_activity_stop(handle)) }
    }
}

extension WritingProcessController {
    func configureAI(_ consent: AIConsent, for id: UUID) {
        consent.save(id)
        aiRevision &+= 1
        guard recordingState.projectID == id else { return }
        aiConsent = consent
        if recordingState.isRecording { recordScope(); sampleAI() }
    }

    func sampleAI() {
        guard case .recording(let id) = recordingState, let sessionID, !isScreenLockedOrAsleep else { return }
        guard CGPreflightScreenCaptureAccess() else {
            recordEvent(id, "capture.permission")
            pauseRecording(reason: L10n.text("Check your display and permission."))
            return
        }
        let previous = liveWarning
        let app = permittedForeground(for: id, appTime: true)
        let result = observerAI.sample(folder: storage.projectDirectory(for: id), session: sessionID, consent: aiConsent, foreground: app)
        aiFeedback = result
        updateMenuIfNeeded(previousWarning: previous)
        if result.changed { aiRevision &+= 1 }
        if !result.error.isEmpty {
            recordEvent(id, "ai.failed")
            lastError = result.error
            pauseRecording(reason: L10n.text("AI activity recording was interrupted"))
        }
    }
    func endAI() {
        let reply = observerAI.stop()
        if reply.changed { aiRevision &+= 1 }
        if !reply.error.isEmpty { lastError = reply.error }
        aiFeedback = AIFeedback()
    }
}


/// Browser anti-bypass readiness. Before entering from permission onboarding or
/// starting/resuming capture, every supported browser installed on this Mac
/// must have its extension enabled, freshly connected and all catalogued AI
/// site permissions granted so AI in an unmonitored browser cannot be missed.
nonisolated struct BrowserCoverageItem: Equatable, Sendable {
    let id: String
    let label: String
    let installed: Bool
    let enabled: Bool
    let connected: Bool
    let granted: Int
    let total: Int
    var ready: Bool {
        guard installed else { return true }
        return enabled && connected && total > 0 && granted >= total
    }
    var statusText: String {
        if !installed { return L10n.text("%@: not installed", label) }
        if !enabled { return L10n.text("%@: extension disabled", label) }
        if !connected { return L10n.text("%@: extension not connected", label) }
        if !(total > 0 && granted >= total) {
            return L10n.text("%@: site permissions %@/%@ (grant all in extension)", label, granted, total)
        }
        return L10n.text("%@: connected · %@/%@ allowed", label, granted, total)
    }
}

nonisolated enum BrowserCoverageGate {
    static let chromiumBrowsers: [(id: String, label: String, bundle: String)] = [
        ("chrome", "Chrome", "com.google.Chrome"),
        ("edge", "Edge", "com.microsoft.edgemac"),
        ("firefox", "Firefox", "org.mozilla.firefox"),
    ]
    static let safariBundle = "com.apple.Safari"

    static func blockers(_ items: [BrowserCoverageItem]) -> [String] {
        items.filter { !$0.ready }.map(\.label)
    }

    @MainActor static func isInstalled(_ bundleID: String) -> Bool {
        if bundleID == safariBundle { return true }
        return NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID) != nil
    }

    private static func mailbox(_ dir: URL?, browser: String) -> (connected: Bool, granted: Int, total: Int) {
        guard let dir else { return (false, 0, 0) }
        struct Presence: Decodable { let browser: String; let granted: Int; let total: Int }
        guard let ptr = essay_browser_presence_for(dir.path, browser) else { return (false, 0, 0) }
        defer { essay_history_free(ptr) }
        guard let value = try? JSONDecoder().decode(Presence.self, from: Data(String(cString: ptr).utf8)),
              value.browser == browser else { return (false, 0, 0) }
        return (true, value.granted, value.total)
    }

    @MainActor static func probe() async -> [BrowserCoverageItem] {
        let chromiumDir = URL(fileURLWithPath: NSHomeDirectory())
            .appendingPathComponent("Library/Application Support/essay recording/Browser", isDirectory: true)
        var out = [BrowserCoverageItem]()
        for b in chromiumBrowsers {
            let installed = isInstalled(b.bundle)
            let mb: (connected: Bool, granted: Int, total: Int) = installed ? mailbox(chromiumDir, browser: b.id) : (false, 0, 0)
            out.append(BrowserCoverageItem(id: b.id, label: b.label, installed: installed,
                                           enabled: true, connected: mb.connected, granted: mb.granted, total: mb.total))
        }
        let safariID = "com.zhangchengze.essayrecording.activity"
        let safariEnabled: Bool = await withCheckedContinuation { continuation in
            SFSafariExtensionManager.getStateOfSafariExtension(withIdentifier: safariID) { state, _ in
                continuation.resume(returning: state?.isEnabled ?? false)
            }
        }
        let safariGroup = FileManager.default.containerURL(
            forSecurityApplicationGroupIdentifier: "T75ZC285FP.com.zhangchengze.essayrecording.activity"
        )?.appendingPathComponent("Browser", isDirectory: true)
        let smb: (connected: Bool, granted: Int, total: Int) = safariEnabled ? mailbox(safariGroup, browser: "safari") : (false, 0, 0)
        out.append(BrowserCoverageItem(id: "safari", label: "Safari", installed: isInstalled(safariBundle),
                                       enabled: safariEnabled, connected: smb.connected, granted: smb.granted, total: smb.total))
        return out
    }
}
