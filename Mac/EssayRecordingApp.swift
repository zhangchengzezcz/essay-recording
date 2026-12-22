import SwiftUI
import AppKit

@MainActor
final class Delegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        SoftwareUpdate.shared.start()
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { !WritingProcessController.shared.recordingState.isActive }
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag, WritingProcessController.shared.recordingState.isActive {
            WritingProcessController.shared.windowAccess.reveal()
            return false
        }
        return true
    }
    func applicationWillTerminate(_ notification: Notification) {
        WritingProcessController.shared.stopRecording()
    }
}
@main
struct EssayRecording: App {
    @NSApplicationDelegateAdaptor(Delegate.self) var delegate
    @AppStorage("welcome.version") private var seenVersion = ""
    @State private var showWelcome = false
    var body: some Scene {
        Window("essay recording", id: "main") {
            MacWritingProcessView(controller: .shared).frame(minWidth: 960, minHeight: 640)
                .onAppear { showWelcome = seenVersion.isEmpty }
                .sheet(isPresented: $showWelcome, onDismiss: { seenVersion = Product.version }) {
                    WelcomeView(firstRun: true) { seenVersion = Product.version }
                }
        }.windowStyle(.hiddenTitleBar).defaultSize(width: 1220, height: 800)
        .commands {
            CommandGroup(after: .appInfo) {
                Button(L10n.text("Check for Updates…")) { SoftwareUpdate.shared.checkNow() }
            }
        }
    }
}
