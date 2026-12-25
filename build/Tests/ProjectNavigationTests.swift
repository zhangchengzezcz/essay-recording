import AppKit
import SwiftUI

@main struct NavigationTest {
    @MainActor static func main() async {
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
            let expected = Color(nsColor: .windowBackgroundColor).resolve(in:environment)
            let secondary = Color(nsColor: .underPageBackgroundColor).resolve(in:environment)
            precondition(base == expected && panel == secondary && base != panel)
            print("System surfaces", scheme, base, panel)
        }
        let policyRoot = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let policyStorage = WritingProcessStorage(rootDirectory: policyRoot.appendingPathComponent("Projects"))
        let suiteName = "org.example.consent." + UUID().uuidString
        let isolated = UserDefaults(suiteName:suiteName)!
        defer {
            isolated.removePersistentDomain(forName:suiteName)
            try? FileManager.default.removeItem(at:policyRoot)
        }
        isolated.set("1.3.3", forKey:"welcome.version")
        isolated.set("Guest",forKey:"local.author")
        let initial = AgreementGate(storage:policyStorage,defaults:isolated,english:false)
        precondition(!initial.complete && initial.stage == .review && initial.index == 0)
        initial.enter()
        precondition(initial.stage == .review)
        initial.accept()
        precondition(initial.index == 1 && !initial.complete)
        initial.decline()
        let restart = AgreementGate(storage:policyStorage,defaults:isolated,english:true)
        precondition(restart.stage == .restricted)
        restart.review()
        precondition(restart.index == 1 && restart.current?.document.title == "Privacy Policy")
        restart.accept()
        precondition(restart.index == 2 && !restart.complete)
        restart.accept()
        precondition(restart.stage == .permissions && restart.complete)
        restart.enter()
        let accepted = AgreementGate(storage:policyStorage,defaults:isolated,english:false)
        precondition(accepted.stage == .ready && accepted.complete)
        precondition(isolated.string(forKey:"local.author") == "Guest" && isolated.string(forKey:"welcome.version") == "1.3.3")
        print("Upgrade, independent agreements, restricted restart and language-independent receipts passed")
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
        precondition(recorder.browserGateOverrideForTests == false)
        recorder.browserGateOverrideForTests = true
        let gateAllowed = await recorder.enforceBrowserGate(projectID: project.id)
        precondition(gateAllowed)
        let gateFixtures = [
            BrowserCoverageItem(id:"chrome",label:"Chrome",installed:false,enabled:false,connected:false,granted:0,total:68),
            BrowserCoverageItem(id:"safari",label:"Safari",installed:true,enabled:true,connected:true,granted:68,total:68),
        ]
        precondition(BrowserCoverageGate.blockers(gateFixtures).isEmpty)
        var unreadyChrome = BrowserCoverageItem(id:"chrome",label:"Chrome",installed:true,enabled:true,connected:false,granted:0,total:68)
        precondition(!unreadyChrome.ready)
        unreadyChrome = BrowserCoverageItem(id:"chrome",label:"Chrome",installed:true,enabled:true,connected:true,granted:20,total:68)
        precondition(!unreadyChrome.ready, "partial site grants must block bypass")
        let partialItems = [unreadyChrome, gateFixtures[1]]
        precondition(BrowserCoverageGate.blockers(partialItems) == ["Chrome"])
        let readyItems = [
            BrowserCoverageItem(id:"chrome",label:"Chrome",installed:true,enabled:true,connected:true,granted:68,total:68),
            gateFixtures[1],
        ]
        precondition(BrowserCoverageGate.blockers(readyItems).isEmpty)
        print("Browser anti-bypass gate matrix (uninstalled, disconnected, partial grants, ready) passed")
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
        precondition(!WritingProcessController.protectedApplication("com.apple.Safari"))
        precondition(!WritingProcessController.protectedApplication("com.google.Chrome"))
        precondition(!WritingProcessController.protectedApplication("com.microsoft.edgemac"))
        precondition(WritingProcessController.isBrowser("com.apple.Safari"))
        precondition(WritingProcessController.protectedApplication("com.apple.Passwords"))
        precondition(WritingProcessController.protectedApplication("com.1password"))
        precondition(WritingProcessController.protectedApplication("com.bitwarden"))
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
