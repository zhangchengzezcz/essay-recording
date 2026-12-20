import SwiftUI

enum ProjectSection: Int, CaseIterable, Identifiable {
    case capture = 0
    case timeline = 1
    case workspace = 2
    case research = 3
    case export = 4

    var id: Int { rawValue }

    var title: String {
        return switch self {
        case .capture: L10n.text("Capture")
        case .timeline: L10n.text("Timeline")
        case .workspace: L10n.text("Files & Versions")
        case .research: L10n.text("Research")
        case .export: L10n.text("Export")
        }
    }

    var systemImage: String {
        switch self {
        case .capture: "camera.viewfinder"
        case .timeline: "clock.arrow.circlepath"
        case .workspace: "doc.on.doc"
        case .research: "books.vertical"
        case .export: "square.and.arrow.up"
        }
    }
}

struct ProjectSidebarSections: View {
    @Binding var selection: Int
    let versionCount: Int64
    let sourceCount: Int

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(ProjectSection.allCases) { item in
                let isSelected = selection == item.rawValue
                Button {
                    selection = item.rawValue
                } label: {
                    HStack(spacing: 9) {
                        Image(systemName: item.systemImage)
                            .frame(width: 18)
                            .foregroundStyle(isSelected ? Color.accentColor : .secondary)
                        Text(item.title)
                            .fontWeight(isSelected ? .semibold : .regular)
                            .lineLimit(1)
                        Spacer(minLength: 4)
                        if let badge = countBadge(for: item) {
                            Text(badge)
                                .font(.caption2.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                    .background(isSelected ? Color.primary.opacity(0.11) : .clear, in: .rect(cornerRadius: 10))
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(isSelected ? .isSelected : [])
            }
        }
        .padding(.horizontal, 9)
    }

    private func countBadge(for item: ProjectSection) -> String? {
        switch item {
        case .workspace where versionCount > 0: "\(versionCount)"
        case .research where sourceCount > 0: "\(sourceCount)"
        default: nil
        }
    }
}

struct ProjectExportView: View {
    let project: WritingProject
    @Bindable var store: HistoryStore
    let isRecording: Bool
    let isCapturing: Bool
    let exportStoryboard: () -> Void
    let exportVideo: () -> Void
    let exportReport: () -> Void

    private let columns = [GridItem(.adaptive(minimum: 260, maximum: 420), spacing: 14, alignment: .top)]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(L10n.text("Export & Share"))
                        .font(.title2.bold())
                    Text(L10n.text("Video and storyboard · %@ selected screenshots    Versions %@    Sources %@", project.selectedFrames.count, store.snapshot.usage.versions, store.snapshot.sources.count))
                    .font(.callout.monospacedDigit())
                    .foregroundStyle(.secondary)
                }

                LazyVGrid(columns: columns, spacing: 14) {
                    exportCard(
                        icon: "doc.text.magnifyingglass",
                        title: L10n.text("Project report · PDF"),
                        detail: L10n.text("Both languages in one step. Includes all remaining screenshots and notes added to the report. Choose which file edits to show."),
                        button: L10n.text("Review Report…"),
                        primary: true,
                        disabled: store.busy,
                        action: exportReport
                    )
                    exportCard(
                        icon: "film",
                        title: L10n.text("Video · MP4"),
                        detail: L10n.text("Encode selected screenshots into a timelapse video with optional timestamp watermark."),
                        button: L10n.text("Export Video…"),
                        primary: false,
                        disabled: project.selectedFrames.isEmpty,
                        action: exportVideo
                    )
                    exportCard(
                        icon: "rectangle.grid.2x2",
                        title: L10n.text("Storyboard · PDF / PNG"),
                        detail: L10n.text("Create printable contact sheets with notes, timestamps and session summaries."),
                        button: L10n.text("Export Storyboard…"),
                        primary: false,
                        disabled: project.selectedFrames.isEmpty,
                        action: exportStoryboard
                    )
                    exportCard(
                        icon: "archivebox",
                        title: L10n.text("Project Archive · ZIP"),
                        detail: L10n.text("Unencrypted backup with all revisions, AI activity and excluded screenshots. Keep it private."),
                        button: L10n.text("Export Archive…"),
                        primary: false,
                        disabled: store.busy || isRecording || isCapturing,
                        action: { store.archiveConfirmation = true }
                    )
                }

                Divider()

                HStack {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(L10n.text("Integrity & Storage"))
                            .font(.headline)
                        Text(L10n.text("Verify SHA-256 object integrity or reclaim old snapshots."))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button(L10n.text("Verify Versions")) { store.send("verify") }
                        .disabled(store.busy)
                    Button(L10n.text("Manage Storage…")) { store.showStorage = true }
                        .disabled(store.busy)
                }
                .padding(16)
                .background(StudioSurface.group, in: .rect(cornerRadius: 16))
            }
            .padding(22)
        }
    }

    private func exportCard(
        icon: String,
        title: String,
        detail: String,
        button: String,
        primary: Bool,
        disabled: Bool,
        action: @escaping () -> Void
    ) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 10) {
                Image(systemName: icon)
                    .font(.title2)
                    .foregroundStyle(.tint)
                    .frame(width: 28)
                Text(title).font(.headline)
            }
            Text(detail)
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 4)
            HStack {
                Spacer()
                if primary {
                    Button(button, action: action)
                        .modifier(PrimaryRecordingButton())
                        .disabled(disabled)
                } else {
                    Button(button, action: action)
                        .modifier(QuietControl())
                        .disabled(disabled)
                }
            }
        }
        .padding(18)
        .frame(maxWidth: .infinity, minHeight: 152, alignment: .topLeading)
        .background(StudioSurface.group, in: .rect(cornerRadius: 16))
    }
}
