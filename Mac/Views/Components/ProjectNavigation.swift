import AppKit
import SwiftUI

// Keep the native control alive across project updates and recording ticks.
// AppKit owns the selection indicator and its tracking animation.
@available(macOS 27, *)
private struct NativeProjectSegments: NSViewRepresentable {
    @Binding var selection: Int
    let labels: [String]
    let title: String
    @Environment(\.isEnabled) private var enabled

    func makeCoordinator() -> Coordinator { Coordinator($selection) }

    func makeNSView(context: Context) -> NSSegmentedControl {
        let view = ProjectTabControl()
        view.role = .tabs
        view.borderShape = .capsule
        view.segmentStyle = .automatic
        view.trackingMode = .selectOne
        view.controlSize = .large
        view.segmentDistribution = .fillEqually
        view.target = context.coordinator
        view.action = #selector(Coordinator.choose(_:))
        view.setContentHuggingPriority(.defaultLow, for: .horizontal)
        updateNSView(view, context: context)
        return view
    }

    func updateNSView(_ view: NSSegmentedControl, context: Context) {
        let coordinator = context.coordinator
        coordinator.selection = $selection
        if coordinator.labels != labels || coordinator.title != title {
            coordinator.labels = labels
            coordinator.title = title
            if view.segmentCount != labels.count { view.segmentCount = labels.count }
            for (index, label) in labels.enumerated() {
                view.setLabel(label, forSegment: index)
                view.setToolTip(label, forSegment: index)
            }
            view.setAccessibilityLabel(title)
        }
        if view.isEnabled != enabled { view.isEnabled = enabled }
        if view.selectedSegment != selection { view.selectedSegment = selection }
    }

    @MainActor final class Coordinator: NSObject {
        var selection: Binding<Int>
        var labels: [String] = []
        var title = ""
        init(_ selection: Binding<Int>) { self.selection = selection }
        @objc func choose(_ sender: NSSegmentedControl) {
            guard sender.isEnabled, labels.indices.contains(sender.selectedSegment),
                  selection.wrappedValue != sender.selectedSegment else { return }
            selection.wrappedValue = sender.selectedSegment
        }
    }
}

// AppKit handles clicks and press-drag tracking. Consume horizontal trackpad
// gestures only while the pointer is over the tabs. Ignore momentum after a switch.
private final class ProjectTabControl: NSSegmentedControl {
    private var travel: CGFloat = 0
    private var switched = false
    private var lastTime: TimeInterval = 0

    override func scrollWheel(with event: NSEvent) {
        guard isEnabled, abs(event.scrollingDeltaX) > abs(event.scrollingDeltaY) else {
            super.scrollWheel(with: event)
            return
        }
        guard event.momentumPhase.isEmpty else { return }
        if event.phase.contains(.began) || event.timestamp - lastTime > 0.22 {
            travel = 0
            switched = false
        }
        lastTime = event.timestamp
        guard !switched else { return }
        travel += event.scrollingDeltaX * (event.hasPreciseScrollingDeltas ? 1 : 32)
        guard abs(travel) >= 28 else { return }
        let direction = userInterfaceLayoutDirection == .rightToLeft ? -1 : 1
        let destination = selectedSegment + (travel < 0 ? direction : -direction)
        guard (0..<segmentCount).contains(destination) else { return }
        switched = true
        selectedSegment = destination
        sendAction(action, to: target)
    }
}

struct ProjectNavigation: View {
    @Binding var selection: Int
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Namespace private var glass

    private var labels: [String] {
        let t = WritingProcessController.localized
        return [t("Capture", "录制"), t("Timeline", "时间线"), t("Workspace", "工作空间"), t("Research", "资料")]
    }

    private var title: String { WritingProcessController.localized("Project sections", "项目页面") }

    @ViewBuilder var body: some View {
        if #available(macOS 26, *) {
            if #available(macOS 27, *) {
                NativeProjectSegments(selection: $selection, labels: labels, title: title)
                    .controlSize(.large)
                    .frame(width: 428, height: 38)
            } else {
                glassTabs
            }
        } else { fallback }
    }

    @available(macOS 26, *)
    @ViewBuilder private var glassTabs: some View {
        if !reduceTransparency {
            GlassEffectContainer(spacing: 0) {
                HStack(spacing: 0) {
                    ForEach(labels.indices, id: \.self) { index in
                        Button {
                            selection = index
                        } label: {
                            Text(labels[index]).font(.body.weight(selection == index ? .semibold : .regular))
                                .frame(width: 107, height: 38).contentShape(.capsule)
                                .background {
                                    if selection == index {
                                        Capsule().fill(.clear)
                                            .glassEffect(.regular.interactive(), in: .capsule)
                                            .glassEffectID("selection", in: glass)
                                    }
                                }
                        }
                        .buttonStyle(.plain)
                        .accessibilityAddTraits(selection == index ? .isSelected : [])
                    }
                }
                .animation(reduceMotion ? nil : .smooth(duration: 0.25), value: selection)
            }
            .background(.bar, in: .capsule)
        } else { fallback }
    }

    private var fallback: some View {
        Picker(title, selection: $selection) {
            ForEach(labels.indices, id: \.self) { Text(labels[$0]).tag($0) }
        }
        .labelsHidden().pickerStyle(.segmented).controlSize(.large).frame(width: 428)
    }
}
