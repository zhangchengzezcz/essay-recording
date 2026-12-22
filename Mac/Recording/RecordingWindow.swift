import AppKit
import SwiftUI

/// Preserve SwiftUI's scene, in-progress edits and file monitor on close.
/// Forward everything except a close during an explicitly started session.
@MainActor
final class RecordingWindow: NSObject, NSWindowDelegate {
    private weak var main: NSWindow?
    private weak var original: NSWindowDelegate?
    private weak var controller: WritingProcessController?

    func attach(_ window: NSWindow, to controller: WritingProcessController) {
        if main === window, window.delegate === self { return }
        if main?.delegate === self { main?.delegate = original }
        self.controller = controller
        main = window
        original = window.delegate
        window.delegate = self
    }
    func windowShouldClose(_ sender: NSWindow) -> Bool {
        if let controller, controller.recordingState.isActive, controller.isRecordingInMenu {
            sender.orderOut(nil)
            return false
        }
        return original?.windowShouldClose?(sender) ?? true
    }
    override func responds(to selector: Selector!) -> Bool {
        if super.responds(to: selector) { return true }
        return MainActor.assumeIsolated { original?.responds(to: selector) ?? false }
    }
    override func forwardingTarget(for selector: Selector!) -> Any? {
        MainActor.assumeIsolated { original }
    }
    func reveal() {
        NSApp.unhide(nil)
        NSApp.activate()
        if main?.isMiniaturized == true { main?.deminiaturize(nil) }
        main?.makeKeyAndOrderFront(nil)
    }
}

struct MainWindowAccess: NSViewRepresentable {
    let controller: WritingProcessController
    final class Host: NSView {
        weak var controller: WritingProcessController?
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            guard let window, let controller else { return }
            controller.windowAccess.attach(window, to: controller)
        }
    }
    func makeNSView(context: Context) -> Host {
        let host = Host()
        host.controller = controller
        return host
    }
    func updateNSView(_ view: Host, context: Context) {
        if let window = view.window, window.delegate !== controller.windowAccess {
            controller.windowAccess.attach(window, to: controller)
        }
    }
}
