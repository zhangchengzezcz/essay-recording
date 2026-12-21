import SwiftUI

extension SoftwareUpdate {
    var status: String {
        switch phase {
        case .idle: return L10n.text("Software Update")
        case .checking: return L10n.text("Checking for updates…")
        case .current: return L10n.text("You’re up to date")
        case .available: return L10n.text("Version %@ is available", version)
        case .downloading: return L10n.text("Downloading version %@…", version)
        case .preparing: return L10n.text("Verifying version %@…", version)
        case .ready: return L10n.text("Version %@ is ready to install", version)
        case .installing: return L10n.text("Restarting to install the update…")
        case .failed: return L10n.text("Unable to update")
        }
    }
}

struct UpdateStatusView: View {
    @ObservedObject var updates: SoftwareUpdate

    private var actions: some View {
        HStack(spacing: 10) {
            switch updates.phase {
            case .available:
                Spacer()
                Button(L10n.text("Remind Me Tomorrow")) { updates.deferUpdate() }.keyboardShortcut(.cancelAction)
                Button(L10n.text("Download Update")) { updates.download() }.modifier(PrimaryRecordingButton())
            case .downloading, .preparing, .checking:
                if updates.canCancel { Button(L10n.text("Cancel"), action: updates.cancel) }
                Spacer()
                Button(L10n.text("Hide"), action: updates.hide)
            case .ready:
                Button(L10n.text("Cancel Update"), action: updates.cancel).buttonStyle(.borderless)
                Spacer()
                Button(L10n.text("Install on Quit"), action: updates.hide).keyboardShortcut(.cancelAction)
                Button(L10n.text("Install and Restart"), action: updates.install).modifier(PrimaryRecordingButton())
            case .installing:
                Spacer()
                if updates.canRetry { Button(L10n.text("Try Again"), action: updates.install) }
            default:
                Spacer()
                if updates.phase == .failed { Button(L10n.text("Try Again"), action: updates.checkNow) }
                Button(L10n.text("Done"), action: updates.hide).keyboardShortcut(.defaultAction)
            }
        }.controlSize(.large)
    }

    @ViewBuilder private var progressView: some View {
        if [SoftwareUpdate.Phase.downloading, .preparing, .checking, .installing].contains(updates.phase) {
            HStack {
                if [SoftwareUpdate.Phase.downloading, .preparing].contains(updates.phase), let progress = updates.progress {
                    ProgressView(value: progress)
                    Text(progress, format: .percent.precision(.fractionLength(0))).monospacedDigit().font(.callout)
                } else { ProgressView().controlSize(.small) }
            }
        }
    }

    @ViewBuilder private var releaseNotes: some View {
        if updates.hasUpdate && !updates.notes.isEmpty {
            ViewThatFits(in: .vertical) {
                Text(verbatim: updates.notes).fixedSize(horizontal: false, vertical: true)
                ScrollView { Text(verbatim: updates.notes).frame(maxWidth: .infinity, alignment: .leading) }
            }.font(.callout).lineSpacing(3).frame(maxWidth: .infinity, minHeight: 36, maxHeight: 76, alignment: .topLeading)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 14) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 58, height: 58)
                VStack(alignment: .leading, spacing: 4) {
                    Text(updates.status).font(.title3.bold()).fixedSize(horizontal: false, vertical: true)
                    Text("\(Product.name)  ·  \(Product.version)").font(.subheadline).foregroundStyle(.secondary)
                }
            }
            releaseNotes
            progressView
            if updates.phase == .failed {
                Text(updates.problem).foregroundStyle(.secondary).lineLimit(6).textSelection(.enabled)
            }
            if !updates.waitingForWork && (updates.phase == .ready || updates.phase == .available) {
                Text(L10n.text("Once prepared, the update can also install when you quit.")).font(.callout).foregroundStyle(.secondary)
            }
            if updates.waitingForWork {
                Text(L10n.text("Finish recording, saving or exporting and close any open sheets, then try again."))
                    .font(.callout).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
            actions
        }.padding(.horizontal, 24).padding(.vertical, 18).frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(StudioSurface.canvas)
    }
}

struct SoftwareUpdateSettings: View {
    var beforeCheck: () -> Void = {}
    @ObservedObject private var updates = SoftwareUpdate.shared
    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(updates.status).font(.headline)
                    if let last = updates.lastChecked {
                        Text(L10n.text("Last checked %@", last.formatted(date: .abbreviated, time: .shortened)))
                            .font(.caption).foregroundStyle(.secondary)
                    }
                }
                Spacer()
                Button(updates.hasUpdate ? L10n.text("Show Update…") : L10n.text("Check for Updates…")) {
                    beforeCheck()
                    updates.checkNow()
                }.fixedSize()
            }
            Toggle(L10n.text("Automatically check for updates"), isOn: $updates.automatic)
            Toggle(L10n.text("Download updates automatically"), isOn: $updates.downloads)
                .disabled(!updates.automatic)
            Text(updates.automatic
                 ? L10n.text("Checks GitHub every five minutes while open. Prepared updates can install on quit. These settings save automatically.")
                 : L10n.text("Automatic checks are off. You can still check manually. These settings save automatically."))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}
