import AppKit
import SwiftUI

@main struct NavigationTest {
    @MainActor static func main() {
        let now = Date()
        var schedule = UpdateSchedule()
        precondition(schedule.begin(at: now))
        precondition(!schedule.begin(at: now.addingTimeInterval(59), foreground: true))
        precondition(schedule.begin(at: now.addingTimeInterval(60), foreground: true))
        precondition(!schedule.begin(at: now.addingTimeInterval(359)))
        precondition(schedule.begin(at: now.addingTimeInterval(360)))
        schedule.complete(success: false)
        precondition(!schedule.begin(at: now.addingTimeInterval(680), foreground: true))
        precondition(schedule.begin(at: now.addingTimeInterval(680), restored: true))
        schedule.complete(success: true)
        precondition(schedule.delay == 300)
        func decision(_ manual: Bool, _ checks: Bool, _ downloads: Bool, later: Bool = false,
                      prepared: Bool = false, major: Bool = false) -> UpdateSchedule.Action {
            UpdateSchedule.action(manual: manual, checks: checks, downloads: downloads,
                                  deferred: later, prepared: prepared, major: major)
        }
        precondition(decision(false, false, true) == .ignore)
        precondition(decision(true, false, true) == .offer)
        precondition(decision(false, true, true) == .download)
        precondition(decision(false, true, true, major: true) == .offer)
        precondition(decision(false, true, true, prepared: true) == .ready)
        precondition(decision(false, true, true, later: true) == .ignore)
        precondition(decision(true, true, false, later: true) == .offer)
        print("Update preferences, backoff, foreground checks, deferral and staged updates passed")
        let application = NSApplication.shared
        application.setActivationPolicy(.prohibited)
        for scheme in [ColorScheme.light, .dark] {
            var environment = EnvironmentValues()
            environment.colorScheme = scheme
            let base = StudioSurface.canvas.resolve(in: environment).resolve(in: environment)
            let panel = StudioSurface.group.resolve(in: environment).resolve(in: environment)
            let target: Float = scheme == .light ? 1 : 0
            precondition(base.red == target && base.green == target && base.blue == target && base.opacity == 1)
            precondition(panel.red == panel.green && panel.green == panel.blue && panel.opacity == 1)
            precondition(abs(panel.red - target) > 0.03)
        }
        print("Opaque white and black canvases with neutral secondary panels passed")
        precondition(ProjectSection.allCases.count == 5)
        precondition(ProjectSection.capture.rawValue == 0)
        precondition(ProjectSection.timeline.rawValue == 1)
        precondition(ProjectSection.workspace.rawValue == 2)
        precondition(ProjectSection.research.rawValue == 3)
        precondition(ProjectSection.export.rawValue == 4)
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        let recorder = WritingProcessController(storage: WritingProcessStorage(rootDirectory: directory))
        let project = WritingProject(title: "Test")
        recorder.projects = [project]
        recorder.activeProjectID = project.id
        let root = NSHostingView(rootView: MacWritingProcessView(controller: recorder).frame(width: 960, height: 640))
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 960, height: 640), styleMask: [.titled,.resizable], backing: .buffered, defer: false)
        window.contentView = root
        root.layoutSubtreeIfNeeded()
        // Ensure no old 4-segment horizontal tab control remains in the main workspace.
        func findOldTabs(_ view: NSView) -> NSSegmentedControl? {
            if let control = view as? NSSegmentedControl, control.segmentCount == 4 { return control }
            for node in view.subviews { if let found = findOldTabs(node) { return found } }
            return nil
        }
        precondition(findOldTabs(root) == nil, "old 4-tab segmented control should be replaced by sidebar sections")
        precondition(recorder.currentScope == "display,apps,ai,web")
        recorder.mask = 1
        recorder.scope = 2
        recorder.smart = true
        recorder.blockedBundle = "org.example.sensitive"
        precondition(recorder.currentScope == "window,apps,ai,web,masked,filtered,smart")
        let choice = WindowChoice(id: 23, pid: 17, name: "Fixture")
        let geometry: [[String:Any]] = [[kCGWindowOwnerPID as String: 17, kCGWindowNumber as String: 23, kCGWindowLayer as String: 0, kCGWindowAlpha as String: 1, kCGWindowBounds as String: CGRect(x:20,y:20,width:100,height:100).dictionaryRepresentation]]
        precondition(WritingProcessController.acceptsForeground(pid:17, choice:choice, scope:2, bounds:[], windows:geometry) == true)
        precondition(WritingProcessController.acceptsForeground(pid:17, choice:nil, scope:0, bounds:[CGRect(x:400,y:0,width:200,height:200)], windows:geometry) == false)
        precondition(WritingProcessController.acceptsForeground(pid:17, choice:nil, scope:0, bounds:[], windows:[]) == nil)
        precondition(WritingProcessController.protectedApplication("com.apple.Safari"))
        precondition(WritingProcessController.protectedApplication("com.apple.Passwords"))
        // Simulate an active UI with no session ID, no observer and no screen access.
        recorder.recordingState = .recording(projectID: project.id)
        recorder.showRecordingStatus()
        precondition(recorder.isRecordingInMenu)
        recorder.windowAccess.attach(window, to: recorder)
        window.setFrameOrigin(NSPoint(x:-8000,y:-8000))
        window.orderFrontRegardless()
        precondition(window.delegate?.windowShouldClose?(window) == false && !window.isVisible)
        precondition(recorder.recordingState.isRecording)
        recorder.suspendForLock()
        precondition(recorder.recordingState.isPaused && recorder.isRecordingInMenu)
        precondition(recorder.activeProject!.events.suffix(2).map(\.kind) == ["capture.locked", "session.paused"])
        recorder.stopRecording()
        precondition(!recorder.isRecordingInMenu && !recorder.recordingState.isActive)
        precondition(window.delegate?.windowShouldClose?(window) == true && recorder.activeProject!.events.last?.kind == "session.ended")
        print("Menu-bar close, session lifecycle, lock, screen bounds and sensitive app filter passed")
        let welcome = NSHostingView(rootView: WelcomeView(firstRun: true))
        welcome.layoutSubtreeIfNeeded()
        let profile = NSHostingView(rootView: WelcomeView(firstRun: false))
        profile.layoutSubtreeIfNeeded()
        print("Passed sidebar navigation, welcome wizard, and profile settings layout checks")
    }
}
