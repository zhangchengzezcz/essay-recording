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
    @AppStorage("welcome.version") private var seenVersion = ""
    @State private var showWelcome = false
    var body: some Scene {
        Window("essay recording", id: "main") {
            MacWritingProcessView(controller: .shared).frame(minWidth: 960, minHeight: 640)
                .onAppear { showWelcome = seenVersion != Product.version }
                .sheet(isPresented: $showWelcome, onDismiss: { seenVersion = Product.version }) {
                    WelcomeView(firstRun: true) { seenVersion = Product.version }
                }
        }.windowStyle(.hiddenTitleBar).defaultSize(width: 1220, height: 800)
    }
}
