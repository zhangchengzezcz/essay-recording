import AppKit
import SwiftUI

@main struct NavigationTest {
    @MainActor static func main() {
        let application = NSApplication.shared
        application.setActivationPolicy(.prohibited)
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
        func find(_ view: NSView) -> NSSegmentedControl? {
            if let control = view as? NSSegmentedControl, control.segmentCount == 4 { return control }
            for node in view.subviews { if let found = find(node) { return found } }
            return nil
        }
        guard #available(macOS 27, *) else { return }
        guard let control = find(root) else { fatalError("missing native tabs") }
        precondition(control.role == .tabs && control.borderShape == .capsule)
        print("Native tabs",control.frame,control.controlSize.rawValue,control.intrinsicContentSize)
        for index in [1,2,3,0] {
            control.selectedSegment = index
            _ = control.sendAction(control.action, to: control.target)
            recorder.sessionElapsedSeconds += 1
            root.layoutSubtreeIfNeeded()
            precondition(find(root) === control && control.selectedSegment == index)
        }
        let wheel = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: 0, wheel2: -48, wheel3: 0)!
        let scroll = NSEvent(cgEvent: wheel)!
        control.scrollWheel(with: scroll)
        root.layoutSubtreeIfNeeded()
        precondition(control.selectedSegment == 1 && find(root) === control)
        control.scrollWheel(with: scroll)
        precondition(control.selectedSegment == 1)
        print("Passed tab selection, horizontal scrolling and control identity")
    }
}
