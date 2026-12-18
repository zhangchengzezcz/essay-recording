import SwiftUI
import AppKit

@MainActor
final class Delegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
    func applicationWillTerminate(_ notification: Notification) {
        WritingProcessController.shared.stopRecording()
    }
}
@main
struct EssayRecording: App {
    @NSApplicationDelegateAdaptor(Delegate.self) var delegate
    var body: some Scene {
        Window("essay recording", id: "main") {
            MacWritingProcessView().frame(minWidth: 960, minHeight: 640)
        }.defaultSize(width: 1220, height: 800)
    }
}
