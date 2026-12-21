import SwiftUI
import CryptoKit
import ImageIO
import UniformTypeIdentifiers

extension HistoryEngine {
    func chatPicture(_ folder: URL, picture: AIPicture) throws -> Data {
        if picture.crop == nil && picture.masks.isEmpty {
            return picture.id == 0 ? picture.data : try contents(folder, picture.id)
        }
        let preview = try request(folder, "ai-picture", picture).preview
        guard let bytes = Data(base64Encoded: preview) else { throw CocoaError(.fileReadCorruptFile) }
        return bytes
    }

    func chatThumbnail(_ folder: URL, frame: WritingFrame?, picture: AIPicture) throws -> CGImage {
        let data = try frame.map { try ProcessReport.frameBytes($0, folder: folder) } ?? chatPicture(folder, picture: picture)
        return try Self.decodeChatImage(data, maxDimension: 260)
    }

    nonisolated static func decodeChatImage(_ data: Data, maxDimension: Int) throws -> CGImage {
        guard data.count <= 64 * 1024 * 1024, let source = CGImageSourceCreateWithData(data as CFData, nil),
              let dimensions = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let w = dimensions[kCGImagePropertyPixelWidth] as? Int, let h = dimensions[kCGImagePropertyPixelHeight] as? Int,
              w > 0, h > 0, w <= 32768, h <= 32768, w * h <= 32_000_000,
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: maxDimension, kCGImageSourceShouldCacheImmediately: true
              ] as CFDictionary) else { throw ReportError(L10n.text("This picture is damaged or too large. Choose another.")) }
        return image
    }
    /// Normalize orientation once, before the student marks any areas.
    func prepareChatImage(_ data: Data) throws -> AIPicture {
        let image = try Self.decodeChatImage(data, maxDimension: 32768)
        let bytes = NSMutableData()
        guard let dest = CGImageDestinationCreateWithData(bytes, UTType.png.identifier as CFString, 1, nil) else { throw CocoaError(.fileWriteUnknown) }
        CGImageDestinationAddImage(dest, image, nil)
        guard CGImageDestinationFinalize(dest), bytes.length <= 24 * 1024 * 1024 else {
            throw ReportError(L10n.text("The edited screenshot exceeds 24 MB. Split it into smaller images first."))
        }
        return AIPicture(data: bytes as Data)
    }
    func prepareChatFile(_ url: URL, matching captures: Set<String> = []) throws -> AIPicture {
        let values = try url.resourceValues(forKeys: [.isSymbolicLinkKey,.isRegularFileKey,.fileSizeKey])
        guard values.isRegularFile == true, values.isSymbolicLink != true, (values.fileSize ?? 0) <= 64 * 1024 * 1024 else {
            throw ReportError(L10n.text("Choose a local image up to 64 MB."))
        }
        let data = try Data(contentsOf: url)
        var picture = try prepareChatImage(data)
        if !captures.isEmpty {
            let hash = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
            if captures.contains(hash) { picture.origin = hash }
        }
        return picture
    }
}

struct AIThumbnail: View {
    let folder: URL
    var frame: WritingFrame?
    var imageID: Int64 = 0
    var picture: AIPicture?
    @State private var image: CGImage?
    @State private var unavailable = false
    var body: some View {
        let item = picture ?? AIPicture(id: imageID)
        Group {
            if let image { Image(decorative: image, scale: 1).resizable().scaledToFit() }
            else if unavailable { Label(L10n.text("Picture unavailable"), systemImage: "exclamationmark.triangle").font(.caption) }
            else { ProgressView().controlSize(.small) }
        }
        .frame(width: 106, height: 70)
        .background(StudioSurface.group, in: .rect(cornerRadius: 6)).clipShape(.rect(cornerRadius: 6))
        .task(id: item) {
            image = nil; unavailable = false
            do {
                let cg = try await HistoryEngine.shared.chatThumbnail(folder, frame: frame, picture: item)
                if !Task.isCancelled { image = cg }
            } catch { if !Task.isCancelled { unavailable = true } }
        }
    }
}

struct AIChatCrop: View {
    let folder: URL
    let update: (AIPicture) -> Void
    @State var item: AIPicture
    @State private var picture: CGImage?
    @State private var tool = 0
    @State private var drag: CGRect?
    @State private var error = ""
    @State private var zoom: CGFloat = 1
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Picker(L10n.text("Edit"), selection: $tool) {
                    Text(L10n.text("Mask")).tag(0)
                    Text(L10n.text("Crop")).tag(1)
                }.pickerStyle(.segmented).frame(width: 175).labelsHidden()
                Button(L10n.text("Undo Mask")) { item.masks.removeLast() }.disabled(item.masks.isEmpty)
                Button(L10n.text("Reset Crop")) { item.crop = nil }.disabled(item.crop == nil)
                Spacer()
                Slider(value: $zoom, in: 1...5).frame(width: 100).accessibilityLabel(L10n.text("Zoom image"))
                Button(L10n.text("Cancel")) { dismiss() }.keyboardShortcut(.cancelAction)
                Button(L10n.text("Done")) { update(item); dismiss() }.modifier(PrimaryRecordingButton()).disabled(picture == nil)
            }
            Text(tool == 0 ? L10n.text("Drag over each area to hide it permanently in this copy only.") : L10n.text("Drag to select the area to keep. Gray areas will be removed."))
                .font(.callout).foregroundStyle(.secondary)
            if let picture {
                GeometryReader { geo in
                    let scale = min(geo.size.width / CGFloat(picture.width), geo.size.height / CGFloat(picture.height)) * zoom
                    let size = CGSize(width: CGFloat(picture.width) * scale, height: CGFloat(picture.height) * scale)
                    ScrollView([.vertical, .horizontal]) {
                        ZStack(alignment: .topLeading) {
                            Image(decorative: picture, scale: 1).resizable().frame(width: size.width, height: size.height)
                            Canvas { context, canvas in
                                func rect(_ r: [Double]) -> CGRect {
                                    CGRect(x: r[0] * canvas.width, y: r[1] * canvas.height,
                                           width: (r[2]-r[0]) * canvas.width, height: (r[3]-r[1]) * canvas.height)
                                }
                                for mask in item.masks { context.fill(Path(rect(mask)), with: .color(Color(white: 0.118))) }
                                if let crop = item.crop {
                                    var outside = Path(CGRect(origin: .zero, size: canvas))
                                    outside.addRect(rect(crop))
                                    context.fill(outside, with: .color(.gray.opacity(0.8)), style: FillStyle(eoFill: true))
                                    context.stroke(Path(rect(crop)), with: .color(.accentColor), lineWidth: 1.5)
                                }
                                if let drag {
                                    context.fill(Path(drag), with: .color(tool == 0 ? .black : .accentColor.opacity(0.2)))
                                    context.stroke(Path(drag), with: .color(.accentColor), lineWidth: 1.5)
                                }
                            }.frame(width: size.width, height: size.height)
                        }
                        .contentShape(.rect)
                        .gesture(DragGesture(minimumDistance: 2).onChanged { value in
                            let a = value.startLocation, b = value.location
                            drag = CGRect(x: min(a.x,b.x), y: min(a.y,b.y), width: abs(a.x-b.x), height: abs(a.y-b.y))
                                .intersection(CGRect(origin: .zero, size: size))
                        }.onEnded { _ in
                            defer { drag = nil }
                            guard let drag, drag.width > 1, drag.height > 1 else { return }
                            let edges: [Double] = [drag.minX/size.width, drag.minY/size.height, drag.maxX/size.width, drag.maxY/size.height]
                            if tool == 1 { item.crop = edges }
                            else if item.masks.count < 80 { item.masks.append(edges) }
                        })
                        .frame(minWidth: geo.size.width, minHeight: geo.size.height)
                    }
                }
            } else if !error.isEmpty { Text(error).foregroundStyle(.red) }
            else { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity) }
        }
        .padding(18).frame(minWidth: 670, idealWidth: 800, minHeight: 470, idealHeight: 585)
        .presentationBackground(StudioSurface.canvas)
        .task {
            do {
                var raw = item
                raw.crop = nil; raw.masks = []
                let bytes = try await HistoryEngine.shared.chatPicture(folder, picture: raw)
                picture = try HistoryEngine.decodeChatImage(bytes, maxDimension: 8192)
            } catch { self.error = error.localizedDescription }
        }
    }
}
