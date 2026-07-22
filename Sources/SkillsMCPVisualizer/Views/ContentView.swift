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

    var body: some View {
        NavigationSplitView {
            List(SidebarSection.allCases, selection: $selection) { section in
                Label(section.rawValue, systemImage: section.symbolName)
                    .tag(section)
            }
            .navigationTitle("Inventory")
            .safeAreaInset(edge: .bottom) {
                ScanStatusView(snapshot: store.snapshot, isScanning: store.isScanning)
                    .padding(12)
            }
        } detail: {
            Group {
                switch selection ?? .overview {
                case .overview: OverviewView(store: store)
                case .skills: SkillsView(snapshot: store.snapshot)
                case .mcpServers: MCPServersView(snapshot: store.snapshot)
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
                }
            }
        }
        .task { store.scan() }
    }
}

private struct ScanStatusView: View {
    let snapshot: InventorySnapshot
    let isScanning: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if isScanning {
                ProgressView("Scanning sources…")
                    .controlSize(.small)
            } else {
                Label("Read-only inventory", systemImage: "lock.shield")
                    .font(.caption.weight(.medium))
                Text("\(snapshot.scannedSources) sources scanned")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
        }
    }
}

private struct OverviewView: View {
    @Bindable var store: InventoryStore

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Your agent inventory")
                        .font(.largeTitle.bold())
                    Text("A local, read-only view of skills and MCP server configurations across six developer clients.")
                        .font(.title3)
                        .foregroundStyle(.secondary)
                }

                LazyVGrid(columns: [GridItem(.adaptive(minimum: 170), spacing: 14)], spacing: 14) {
                    MetricCard(title: "Skill occurrences", value: store.snapshot.skills.count, symbol: "sparkles", tint: .purple)
                    MetricCard(title: "MCP configurations", value: store.snapshot.mcps.count, symbol: "point.3.connected.trianglepath.dotted", tint: .blue)
                    MetricCard(title: "Active clients", value: store.snapshot.activeClients.count, symbol: "apps.iphone", tint: .orange)
                    MetricCard(title: "Workspaces", value: store.workspaces.count, symbol: "folder", tint: .green)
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
                            let skillCount = store.snapshot.skills.filter { $0.client == client }.count
                            let mcpCount = store.snapshot.mcps.filter { $0.client == client }.count
                            HStack {
                                Image(systemName: client.symbolName)
                                    .frame(width: 22)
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

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Image(systemName: symbol)
                .font(.title2)
                .foregroundStyle(tint)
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

private struct SkillsView: View {
    let snapshot: InventorySnapshot
    @State private var search = ""

    private var items: [SkillItem] {
        guard !search.isEmpty else { return snapshot.skills }
        return snapshot.skills.filter { $0.name.localizedCaseInsensitiveContains(search) || $0.summary.localizedCaseInsensitiveContains(search) || $0.path.localizedCaseInsensitiveContains(search) }
    }

    var body: some View {
        List(items) { item in
            VStack(alignment: .leading, spacing: 5) {
                HStack {
                    Label(item.name, systemImage: "sparkles")
                        .font(.headline)
                    Spacer()
                    ClientBadge(client: item.client)
                    ScopeBadge(scope: item.scope)
                }
                Text(item.summary)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                Text(item.path)
                    .font(.caption.monospaced())
                    .foregroundStyle(.tertiary)
                    .textSelection(.enabled)
            }
            .padding(.vertical, 4)
        }
        .overlay { EmptyState(count: items.count, title: "No skills discovered", message: "Add a workspace or check that your skill directories contain SKILL.md files.", symbol: "sparkles") }
        .searchable(text: $search, prompt: "Search skills")
        .navigationTitle("Skills (\(snapshot.skills.count))")
    }
}

private struct MCPServersView: View {
    let snapshot: InventorySnapshot
    @State private var search = ""

    private var items: [MCPItem] {
        guard !search.isEmpty else { return snapshot.mcps }
        return snapshot.mcps.filter { $0.name.localizedCaseInsensitiveContains(search) || $0.endpoint.localizedCaseInsensitiveContains(search) || $0.path.localizedCaseInsensitiveContains(search) }
    }

    var body: some View {
        List(items) { item in
            VStack(alignment: .leading, spacing: 5) {
                HStack {
                    Label(item.name, systemImage: item.transport.symbolName)
                        .font(.headline)
                    Spacer()
                    Text(item.transport.rawValue)
                        .font(.caption.weight(.medium))
                        .padding(.horizontal, 7).padding(.vertical, 3)
                        .background(.blue.opacity(0.13), in: Capsule())
                    ClientBadge(client: item.client)
                    ScopeBadge(scope: item.scope)
                }
                Text(item.endpoint)
                    .font(.subheadline.monospaced())
                    .foregroundStyle(.secondary)
                    .textSelection(.enabled)
                Text(item.path)
                    .font(.caption.monospaced())
                    .foregroundStyle(.tertiary)
                    .textSelection(.enabled)
            }
            .padding(.vertical, 4)
        }
        .overlay { EmptyState(count: items.count, title: "No MCP configurations discovered", message: "The scanner checks each supported client's documented configuration locations.", symbol: "point.3.connected.trianglepath.dotted") }
        .searchable(text: $search, prompt: "Search MCP servers")
        .navigationTitle("MCP Servers (\(snapshot.mcps.count))")
    }
}

private struct ClientsView: View {
    let snapshot: InventorySnapshot

    var body: some View {
        List {
            ForEach([AgentClient.copilot, .vscode, .claude, .codex, .cursor, .opencode], id: \.self) { client in
                ClientRow(client: client, snapshot: snapshot)
            }
        }
        .navigationTitle("Clients")
    }
}

private struct ClientRow: View {
    let client: AgentClient
    let snapshot: InventorySnapshot

    private var skillCount: Int { snapshot.skills.lazy.filter { $0.client == client }.count }
    private var mcpCount: Int { snapshot.mcps.lazy.filter { $0.client == client }.count }

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: client.symbolName)
                .font(.title2)
                .frame(width: 30)
                .foregroundStyle(.tint)
            VStack(alignment: .leading) {
                Text(client.rawValue).font(.headline)
                Text("\(skillCount) skill occurrences · \(mcpCount) MCP configurations")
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

private struct ClientBadge: View {
    let client: AgentClient
    var body: some View {
        Text(client.rawValue)
            .font(.caption.weight(.medium))
            .padding(.horizontal, 7).padding(.vertical, 3)
            .background(.quaternary, in: Capsule())
    }
}

private struct ScopeBadge: View {
    let scope: InventoryScope
    var body: some View {
        Label(scope.rawValue, systemImage: scope.symbolName)
            .font(.caption)
            .foregroundStyle(.secondary)
    }
}

private struct EmptyState: View {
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
    @AppStorage("autoRescan") private var autoRescan = true
    var body: some View {
        TabView {
            Form {
                Toggle("Rescan when the app opens", isOn: $autoRescan)
                Text("The current review build does not watch files or launch any configured MCP servers.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .padding(20)
            .tabItem { Label("General", systemImage: "gear") }

            VStack(alignment: .leading, spacing: 10) {
                Text("Privacy").font(.title2.bold())
                Text("Inventory data is discovered locally. Secrets are redacted from the MCP summary before it reaches the UI.")
                    .foregroundStyle(.secondary)
                Spacer()
            }
            .padding(20)
            .tabItem { Label("Privacy", systemImage: "hand.raised") }
        }
        .frame(width: 480, height: 240)
    }
}
