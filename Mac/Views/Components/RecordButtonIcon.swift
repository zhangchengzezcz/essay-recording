import SwiftUI

struct RecordButtonIcon: View {
    var size: CGFloat = 18

    var body: some View {
        ZStack {
            Circle().fill(.white)
            Circle().fill(Color(.sRGB, red: 23/255, green: 61/255, blue: 138/255))
                .scaleEffect(52.0 / 58.0)
            Circle().fill(.white)
                .scaleEffect(42.0 / 58.0)
            Circle().fill(Color(.sRGB, red: 1, green: 59/255, blue: 48/255))
                .scaleEffect(34.0 / 58.0)
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

struct PrimaryRecordingButton: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) var reduceTransparency
    @ViewBuilder func body(content: Content) -> some View {
        if #available(macOS 26, *), !reduceTransparency {
            content.buttonStyle(.glassProminent).tint(Color.accentColor)
        } else {
            content.buttonStyle(.borderedProminent)
        }
    }
}
