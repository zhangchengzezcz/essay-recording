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
        let t = WritingProcessController.localized
        Picker(t("Interval", "截图间隔"), selection: Binding(
            get: { seconds },
            set: { value in
                if value == 0 {
                    draft = String(seconds)
                    editing = true
                } else { seconds = value }
            }
        )) {
            ForEach(WritingProject.allowedIntervals, id: \.self) { value in
                Text(value < 60 ? t("30 seconds", "30 秒") : t("\(value/60) min", "\(value/60) 分钟")).tag(value)
            }
            if !WritingProject.allowedIntervals.contains(seconds) {
                Text(t("\(seconds) seconds", "\(seconds) 秒")).tag(seconds)
            }
            Divider()
            Text(t("Custom…", "自定义…")).tag(0)
        }
        .popover(isPresented: $editing) {
            VStack(alignment: .leading, spacing: 14) {
                Text(t("Custom capture interval", "自定义截图间隔")).font(.headline)
                HStack {
                    TextField("5–3600", text: $draft).frame(width: 90)
                    Text(t("seconds (5–3600)", "秒（5–3600）"))
                }
                HStack {
                    Spacer()
                    Button(t("Cancel", "取消")) { editing = false }.keyboardShortcut(.cancelAction)
                    Button(t("Apply", "应用")) {
                        if let valid { seconds = valid; editing = false }
                    }.keyboardShortcut(.defaultAction).disabled(valid == nil)
                }
            }.padding(18)
        }
    }
}
