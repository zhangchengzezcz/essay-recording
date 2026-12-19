#if os(macOS)
import AppKit
import Foundation
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

struct NewWritingProjectSheet: View {
    let onCreate: (String, Int) -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var title: String = ""
    @State private var intervalSeconds: Int = 60

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(WritingProcessController.localized("New Writing Project", "新建写作项目"))
                .font(.title3.weight(.bold))

            TextField(WritingProcessController.localized("Project name (e.g. Physics essay)", "项目名称（例如：物理论文）"), text: $title)
                .textFieldStyle(.roundedBorder)

            CaptureIntervalPicker(seconds: $intervalSeconds)

            HStack {
                Spacer()
                Button(WritingProcessController.localized("Cancel", "取消")) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(WritingProcessController.localized("Create", "创建")) {
                    onCreate(title, intervalSeconds)
                    dismiss()
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
                .disabled(title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(20)
        .frame(width: 460)
        .presentationBackground(StudioSurface.canvas)
    }
}

struct RenameWritingProjectSheet: View {
    let project: WritingProject
    let onSave: (String) -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var title: String = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(WritingProcessController.localized("Rename Project", "重命名写作项目"))
                .font(.headline)
            TextField("", text: $title)
                .textFieldStyle(.roundedBorder)
            HStack {
                Spacer()
                Button(WritingProcessController.localized("Cancel", "取消")) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(WritingProcessController.localized("Save", "保存")) {
                    onSave(title)
                    dismiss()
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
                .disabled(title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(20)
        .frame(width: 380)
        .presentationBackground(StudioSurface.canvas)
        .onAppear { title = project.title }
    }
}

#endif
