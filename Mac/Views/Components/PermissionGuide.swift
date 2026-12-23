import SwiftUI
import AppKit
import SafariServices

struct PermissionGuide: View {
    var manage = false
    let finish: () -> Void
    @State private var screen = CGPreflightScreenCaptureAccess()
    @State private var safari: Bool?
    @State private var issue = ""
    private let extensionID = "com.zhangchengze.essayrecording.activity"

    var body: some View {
        VStack(alignment: .leading, spacing: 17) {
            Text(L10n.text("Recording permissions")).font(.title.bold())
            Text(L10n.text("Agreements and device permissions are separate. Project data stays local. Update checks connect to GitHub."))
                .foregroundStyle(.secondary).fixedSize(horizontal:false,vertical:true)
            VStack(alignment: .leading, spacing: 16) {
                HStack {
                    Label(L10n.text("Screen Recording"),systemImage:"display")
                    Spacer()
                    Text(screen ? L10n.text("Allowed") : L10n.text("Not allowed")).foregroundStyle(.secondary)
                    Button(L10n.text("Open Settings")) {
                        if let url = URL(string:"x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture") { NSWorkspace.shared.open(url) }
                    }
                }
                Divider()
                HStack {
                    Label("Safari",systemImage:"safari")
                    Spacer()
                    Text(safari.map { $0 ? L10n.text("Safari extension on") : L10n.text("Safari extension off") } ?? L10n.text("Safari status unavailable")).foregroundStyle(.secondary)
                    Button(L10n.text("Safari Settings…")) {
                        SFSafariApplication.showPreferencesForExtension(withIdentifier:extensionID) { error in
                            let failed = error != nil
                            Task { @MainActor in if failed { issue = L10n.text("Open Safari Settings and choose Extensions.") } }
                        }
                    }
                }
                Divider()
                HStack {
                    Label("Chrome, Edge, Firefox",systemImage:"puzzlepiece.extension")
                    Spacer()
                    Button(L10n.text("Browser Extension…")) {
                        if let path = Bundle.main.resourceURL?.appendingPathComponent("Browser"), FileManager.default.fileExists(atPath:path.path) {
                            NSWorkspace.shared.open(path)
                        } else { issue = L10n.text("The browser extension isn’t included in this build.") }
                    }
                }
            }.padding(18).background(StudioSurface.group,in:.rect(cornerRadius:15))
            Text(manage ? L10n.text("Turn off screen access in System Settings. In each browser, remove site access or disable the extension.") :
                    L10n.text("Open the extension and allow the AI sites together. The browser confirms the request. Unavailable access is reported as a gap."))
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal:false,vertical:true)
            if !issue.isEmpty { Text(issue).foregroundStyle(.secondary) }
            HStack {
                Button(L10n.text("Refresh"),action:refresh)
                Spacer()
                Button(manage ? L10n.text("Done") : L10n.text("Continue"),action:finish).modifier(PrimaryRecordingButton())
            }.controlSize(.large)
        }.padding(30).frame(width: 650).onAppear(perform:refresh)
            .onReceive(NotificationCenter.default.publisher(for:NSApplication.didBecomeActiveNotification)) { _ in refresh() }
    }
    private func refresh() {
        screen = CGPreflightScreenCaptureAccess()
        SFSafariExtensionManager.getStateOfSafariExtension(withIdentifier: extensionID) { state,_ in
            let value = state?.isEnabled
            Task { @MainActor in safari = value }
        }
    }
}
