import Foundation

/// One scheduler drives both the launch check and the periodic Sparkle checks.
/// A foreground transition can bring the next check forward without creating
/// a request every time the writer switches apps.
struct UpdateSchedule {
    static let interval: TimeInterval = 300
    private(set) var lastRequest: Date?
    private(set) var failures = 0
    var delay: TimeInterval { Self.interval * Double(1 << min(failures, 4)) }

    mutating func begin(at now: Date, foreground: Bool = false, restored: Bool = false, force: Bool = false) -> Bool {
        if !force, let lastRequest {
            let minimum: TimeInterval = restored || (foreground && failures == 0) ? 60 : delay
            let elapsed = now.timeIntervalSince(lastRequest)
            if elapsed >= 0 && elapsed < minimum { return false }
        }
        lastRequest = now
        return true
    }

    mutating func complete(success: Bool) {
        failures = success ? 0 : min(4, failures + 1)
    }

    enum Action { case ignore, offer, download, ready }
    static func action(manual: Bool, checks: Bool, downloads: Bool, deferred: Bool,
                       prepared: Bool, major: Bool) -> Action {
        if !manual && (!checks || deferred) { return .ignore }
        if prepared { return .ready }
        return downloads && !major && checks ? .download : .offer
    }

    static func mayRestart(recording: Bool, busy: Bool, editing: Bool) -> Bool {
        !recording && !busy && !editing
    }
}
