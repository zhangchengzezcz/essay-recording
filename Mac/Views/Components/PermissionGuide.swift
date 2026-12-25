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
    @State private var coverage = [BrowserCoverageItem]()
    @State private var coverageChecked = false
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
                    Text(safariStatus).foregroundStyle(.secondary)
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
                        setupBrowserExtension()
                    }
                }
            }.padding(18).background(StudioSurface.group,in:.rect(cornerRadius:15))
            Text(helpText)
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal:false,vertical:true)
            if !issue.isEmpty { Text(issue).foregroundStyle(.secondary) }
            HStack {
                Button(L10n.text("Refresh"),action:refresh)
                Spacer()
                Button(manage ? L10n.text("Done") : L10n.text("Continue"),action:finish).modifier(PrimaryRecordingButton())
                    .disabled(!manage && (!coverageChecked || !missing.isEmpty))
            }.controlSize(.large)
        }.padding(30).frame(width: 650).onAppear(perform:refresh)
            .onReceive(NotificationCenter.default.publisher(for:NSApplication.didBecomeActiveNotification)) { _ in refresh() }
    }
    private var missing: [String] { BrowserCoverageGate.blockers(coverage) }
    private var safariStatus: String {
        if let item = coverage.first(where: { $0.id == "safari" }) { return item.statusText }
        return safari.map { $0 ? L10n.text("Safari extension on") : L10n.text("Safari extension off") } ?? L10n.text("Safari status unavailable")
    }
    private var helpText: String {
        if manage { return L10n.text("Turn off screen access in System Settings. In each browser, remove site access or disable the extension.") }
        if !missing.isEmpty {
            return L10n.text("To prevent AI use from going unrecorded, Continue stays locked until every installed browser has its extension enabled, connected and all catalogued AI sites granted. Not ready: %@. Use Browser Extension… below for Chrome/Edge/Firefox and Safari Settings for Safari, then click Refresh.", missing.joined(separator: ", "))
        }
        return L10n.text("All installed browsers are ready. Browser grants persist; the extension only matches specific catalogued AI sites during visible recording and never records other websites, URLs or conversations.")
    }

    private func refresh() {
        screen = CGPreflightScreenCaptureAccess()
        Task { @MainActor in
            let items = await BrowserCoverageGate.probe()
            coverage = items
            coverageChecked = true
            safari = items.first(where: { $0.id == "safari" }).map { $0.enabled }
            browserStatus = items.filter { $0.id != "safari" }.map(\.statusText).joined(separator: "\n")
        }
    }

    /// One-click native helper registration + permanent extension folder for
    /// Chromium browsers. The user only confirms unpacked load once in Chrome's
    /// own UI (macOS/Chrome security requirement); updates reload automatically.
    private func setupBrowserExtension() {
        let helper = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/essay-web-host").path
        let home = NSHomeDirectory()
        var targets = [String]()
        if BrowserCoverageGate.isInstalled("com.google.Chrome") { targets.append("chrome") }
        if BrowserCoverageGate.isInstalled("com.microsoft.edgemac") { targets.append("edge") }
        if BrowserCoverageGate.isInstalled("org.mozilla.firefox") { targets.append("firefox") }
        if targets.isEmpty { targets = ["chrome"] }
        var registered = [String]()
        for name in targets {
            let task = Process()
            task.executableURL = URL(fileURLWithPath: helper)
            task.arguments = ["--connect", name]
            task.standardOutput = Pipe()
            task.standardError = Pipe()
            if (try? task.run()) != nil {
                task.waitUntilExit()
                if task.terminationStatus == 0 { registered.append(name) }
            }
        }
        guard !registered.isEmpty else {
            issue = L10n.text("Native browser helper registration failed. Install the app to its permanent location and try again.")
            return
        }
        for (name, appBundle, extPage) in [
            ("chrome", "com.google.Chrome", "chrome://extensions"),
            ("edge", "com.microsoft.edgemac", "edge://extensions"),
        ] where registered.contains(name) {
            let open = Process()
            open.executableURL = URL(fileURLWithPath: "/usr/bin/open")
            open.arguments = ["-b", appBundle, extPage]
            try? open.run()
        }
        let extRoot = URL(fileURLWithPath: home).appendingPathComponent("Library/Application Support/essay recording/Extension", isDirectory: true)
        NSWorkspace.shared.activateFileViewerSelecting([extRoot.appendingPathComponent("chromium", isDirectory: true)])
        issue = L10n.text("Native helper connected. Open Chrome Extensions (developer mode on) and load unpacked the selected chromium folder in Finder once, then click the extension icon and choose Allow all catalogued AI sites. After that, click Refresh here.")
    }
}
