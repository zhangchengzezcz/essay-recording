import PDFKit
import SwiftUI
import Vision

struct ReadingCopy: Identifiable {
    let item: HistoryItem
    let data: Data
    var id: Int64 { item.id }
    var page = 1
}

extension HistoryEngine {
    func contents(_ folder: URL, _ id: Int64) throws -> Data {
        var count = 0
        guard let buffer = essay_contents(folder.path, id, &count) else { throw CocoaError(.fileReadCorruptFile) }
        defer { essay_contents_free(buffer, count) }
        return Data(bytes: buffer, count: count)
    }

    func indexPDF(_ folder: URL, _ item: HistoryItem) throws -> HistorySnapshot? {
        let data = try contents(folder, item.id)
        guard let pdf = PDFDocument(data: data), !pdf.isLocked else { return nil }
        var pages: [PageText] = []
        var size = 0
        for i in 0..<min(10000, pdf.pageCount) {
            try Task.checkCancellation()
            guard let text = pdf.page(at: i)?.string, !text.isEmpty else { continue }
            size += text.utf8.count
            if size > 5_000_000 { break }
            pages.append(PageText(id: item.id, page: i + 1, text: text))
        }
        guard !pages.isEmpty else { return nil }
        return try run(folder, "pages", "\(item.id)\n" + String(decoding: JSONEncoder().encode(pages), as: UTF8.self))
    }

    func recognize(_ data: Data) throws -> String {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.recognitionLanguages = ["zh-Hans","en-US"]
        let handler = VNImageRequestHandler(data: data)
        try handler.perform([request])
        return (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }.joined(separator: "\n")
    }
}

private struct PDFReader: NSViewRepresentable {
    let view: PDFView
    func makeNSView(context: Context) -> PDFView { view }
    func updateNSView(_ nsView: PDFView, context: Context) {}
}

struct ResearchReader: View {
    let copy: ReadingCopy
    let store: HistoryStore
    @State private var pdf = PDFView()
    @State private var note = ""
    @State private var processing = false
    @State private var selected = ""
    @State private var query = ""
    @State private var lastMatch: PDFSelection?
    @State private var recognized = false
    @State private var targetPage: Int?
    private var page: Int {
        if let current = pdf.currentPage, let doc = pdf.document {
            return max(1, doc.index(for: current) + 1)
        }
        return 1
    }
    @State private var error = ""
    @Environment(\.dismiss) var close
    private var isPDF: Bool { copy.item.name.lowercased().hasSuffix(".pdf") }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(copy.item.name).font(.headline).lineLimit(1)
                Spacer()
                if isPDF {
                    TextField(L10n.text("Search PDF text"), text: $query).frame(width: 135).onSubmit(find)
                        .onChange(of: query) { lastMatch = nil }
                    Button(L10n.text("Find"), action: find)
                    Button(L10n.text("Excerpt")) {
                        selected = pdf.currentSelection?.string ?? ""
                        targetPage = page
                        if note.isEmpty { note = selected }
                    }
                }
                Button(L10n.text("Recognize Text on This Page")) { recognize() }.disabled(processing)
                Button(L10n.text("Done")) { close() }
            }
            if isPDF {
                PDFReader(view: pdf).onAppear {
                    pdf.document = PDFDocument(data: copy.data)
                    pdf.autoScales = true
                    pdf.displayMode = .singlePageContinuous
                    if let target = pdf.document?.page(at: copy.page - 1) { pdf.go(to: target) }
                    if pdf.document?.isLocked == true { error = L10n.text("This PDF is password-protected. Save a copy and open it in Preview.") }
                }
            } else if let image = NSImage(data: copy.data) {
                Image(nsImage: image).resizable().scaledToFit().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else { ContentUnavailableView(L10n.text("This file can’t be previewed"), systemImage: "doc") }
            if !error.isEmpty { Text(error).foregroundStyle(.secondary) }
            TextEditor(text: $note).frame(height: 76).border(.quaternary)
            HStack {
                Text(copy.item.reference ? L10n.text("Annotations are saved separately. Return to this page from Research.") : L10n.text("Add this version to Research to save annotations.")).font(.caption)
                Spacer()
                if copy.item.reference {
                    Button(L10n.text("Save Annotation")) {
                        let annotation = PageText(id: copy.id, page: targetPage ?? page, source: recognized ? "ocr" : "text", text: note, selected: selected == note ? "" : selected)
                        store.submit("annotation", annotation, id: copy.id)
                        close()
                    }.disabled(note.isEmpty || processing || store.busy).modifier(PrimaryRecordingButton())
                } else {
                    Button(L10n.text("Add to Research")) { store.send("collect", String(copy.id)); close() }
                }
            }
        }.padding(20).frame(width: 788, height: 572)
        .presentationBackground(StudioSurface.canvas)
    }

    private func find() {
        guard !query.isEmpty, let doc = pdf.document else { return }
        if let match = doc.findString(query, fromSelection: lastMatch, withOptions: .caseInsensitive)
            ?? doc.findString(query, fromSelection: nil, withOptions: .caseInsensitive) {
            lastMatch = match
            pdf.setCurrentSelection(match, animate: false)
            pdf.go(to: match)
            error = ""
        } else { error = L10n.text("No text was found. Try recognizing text on this page.") }
    }

    private func recognize() {
        let data = isPDF ? pdf.currentPage?.thumbnail(of: CGSize(width: 1800, height: 2400), for: .cropBox).tiffRepresentation : copy.data
        guard let data else { error = L10n.text("This page couldn’t be rendered"); return }
        let index = page
        processing = true
        Task {
            defer { processing = false }
            do {
                let result = try await HistoryEngine.shared.recognize(data)
                if result.isEmpty { error = L10n.text("No text recognized") }
                else {
                    recognized = true
                    targetPage = index
                    note += (note.isEmpty ? "" : "\n") + result
                    if copy.item.reference {
                        store.submit("pages", [PageText(id: copy.id, page: index, source: "ocr", text: result)], id: copy.id)
                        error = L10n.text("Recognized text was added to local search. Check it before saving your annotation.")
                    }
                }
            } catch { self.error = error.localizedDescription }
        }
    }
}
