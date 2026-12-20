import AppKit

/// Holds all non-archived projects, including projects that aren't selected.
/// A single worker scans in the background. No screen or input permissions.
@MainActor
final class WorkspaceMonitor {
    nonisolated struct Registration: Encodable {
        var dir: String
        var session: String
        var refresh: String
    }
    nonisolated struct Notice: Decodable {
        let dir, warning: String
        let changed: Bool
    }
    private let handle = essay_workspaces_start()
    private var pending = Set<String>()
    private var lastTick = Date.now
    deinit { essay_workspaces_stop(handle) }

    func poll(controller: WritingProcessController, store: HistoryStore, wake: Bool) async {
        guard let handle else { return }
        let active = store.folder?.path
        let projects = controller.projects.filter { !$0.archived }.map { project in
            let folder = controller.storage.projectDirectory(for: project.id).path
            let recording = controller.recordingState.isRecording && controller.recordingState.projectID == project.id
            let key = folder == active ? store.snapshot.root + (store.snapshot.policy.automatic ? "+" : "-") : ""
            return Registration(dir: folder, session: recording ? (controller.sessionID?.uuidString ?? "") : "", refresh: key)
        }
        let resumed = Date.now.timeIntervalSince(lastTick) > 8
        lastTick = .now
        guard let data = try? JSONEncoder().encode(projects),
              let buffer = essay_workspaces_poll(handle, String(decoding: data, as: UTF8.self), wake || resumed) else { return }
        defer { essay_history_free(buffer) }
        let results = (try? JSONDecoder().decode([Notice].self, from: Data(String(cString: buffer).utf8))) ?? []
        var warning = ""
        for result in results {
            if result.changed {
                controller.workspaceRevision &+= 1
                if active == result.dir { pending.insert(result.dir) }
            }
            if !result.warning.isEmpty {
                if active == result.dir { warning = L10n.history(result.warning) }
                else if let project = controller.projects.first(where: { controller.storage.projectDirectory(for: $0.id).path == result.dir }) {
                    warning = project.title + " · " + L10n.history(result.warning)
                }
            }
        }
        if let active, !store.busy, pending.remove(active) != nil, store.folder?.path == active {
            await store.perform("list", "")
        }
        if !warning.isEmpty { store.message = warning }
    }
}
