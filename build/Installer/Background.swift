import AppKit

// Finder resolves the embedded background in points. Render at 144 dpi on every build host.
let size = NSSize(width: 720, height: 460)
let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 1440, pixelsHigh: 920,
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
    bytesPerRow: 0, bitsPerPixel: 0)!
bitmap.size = size
NSGraphicsContext.saveGraphicsState()
let context = NSGraphicsContext(bitmapImageRep: bitmap)!
NSGraphicsContext.current = context
let bounds = CGRect(origin: .zero, size: size)
func rgb(_ value: Int, _ alpha: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat(value >> 16) / 255, green: CGFloat((value >> 8) & 255) / 255,
            blue: CGFloat(value & 255) / 255, alpha: alpha)
}
// Match the solid sRGB fill of the app icon. Keep Finder's icon labels on a light surface.
rgb(0x0088FF).setFill()
bounds.fill()
let panel = NSBezierPath(roundedRect: CGRect(x: 72, y: 145, width: 576, height: 182), xRadius: 45, yRadius: 45)
rgb(0xF4F9FF).setFill()
panel.fill()
func label(_ text: String, center: CGFloat = 360, top: CGFloat, points: CGFloat, weight: NSFont.Weight, color: NSColor) {
    let font = NSFont.systemFont(ofSize: points, weight: weight)
    let line = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color])
    let measure = line.size()
    line.draw(at: NSPoint(x: center - measure.width * 0.5, y: size.height - top - measure.height))
}
let ink = NSColor.white
let secondary = rgb(0x041A33)
label("essay recording", top: 25, points: 35, weight: .bold, color: ink)
label("Drag essay recording into Applications", top: 76, points: 16, weight: .medium, color: secondary)
label("拖入「应用程序」即可安装", top: 100, points: 13, weight: .regular, color: secondary)
let arrow = NSBezierPath()
arrow.move(to: .init(x: 336, y: 250))
arrow.line(to: .init(x: 383, y: 250))
arrow.move(to: .init(x: 368, y: 265))
arrow.line(to: .init(x: 383, y: 250))
arrow.line(to: .init(x: 368, y: 235))
arrow.lineCapStyle = .round
arrow.lineJoinStyle = .round
arrow.lineWidth = 4.5
rgb(0x0A71EA).setStroke()
arrow.stroke()
let divider = NSBezierPath()
divider.move(to: CGPoint(x: 535, y: 54))
divider.line(to: CGPoint(x: 535, y: 115))
divider.lineWidth = 1
rgb(0xFFFFFF, 0.46).setStroke()
divider.stroke()
label("Your work. Your process. Your proof.", center: 302, top: 348, points: 22, weight: .semibold, color: ink)
label("你的作品，你的过程，你的佐证。", center: 302, top: 384, points: 15, weight: .regular, color: secondary)
context.flushGraphics()
NSGraphicsContext.restoreGraphicsState()
try bitmap.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: CommandLine.arguments[1]), options: .atomic)
