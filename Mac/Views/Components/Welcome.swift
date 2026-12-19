import AppKit
import ImageIO
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

nonisolated enum Product {
    static let name = "essay recording"
    static let english = "Your work. Your process. Your proof."
    static let chinese = "你的作品，你的过程，你的佐证。"
    static var version: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.3.0" }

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
            Text(Product.english).font(.system(size: compact ? 12 : 20, weight: .semibold)).tracking(-0.3)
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

/// Apple Setup Assistant style onboarding: one focused decision per screen.
/// When firstRun is false, shows a compact standalone profile settings sheet.
struct WelcomeView: View {
    let firstRun: Bool
    var didFinish: () -> Void = {}
    @Environment(\.dismiss) private var dismiss
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @AppStorage("local.author") private var author = ""
    @AppStorage("local.portrait") private var portrait: Data?
    @AppStorage("local.symbol") private var symbol = "person.fill"
    @State private var step = 0
    @State private var picked: PhotosPickerItem?
    @State private var draft = ""
    @State private var selectedImage: Data?
    @State private var selectedSymbol = "person.fill"
    @State private var loading = false
    @State private var error = ""
    private let icons = ["person.fill", "book.fill", "leaf.fill", "moon.stars.fill", "cat.fill", "pencil.tip"]
    private let totalSteps = 4

    var body: some View {
        ZStack {
            Rectangle().fill(StudioSurface.canvas).ignoresSafeArea()
            if firstRun {
                onboardingBody
            } else {
                profileSettingsBody
            }
        }
        .onAppear {
            draft = author
            selectedImage = portrait
            selectedSymbol = symbol
        }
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

    // MARK: - 4-Step Setup Assistant

    private var onboardingBody: some View {
        VStack(spacing: 0) {
            Group {
                switch step {
                case 0: welcomeStep
                case 1: featuresStep
                case 2: profileStep
                default: readyStep
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .padding(.horizontal, 44)
            .padding(.top, 38)
            .padding(.bottom, 22)
            .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: step)

            Divider()
            HStack(spacing: 12) {
                HStack(spacing: 7) {
                    ForEach(0..<totalSteps, id: \.self) { index in
                        Circle()
                            .fill(index == step ? Color.accentColor : Color.secondary.opacity(0.32))
                            .frame(width: 7, height: 7)
                    }
                }
                .accessibilityHidden(true)
                Spacer()
                if step > 0 {
                    Button("返回") { step -= 1 }
                        .controlSize(.large)
                } else {
                    Button("跳过") { finish(save: false) }
                        .controlSize(.large)
                        .keyboardShortcut(.cancelAction)
                }
                if step < totalSteps - 1 {
                    Button("继续") { step += 1 }
                        .modifier(PrimaryRecordingButton())
                        .controlSize(.large)
                        .keyboardShortcut(.defaultAction)
                } else {
                    Button("开始使用") { finish(save: true) }
                        .modifier(PrimaryRecordingButton())
                        .controlSize(.large)
                        .keyboardShortcut(.defaultAction)
                        .disabled(loading)
                }
            }
            .padding(.horizontal, 28)
            .padding(.vertical, 16)
        }
        .frame(width: 560, height: 470)
    }

    private var welcomeStep: some View {
        VStack(spacing: 18) {
            Spacer()
            Image(nsImage: NSApp.applicationIconImage)
                .resizable()
                .frame(width: 108, height: 108)
            VStack(spacing: 8) {
                Text("欢迎使用")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                Text(Product.name)
                    .font(.system(size: 34, weight: .bold))
                    .tracking(-0.8)
            }
            BrandLine(compact: false)
                .padding(.top, 4)
            Text("版本 \(Product.version) · 资料仅保存在此设备")
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(.top, 6)
            Spacer()
        }
    }

    private var featuresStep: some View {
        VStack(spacing: 24) {
            Text("为写作过程留下清晰记录")
                .font(.system(size: 24, weight: .bold))
            VStack(alignment: .leading, spacing: 20) {
                feature("doc.on.doc", "文件与版本", "关联写作文件夹，原件留在原处。随时对比任意两版并恢复为新副本。")
                feature("clock.arrow.circlepath", "聚合时间线", "按会话查看截图、文件保存与参考资料，自动合并重复记录。")
                feature("text.page", "过程报告", "自由选择要分享的内容，隐藏敏感文字，先逐页预览再导出 PDF。")
            }
            .padding(22)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(StudioSurface.group, in: .rect(cornerRadius: 20))
            Spacer(minLength: 0)
        }
    }

    private var profileStep: some View {
        VStack(spacing: 20) {
            VStack(spacing: 6) {
                Text("设置你的署名（选填）")
                    .font(.system(size: 24, weight: .bold))
                Text("仅用于本机识别和导出报告时的可选署名，随时可以修改。")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
            }
            AuthorBadge(image: selectedImage, symbol: selectedSymbol, diameter: 86)
                .padding(.top, 4)
            VStack(spacing: 12) {
                TextField("输入署名（选填）", text: $draft)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 300)
                HStack(spacing: 12) {
                    ForEach(icons, id: \.self) { icon in
                        Button { selectedSymbol = icon; selectedImage = nil } label: {
                            Image(systemName: icon).frame(width: 24, height: 24)
                        }
                        .buttonStyle(.borderless)
                        .foregroundStyle(selectedImage == nil && icon == selectedSymbol ? Color.accentColor : .secondary)
                        .accessibilityLabel("预设头像 \(icons.firstIndex(of: icon)! + 1)")
                    }
                }
                HStack(spacing: 12) {
                    PhotosPicker(selection: $picked, matching: .images) {
                        Label("照片图库", systemImage: "photo").fixedSize()
                    }
                    Button("选取文件…", action: pickFile)
                }
                .controlSize(.small)
                .disabled(loading)
            }
            if !error.isEmpty { Text(error).font(.caption).foregroundStyle(.red) }
            Spacer(minLength: 0)
        }
    }

    private var readyStep: some View {
        VStack(spacing: 20) {
            Spacer()
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 56))
                .foregroundStyle(Color.accentColor)
            Text("一切就绪")
                .font(.system(size: 26, weight: .bold))
            Text("继续在 Word、Pages 或 WPS 中写作。\n在左侧栏切换录制、时间线、文件与版本、资料库与导出。")
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
                .lineSpacing(5)
            Spacer()
        }
    }

    // MARK: - Standalone Profile Settings

    private var profileSettingsBody: some View {
        VStack(spacing: 20) {
            HStack {
                Text("个人资料").font(.title2.bold())
                Spacer()
                Text(Product.version).font(.callout.monospacedDigit()).foregroundStyle(.secondary)
            }
            HStack(spacing: 18) {
                AuthorBadge(image: selectedImage, symbol: selectedSymbol, diameter: 72)
                VStack(alignment: .leading, spacing: 10) {
                    TextField("署名（选填）", text: $draft).textFieldStyle(.roundedBorder)
                    HStack(spacing: 8) {
                        ForEach(icons, id: \.self) { icon in
                            Button { selectedSymbol = icon; selectedImage = nil } label: {
                                Image(systemName: icon).frame(width: 22, height: 22)
                            }.buttonStyle(.borderless)
                                .foregroundStyle(selectedImage == nil && icon == selectedSymbol ? Color.accentColor : .secondary)
                        }
                        Spacer()
                        PhotosPicker(selection: $picked, matching: .images) {
                            Label("照片图库", systemImage: "photo").fixedSize()
                        }
                        Button("选取文件…", action: pickFile)
                    }.controlSize(.small).disabled(loading)
                }
            }
            if !error.isEmpty { Text(error).font(.caption).foregroundStyle(.red) }
            HStack {
                Text("资料仅存于此设备。")
                    .font(.caption).foregroundStyle(.secondary)
                Spacer()
                Button("取消") { finish(save: false) }.keyboardShortcut(.cancelAction)
                Button("保存") { finish(save: true) }
                    .modifier(PrimaryRecordingButton()).keyboardShortcut(.defaultAction).disabled(loading)
            }
        }
        .padding(26)
        .frame(width: 490)
    }

    private func feature(_ symbol: String, _ title: String, _ detail: String) -> some View {
        HStack(alignment: .top, spacing: 14) {
            Image(systemName: symbol).font(.title2).foregroundStyle(.tint).frame(width: 30)
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.headline)
                Text(detail).foregroundStyle(.secondary).font(.callout).fixedSize(horizontal: false, vertical: true)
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
