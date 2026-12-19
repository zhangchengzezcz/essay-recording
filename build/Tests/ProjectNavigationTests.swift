import AppKit
import SwiftUI

@main struct NavigationTest {
    @MainActor static func main() {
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
        let welcome = NSHostingView(rootView: WelcomeView(firstRun: true))
        welcome.layoutSubtreeIfNeeded()
        let profile = NSHostingView(rootView: WelcomeView(firstRun: false))
        profile.layoutSubtreeIfNeeded()
        print("Passed sidebar navigation, welcome wizard, and profile settings layout checks")
    }
}
