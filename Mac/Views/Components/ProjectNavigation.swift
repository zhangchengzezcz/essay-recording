import SwiftUI

enum ProjectSection: Int, CaseIterable, Identifiable {
    case capture = 0
    case timeline = 1
    case workspace = 2
    case research = 3
    case export = 4

    var id: Int { rawValue }

    var title: String {
        let t = WritingProcessController.localized
        return switch self {
        case .capture: t("Capture", "录制")
        case .timeline: t("Timeline", "时间线")
        case .workspace: t("Files & Versions", "文件与版本")
        case .research: t("Research", "资料库")
        case .export: t("Export", "导出")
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

    private var t: (String, String) -> String { WritingProcessController.localized }
    private let columns = [GridItem(.adaptive(minimum: 260, maximum: 420), spacing: 14, alignment: .top)]

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(t("Export & Share", "导出与分享"))
                        .font(.title2.bold())
                    Text(t(
                        "\(project.selectedFrames.count) selected screenshots · \(store.snapshot.usage.versions) saved versions · \(store.snapshot.sources.count) sources",
                        "已选 \(project.selectedFrames.count) 张截图 · \(store.snapshot.usage.versions) 个版本 · \(store.snapshot.sources.count) 项资料"
                    ))
                    .font(.callout.monospacedDigit())
                    .foregroundStyle(.secondary)
                }

                LazyVGrid(columns: columns, spacing: 14) {
                    exportCard(
                        icon: "film",
                        title: t("Video · MP4", "视频 · MP4"),
                        detail: t("Encode selected screenshots into a timelapse video with optional timestamp watermark.", "将已选截图合成为延时视频，可选时间水印与分辨率。"),
                        button: t("Export Video…", "导出视频…"),
                        primary: false,
                        disabled: project.selectedFrames.isEmpty,
                        action: exportVideo
                    )
                    exportCard(
                        icon: "rectangle.grid.2x2",
                        title: t("Storyboard · PDF / PNG", "分镜 · PDF / PNG"),
                        detail: t("Create printable contact sheets with notes, timestamps and session summaries.", "生成带时间、备注与统计信息的 A4 分镜页面。"),
                        button: t("Export Storyboard…", "导出分镜…"),
                        primary: false,
                        disabled: project.selectedFrames.isEmpty,
                        action: exportStoryboard
                    )
                    exportCard(
                        icon: "doc.text.magnifyingglass",
                        title: t("Process Report · PDF", "创作过程报告 · PDF"),
                        detail: t("Choose what to share, redact sensitive text and preview each page before saving.", "自选公开范围、隐藏敏感文字，先逐页预览再保存。"),
                        button: t("Compose Report…", "生成报告…"),
                        primary: true,
                        disabled: store.busy,
                        action: exportReport
                    )
                    exportCard(
                        icon: "archivebox",
                        title: t("Project Archive · ZIP", "完整项目归档 · ZIP"),
                        detail: t("Package saved versions, sources, screenshots and events for backup or cross-platform transfer.", "打包已保存版本、资料、截图与事件，便于备份或跨端迁移。"),
                        button: t("Export Archive…", "导出归档…"),
                        primary: false,
                        disabled: store.busy || isRecording || isCapturing,
                        action: { store.archiveConfirmation = true }
                    )
                }

                Divider()

                HStack {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(t("Integrity & Storage", "校验与存储"))
                            .font(.headline)
                        Text(t("Verify SHA-256 object integrity or reclaim old snapshots.", "检查版本对象 SHA-256 完整性，或管理本地存储空间。"))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button(t("Verify Versions", "校验完整性")) { store.send("verify") }
                        .disabled(store.busy)
                    Button(t("Manage Storage…", "管理存储…")) { store.showStorage = true }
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
