import AppKit
import ImageIO
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

nonisolated enum Product {
    static let name = "essay recording"
    static let tagline = L10n.text("Your work. Your process. Your proof.")
    static var version: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.3.4" }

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
            Text(Product.tagline).font(.system(size: compact ? 12 : 20, weight: .semibold)).tracking(-0.3)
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
            .accessibilityLabel(author.isEmpty ? L10n.text("Profile and About") : L10n.text("%@ · Profile", author))
            .help(author.isEmpty ? L10n.text("Set name and picture") : author)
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
    @State private var policies = false
    @State private var permissions = false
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
            } catch { self.error = L10n.text("This photo couldn’t be read. Choose another.") }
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
                    Button(L10n.text("Back")) { step -= 1 }
                        .controlSize(.large)
                } else {
                    Button(L10n.text("Skip")) { finish(save: false) }
                        .controlSize(.large)
                        .keyboardShortcut(.cancelAction)
                }
                if step < totalSteps - 1 {
                    Button(L10n.text("Continue")) { step += 1 }
                        .modifier(PrimaryRecordingButton())
                        .controlSize(.large)
                        .keyboardShortcut(.defaultAction)
                } else {
                    Button(L10n.text("Get Started")) { finish(save: true) }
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
                Text(L10n.text("Welcome to"))
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                Text(Product.name)
                    .font(.system(size: 34, weight: .bold))
                    .tracking(-0.8)
            }
            BrandLine(compact: false)
                .padding(.top, 4)
            Text(L10n.text("Version %@ · Your data stays on this device", Product.version))
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(.top, 6)
            Spacer()
        }
    }

    private var featuresStep: some View {
        VStack(spacing: 24) {
            Text(L10n.text("A record of your writing process"))
                .font(.system(size: 24, weight: .bold))
            VStack(alignment: .leading, spacing: 20) {
                feature("doc.on.doc", L10n.text("Files & Versions"), L10n.text("Link a folder and keep writing in place. Compare any two versions or restore a separate copy."))
                feature("clock.arrow.circlepath", L10n.text("Timeline by Session"), L10n.text("Review screenshots, file saves and references together. Repeated events are grouped."))
                feature("text.page", L10n.text("Process Report"), L10n.text("Choose what to share, hide sensitive text and preview every page before saving both PDFs."))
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
                Text(L10n.text("Choose a name (optional)"))
                    .font(.system(size: 24, weight: .bold))
                Text(L10n.text("For your local profile and an optional report byline. You can change it anytime."))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
            }
            AuthorBadge(image: selectedImage, symbol: selectedSymbol, diameter: 86)
                .padding(.top, 4)
            VStack(spacing: 12) {
                TextField(L10n.text("Name (optional)"), text: $draft)
                    .textFieldStyle(.roundedBorder)
                    .frame(maxWidth: 300)
                HStack(spacing: 12) {
                    ForEach(icons, id: \.self) { icon in
                        Button { selectedSymbol = icon; selectedImage = nil } label: {
                            Image(systemName: icon).frame(width: 24, height: 24)
                        }
                        .buttonStyle(.borderless)
                        .foregroundStyle(selectedImage == nil && icon == selectedSymbol ? Color.accentColor : .secondary)
                        .accessibilityLabel(L10n.text("Profile picture %@", icons.firstIndex(of: icon)! + 1))
                    }
                }
                HStack(spacing: 12) {
                    PhotosPicker(selection: $picked, matching: .images) {
                        Label(L10n.text("Photo Library"), systemImage: "photo").fixedSize()
                    }
                    Button(L10n.text("Choose File…"), action: pickFile)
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
            Text(L10n.text("You’re all set"))
                .font(.system(size: 26, weight: .bold))
            Text(L10n.text("Recording notice")).font(.callout).padding(.horizontal, 16)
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
                Text(L10n.text("Profile")).font(.title2.bold())
                Spacer()
                Text(Product.version).font(.callout.monospacedDigit()).foregroundStyle(.secondary)
            }
            HStack(spacing: 18) {
                AuthorBadge(image: selectedImage, symbol: selectedSymbol, diameter: 72)
                VStack(alignment: .leading, spacing: 10) {
                    TextField(L10n.text("Byline (optional)"), text: $draft).textFieldStyle(.roundedBorder)
                    HStack(spacing: 8) {
                        ForEach(icons, id: \.self) { icon in
                            Button { selectedSymbol = icon; selectedImage = nil } label: {
                                Image(systemName: icon).frame(width: 22, height: 22)
                            }.buttonStyle(.borderless)
                                .foregroundStyle(selectedImage == nil && icon == selectedSymbol ? Color.accentColor : .secondary)
                        }
                        Spacer()
                        PhotosPicker(selection: $picked, matching: .images) {
                            Label(L10n.text("Photo Library"), systemImage: "photo").fixedSize()
                        }
                        Button(L10n.text("Choose File…"), action: pickFile)
                    }.controlSize(.small).disabled(loading)
                }
            }
            if !error.isEmpty { Text(error).font(.caption).foregroundStyle(.red) }
            Divider()
            SoftwareUpdateSettings {
                // Only dismiss a pristine profile. Keep unfinished edits protected by the sheet.
                if !loading && draft == author && selectedSymbol == symbol && selectedImage == portrait {
                    dismiss()
                }
            }
            Divider()
            HStack {
                Button(L10n.text("Agreements")) { policies = true }.buttonStyle(.borderless)
                    .sheet(isPresented: $policies) { AgreementLibrary(gate: .shared) }
                Button(L10n.text("Permissions")) { permissions = true }.buttonStyle(.borderless)
                    .sheet(isPresented: $permissions) { PermissionGuide(manage: true) { permissions = false } }
                Spacer()
                Button(L10n.text("Cancel")) { finish(save: false) }.keyboardShortcut(.cancelAction)
                Button(L10n.text("Save")) { finish(save: true) }
                    .modifier(PrimaryRecordingButton()).keyboardShortcut(.defaultAction).disabled(loading)
            }
        }
        .padding(26)
        .frame(width: 548)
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
        catch { self.error = L10n.text("Choose a readable photo.") }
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
