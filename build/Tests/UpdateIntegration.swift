// A standalone test host. Never compiled into the shipping app.
import AppKit
import Foundation
import Sparkle
import SwiftUI

@main @MainActor
final class UpdateIntegration: NSObject, NSApplicationDelegate {
    private let folder = Bundle.main.bundleURL.deletingLastPathComponent()
    private lazy var scenario = try! String(contentsOf: folder.appendingPathComponent("scenario"), encoding: .utf8)
    private lazy var recorder = WritingProcessController(storage: WritingProcessStorage(rootDirectory: folder.appendingPathComponent("empty")))
    private let updates = SoftwareUpdate.shared
    private var feedProbe: SPUUpdater?
    private var step = 0
    private var last = ""
    private var started = Date()
    private var trace = ""
    private var dummySheet: NSWindow?
    private var mainWindow: NSWindow?
    private var timer: Timer?

    static func main() {
        let delegate = UpdateIntegration()
        let application = NSApplication.shared
        application.setActivationPolicy(.accessory)
        application.delegate = delegate
        withExtendedLifetime(delegate) { application.run() }
    }

    private func log(_ text: String) {
        trace += "\(String(format: "%.2f", Date().timeIntervalSince(started))) \(text)\n"
        try! trace.write(to: folder.appendingPathComponent("trace"), atomically: true, encoding: .utf8)
    }
    private func finish(_ text: String) {
        log(text)
        timer?.invalidate()
        try! text.write(to: folder.appendingPathComponent("outcome"), atomically: true, encoding: .utf8)
        NSApp.terminate(nil)
    }
    func applicationDidFinishLaunching(_ notification: Notification) {
        if Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String == "7", scenario == "upgrade" {
            try! "relaunch".write(to: folder.appendingPathComponent("outcome"), atomically: true, encoding: .utf8)
            NSApp.terminate(nil)
            return
        }
        updates.controller = recorder
        updates.automatic = !["manual", "current", "offline", "live"].contains(scenario)
        updates.downloads = ["upgrade", "damaged", "cancel"].contains(scenario)
        if scenario == "live" {
            // Query the real product identity without running the installed app,
            // registering its preferences, downloading or replacing anything.
            let host = Bundle(url: folder.appendingPathComponent("Host.bundle"))!
            let probe = SPUUpdater(hostBundle: host, applicationBundle: .main,
                                   userDriver: updates, delegate: updates)
            feedProbe = probe
            do { try probe.start() }
            catch { finish(error.localizedDescription); return }
            probe.checkForUpdates()
        } else {
            updates.start()
            if ["current", "offline"].contains(scenario) { updates.checkNow() }
        }
        timer = Timer.scheduledTimer(withTimeInterval: 0.08, repeats: true) { [self] _ in
            MainActor.assumeIsolated { self.poll() }
        }
    }

    private func poll() {
        let phase = String(describing: updates.phase)
        let visible = NSApp.windows.first { $0 is NSPanel && $0.isVisible && $0.title == L10n.text("Software Update") }
        if phase != last {
            log("\(phase) visible=\(visible != nil) \(updates.version) \(updates.notes) \(updates.problem)")
            last = phase
            if let content = visible?.contentView, let bitmap = content.bitmapImageRepForCachingDisplay(in: content.bounds) {
                content.cacheDisplay(in: content.bounds, to: bitmap)
                try? bitmap.representation(using: .png, properties: [:])?.write(to: folder.appendingPathComponent("\(phase).png"))
            }
        }
        if started.timeIntervalSinceNow < -45 { finish("timeout"); return }
        if updates.phase == .failed {
            finish(["damaged", "unsigned", "broken", "identity", "offline"].contains(scenario) ? "rejected" : "error")
            return
        }
        if scenario == "manual", step == 0, started.timeIntervalSinceNow < -1 {
            guard updates.lastChecked == nil, updates.phase == .idle else { finish("checked-while-disabled"); return }
            log("automatic off")
            updates.checkNow()
            step = 1
        }
        if updates.phase == .current, ["current", "live"].contains(scenario) {
            finish(visible != nil && updates.lastChecked != nil ? "current" : "missing-window")
            return
        }
        if updates.phase == .available {
            guard visible != nil else { finish("missing-offer"); return }
            if scenario == "manual" {
                if step == 1 {
                    updates.deferUpdate()
                    step = 2
                } else if step == 3 {
                    updates.download()
                    step = 4
                }
            } else if scenario == "offer" {
                updates.deferUpdate()
                finish("offered")
            } else { finish("unexpected-offer") }
        } else if scenario == "manual", step == 2, updates.phase == .idle {
            updates.checkNow()
            step = 3
        }
        if updates.phase == .downloading && scenario == "cancel" && updates.canCancel {
            updates.cancel()
            step = 1
        }
        if scenario == "cancel", step == 1, updates.phase == .idle { finish("cancelled"); return }
        guard updates.phase == .ready, step < 5 else { return }
        guard visible != nil else { finish("missing-ready"); return }
        recorder.recordingState = .paused(projectID: UUID())
        updates.install()
        guard updates.waitingForWork, updates.phase == .ready else { finish("paused-restart"); return }
        recorder.recordingState = .idle
        let project = HistoryStore()
        updates.history = project
        project.busy = true
        updates.install()
        guard updates.phase == .ready else { finish("busy-restart"); return }
        project.busy = false
        if scenario == "manual" {
            let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 300, height: 220),
                                  styleMask: .titled, backing: .buffered, defer: false)
            let draft = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 200, height: 160),
                                styleMask: .titled, backing: .buffered, defer: false)
            mainWindow = window
            dummySheet = draft
            window.beginSheet(draft)
            updates.install()
            guard updates.phase == .ready else { finish("sheet-restart"); return }
            window.endSheet(draft)
            log("blocked restart during paused recording, save and sheet")
            updates.cancel()
            step = 5
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) { self.finish("protected") }
        } else if scenario == "upgrade" {
            step = 5
            log("installing by explicit choice")
            updates.install()
        } else { finish("unexpected-ready") }
    }
}
