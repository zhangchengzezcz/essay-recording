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
            Text(L10n.text("New Writing Project"))
                .font(.title3.weight(.bold))

            TextField(L10n.text("Project name (e.g. Physics essay)"), text: $title)
                .textFieldStyle(.roundedBorder)

            CaptureIntervalPicker(seconds: $intervalSeconds)

            HStack {
                Spacer()
                Button(L10n.text("Cancel")) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(L10n.text("Create")) {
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
            Text(L10n.text("Rename Project"))
                .font(.headline)
            TextField("", text: $title)
                .textFieldStyle(.roundedBorder)
            HStack {
                Spacer()
                Button(L10n.text("Cancel")) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(L10n.text("Save")) {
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
