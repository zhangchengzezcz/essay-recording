import AppKit

let file = CommandLine.arguments[1]
let art = NSImage(size: NSSize(width: 256, height: 256), flipped: false) { _ in
    let ink = NSColor(srgbRed: 0.02, green: 0.29, blue: 0.64, alpha: 1)
    let ring = NSBezierPath(ovalIn: NSRect(x: 74, y: 3, width: 108, height: 108))
    NSColor.white.setFill()
    ring.fill()
    ink.setStroke()
    ring.lineWidth = 6
    ring.stroke()
    let mark = NSAttributedString(string: "?", attributes: [.font: NSFont.systemFont(ofSize: 75, weight: .medium), .foregroundColor: ink])
    let size = mark.size()
    mark.draw(at: NSPoint(x: 128 - size.width / 2, y: 57 - size.height / 2))
    return true
}
guard NSWorkspace.shared.setIcon(art, forFile: file, options: []) else { exit(1) }
