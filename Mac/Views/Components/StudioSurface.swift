import SwiftUI

/// Content is opaque so the desktop tint never becomes a document background.
/// Reserve glass for the navigation layer and interactive controls.
nonisolated enum StudioSurface: ShapeStyle {
    case canvas, group

    func resolve(in environment: EnvironmentValues) -> Color {
        let dark = environment.colorScheme == .dark
        switch self {
        case .canvas:
            return dark ? .black : .white
        case .group:
            let contrast = environment.colorSchemeContrast == .increased
            let shade: Double = dark ? (contrast ? 48 : 28) : (contrast ? 231 : 245)
            return Color(.sRGB, white: shade / 255)
        }
    }
}

struct ProjectSidebarSurface: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var solid
    @Environment(\.colorSchemeContrast) private var contrast

    @ViewBuilder func body(content: Content) -> some View {
        let outline = RoundedRectangle(cornerRadius: 23, style: .continuous)
        if #available(macOS 26, *), !solid, contrast == .standard {
            content.glassEffect(.regular, in: outline)
        } else {
            content.background(StudioSurface.group, in: outline)
                .overlay {
                    if contrast == .increased {
                        outline.strokeBorder(.secondary, lineWidth: 1).allowsHitTesting(false)
                    }
                }
        }
    }
}
