import SwiftUI
import AppKit

@MainActor
final class Delegate: NSObject, NSApplicationDelegate {
    // Assigned only after the agreement gate opens the workspace. Held strongly
    // for the process lifetime so quitting never misses an active recorder.
    static var activeRecorder: WritingProcessController?
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        Delegate.activeRecorder?.recordingState.isActive != true
    }
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag, let recorder = Delegate.activeRecorder, recorder.recordingState.isActive {
            recorder.windowAccess.reveal()
            return false
        }
        return true
    }
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        AgreementGate.shared.backupRunning ? .terminateCancel : .terminateNow
    }
    func applicationWillTerminate(_ notification: Notification) {
        Delegate.activeRecorder?.stopRecording()
    }
}

@main
struct EssayRecording: App {
    @NSApplicationDelegateAdaptor(Delegate.self) var delegate
    @AppStorage("welcome.version") private var seenVersion = ""
    @State private var gate = AgreementGate.shared
    @State private var showWelcome = false
    var body: some Scene {
        Window("essay recording", id: "main") {
            Group {
                if gate.stage == .ready, gate.complete {
                    MacWritingProcessView(controller: .shared)
                        .onAppear {
                            Delegate.activeRecorder = WritingProcessController.shared
                            showWelcome = seenVersion.isEmpty && WritingProcessController.shared.projects.isEmpty
                            SoftwareUpdate.shared.start()
                        }
                        .sheet(isPresented: $showWelcome, onDismiss: { seenVersion = Product.version }) {
                            WelcomeView(firstRun: true) { seenVersion = Product.version }
                        }
                } else {
                    AgreementSetup(gate: gate)
                }
            }.frame(minWidth: 960, minHeight: 640)
        }.windowStyle(.hiddenTitleBar).defaultSize(width: 1120, height: 750)
        .commands {
            CommandGroup(after: .appInfo) {
                Button(L10n.text("Check for Updates…")) { SoftwareUpdate.shared.checkNow() }
                    .disabled(gate.stage != .ready || !gate.complete)
            }
        }
    }
}
