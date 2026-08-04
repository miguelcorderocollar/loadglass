import SwiftUI

enum SidebarSection: String, CaseIterable, Identifiable {
    case overview = "Overview"
    case skills = "Skills"
    case mcpServers = "MCP Servers"
    case clients = "Clients"
    case workspaces = "Workspaces"
    case diagnostics = "Diagnostics"

    var id: String { rawValue }

    var symbolName: String {
        switch self {
        case .overview: "rectangle.3.group"
        case .skills: "sparkles"
        case .mcpServers: "point.3.connected.trianglepath.dotted"
        case .clients: "apps.iphone"
        case .workspaces: "folder"
        case .diagnostics: "exclamationmark.triangle"
        }
    }
}

struct ContentView: View {
    @Bindable var store: InventoryStore
    @State private var selection: SidebarSection? = .overview
    @AppStorage("autoRescan") private var autoRescan = true
    @State private var skillClientFilter: AgentClient?
    @State private var mcpClientFilter: AgentClient?
    @State private var mcpRiskOnly = false
    @State private var showInspector = false

    var body: some View {
        NavigationSplitView {
            List(SidebarSection.allCases, selection: $selection) { section in
                SidebarRow(title: section.rawValue) {
                    if section == .mcpServers {
                        ProtocolLogo(size: 16)
                    } else {
                        Image(systemName: section.symbolName)
                    }
                }
                .tag(section)
            }
            .listStyle(.sidebar)
            .navigationTitle("Inventory")
            .safeAreaInset(edge: .bottom) {
                ScanStatusView(snapshot: store.snapshot, isScanning: store.isScanning, automaticMessage: store.automaticRescanMessage, cancel: store.cancelScan)
                    .padding(12)
            }
        } detail: {
            Group {
                switch selection ?? .overview {
                case .overview: OverviewView(store: store) { destination, client, risksOnly in
                    if let client {
                        switch destination {
                        case .skills: skillClientFilter = client
                        case .mcpServers: mcpClientFilter = client
                        default: break
                        }
                    }
                    if destination == .mcpServers { mcpRiskOnly = risksOnly }
                    selection = destination
                }
                case .skills: SkillBrowserView(store: store, clientFilter: $skillClientFilter)
                case .mcpServers: MCPBrowserView(store: store, clientFilter: $mcpClientFilter, riskOnly: $mcpRiskOnly)
                case .clients: ClientsView(snapshot: store.snapshot)
                case .workspaces: WorkspacesView(store: store)
                case .diagnostics: DiagnosticsView(snapshot: store.snapshot)
                }
            }
            .toolbar {
                ToolbarItemGroup(placement: .primaryAction) {
                    Button { store.chooseWorkspace() } label: {
                        Label("Add Workspace", systemImage: "folder.badge.plus")
                    }
                    Button { store.scan() } label: {
                        Label("Rescan Inventory", systemImage: store.isScanning ? "arrow.triangle.2.circlepath.circle.fill" : "arrow.clockwise")
                    }
                    .disabled(store.isScanning)
                    SettingsLink {
                        Label("Settings", systemImage: "gearshape")
                    }
                    Button { showInspector.toggle() } label: {
                        Label("Inspector", systemImage: "sidebar.right")
                    }
                    Menu {
                        Button("Export JSON…", action: store.exportJSON)
                        Button("Export Markdown…", action: store.exportMarkdown)
                    } label: {
                        Label("Export Snapshot", systemImage: "square.and.arrow.up")
                    }
                }
            }
        }
        .task {
            if autoRescan { store.scan() }
        }
        .inspector(isPresented: $showInspector) {
            InventoryInspectorView(snapshot: store.snapshot, isScanning: store.isScanning, lastScanDuration: store.lastScanDuration)
        }
    }
}

private struct SidebarRow<Icon: View>: View {
    let title: String
    @ViewBuilder let icon: () -> Icon

    var body: some View {
        HStack(spacing: 10) {
            icon()
                .frame(width: 18, height: 18)

            Text(title)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .contentShape(Rectangle())
    }
}

private struct ScanStatusView: View {
    let snapshot: InventorySnapshot
    let isScanning: Bool
    let automaticMessage: String?
    let cancel: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if isScanning {
                HStack(spacing: 8) {
                    ProgressView("Scanning sources…")
                        .controlSize(.small)
                    Spacer()
                    Button("Cancel", action: cancel)
                        .buttonStyle(.borderless)
                        .font(.caption)
                }
            } else {
                Label("Read-only inventory", systemImage: "lock.shield")
                    .font(.caption.weight(.medium))
                Text("\(snapshot.scannedSources) sources scanned")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                if let automaticMessage {
                    Text(automaticMessage)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
        }
    }
}

private struct OverviewView: View {
    @Bindable var store: InventoryStore
    let onNavigate: (SidebarSection, AgentClient?, Bool) -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Your agent inventory")
                        .font(.largeTitle.bold())
                    Text("A local, read-only view of skills and MCP server configurations across supported clients.")
                        .font(.title3)
                        .foregroundStyle(.secondary)
                }

                LazyVGrid(columns: [GridItem(.adaptive(minimum: 170), spacing: 14)], spacing: 14) {
                    Button { onNavigate(.skills, nil, false) } label: {
                        MetricCard(title: "Skills", value: store.snapshot.uniqueSkillCount, symbol: "sparkles", tint: .purple)
                    }
                    .buttonStyle(.plain)
                    Button { onNavigate(.mcpServers, nil, false) } label: {
                        MetricCard(title: "MCP configurations", value: store.snapshot.uniqueMCPCount, symbol: "point.3.connected.trianglepath.dotted", tint: .blue, usesMCPLogo: true)
                    }
                    .buttonStyle(.plain)
                    Button { onNavigate(.clients, nil, false) } label: {
                        MetricCard(title: "Active clients", value: store.snapshot.activeClients.count, symbol: "apps.iphone", tint: .orange)
                    }
                    .buttonStyle(.plain)
                    Button { onNavigate(.workspaces, nil, false) } label: {
                        MetricCard(title: "Workspaces", value: store.workspaces.count, symbol: "folder", tint: .green)
                    }
                    .buttonStyle(.plain)
                }

                GroupBox("Review signals") {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 170), spacing: 14)], spacing: 14) {
                        Button { onNavigate(.diagnostics, nil, false) } label: {
                            MetricCard(title: "Diagnostics", value: store.snapshot.diagnostics.count, symbol: "exclamationmark.triangle", tint: .orange)
                        }
                        .buttonStyle(.plain)
                        Button { onNavigate(.diagnostics, nil, false) } label: {
                            MetricCard(title: "Invalid artifacts", value: store.snapshot.invalidCount, symbol: "xmark.octagon", tint: .red)
                        }
                        .buttonStyle(.plain)
                        Button { onNavigate(.mcpServers, nil, true) } label: {
                            MetricCard(title: "Secret-risk values", value: store.snapshot.secretRiskCount, symbol: "eye.slash", tint: .orange)
                        }
                        .buttonStyle(.plain)
                        Button { onNavigate(.mcpServers, nil, false) } label: {
                            MetricCard(title: "Disabled artifacts", value: store.snapshot.disabledCount, symbol: "pause.circle", tint: .secondary)
                        }
                        .buttonStyle(.plain)
                    }
                }

                GroupBox("Safety boundary") {
                    HStack(alignment: .top, spacing: 12) {
                        Image(systemName: "shield.lefthalf.filled")
                            .foregroundStyle(.green)
                        Text("This review build reads local configuration and SKILL.md metadata only. It never executes MCP commands, starts servers, sends network traffic, or stores secret values.")
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(4)
                }

                GroupBox("Clients") {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 190))], spacing: 8) {
                        ForEach(AgentClient.allCases) { client in
                            let skillCount = store.snapshot.skills.filter { $0.supports(client) }.count
                            let mcpCount = store.snapshot.mcps.filter { $0.client == client }.count
                            HStack {
                                ClientLogo(client: client, size: 22)
                                Text(client.rawValue)
                                Spacer()
                                Text("\(skillCount) skills · \(mcpCount) MCP")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                    .padding(4)
                }

                Text("Last scan: \(store.snapshot.scannedAt.formatted(date: .abbreviated, time: .shortened)) · \(store.snapshot.scannedSources) sources read · static results are unverified")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .padding(28)
        }
        .navigationTitle("Overview")
    }
}

private struct MetricCard: View {
    let title: String
    let value: Int
    let symbol: String
    let tint: Color
    var usesMCPLogo = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if usesMCPLogo {
                ProtocolLogo(size: 24)
            } else {
                Image(systemName: symbol)
                    .font(.title2)
                    .foregroundStyle(tint)
            }
            Text("\(value)")
                .font(.system(size: 30, weight: .bold, design: .rounded))
            Text(title)
                .font(.subheadline)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding()
        .background(.quaternary, in: RoundedRectangle(cornerRadius: 12))
    }
}

private struct ClientsView: View {
    let snapshot: InventorySnapshot

    var body: some View {
        List {
            ForEach([AgentClient.copilot, .vscode, .claude, .codex, .cursor, .opencode, .cowork], id: \.self) { client in
                ClientRow(client: client, snapshot: snapshot)
            }
        }
        .navigationTitle("Clients")
    }
}

private struct ClientRow: View {
    let client: AgentClient
    let snapshot: InventorySnapshot

    private var skillCount: Int { snapshot.skills.lazy.filter { $0.supports(client) }.count }
    private var mcpCount: Int { snapshot.mcps.lazy.filter { $0.client == client }.count }

    var body: some View {
        HStack(spacing: 14) {
            ClientLogo(client: client, size: 28)
                .frame(width: 30)
            VStack(alignment: .leading) {
                Text(client.rawValue).font(.headline)
                Text("\(skillCount) available skills · \(mcpCount) MCP configurations")
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Image(systemName: (skillCount == 0 && mcpCount == 0) ? "circle.dashed" : "checkmark.circle.fill")
                .foregroundStyle((skillCount == 0 && mcpCount == 0) ? Color.secondary : Color.green)
        }
        .padding(.vertical, 6)
    }
}

private struct WorkspacesView: View {
    @Bindable var store: InventoryStore

    var body: some View {
        List {
            Section {
                ForEach(store.workspaces) { workspace in
                    HStack {
                        Image(systemName: "folder")
                        VStack(alignment: .leading) {
                            Text(workspace.name)
                            Text(workspace.path).font(.caption.monospaced()).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button(role: .destructive) { store.removeWorkspace(workspace) } label: {
                            Image(systemName: "trash")
                        }
                        .buttonStyle(.borderless)
                        .accessibilityLabel("Remove \(workspace.name)")
                    }
                    .padding(.vertical, 4)
                }
            } header: {
                Text("Selected workspaces")
            } footer: {
                Text("Each folder is scanned only for known client configuration and skill paths. Remove it here to stop scanning it.")
            }
        }
        .overlay { EmptyState(count: store.workspaces.count, title: "No workspaces selected", message: "Add repositories or folders to include workspace-level skills and MCP configurations.", symbol: "folder.badge.plus") }
        .navigationTitle("Workspaces")
    }
}

private struct DiagnosticsView: View {
    let snapshot: InventorySnapshot

    var body: some View {
        List(snapshot.diagnostics) { diagnostic in
            HStack(alignment: .top, spacing: 12) {
                Image(systemName: diagnostic.severity == .error ? "xmark.octagon.fill" : "exclamationmark.triangle.fill")
                    .foregroundStyle(diagnostic.severity == .error ? .red : .orange)
                VStack(alignment: .leading, spacing: 4) {
                    Text(diagnostic.message)
                    HStack(spacing: 6) {
                        if let client = diagnostic.client { ClientBadge(client: client) }
                        Text(diagnostic.path).font(.caption.monospaced()).foregroundStyle(.secondary).textSelection(.enabled)
                    }
                }
            }
            .padding(.vertical, 4)
        }
        .overlay { EmptyState(count: snapshot.diagnostics.count, title: "No scan diagnostics", message: "Configuration parse and access notices will appear here.", symbol: "checkmark.seal") }
        .navigationTitle("Diagnostics (\(snapshot.diagnostics.count))")
    }
}

struct ClientBadge: View {
    let client: AgentClient
    var body: some View {
        Text(client.rawValue)
            .font(.caption.weight(.medium))
            .padding(.horizontal, 7).padding(.vertical, 3)
            .background(.quaternary, in: Capsule())
    }
}

struct ScopeBadge: View {
    let scope: InventoryScope
    var body: some View {
        Label(scope.rawValue, systemImage: scope.symbolName)
            .font(.caption)
            .foregroundStyle(.secondary)
    }
}

struct EmptyState: View {
    let count: Int
    let title: String
    let message: String
    let symbol: String
    var body: some View {
        if count == 0 {
            ContentUnavailableView(title, systemImage: symbol, description: Text(message))
        }
    }
}

struct SettingsView: View {
    @Bindable var store: InventoryStore
    @AppStorage("autoRescan") private var autoRescan = true
    @AppStorage("skills-mcp-visualizer.watch-sources") private var watchSources = true
    var body: some View {
        TabView {
            Form {
                Toggle("Rescan when the app opens", isOn: $autoRescan)
                Toggle("Rescan when known sources change", isOn: $watchSources)
                    .onChange(of: watchSources) { _, newValue in
                        store.setWatchingSources(newValue)
                    }
                Text("The watcher observes only bounded, known client and selected workspace roots. It never watches the whole home folder or launches configured MCP servers.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                if let cacheSavedAt = store.cacheSavedAt {
                    HStack {
                        Label("Sanitized cache saved \(cacheSavedAt.formatted(date: .abbreviated, time: .shortened))", systemImage: "externaldrive")
                            .foregroundStyle(.secondary)
                        Spacer()
                        Button("Clear Cache") { store.clearCachedInventory() }
                    }
                    .font(.caption)
                } else {
                    Text("No sanitized inventory cache is saved yet.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(20)
            .tabItem { Label("General", systemImage: "gear") }

            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Authorized folders").font(.title2.bold())
                        Text("Choose the exact Cowork skills folder to grant access, including OneDrive locations.")
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button("Add Cowork Skills Folder…") { store.chooseCoworkSkillRoot() }
                }

                if store.authorizedCoworkSkillRoots.isEmpty {
                    ContentUnavailableView("No authorized Cowork folders", systemImage: "externaldrive.badge.plus", description: Text("Select `…/Cowork/skills` to let the app inspect those skills."))
                } else {
                    List {
                        ForEach(store.authorizedCoworkSkillRoots) { root in
                            HStack {
                                Image(systemName: FileManager.default.isReadableFile(atPath: root.path) ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                                    .foregroundStyle(FileManager.default.isReadableFile(atPath: root.path) ? .green : .orange)
                                VStack(alignment: .leading) {
                                    Text(root.name)
                                    Text(root.path).font(.caption.monospaced()).foregroundStyle(.secondary)
                                }
                                Spacer()
                                Button { store.revealInFinder(path: root.path) } label: { Image(systemName: "folder") }
                                    .buttonStyle(.borderless)
                                Button(role: .destructive) { store.removeCoworkSkillRoot(root) } label: { Image(systemName: "minus.circle") }
                                    .buttonStyle(.borderless)
                            }
                        }
                    }
                    .frame(minHeight: 130)
                }
            }
            .padding(20)
            .tabItem { Label("Discovery", systemImage: "folder.badge.gearshape") }

            VStack(alignment: .leading, spacing: 10) {
                Text("Privacy").font(.title2.bold())
                Text("Inventory data is discovered locally. Secrets are redacted from the MCP summary before it reaches the UI.")
                    .foregroundStyle(.secondary)
                Text("If macOS denied OneDrive or cloud-folder access, add the exact skills folder under Discovery. If access is still denied, open System Settings and allow the app under Privacy & Security → Files and Folders.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Button("Open System Settings") { store.openSystemSettings() }
                Spacer()
            }
            .padding(20)
            .tabItem { Label("Privacy", systemImage: "hand.raised") }

            KeybindingsSettingsView()
                .tabItem { Label("Keybindings", systemImage: "keyboard") }

            Form {
                LabeledContent("Version", value: BuildInfo.version)
                LabeledContent("Build", value: BuildInfo.build)
                Text("Runtime MCP probing, config editing, and network access are intentionally not part of this build. Static sources are shown with evidence and redaction instead.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .padding(20)
            .tabItem { Label("Advanced", systemImage: "slider.horizontal.3") }
        }
        .frame(width: 600, height: 420)
    }
}

private struct KeybindingsSettingsView: View {
    private let bindings = [
        ("Open Settings", "⌘ ,", "Open this preferences window."),
        ("Rescan Inventory", "⌘ R", "Refresh all known global and selected workspace sources."),
        ("Add Workspace", "⇧ ⌘ O", "Choose one or more folders to inspect for workspace-level skills and MCP configurations."),
        ("Open Skill Details", "Click", "Click a skill row to open its separate detail sheet."),
        ("Open Actions", "Control-click", "Open copy, Finder, favorite, and Trash actions for an item.")
    ]

    var body: some View {
        List(bindings, id: \.0) { binding in
            HStack(alignment: .top, spacing: 14) {
                Text(binding.1)
                    .font(.system(.body, design: .monospaced).weight(.medium))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(.quaternary, in: RoundedRectangle(cornerRadius: 5))
                    .frame(width: 74, alignment: .center)
                VStack(alignment: .leading, spacing: 3) {
                    Text(binding.0).font(.headline)
                    Text(binding.2).font(.caption).foregroundStyle(.secondary)
                }
            }
            .padding(.vertical, 4)
        }
        .navigationTitle("Keybindings")
    }
}
