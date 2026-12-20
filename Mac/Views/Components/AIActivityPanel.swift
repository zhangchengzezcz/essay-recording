import SwiftUI

struct AIActivityPanel: View {
    @Bindable var controller: WritingProcessController
    @Bindable var store: HistoryStore
    let project: WritingProject
    let timeline: (Int64) -> Void
    @State private var consent: AIConsent
    @State private var editing: AIEditorTarget?
    @State private var expanded = Set<String>()
    @State private var selection = 0
    @State private var query = ""
    @State private var focus: Int64?
    @Environment(\.dismiss) private var close
    init(controller: WritingProcessController, store: HistoryStore, project: WritingProject, timeline: @escaping (Int64) -> Void) {
        self.controller = controller
        self.store = store
        self.project = project
        self.timeline = timeline
        _consent = State(initialValue: AIConsent.load(project.id))
        if let target = store.activityVisit, let visit = store.snapshot.activity.visit(target) {
            _expanded = State(initialValue: [visit.observation.tool])
            _focus = State(initialValue: target)
        }
    }
    private var activity: AIActivity { store.snapshot.activity }

    var body: some View {
        VStack(alignment: .leading, spacing: 15) {
            HStack {
                Text(L10n.text("Activity")).font(.title2.bold())
                Spacer()
                Button(L10n.text("Add a Note Manually…")) { editing = AIEditorTarget() }
                Button(L10n.text("Done")) { close() }.keyboardShortcut(.cancelAction).modifier(PrimaryRecordingButton())
            }
            Picker("", selection: $selection) {
                Text(L10n.text("AI Use")).tag(0)
                Text(L10n.text("Student note")).tag(1)
                Text(L10n.text("Detection Settings")).tag(2)
                Text(L10n.text("Other Activity")).tag(3)
            }.pickerStyle(.segmented).labelsHidden()
            switch selection {
            case 1: notes
            case 2: tools
            case 3: other
            default: activityList
            }
            if selection != 3 {
                Text(L10n.text("Foreground time alone doesn’t confirm AI use. Explain your purpose, mark browsing or correct a match.")).font(.caption).foregroundStyle(.secondary)
            }
        }
        .padding(22).frame(minWidth: 665, idealWidth: 776, maxWidth: 1080, minHeight: 488, idealHeight: 591, maxHeight: 900)
        .presentationBackground(StudioSurface.canvas)
        .sheet(item: $editing) { target in AIStatementEditor(store: store, project: project, target: target) }
        .onChange(of: consent) { controller.configureAI(consent, for: project.id) }
    }
    private var activityList: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text(L10n.text("Detect only while recording this project")).font(.headline)
                    Spacer()
                    Button(L10n.text("Detection Settings…")) { selection = 2 }.buttonStyle(.borderless)
                }
                Text(L10n.text("Only the tool, source and foreground times are stored. Websites require extension access. Detection doesn’t read conversations or input. Screen capture has separate privacy settings."))
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 18) {
                    Toggle(L10n.text("Desktop apps"), isOn: $consent.apps)
                    Toggle(L10n.text("Allowed websites"), isOn: $consent.web)
                    Spacer()
                    if !controller.recordingState.isActive && !store.snapshot.root.isEmpty {
                        Button(L10n.text("Record Files and AI Activity")) {
                            controller.configureAI(consent, for: project.id)
                            close()
                            Task { await controller.startRecording(projectID: project.id, onlyFiles: true, withAI: true) }
                        }.disabled(!consent.enabled || project.archived)
                    }
                }
            }.padding(14).background(StudioSurface.group, in: .rect(cornerRadius: 13))
            if activity.visits.isEmpty {
                ContentUnavailableView(L10n.text("No foreground activity recorded"), systemImage: "clock",
                    description: Text(L10n.text("You can add a note manually. Files Only leaves detection off.")))
            } else {
                ScrollViewReader { reader in
                    List {
                        ForEach(activity.totals) { total in
                            DisclosureGroup(isExpanded: Binding(get: { expanded.contains(total.tool) }, set: { on in
                                if on { expanded.insert(total.tool) } else { expanded.remove(total.tool) }
                            })) {
                                ForEach(activity.visits.filter { $0.observation.tool == total.tool && $0.status != "mistake" }) { v in
                                    visitRow(v).id(v.id)
                                }
                            } label: {
                                HStack(spacing: 14) {
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(total.tool).font(.headline)
                                        Text([total.desktop > 0 ? L10n.text("Desktop ") + AIVisit.duration(total.desktop) : "",
                                              total.web > 0 ? L10n.text("Web ") + AIVisit.duration(total.web) : ""]
                                            .filter { !$0.isEmpty }.joined(separator: "   ·   ")).foregroundStyle(.secondary).font(.callout)
                                    }
                                    Spacer()
                                    Text(L10n.text("Visits · %@", total.count)).foregroundStyle(.secondary)
                                    Text(AIVisit.duration(total.ms)).font(.headline.monospacedDigit())
                                }.padding(.vertical, 6)
                            }
                        }
                        let excluded = activity.visits.filter { $0.status == "mistake" }
                        if !excluded.isEmpty {
                            Section(L10n.text("Incorrect matches · Excluded from totals and reports")) {
                                ForEach(excluded) { visit in visitRow(visit).id(visit.id) }
                            }
                        }
                    }.listStyle(.inset).scrollContentBackground(.hidden)
                    .task { if let focus { await Task.yield(); reader.scrollTo(focus, anchor: .center) } }
                }
            }
        }
    }
    private func visitRow(_ v: AIVisit) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 5) {
                Text(v.status == "mistake" ? v.observation.tool + " · " + v.observation.interval : v.observation.interval)
                    .monospacedDigit().font(.callout)
                Text(v.description).font(.callout).foregroundStyle(.secondary)
            }
            Spacer()
            if v.note > 0 { Button(L10n.text("Timeline")) { close(); timeline(v.note) }.buttonStyle(.borderless) }
            Button(v.note == 0 ? L10n.text("Add Note…") : L10n.text("View and Edit…")) {
                editing = AIEditorTarget(visit: v, note: activity.note(v.note))
            }
        }.padding(.vertical, 7).padding(.horizontal, 6)
            .background(focus == v.id ? Color.accentColor.opacity(0.10) : .clear, in: .rect(cornerRadius: 8))
    }
    private var notes: some View {
        List(activity.notes) { n in
            let included = store.snapshot.prepared.contains(n.id)
            VStack(alignment: .leading, spacing: 9) {
                HStack {
                    Text(n.name).font(.headline)
                    Text((n.current ? "" : L10n.text("Previous revision · ")) + n.stamp).font(.caption).foregroundStyle(.secondary)
                    Spacer()
                    if included { Label(L10n.text("In report"), systemImage: "checkmark").font(.caption).foregroundStyle(.tint) }
                }
                Text(n.summary).lineLimit(4)
                HStack {
                    Button(L10n.text("View and Edit…")) { editing = AIEditorTarget(visit: activity.visit(n.statement.visit), note: n) }
                    Button(L10n.text("Timeline")) { close(); timeline(n.id) }
                    if let visit = activity.visit(n.statement.visit) {
                        Button(L10n.text("Show Foreground Activity")) { expanded.insert(visit.observation.tool); focus = visit.id; selection = 0 }
                    }
                    Spacer()
                    if activity.eligible(n) {
                        Button(included ? L10n.text("Remove from Report") : L10n.text("Add to Report")) {
                            store.send("report-note", "[\(n.id),\(included ? "false" : "true")]")
                        }.disabled(store.busy)
                    }
                }.buttonStyle(.borderless)
            }.padding(.vertical, 8)
        }.listStyle(.inset).scrollContentBackground(.hidden)
        .overlay { if activity.notes.isEmpty { ContentUnavailableView(L10n.text("No student notes yet"), systemImage: "text.bubble") } }
    }
    private var tools: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                TextField(L10n.text("Search tools"), text: $query)
                Button(L10n.text("Browser Extension…")) {
                    if let url = Bundle.main.resourceURL?.appendingPathComponent("Browser"), FileManager.default.fileExists(atPath: url.path) {
                        NSWorkspace.shared.open(url)
                    } else { store.message = L10n.text("The browser extension isn’t included in this build.") }
                }
            }
            Text(L10n.text("Turn off a tool to stop timing it. Timing pauses after five minutes of inactivity. Screenshot exclusions are separate."))
                .font(.caption).foregroundStyle(.secondary)
            List(AIToolCatalog.shared.tools.filter { query.isEmpty || $0.name.localizedCaseInsensitiveContains(query) }) { item in
                let manual = item.web == nil && item.mac == nil
                let sources = [item.mac == nil ? "" : L10n.text("Desktop"), item.web == nil ? "" : L10n.text("Web")].filter { !$0.isEmpty }
                HStack {
                    Text(item.name).fontWeight(.medium)
                    if item.category == "multi" { Text(L10n.text("Multipurpose")).font(.caption).foregroundStyle(.secondary) }
                    Spacer()
                    Text(manual ? L10n.text("Manual") : sources.joined(separator: " · ")).foregroundStyle(.secondary)
                    if !manual {
                        Toggle(item.name, isOn: Binding(get: { !consent.excluded.contains(item.name) }, set: { value in
                            if value { consent.excluded.remove(item.name) } else { consent.excluded.insert(item.name) }
                        })).labelsHidden()
                    }
                }.padding(.vertical, 4)
            }.listStyle(.inset).scrollContentBackground(.hidden)
        }
    }
    private var other: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(L10n.text("App use · Legacy totals")).font(.headline)
            Text(project.formattedAppUsageSummary(isChinese: WritingProcessController.isChinese, extraAppUsage: controller.sessionAppUsageSeconds, includePrefix: true))
            Text(L10n.text("Input counts")).font(.headline)
            Text(project.formattedInputStats(isChinese: WritingProcessController.isChinese, extraKeyPresses: controller.sessionKeyPresses,
                extraMouseClicks: controller.sessionMouseClicks, extraMouseScrolls: controller.sessionMouseScrolls,
                extraMouseDistancePx: controller.sessionMouseDistancePx, extraTrackedSeconds: controller.trackInput ? controller.sessionElapsedSeconds : 0,
                keyboardAuthorizedOverride: nil, includePrefix: false))
            Text(L10n.text("Older records contain totals only. Individual visits are unavailable.")).font(.caption).foregroundStyle(.secondary)
            Spacer()
        }.frame(maxWidth: .infinity, alignment: .leading)
    }
}
