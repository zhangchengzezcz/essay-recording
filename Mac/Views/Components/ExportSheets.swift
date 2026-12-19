#if os(macOS)
import AppKit
import Foundation
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

struct WritingVideoExportSheet: View {
    let project: WritingProject
    let storage: WritingProcessStorage

    @Environment(\.dismiss) private var dismiss
    @State private var options = WritingVideoExportOptions()
    @State private var isExporting = false
    @State private var progress: Double = 0
    @State private var result: WritingVideoExportResult?
    @State private var errorMessage: String?

    private var selectedFrames: [WritingFrame] { project.selectedFrames }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(WritingProcessController.localized("Export H.265 Writing Video", "导出写作视频"))
                .font(.title3.weight(.bold))

            Text(WritingProcessController.localized(
                "Using HEVC (H.265) keeps file size compact while preserving crisp, readable text across \(selectedFrames.count) selected screenshots.",
                "将使用 H.265 编码导出已选的 \(selectedFrames.count) 张截图。"
            ))
            .font(.callout)
            .foregroundStyle(.secondary)

            Picker(WritingProcessController.localized("Duration per frame", "每张持续时长"), selection: $options.secondsPerFrame) {
                ForEach(WritingVideoExportOptions.allowedSecondsPerFrame, id: \.self) { sec in
                    Text("\(sec, specifier: "%.1f")s").tag(sec)
                }
            }

            Picker(WritingProcessController.localized("Resolution", "输出分辨率"), selection: $options.resolution) {
                ForEach(WritingVideoResolution.allCases) { res in
                    Text(res.label).tag(res)
                }
            }

            Toggle(
                WritingProcessController.localized("Show timestamp & frame index watermark", "在右下角显示时间戳与序号水印"),
                isOn: $options.showTimestampWatermark
            )

            let estimatedDuration = Double(selectedFrames.count) * options.secondsPerFrame
            Text(WritingProcessController.localized(
                "Estimated duration: \(estimatedDuration.formatted(.number.precision(.fractionLength(1)))) seconds",
                "预计成片时长：\(estimatedDuration.formatted(.number.precision(.fractionLength(1)))) 秒"
            ))
            .font(.caption.monospacedDigit())
            .foregroundStyle(.secondary)

            if isExporting {
                VStack(alignment: .leading, spacing: 6) {
                    ProgressView(value: progress)
                    Text(WritingProcessController.localized(
                        "Encoding H.265 video… \(Int((progress * 100).rounded()))%",
                        "正在编码 H.265 视频… \(Int((progress * 100).rounded()))%"
                    ))
                    .font(.caption.monospacedDigit())
                }
            }

            if let errorMessage {
                Text(errorMessage).font(.caption).foregroundStyle(.red)
            }

            if let result {
                VStack(alignment: .leading, spacing: 6) {
                    Label(WritingProcessController.localized("H.265 Video Exported", "H.265 视频导出成功"), systemImage: "checkmark.circle.fill")
                        .foregroundStyle(.green)
                        .font(.subheadline.weight(.semibold))
                    Text("\(result.url.lastPathComponent) · \(ByteCountFormatter.string(fromByteCount: result.byteSize, countStyle: .file)) · \(result.codec)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    HStack {
                        Button(WritingProcessController.localized("Reveal in Finder", "在访达中显示")) {
                            NSWorkspace.shared.activateFileViewerSelecting([result.url])
                        }
                        Button(WritingProcessController.localized("Open Video", "打开视频")) {
                            NSWorkspace.shared.open(result.url)
                        }
                    }
                    .padding(.top, 2)
                }
                .padding(10)
                .background(Color.green.opacity(0.10), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            }

            HStack {
                Spacer()
                Button(WritingProcessController.localized("Close", "关闭")) { dismiss() }
                    .disabled(isExporting)
                Button(WritingProcessController.localized("Choose Save Location & Export", "选择保存位置并导出")) {
                    chooseAndExport()
                }
                .buttonStyle(.borderedProminent)
                .disabled(isExporting || selectedFrames.isEmpty)
            }
        }
        .padding(20)
        .frame(width: 480)
        .presentationBackground(StudioSurface.canvas)
    }

    private func chooseAndExport() {
        let panel = NSSavePanel()
        panel.message = WritingProcessController.localized("Choose a new filename. Existing files will be kept.", "请选择新的文件名。已有文件不会被覆盖。")
        panel.allowedContentTypes = [.mpeg4Movie]
        panel.nameFieldStringValue = "\(sanitizedFileStem(project.title))-H265.mp4"
        guard panel.runModal() == .OK, let url = panel.url else { return }

        isExporting = true
        progress = 0
        errorMessage = nil
        result = nil
        let framesSnapshot = selectedFrames
        let projectSnapshot = project
        let optionsSnapshot = options
        let storageSnapshot = storage

        Task {
            do {
                let exported = try await Task.detached(priority: .userInitiated) {
                    try await WritingProcessExporter.exportHEVCVideo(
                        project: projectSnapshot,
                        frames: framesSnapshot,
                        storage: storageSnapshot,
                        options: optionsSnapshot,
                        outputURL: url
                    ) { fraction in
                        Task { @MainActor in
                            progress = fraction
                        }
                    }
                }.value
                result = exported
            } catch {
                errorMessage = error.localizedDescription
            }
            isExporting = false
        }
    }
}

struct WritingStoryboardExportSheet: View {
    let project: WritingProject
    let storage: WritingProcessStorage

    @Environment(\.dismiss) private var dismiss
    @State private var options = WritingStoryboardExportOptions()
    @State private var isExporting = false
    @State private var progress: Double = 0
    @State private var result: WritingStoryboardExportResult?
    @State private var errorMessage: String?

    private var selectedFrames: [WritingFrame] { project.selectedFrames }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(WritingProcessController.localized("Generate Writing Storyboard", "导出写作分镜"))
                .font(.title3.weight(.bold))

            Picker(WritingProcessController.localized("Output Format", "输出格式"), selection: $options.format) {
                ForEach(WritingStoryboardFormat.allCases) { fmt in
                    Text(fmt.label).tag(fmt)
                }
            }
            .pickerStyle(.segmented)

            Picker(WritingProcessController.localized("Grid Layout", "每页排版网格"), selection: $options.layout) {
                ForEach(WritingStoryboardLayout.allCases) { layout in
                    Text(layout.label).tag(layout)
                }
            }
            .pickerStyle(.segmented)

            Picker(WritingProcessController.localized("Export Language", "导出语言"), selection: $options.language) {
                ForEach(WritingExportLanguage.allCases) { lang in
                    Text(lang.label).tag(lang)
                }
            }
            .pickerStyle(.segmented)

            let pages = max(1, Int(ceil(Double(selectedFrames.count) / Double(options.layout.framesPerPage))))
            Text(WritingProcessController.localized(
                "\(selectedFrames.count) selected screenshots across \(pages) portrait A4 page(s) with project header, input activity stats, timestamps, and notes.",
                "共 \(selectedFrames.count) 张已选截图，将排成 \(pages) 页 A4 竖版页面，包含项目标题、时间范围、累计时长、工作期间键鼠操作统计、逐帧时间戳与备注。"
            ))
            .font(.caption)
            .foregroundStyle(.secondary)

            if selectedFrames.count < project.totalCapturedCount {
                Text(WritingProcessController.localized(
                    "Note: Selected \(selectedFrames.count) of \(project.totalCapturedCount) captured frames. Unselected and deleted timestamps will be clearly listed in the Storyboard audit section.",
                    "已选 \(selectedFrames.count) / 共 \(project.totalCapturedCount) 张。分镜会列出未选及已删除截图的时间。"
                ))
                .font(.caption)
                .foregroundStyle(.orange)
            }

            if isExporting {
                ProgressView(value: progress)
            }

            if let errorMessage {
                Text(errorMessage).font(.caption).foregroundStyle(.red)
            }

            if let result {
                VStack(alignment: .leading, spacing: 6) {
                    Label(WritingProcessController.localized("Storyboard Ready", "分镜已导出"), systemImage: "checkmark.circle.fill")
                        .foregroundStyle(.green)
                        .font(.subheadline.weight(.semibold))
                    Text("\(result.primaryURL.lastPathComponent) · \(result.pageCount)p · \(ByteCountFormatter.string(fromByteCount: result.byteSize, countStyle: .file))")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    HStack {
                        Button(WritingProcessController.localized("Reveal in Finder", "在访达中显示")) {
                            NSWorkspace.shared.activateFileViewerSelecting(result.outputURLs)
                        }
                        Button(WritingProcessController.localized("Open Storyboard", "打开文件")) {
                            NSWorkspace.shared.open(result.primaryURL)
                        }
                    }
                    .padding(.top, 2)
                }
                .padding(10)
                .background(Color.green.opacity(0.10), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            }

            HStack {
                Spacer()
                Button(WritingProcessController.localized("Close", "关闭")) { dismiss() }
                    .disabled(isExporting)
                Button(WritingProcessController.localized("Choose Save Location & Generate", "选择保存位置并生成")) {
                    chooseAndExport()
                }
                .buttonStyle(.borderedProminent)
                .disabled(isExporting || selectedFrames.isEmpty)
            }
        }
        .padding(20)
        .frame(width: 480)
        .presentationBackground(StudioSurface.canvas)
    }

    private func chooseAndExport() {
        let panel = NSSavePanel()
        panel.message = WritingProcessController.localized("Choose a new filename. Existing files will be kept.", "请选择新的文件名。已有文件不会被覆盖。")
        panel.allowedContentTypes = [options.format == .pdf ? .pdf : .png]
        panel.nameFieldStringValue = "\(sanitizedFileStem(project.title))-Storyboard.\(options.format.fileExtension)"
        guard panel.runModal() == .OK, let url = panel.url else { return }

        isExporting = true
        progress = 0
        errorMessage = nil
        result = nil
        let framesSnapshot = selectedFrames
        let projectSnapshot = project
        let optionsSnapshot = options
        let storageSnapshot = storage

        Task {
            do {
                let exported = try await Task.detached(priority: .userInitiated) {
                    try await WritingProcessExporter.exportStoryboard(
                        project: projectSnapshot,
                        frames: framesSnapshot,
                        storage: storageSnapshot,
                        options: optionsSnapshot,
                        outputURL: url
                    ) { fraction in
                        Task { @MainActor in
                            progress = fraction
                        }
                    }
                }.value
                result = exported
            } catch {
                errorMessage = error.localizedDescription
            }
            isExporting = false
        }
    }
}

private func sanitizedFileStem(_ title: String) -> String {
    let invalid = CharacterSet(charactersIn: "/\\:?*\"<>|")
    let cleaned = title.components(separatedBy: invalid).joined(separator: "-").trimmingCharacters(in: .whitespacesAndNewlines)
    return cleaned.isEmpty ? "essay recording" : cleaned
}
#endif
