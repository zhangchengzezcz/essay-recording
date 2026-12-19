import AppKit
import ImageIO
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

nonisolated enum Product {
    static let name = "essay recording"
    static let english = "Your work. Your process. Your proof."
    static let chinese = "你的作品，你的过程，你的佐证。"
    static var version: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.2.0" }

    // Decode only the selected photo, downsample it and discard metadata before saving.
    static func profileImage(_ data: Data) throws -> Data {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil),
              let photo = CGImageSourceCreateThumbnailAtIndex(src, 0, [
                  kCGImageSourceCreateThumbnailFromImageAlways: true,
                  kCGImageSourceCreateThumbnailWithTransform: true,
                  kCGImageSourceThumbnailMaxPixelSize: 720
              ] as CFDictionary) else { throw CocoaError(.fileReadCorruptFile) }
        let edge = min(photo.width, photo.height)
        let area = CGRect(x: (photo.width-edge)/2, y: (photo.height-edge)/2, width: edge, height: edge)
        let result = NSMutableData()
        guard let square = photo.cropping(to: area),
              let context = CGContext(data: nil, width: 256, height: 256, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue),
              let dest = CGImageDestinationCreateWithData(result, UTType.jpeg.identifier as CFString, 1, nil) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        context.interpolationQuality = .high
        context.draw(square, in: CGRect(x: 0, y: 0, width: 256, height: 256))
        guard let image = context.makeImage() else { throw CocoaError(.fileReadCorruptFile) }
        CGImageDestinationAddImage(dest, image, [kCGImageDestinationLossyCompressionQuality: 0.88] as CFDictionary)
        guard CGImageDestinationFinalize(dest) else { throw CocoaError(.fileWriteUnknown) }
        return result as Data
    }
}

struct StudioBackdrop: View {
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceTransparency) private var solid
    var body: some View {
        let paper = scheme == .dark
            ? Color(.sRGB, red: 0.09, green: 0.14, blue: 0.21)
            : Color(.sRGB, red: 233/255, green: 241/255, blue: 253/255)
        (solid ? Color(nsColor: .windowBackgroundColor) : paper).ignoresSafeArea()
    }
}

struct FloatingSurface: ViewModifier {
    var radius: CGFloat
    @Environment(\.accessibilityReduceTransparency) private var solid
    @ViewBuilder func body(content: Content) -> some View {
        if solid {
            content.background(Color(nsColor: .controlBackgroundColor), in: .rect(cornerRadius: radius))
        } else if #available(macOS 26, *) {
            content.glassEffect(.regular, in: .rect(cornerRadius: radius))
        } else {
            content.background(.regularMaterial, in: .rect(cornerRadius: radius))
                .overlay(RoundedRectangle(cornerRadius: radius).stroke(.quaternary, lineWidth: 0.6).allowsHitTesting(false))
        }
    }
}

struct QuietControl: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var solid
    @ViewBuilder func body(content: Content) -> some View {
        if #available(macOS 26, *), !solid { content.buttonStyle(.glass) }
        else { content.buttonStyle(.bordered) }
    }
}

struct BrandLine: View {
    var compact = false
    var body: some View {
        VStack(spacing: compact ? 4 : 6) {
            Text(Product.english).font(.system(size: compact ? 12 : 21, weight: .semibold)).tracking(-0.3)
            Text(Product.chinese).font(compact ? .caption : .body).foregroundStyle(.secondary)
        }.minimumScaleFactor(0.85).lineLimit(1)
    }
}

struct AuthorBadge: View {
    var image: Data?
    var symbol: String
    var diameter: CGFloat
    var body: some View {
        ZStack {
            if let image, let ns = NSImage(data: image) {
                Image(nsImage: ns).resizable().scaledToFill()
            } else {
                Circle().fill(Color.blue)
                Image(systemName: symbol).font(.system(size: diameter * 0.45, weight: .medium)).foregroundStyle(.white)
            }
        }
        .frame(width: diameter, height: diameter).clipShape(.circle)
        .overlay(Circle().strokeBorder(.white.opacity(0.48), lineWidth: 1))
        .accessibilityHidden(true)
    }
}

struct ProfileButton: View {
    @AppStorage("local.author") private var author = ""
    @AppStorage("local.symbol") private var symbol = "person.fill"
    @AppStorage("local.portrait") private var portrait: Data?
    @State private var settings = false
    var body: some View {
        Button { settings = true } label: {
            AuthorBadge(image: portrait, symbol: symbol, diameter: 32).contentShape(.circle)
        }.buttonStyle(.plain)
            .accessibilityLabel(author.isEmpty ? "个人资料与版本信息" : "\(author) · 个人资料")
            .help(author.isEmpty ? "设置署名与头像" : author)
            .sheet(isPresented: $settings) { WelcomeView(firstRun: false) }
    }
}

struct WelcomeView: View {
    let firstRun: Bool
    var didFinish: () -> Void = {}
    @Environment(\.dismiss) private var dismiss
    @AppStorage("local.author") private var author = ""
    @AppStorage("local.portrait") private var portrait: Data?
    @AppStorage("local.symbol") private var symbol = "person.fill"
    @State private var picked: PhotosPickerItem?
    @State private var draft = ""
    @State private var selectedImage: Data?
    @State private var selectedSymbol = "person.fill"
    @State private var loading = false
    @State private var error = ""
    private let icons = ["person.fill", "book.fill", "leaf.fill", "moon.stars.fill", "cat.fill", "pencil.tip"]

    var body: some View {
        ZStack {
            StudioBackdrop()
            VStack(spacing: 20) {
                HStack(spacing: 14) {
                    Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 72, height: 72)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(firstRun ? "欢迎使用" : "个人资料").font(.subheadline).foregroundStyle(.secondary)
                        Text(Product.name).font(.system(size: 29, weight: .bold)).tracking(-0.7)
                    }
                    Spacer()
                    Text(Product.version).font(.body.monospacedDigit()).foregroundStyle(.secondary)
                }
                VStack(alignment: .leading, spacing: 16) {
                    Text("本次更新").font(.headline)
                    feature("doc.on.doc", "文件版本", "关联写作文件夹，对比任意两版，恢复为新副本。")
                    feature("clock.arrow.circlepath", "创作时间线", "把截图、保存记录和参考资料放在同一条时间线上。")
                    feature("text.page", "分享过程", "选择公开内容，先预览再导出 PDF。")
                }.padding(20).frame(maxWidth: .infinity, alignment: .leading).modifier(FloatingSurface(radius: 22))
                HStack(spacing: 18) {
                    AuthorBadge(image: selectedImage, symbol: selectedSymbol, diameter: 68)
                    VStack(alignment: .leading, spacing: 9) {
                        TextField("署名（选填）", text: $draft).textFieldStyle(.roundedBorder)
                        HStack(spacing: 8) {
                            ForEach(icons, id: \.self) { icon in
                                Button { selectedSymbol = icon; selectedImage = nil } label: {
                                    Image(systemName: icon).frame(width: 20, height: 20)
                                }.buttonStyle(.borderless)
                                    .foregroundStyle(selectedImage == nil && icon == selectedSymbol ? Color.accentColor : .secondary)
                                    .accessibilityLabel("预设头像 \(icons.firstIndex(of: icon)! + 1)")
                            }
                            Spacer()
                            PhotosPicker(selection: $picked, matching: .images) {
                                Label("照片图库", systemImage: "photo").fixedSize()
                            }
                            Button("选取文件…", action: pickFile)
                        }.controlSize(.small).disabled(loading)
                    }
                }.padding(.horizontal, 4)
                if !error.isEmpty { Text(error).font(.caption).foregroundStyle(.red) }
                BrandLine()
                HStack {
                    Text("资料仅存于此设备，报告署名可单独选择。")
                        .font(.caption).foregroundStyle(.secondary)
                    Spacer()
                    Button(firstRun ? "跳过" : "取消") { finish(save: false) }.keyboardShortcut(.cancelAction)
                    Button(firstRun ? "开始使用" : "保存") { finish(save: true) }
                        .modifier(PrimaryRecordingButton()).keyboardShortcut(.defaultAction).disabled(loading)
                }
            }.padding(28)
        }.frame(width: 562)
        .onAppear { draft = author; selectedImage = portrait; selectedSymbol = symbol }
        .task(id: picked) {
            guard let picked else { return }
            loading = true
            defer { loading = false }
            do {
                guard let data = try await picked.loadTransferable(type: Data.self), !Task.isCancelled else { return }
                selectedImage = try Product.profileImage(data)
                error = ""
            } catch { self.error = "这张照片无法读取，请重新选择。" }
        }
    }

    private func feature(_ symbol: String, _ title: String, _ detail: String) -> some View {
        HStack(spacing: 12) {
            Image(systemName: symbol).font(.title2).foregroundStyle(.tint).frame(width: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).fontWeight(.semibold)
                Text(detail).foregroundStyle(.secondary).font(.callout)
            }
        }
    }

    private func pickFile() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.image]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do { selectedImage = try Product.profileImage(Data(contentsOf: url, options: .mappedIfSafe)); error = "" }
        catch { self.error = "请选择一张可读取的照片。" }
    }

    private func finish(save: Bool) {
        if save {
            author = String(draft.trimmingCharacters(in: .whitespacesAndNewlines).prefix(64))
            portrait = selectedImage
            symbol = selectedSymbol
        }
        didFinish()
        dismiss()
    }
}
