import SwiftUI

struct CaptureIntervalPicker: View {
    @Binding var seconds: Int
    @State private var editing = false
    @State private var draft = ""

    private var valid: Int? {
        guard let value = Int(draft), (5...3600).contains(value) else { return nil }
        return value
    }

    var body: some View {
        Picker(L10n.text("Interval"), selection: Binding(
            get: { seconds },
            set: { value in
                if value == 0 {
                    draft = String(seconds)
                    editing = true
                } else { seconds = value }
            }
        )) {
            ForEach(WritingProject.allowedIntervals, id: \.self) { value in
                Text(value < 60 ? L10n.text("30 seconds") : L10n.text("%@ mins", value/60)).tag(value)
            }
            if !WritingProject.allowedIntervals.contains(seconds) {
                Text(L10n.text("%@ sec", seconds)).tag(seconds)
            }
            Divider()
            Text(L10n.text("Custom…")).tag(0)
        }
        .popover(isPresented: $editing) {
            VStack(alignment: .leading, spacing: 14) {
                Text(L10n.text("Custom capture interval")).font(.headline)
                HStack {
                    TextField("5–3600", text: $draft).frame(width: 90)
                    Text(L10n.text("seconds (5–3600)"))
                }
                HStack {
                    Spacer()
                    Button(L10n.text("Cancel")) { editing = false }.keyboardShortcut(.cancelAction)
                    Button(L10n.text("Apply")) {
                        if let valid { seconds = valid; editing = false }
                    }.keyboardShortcut(.defaultAction).disabled(valid == nil)
                }
            }.padding(18)
        }
    }
}
