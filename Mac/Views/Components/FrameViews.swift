#if os(macOS)
import AppKit
import Foundation
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

final class WritingThumbnailCache: @unchecked Sendable {
    static let shared = WritingThumbnailCache()
    private let cache = NSCache<NSString, NSImage>()

    private init() {
        cache.totalCostLimit = 64 * 1024 * 1024
    }

    func invalidate(_ url: URL) {
        for size in [160, 560] { cache.removeObject(forKey: "\(url.path)#\(size)" as NSString) }
    }

    func thumbnail(for url: URL, maxPixelSize: Int = 560) async -> NSImage? {
        let key = "\(url.path)#\(maxPixelSize)" as NSString
        if let cached = cache.object(forKey: key) {
            return cached
        }
        let image: NSImage? = await Task.detached(priority: .utility) {
            let options: [CFString: Any] = [
                kCGImageSourceShouldCache: false
            ]
            guard let source = CGImageSourceCreateWithURL(url as CFURL, options as CFDictionary) else {
                return nil
            }
            let thumbOptions: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: maxPixelSize
            ]
            guard let cgImage = CGImageSourceCreateThumbnailAtIndex(source, 0, thumbOptions as CFDictionary) else {
                return nil
            }
            return NSImage(cgImage: cgImage, size: NSSize(width: cgImage.width, height: cgImage.height))
        }.value

        if let image {
            cache.setObject(image, forKey: key, cost: Int(image.size.width * image.size.height) * 4)
        }
        return image
    }

    func fullImage(for url: URL) async -> NSImage? {
        await Task.detached(priority: .userInitiated) {
            NSImage(contentsOf: url)
        }.value
    }
}
struct WritingFrameCard: View {
    let frame: WritingFrame
    let sequenceNumber: Int
    let imageURL: URL
    let onOpenPreview: () -> Void
    let onToggleInclude: () -> Void
    let onDelete: () -> Void

    @State private var thumbnail: NSImage?

    private static let timeFormatter: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "MM-dd HH:mm:ss"
        return f
    }()

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ZStack(alignment: .topLeading) {
                Rectangle()
                    .fill(.quinary)
                    .aspectRatio(16.0 / 10.0, contentMode: .fit)
                    .overlay {
                        if let thumbnail {
                            Image(nsImage: thumbnail)
                                .resizable()
                                .aspectRatio(contentMode: .fit)
                        } else {
                            ProgressView().controlSize(.small)
                        }
                    }
                    .opacity(frame.isIncluded ? 1.0 : 0.45)
                    .onTapGesture(perform: onOpenPreview)

                HStack(spacing: 6) {
                    Text(String(format: "#%02d", sequenceNumber))
                        .font(.caption2.monospacedDigit().weight(.bold))
                        .foregroundStyle(.white)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 3)
                        .background(Color.black.opacity(0.68), in: Capsule())

                    if !frame.isIncluded {
                        Text(WritingProcessController.localized("Excluded", "未选"))
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.white)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 3)
                            .background(Color.black.opacity(0.72), in: Capsule())
                    }

                    Spacer()

                    Button(action: onToggleInclude) {
                        ZStack {
                            if frame.isIncluded {
                                Circle()
                                    .fill(Color.accentColor)
                                Circle()
                                    .strokeBorder(Color.white, lineWidth: 1.5)
                                Image(systemName: "checkmark")
                                    .font(.system(size: 11, weight: .bold))
                                    .foregroundStyle(.white)
                            } else {
                                Circle()
                                    .fill(Color.black.opacity(0.45))
                                Circle()
                                    .strokeBorder(Color.white.opacity(0.95), lineWidth: 2)
                            }
                        }
                        .frame(width: 22, height: 22)
                        .shadow(color: Color.black.opacity(0.28), radius: 2, y: 1)
                    }
                    .buttonStyle(.plain)
                }
                .padding(7)
            }

            HStack(spacing: 6) {
                Text(Self.timeFormatter.string(from: frame.capturedAt))
                    .font(.caption.monospacedDigit().weight(.medium))
                Spacer()
                Text("\(frame.width)×\(frame.height)")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
                Button(action: onDelete) {
                    Image(systemName: "trash")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(.red)
                }
                .buttonStyle(.plain)
                .help(WritingProcessController.localized("Delete Frame", "删除此截图"))
            }

            if !frame.note.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Text(frame.note)
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .fill(StudioSurface.group)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .stroke(frame.isIncluded ? Color.accentColor.opacity(0.7) : Color.secondary.opacity(0.18), lineWidth: frame.isIncluded ? 1.5 : 1)
        )
        .contextMenu {
            Button(WritingProcessController.localized("Inspect Full Size", "查看大图")) { onOpenPreview() }
            Button(frame.isIncluded
                ? WritingProcessController.localized("Exclude from Export", "取消选中")
                : WritingProcessController.localized("Include in Export", "选入导出")) {
                onToggleInclude()
            }
            Divider()
            Button(WritingProcessController.localized("Delete Frame", "删除此截图"), role: .destructive, action: onDelete)
        }
        .task(id: frame.id) {
            thumbnail = await WritingThumbnailCache.shared.thumbnail(for: imageURL)
        }
    }
}

struct WritingFrameLightboxSheet: View {
    let project: WritingProject
    @Binding var selectedFrameID: UUID?
    let storage: WritingProcessStorage
    let onToggleInclude: (UUID) -> Void
    let onSaveNote: (UUID, String) -> Void
    let onDelete: (UUID) -> Void

    @State private var fullImage: NSImage?
    @State private var noteDraft: String = ""
    @State private var isConfirmingDelete = false

    private var frames: [WritingFrame] { project.sortedFrames }
    private var currentIndex: Int? { frames.firstIndex { $0.id == selectedFrameID } }
    private var currentFrame: WritingFrame? { currentIndex.map { frames[$0] } }

    var body: some View {
        VStack(spacing: 12) {
            if let frame = currentFrame, let index = currentIndex {
                HStack {
                    Text(String(format: "#%02d / %d", index + 1, frames.count))
                        .font(.headline.monospacedDigit())
                    Text("·")
                    Text(frame.capturedAt.formatted(date: .abbreviated, time: .standard))
                        .foregroundStyle(.secondary)
                    Text("(\(frame.width)×\(frame.height), \(ByteCountFormatter.string(fromByteCount: frame.byteSize, countStyle: .file)))")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Spacer()

                    Button {
                        if index > 0 { selectedFrameID = frames[index - 1].id }
                    } label: {
                        Image(systemName: "chevron.left")
                    }
                    .disabled(index == 0)

                    Button {
                        if index + 1 < frames.count { selectedFrameID = frames[index + 1].id }
                    } label: {
                        Image(systemName: "chevron.right")
                    }
                    .disabled(index + 1 >= frames.count)

                    Button(WritingProcessController.localized("Done", "完成")) {
                        selectedFrameID = nil
                    }
                    .buttonStyle(.borderedProminent)
                }

                Rectangle()
                    .fill(Color.black.opacity(0.9))
                    .overlay {
                        if let fullImage {
                            Image(nsImage: fullImage)
                                .resizable()
                                .aspectRatio(contentMode: .fit)
                                .padding(6)
                        } else {
                            ProgressView()
                        }
                    }
                    .frame(minHeight: 420)

                HStack(spacing: 12) {
                    Toggle(WritingProcessController.localized("Include in Video & Storyboard", "加入导出清单"), isOn: Binding(
                        get: { frame.isIncluded },
                        set: { _ in onToggleInclude(frame.id) }
                    ))

                    TextField(WritingProcessController.localized("Optional milestone note (e.g. Outline, Draft Ch.2)...", "可选备注（如：列大纲、正文第二段、添加引用）..."), text: $noteDraft)
                        .textFieldStyle(.roundedBorder)

                    Button(WritingProcessController.localized("Save Note", "保存备注")) {
                        onSaveNote(frame.id, noteDraft)
                    }
                    .buttonStyle(.bordered)

                    Button(WritingProcessController.localized("Delete", "删除"), role: .destructive) {
                        isConfirmingDelete = true
                    }
                    .buttonStyle(.bordered)
                    .tint(.red)
                }
            }
        }
        .padding(18)
        .frame(minWidth: 820, minHeight: 580)
        .presentationBackground(StudioSurface.canvas)
        .alert(
            WritingProcessController.localized("Delete Screenshot?", "确认删除截图？"),
            isPresented: $isConfirmingDelete
        ) {
            Button(WritingProcessController.localized("Delete", "删除"), role: .destructive) {
                if let frame = currentFrame, let index = currentIndex {
                    let nextID: UUID? = index + 1 < frames.count
                        ? frames[index + 1].id
                        : (index > 0 ? frames[index - 1].id : nil)
                    onDelete(frame.id)
                    selectedFrameID = nextID
                }
            }
            Button(WritingProcessController.localized("Cancel", "取消"), role: .cancel) {}
        } message: {
            Text(WritingProcessController.localized(
                "The image file will be permanently removed, but its timestamp will remain recorded in the exported Storyboard audit trail.",
                "将永久删除这张截图，分镜仍会保留截图时间。"
            ))
        }
        .onAppear {
            noteDraft = currentFrame?.note ?? ""
        }
        .task(id: selectedFrameID) {
            fullImage = nil
            guard let frame = currentFrame else { return }
            noteDraft = frame.note
            let url = storage.frameURL(projectID: project.id, fileName: frame.fileName)
            fullImage = await WritingThumbnailCache.shared.fullImage(for: url)
        }
    }
}

#endif
