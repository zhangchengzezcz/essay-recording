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
            Text(L10n.text("Export H.265 Writing Video"))
                .font(.title3.weight(.bold))

            Text(L10n.text("Using HEVC (H.265) keeps file size compact while preserving crisp, readable text across %@ selected screenshots.", selectedFrames.count))
            .font(.callout)
            .foregroundStyle(.secondary)

            Picker(L10n.text("Duration per frame"), selection: $options.secondsPerFrame) {
                ForEach(WritingVideoExportOptions.allowedSecondsPerFrame, id: \.self) { sec in
                    Text("\(sec, specifier: "%.1f")s").tag(sec)
                }
            }

            Picker(L10n.text("Resolution"), selection: $options.resolution) {
                ForEach(WritingVideoResolution.allCases) { res in
                    Text(res.label).tag(res)
                }
            }

            Toggle(
                L10n.text("Show timestamp & frame index watermark"),
                isOn: $options.showTimestampWatermark
            )

            let estimatedDuration = Double(selectedFrames.count) * options.secondsPerFrame
            Text(L10n.text("Estimated duration: %@ seconds", estimatedDuration.formatted(.number.precision(.fractionLength(1)))))
            .font(.caption.monospacedDigit())
            .foregroundStyle(.secondary)

            if isExporting {
                VStack(alignment: .leading, spacing: 6) {
                    ProgressView(value: progress)
                    Text(L10n.text("Encoding H.265 video… %@%", Int((progress * 100).rounded())))
                    .font(.caption.monospacedDigit())
                }
            }

            if let errorMessage {
                Text(errorMessage).font(.caption).foregroundStyle(.red)
            }

            if let result {
                VStack(alignment: .leading, spacing: 6) {
                    Label(L10n.text("H.265 Video Exported"), systemImage: "checkmark.circle.fill")
                        .foregroundStyle(.green)
                        .font(.subheadline.weight(.semibold))
                    Text("\(result.url.lastPathComponent) · \(ByteCountFormatter.string(fromByteCount: result.byteSize, countStyle: .file)) · \(result.codec)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    HStack {
                        Button(L10n.text("Reveal in Finder")) {
                            NSWorkspace.shared.activateFileViewerSelecting([result.url])
                        }
                        Button(L10n.text("Open Video")) {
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
                Button(L10n.text("Close")) { dismiss() }
                    .disabled(isExporting)
                Button(L10n.text("Choose Save Location & Export")) {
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
        panel.message = L10n.text("Choose a new filename. Existing files will be kept.")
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
            Text(L10n.text("Export Storyboard"))
                .font(.title3.weight(.bold))

            Picker(L10n.text("Output Format"), selection: $options.format) {
                ForEach(WritingStoryboardFormat.allCases) { fmt in
                    Text(fmt.label).tag(fmt)
                }
            }
            .pickerStyle(.segmented)

            Picker(L10n.text("Grid Layout"), selection: $options.layout) {
                ForEach(WritingStoryboardLayout.allCases) { layout in
                    Text(layout.label).tag(layout)
                }
            }
            .pickerStyle(.segmented)

            Picker(L10n.text("Export Language"), selection: $options.language) {
                ForEach(WritingExportLanguage.allCases) { lang in
                    Text(lang.label).tag(lang)
                }
            }
            .pickerStyle(.segmented)

            let pages = max(1, Int(ceil(Double(selectedFrames.count) / Double(options.layout.framesPerPage))))
            Text(L10n.text("%@ selected screenshots across %@ portrait A4 page(s) with project header, input activity stats, timestamps, and notes.", selectedFrames.count, pages))
            .font(.caption)
            .foregroundStyle(.secondary)

            if selectedFrames.count < project.totalCapturedCount {
                Text(L10n.text("Note: Selected %@ of %@ captured frames. Unselected and deleted timestamps will be clearly listed in the Storyboard audit section.", selectedFrames.count, project.totalCapturedCount))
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
                    Label(L10n.text("Storyboard Ready"), systemImage: "checkmark.circle.fill")
                        .foregroundStyle(.green)
                        .font(.subheadline.weight(.semibold))
                    Text("\(result.primaryURL.lastPathComponent) · \(result.pageCount)p · \(ByteCountFormatter.string(fromByteCount: result.byteSize, countStyle: .file))")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    HStack {
                        Button(L10n.text("Reveal in Finder")) {
                            NSWorkspace.shared.activateFileViewerSelecting(result.outputURLs)
                        }
                        Button(L10n.text("Open Storyboard")) {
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
                Button(L10n.text("Close")) { dismiss() }
                    .disabled(isExporting)
                Button(L10n.text("Choose Save Location & Generate")) {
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
        panel.message = L10n.text("Choose a new filename. Existing files will be kept.")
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
