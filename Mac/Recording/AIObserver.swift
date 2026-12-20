import AppKit
import IOKit
import Security

/// Device-only preferences. Restored archives receive a new project UUID
/// and therefore never inherit an authorization from the original project.
nonisolated struct AIConsent: Codable, Equatable, Sendable {
    var apps = false
    var web = false
    var excluded = Set<String>()
    var enabled: Bool { apps || web }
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
    var error = "", tool = "", web = ""
    var elapsed = 0
}

@MainActor
final class AIObserver {
    private var handle: UnsafeMutableRawPointer?
    private var lastPID: pid_t?
    private var team = ""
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
        let idle: UInt64
        let excluded: Set<String>
    }
    private static func idleTime() -> UInt64 {
        // System aggregate time only. No keyboard event taps or keystrokes.
        let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("IOHIDSystem"))
        guard service != 0 else { return 0 }
        defer { IOObjectRelease(service) }
        guard let idle = IORegistryEntryCreateCFProperty(service, "HIDIdleTime" as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue() as? NSNumber else { return 0 }
        return idle.uint64Value / 1_000_000
    }
    static func signingTeam(_ pid: pid_t) -> String {
        var code: SecCode?
        let attr = [kSecGuestAttributePid as String: pid] as CFDictionary
        guard SecCodeCopyGuestWithAttributes(nil, attr, [], &code) == errSecSuccess, let code else { return "" }
        var info: CFDictionary?
        var signing: SecStaticCode?
        guard SecCodeCopyStaticCode(code, [], &signing) == errSecSuccess, let signing,
              SecCodeCopySigningInformation(signing, SecCSFlags(rawValue: kSecCSSigningInformation), &info) == errSecSuccess,
              let dict = info as? [String: Any] else { return "" }
        return dict[kSecCodeInfoTeamIdentifier as String] as? String ?? ""
    }
    private func result(_ bytes: UnsafeMutablePointer<CChar>?) -> AIFeedback {
        guard let bytes else { return AIFeedback() }
        defer { essay_history_free(bytes) }
        var feedback = (try? JSONDecoder().decode(AIFeedback.self, from: Data(String(cString: bytes).utf8))) ?? AIFeedback()
        feedback.web = L10n.history(feedback.web)
        feedback.error = L10n.history(feedback.error)
        return feedback
    }
    func sample(folder: URL, session: UUID, consent: AIConsent, blockedBundle: String) -> AIFeedback {
        guard consent.enabled else { return stop() }
        if handle == nil { handle = essay_activity_start(folder.path, session.uuidString) }
        guard let handle else { return AIFeedback(error: L10n.text("Tool detection couldn’t start.")) }
        let app = NSWorkspace.shared.frontmostApplication
        let bundle = app?.bundleIdentifier ?? ""
        let excluded = bundle.isEmpty || (!blockedBundle.isEmpty && bundle == blockedBundle)
        if consent.web, !excluded, bundle == "com.apple.Safari", let directory = Self.safariGroup {
            essay_safari_group(directory.path)
        }
        let name = consent.apps && !excluded ? app?.executableURL?.lastPathComponent ?? "" : ""
        if app?.processIdentifier != lastPID || identity != bundle + name {
            identity = bundle + name
            lastPID = app?.processIdentifier
            team = ""
            if !name.isEmpty, let pid = lastPID, AIToolCatalog.shared.tools.contains(where: { tool in
                tool.mac?.contains { $0.first?.caseInsensitiveCompare(bundle) == .orderedSame } == true
            }) {
                team = Self.signingTeam(pid)
            }
        }
        let sample = Sample(apps: consent.apps, web: consent.web, blocked: excluded,
                            bundle: bundle, executable: name, team: team, idle: Self.idleTime(), excluded: consent.excluded)
        guard let data = try? JSONEncoder().encode(sample) else { return stop() }
        return result(essay_activity_tick(handle, String(decoding: data, as: UTF8.self)))
    }
    func stop() -> AIFeedback {
        guard let handle else { return AIFeedback() }
        self.handle = nil
        lastPID = nil
        team = ""; identity = ""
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
        if recordingState.isRecording { sampleAI() }
    }

    func sampleAI() {
        guard aiMode, case .recording(let id) = recordingState, let sessionID, !isScreenLockedOrAsleep else { return }
        let result = observerAI.sample(folder: storage.projectDirectory(for: id), session: sessionID, consent: aiConsent, blockedBundle: blockedBundle)
        aiFeedback = result
        if result.changed { aiRevision &+= 1 }
        if !result.error.isEmpty {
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
