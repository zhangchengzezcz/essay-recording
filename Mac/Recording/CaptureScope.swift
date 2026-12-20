import SwiftUI
import ScreenCaptureKit

struct WindowChoice: Hashable, Identifiable {
    let id: CGWindowID
    let pid: pid_t
    let name: String
}

struct CaptureOptions: View {
    @Bindable var controller: WritingProcessController
    @State private var open = false
    @State private var page = 0
    var body: some View {
        Button { open = true } label: {
            Label(L10n.text("Capture Options"), systemImage: "slider.horizontal.3").labelStyle(.iconOnly)
        }.help(L10n.text("Capture area, smart capture and privacy"))
        .popover(isPresented: $open) {
            VStack(alignment: .leading, spacing: 14) {
                Text(L10n.text("Capture area")).font(.headline)
                Picker(L10n.text("Source"), selection: $controller.scope) {
                    Text(L10n.text("Selected display")).tag(0)
                    Text(L10n.text("All displays")).tag(1)
                    Text(L10n.text("Specific window")).tag(2)
                }.pickerStyle(.segmented).labelsHidden()
                if controller.scope == 2 {
                    Picker(L10n.text("Window"), selection: $controller.windowChoice) {
                        Text(L10n.text("Choose a Window…")).tag(WindowChoice?.none)
                        ForEach(controller.windowOptions) { window in
                            Text(window.name).tag(Optional(window))
                        }
                    }
                    Button(L10n.text("Refresh Windows")) { Task { await controller.refreshDisplays(includeWindows: true) } }
                } else {
                    Picker(L10n.text("Excluded apps"), selection: $controller.blockedBundle) {
                        Text(L10n.text("None")).tag("")
                        ForEach(controller.bundleOptions.keys.sorted(), id: \.self) { bundle in
                            Text(controller.bundleOptions[bundle] ?? bundle).tag(bundle)
                        }
                    }
                }
                Picker(L10n.text("Privacy mask"), selection: $controller.mask) {
                    Text(L10n.text("No mask")).tag(0)
                    Text(L10n.text("Top 12%")).tag(1)
                    Text(L10n.text("Right 25%")).tag(2)
                    Text(L10n.text("Bottom 15%")).tag(3)
                    Text(L10n.text("Custom area")).tag(4)
                }
                if controller.mask == 4 {
                    MaskEditor(rect: $controller.customMask)
                    Text(L10n.text("Drag to mask an area. Its size and position scale with the capture area.")).font(.caption).foregroundStyle(.secondary)
                }
                HStack {
                    Button(L10n.text("Preview Capture Area")) {
                        page = 0
                        Task { await controller.previewCapture() }
                    }.disabled(controller.isCapturingFrame || controller.recordingState.isActive)
                    if controller.isCapturingFrame { ProgressView().controlSize(.small) }
                    Spacer()
                    if controller.previewImages.count > 1 {
                        Stepper(L10n.text("Screen %@", page + 1), value: $page, in: 0...(controller.previewImages.count - 1))
                    }
                }
                if controller.previewImages.indices.contains(page) {
                    Image(decorative: controller.previewImages[page], scale: 1)
                        .resizable().scaledToFit().frame(maxWidth: .infinity, maxHeight: 175).clipShape(.rect(cornerRadius: 9))
                    Text(L10n.text("Previews aren’t saved.")).font(.caption).foregroundStyle(.secondary)
                }
                Divider()
                Toggle(L10n.text("Count keyboard and mouse activity"), isOn: $controller.trackInput)
                Toggle(L10n.text("Smart capture · Skip similar screenshots"), isOn: $controller.smart)
                Text(L10n.text("Screens are checked at the chosen interval. Capture Now always saves a screenshot.")).font(.caption).foregroundStyle(.secondary)
            }.padding(20).frame(width: 380)
                .task { await controller.refreshDisplays(includeWindows: true) }
                .onDisappear { controller.previewImages.removeAll() }
                .onChange(of: controller.mask) { controller.previewImages.removeAll() }
                .onChange(of: controller.customMask) { controller.previewImages.removeAll() }
                .onChange(of: controller.scope) { controller.previewImages.removeAll() }
                .onChange(of: controller.windowChoice) { controller.previewImages.removeAll() }
                .onChange(of: controller.blockedBundle) { controller.previewImages.removeAll() }
                .disabled(controller.isCapturingFrame)
        }
        .disabled(controller.recordingState.isRecording || controller.filesOnly)
    }
}

private struct MaskEditor: View {
    @Binding var rect: CGRect
    var body: some View {
        GeometryReader { area in
            let w = max(area.size.width, 1)
            let h = max(area.size.height, 1)
            ZStack(alignment: .topLeading) {
                RoundedRectangle(cornerRadius: 8).fill(StudioSurface.group)
                Image(systemName: "rectangle.inset.filled").foregroundStyle(.tertiary)
                    .frame(width: w, height: h)
                Rectangle().fill(.black.opacity(0.82))
                    .overlay(Rectangle().strokeBorder(Color.accentColor, lineWidth: 2))
                    .frame(width: w * rect.width, height: h * rect.height)
                    .offset(x: w * rect.minX, y: h * rect.minY)
            }
            .contentShape(.rect)
            .gesture(DragGesture(minimumDistance: 2).onChanged { drag in
                let x1 = min(max(drag.startLocation.x / w, 0), 1), x2 = min(max(drag.location.x / w, 0), 1)
                let y1 = min(max(drag.startLocation.y / h, 0), 1), y2 = min(max(drag.location.y / h, 0), 1)
                if abs(x1 - x2) > 0.01 && abs(y1 - y2) > 0.01 {
                    rect = CGRect(x: min(x1,x2), y: min(y1,y2), width: abs(x1-x2), height: abs(y1-y2))
                }
            })
        }.frame(height: 100)
        HStack {
            ForEach(0..<4, id: \.self) { index in
                let values = [rect.minX, rect.minY, rect.width, rect.height]
                let titles = [L10n.text("Left"), L10n.text("Top"), L10n.text("Width"), L10n.text("Height")]
                Stepper("\(titles[index]) \(Int((values[index] * 100).rounded()))%", value: Binding(get: {
                    Int((values[index] * 100).rounded())
                }, set: { value in
                    let n = CGFloat(value) / 100
                    switch index {
                    case 0: rect.origin.x = min(n, 1 - rect.width)
                    case 1: rect.origin.y = min(n, 1 - rect.height)
                    case 2: rect.size.width = min(n, 1 - rect.minX)
                    default: rect.size.height = min(n, 1 - rect.minY)
                    }
                }), in: (index > 1 ? 1 : 0)...100)
            }
        }.font(.caption.monospacedDigit()).controlSize(.small)
    }
}

nonisolated enum CapturePixels {
    static func redacted(_ image: CGImage, mask: Int, custom: CGRect = .zero) throws -> CGImage {
        guard mask != 0 else { return image }
        let w = image.width, h = image.height
        guard let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { throw CocoaError(.fileWriteUnknown) }
        ctx.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
        ctx.setFillColor(CGColor(gray: 0, alpha: 1))
        let rect: CGRect
        switch mask {
        case 1: rect = CGRect(x: 0, y: h * 88 / 100, width: w, height: h)
        case 2: rect = CGRect(x: w * 3 / 4, y: 0, width: w, height: h)
        case 3: rect = CGRect(x: 0, y: 0, width: w, height: (h * 15 + 99) / 100)
        case 4:
            guard custom.width > 0, custom.height > 0, custom.minX >= 0, custom.minY >= 0,
                  custom.maxX <= 1.000001, custom.maxY <= 1.000001 else { throw CocoaError(.fileWriteUnknown) }
            rect = CGRect(x: custom.minX * CGFloat(w), y: (1 - custom.maxY) * CGFloat(h),
                          width: custom.width * CGFloat(w), height: custom.height * CGFloat(h)).integral
        default: throw CocoaError(.fileWriteUnknown)
        }
        ctx.fill(rect)
        guard let result = ctx.makeImage() else { throw CocoaError(.fileWriteUnknown) }
        return result
    }

    static func sample(_ image: CGImage) -> [UInt8] {
        guard let ctx = CGContext(data: nil, width: 96, height: 54, bitsPerComponent: 8, bytesPerRow: 96, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return [] }
        ctx.interpolationQuality = .medium
        ctx.draw(image, in: CGRect(x: 0, y: 0, width: 96, height: 54))
        guard let data = ctx.data else { return [] }
        return Array(UnsafeBufferPointer(start: data.assumingMemoryBound(to: UInt8.self), count: 96 * 54))
    }

    static func similar(_ a: [UInt8], _ b: [UInt8]) -> Bool {
        guard !a.isEmpty, a.count == b.count else { return false }
        return zip(a,b).filter { abs(Int($0) - Int($1)) > 6 }.count < 4
    }
}
