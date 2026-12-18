import AppKit
import PDFKit
@main
struct MacSmoke {
    static func main() async throws {
        let fm = FileManager.default
        let root = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? fm.removeItem(at: root) }
        let storage = WritingProcessStorage(rootDirectory: root)
        var project = WritingProject(title: "测试 Essay")
        try storage.ensureDirectories(for: project.id)
        for i in 0..<6 {
            let frame = WritingFrame(fileName: "\(i).jpg", width: 640, height: 360, isIncluded: i != 1, note: "Test \(i)")
            let ctx = CGContext(data: nil, width: 640, height: 360, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
            ctx.setFillColor(red: CGFloat(i)/6, green: 0.4, blue: 0.75, alpha: 1)
            ctx.fill(CGRect(x: 0, y: 0, width: 640, height: 360))
            let jpeg = NSBitmapImageRep(cgImage: ctx.makeImage()!).representation(using: .jpeg, properties: [:])!
            try jpeg.write(to: storage.frameURL(projectID: project.id, fileName: frame.fileName))
            project.frames.append(frame)
        }
        try storage.saveProject(project)
        let frames = storage.loadProjects()[0].frames.filter(\.isIncluded)
        precondition(frames.count == 5)
        for format in [WritingStoryboardFormat.pdf, .png] {
            let output = try await WritingProcessExporter.exportStoryboard(project: project, frames: frames, storage: storage, options: .init(format: format, layout: .grid2x2), outputURL: root.appendingPathComponent("story.\(format.fileExtension)"))
            precondition(output.pageCount == 2 && output.byteSize > 0)
            if format == .pdf { precondition(PDFDocument(url: output.primaryURL)?.pageCount == 2) }
            print(format, output.byteSize)
        }
        let video = try await WritingProcessExporter.exportHEVCVideo(project: project, frames: frames, storage: storage, options: .init(), outputURL: root.appendingPathComponent("test.mp4"))
        precondition(video.frameCount == 5 && video.byteSize > 0)
        print("Video", video.byteSize)
    }
}
