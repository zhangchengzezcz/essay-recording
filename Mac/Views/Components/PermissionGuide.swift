import SwiftUI
import AppKit
import SafariServices

struct PermissionGuide: View {
    var manage = false
    let finish: () -> Void
    @State private var screen = CGPreflightScreenCaptureAccess()
    @State private var safari: Bool?
    @State private var issue = ""
    @State private var browserStatus = ""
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
                    VStack(alignment: .leading, spacing: 3) {
                        Label("Chrome, Edge, Firefox",systemImage:"puzzlepiece.extension")
                        Text(browserStatus).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                    Spacer()
                    Button(L10n.text("Browser Extension…")) {
                        if let path = Bundle.main.resourceURL?.appendingPathComponent("Browser"), FileManager.default.fileExists(atPath:path.path) {
                            NSWorkspace.shared.open(path)
                        } else { issue = L10n.text("The browser extension isn’t included in this build.") }
                    }
                }
            }.padding(18).background(StudioSurface.group,in:.rect(cornerRadius:15))
            Text(manage ? L10n.text("Turn off screen access in System Settings. In each browser, remove site access or disable the extension.") :
                    L10n.text("Start recording with Allowed websites enabled, then click the extension to grant catalogued sites together. Grants stay until revoked; matching only runs during visible recording. Unavailable access is reported as a gap."))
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
        let browserDir = URL(fileURLWithPath: NSHomeDirectory())
            .appendingPathComponent("Library/Application Support/essay recording/Browser")
        struct Presence: Decodable { let browser: String; let granted: Int; let total: Int }
        func decode(_ url: URL) -> Presence? {
            guard let ptr = essay_browser_presence(url.path) else { return nil }
            defer { essay_history_free(ptr) }
            return try? JSONDecoder().decode(Presence.self, from: Data(String(cString: ptr).utf8))
        }
        if let found = decode(browserDir) {
            browserStatus = L10n.text("Browser heartbeat: %@ · %@ / %@ sites allowed", found.browser, found.granted, found.total)
        } else {
            browserStatus = L10n.text("No Chromium or Firefox extension heartbeat detected (cause undetermined).")
        }
        SFSafariExtensionManager.getStateOfSafariExtension(withIdentifier: extensionID) { state,_ in
            let value = state?.isEnabled
            Task { @MainActor in safari = value }
        }
    }
}
