import SwiftUI
import ScreenCaptureKit
import SafariServices

struct WindowChoice: Hashable, Identifiable {
    let id: CGWindowID
    let pid: pid_t
    let name: String
}

/// Keep the current recording scope unchanged until the user presses Apply.
struct CaptureDraft {
    var scope: Int
    var display: CGDirectDisplayID?
    var window: WindowChoice?
    var excluded: String
    var mask: Int
    var rect: CGRect
    var smart: Bool
    var seconds: Int
    var tools: AIConsent

    @MainActor init(_ controller: WritingProcessController, project: WritingProject) {
        scope = controller.scope
        display = controller.selectedDisplayID
        window = controller.windowChoice
        excluded = controller.blockedBundle
        mask = controller.mask
        rect = controller.customMask
        smart = controller.smart
        seconds = project.intervalSeconds
        tools = AIConsent.load(project.id)
    }

    @MainActor func canApply(_ controller: WritingProcessController) -> Bool {
        guard !controller.recordingState.isRecording, !controller.isCapturingFrame,
              (5...3600).contains(seconds) else { return false }
        switch scope {
        case 0: return controller.availableDisplays.contains { $0.id == display }
        case 1: return !controller.availableDisplays.isEmpty
        case 2: return window.map(controller.windowOptions.contains) == true
        default: return false
        }
    }

    @MainActor func apply(_ controller: WritingProcessController, project: WritingProject) {
        guard controller.activeProjectID == project.id, canApply(controller) else { return }
        controller.scope = scope
        controller.selectedDisplayID = display
        controller.windowChoice = window
        controller.blockedBundle = excluded
        controller.mask = mask
        controller.customMask = rect
        controller.smart = smart
        if seconds != project.intervalSeconds { controller.updateInterval(projectID: project.id, intervalSeconds: seconds) }
        if tools != AIConsent.load(project.id) { controller.configureAI(tools, for: project.id) }
    }
}

struct CaptureSettings: View {
    @Bindable var controller: WritingProcessController
    let project: WritingProject
    @State private var draft: CaptureDraft
    @State private var tab: Int
    @Environment(\.dismiss) private var dismiss

    init(controller: WritingProcessController, project: WritingProject, tools: Bool = false) {
        self.controller = controller
        self.project = project
        _draft = State(initialValue: CaptureDraft(controller, project: project))
        _tab = State(initialValue: tools ? 1 : 0)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(L10n.text("Recording settings")).font(.title2.bold())
            Picker(L10n.text("Recording settings"), selection: $tab) {
                Text(L10n.text("Capture area")).tag(0)
                Text(L10n.text("Apps and websites")).tag(1)
            }.labelsHidden().pickerStyle(.segmented)
            if tab == 0 { capture }
            else { RecordingToolSettings(consent: $draft.tools) }
            Divider()
            HStack(spacing: 10) {
                if controller.recordingState.isRecording { Text(L10n.text("Pause recording to change settings.")).font(.caption) }
                Spacer()
                Button(L10n.text("Cancel")) { dismiss() }.keyboardShortcut(.cancelAction)
                Button(L10n.text("Apply")) {
                    draft.apply(controller, project: project)
                    dismiss()
                }.keyboardShortcut(.defaultAction).modifier(PrimaryRecordingButton()).disabled(!draft.canApply(controller))
            }
        }.padding(20).frame(width: 530, height: 536)
            .presentationBackground(StudioSurface.canvas)
            .task { await refresh() }
    }

    private func refresh() async {
        await controller.refreshDisplays(includeWindows: true)
        if let window = draft.window, !controller.windowOptions.contains(window) { draft.window = nil }
        if draft.display == nil { draft.display = controller.selectedDisplayID }
    }

    private var capture: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 15) {
                Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 13) {
                    GridRow {
                        Text(L10n.text("Source"))
                        Picker(L10n.text("Source"), selection: $draft.scope) {
                            Text(L10n.text("Selected display")).tag(0)
                            Text(L10n.text("All displays")).tag(1)
                            Text(L10n.text("Specific window")).tag(2)
                        }.labelsHidden()
                    }
                    if draft.scope == 0 {
                        GridRow {
                            Text(L10n.text("Display"))
                            Picker(L10n.text("Display"), selection: $draft.display) {
                                if draft.display == nil || !controller.availableDisplays.contains(where: { $0.id == draft.display }) {
                                    Text(L10n.text("Choose Display")).tag(draft.display)
                                }
                                ForEach(controller.availableDisplays) { d in Text(d.name).tag(Optional(d.id)) }
                            }.labelsHidden()
                        }
                    }
                    if draft.scope == 2 {
                        GridRow {
                            Text(L10n.text("Window"))
                            HStack {
                                Picker(L10n.text("Window"), selection: $draft.window) {
                                    Text(L10n.text("Choose a Window…")).tag(WindowChoice?.none)
                                    ForEach(controller.windowOptions) { w in Text(w.name).tag(Optional(w)) }
                                }.labelsHidden()
                                refreshButton
                            }
                        }
                    } else {
                        GridRow {
                            Text(L10n.text("Excluded apps"))
                            HStack {
                                Picker(L10n.text("Excluded apps"), selection: $draft.excluded) {
                                    Text(L10n.text("None")).tag("")
                                    ForEach(controller.bundleOptions.keys.sorted(), id: \.self) { bundle in
                                        Text(controller.bundleOptions[bundle] ?? bundle).tag(bundle)
                                    }
                                }.labelsHidden()
                                refreshButton
                            }
                        }
                    }
                    GridRow {
                        Text(L10n.text("Interval"))
                        CaptureIntervalPicker(seconds: $draft.seconds).labelsHidden()
                    }
                    GridRow {
                        Text(L10n.text("Privacy mask"))
                        Picker(L10n.text("Privacy mask"), selection: $draft.mask) {
                            Text(L10n.text("No mask")).tag(0)
                            Text(L10n.text("Top 12%")).tag(1)
                            Text(L10n.text("Right 25%")).tag(2)
                            Text(L10n.text("Bottom 15%")).tag(3)
                            Text(L10n.text("Custom area")).tag(4)
                        }.labelsHidden()
                    }
                }
                if draft.mask == 4 {
                    MaskEditor(rect: $draft.rect)
                    Text(L10n.text("Drag to mask an area. Its size and position scale with the capture area.")).font(.caption).foregroundStyle(.secondary)
                }
                Divider()
                Toggle(L10n.text("Smart capture · Skip similar screenshots"), isOn: $draft.smart)
                Text(L10n.text("Screen pixels are read only during recording. Browsers are recorded; only password managers are excluded."))
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                if !controller.hasScreenPermission {
                    Button(L10n.text("Open Screen Recording settings")) { controller.openScreenRecordingSettings() }
                }
            }.padding(4)
        }
    }
    private var refreshButton: some View {
        Button { Task { await refresh() } } label: {
            Label(L10n.text("Refresh Windows"), systemImage: "arrow.clockwise").labelStyle(.iconOnly)
        }.help(L10n.text("Refresh Windows"))
    }
}

private struct RecordingToolSettings: View {
    @Binding var consent: AIConsent
    @State private var query = ""
    @State private var enabled: Bool?
    @State private var error = ""
    private static let identifier = "com.zhangchengze.essayrecording.activity"

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(enabled.map { $0 ? L10n.text("Safari extension on") : L10n.text("Safari extension off") } ?? L10n.text("Safari status unavailable"))
                    .font(.callout.weight(.medium))
                Spacer()
                Button(L10n.text("Safari Settings…")) {
                    SFSafariApplication.showPreferencesForExtension(withIdentifier: Self.identifier) { problem in
                        let failed = problem != nil
                        Task { @MainActor in
                            error = failed ? L10n.text("Open Safari Settings and choose Extensions.") : ""
                        }
                    }
                }
                Button(L10n.text("Browser Extension…")) {
                    if let url = Bundle.main.resourceURL?.appendingPathComponent("Browser"), FileManager.default.fileExists(atPath: url.path) {
                        NSWorkspace.shared.open(url)
                    } else { error = L10n.text("The browser extension isn’t included in this build.") }
                }
            }
            if !error.isEmpty { Text(error).font(.caption).foregroundStyle(.secondary) }
            Text(L10n.text("Site access is required separately. Only the active, permitted tab can report a tool. Turning off a tool stops its timer, not screen capture."))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            TextField(L10n.text("Search tools"), text: $query).textFieldStyle(.roundedBorder)
            List(AIToolCatalog.shared.tools.filter { query.isEmpty || $0.name.localizedCaseInsensitiveContains(query) }) { item in
                let manual = item.web == nil && item.mac == nil
                let sources = [item.mac == nil ? "" : L10n.text("Desktop"), item.web == nil ? "" : L10n.text("Web")].filter { !$0.isEmpty }
                HStack {
                    Text(item.name).fontWeight(.medium)
                    if item.category == "multi" { Text(L10n.text("Multipurpose")).font(.caption).foregroundStyle(.secondary) }
                    Spacer()
                    Text(manual ? L10n.text("Manual") : sources.joined(separator: " · ")).foregroundStyle(.secondary)
                    if !manual {
                        Toggle(item.name, isOn: Binding(get: { !consent.excluded.contains(item.name) }, set: { value in
                            if value { consent.excluded.remove(item.name) } else { consent.excluded.insert(item.name) }
                        })).labelsHidden()
                    }
                }.padding(.vertical, 4)
            }.listStyle(.inset).scrollContentBackground(.hidden)
        }.onAppear(perform: checkSafari)
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in checkSafari() }
    }

    private func checkSafari() {
        SFSafariExtensionManager.getStateOfSafariExtension(withIdentifier: Self.identifier) { state, _ in
            let value = state?.isEnabled
            Task { @MainActor in enabled = value }
        }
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
