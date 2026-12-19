import AppKit

guard CommandLine.arguments.count == 3 else { exit(1) }
let target = CommandLine.arguments[1]
let imagePath = CommandLine.arguments[2]
guard let icon = NSImage(contentsOfFile: imagePath) else { exit(1) }
guard NSWorkspace.shared.setIcon(icon, forFile: target, options: []) else { exit(1) }
