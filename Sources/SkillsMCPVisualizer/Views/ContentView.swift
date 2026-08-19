import SwiftUI

enum SidebarSection: String, CaseIterable, Identifiable {
    case overview = "Overview"
    case skills = "Skills"
    case mcpServers = "MCP Servers"
    case plugins = "Plugins & Marketplaces"
    case clients = "Clients"
    case workspaces = "Workspaces"
    case diagnostics = "Diagnostics"

    var id: String { rawValue }

    var symbolName: String {
        switch self {
        case .overview: "rectangle.3.group"
        case .skills: "sparkles"
        case .mcpServers: "point.3.connected.trianglepath.dotted"
        case .plugins: "puzzlepiece.extension"
        case .clients: "apps.iphone"
        case .workspaces: "folder"
        case .diagnostics: "exclamationmark.triangle"
        }
    }
}

struct ContentView: View {
    @Bindable var store: InventoryStore
    @SceneStorage("skills-mcp-visualizer.sidebar-selection") private var selectionRaw = SidebarSection.overview.rawValue
    @SceneStorage("skills-mcp-visualizer.skill-client-filter") private var skillClientRaw = ""
    @SceneStorage("skills-mcp-visualizer.mcp-client-filter") private var mcpClientRaw = ""
    @SceneStorage("skills-mcp-visualizer.mcp-risk-only") private var mcpRiskOnly = false
    @SceneStorage("skills-mcp-visualizer.inspector-visible") private var showInspector = false

    private var selection: SidebarSection { SidebarSection(rawValue: selectionRaw) ?? .overview }

    private var selectionBinding: Binding<SidebarSection?> {
        Binding(
            get: { SidebarSection(rawValue: selectionRaw) },
            set: { selectionRaw = ($0 ?? .overview).rawValue }
        )
    }

    private var skillClientFilter: Binding<AgentClient?> {
        Binding(
            get: { skillClientRaw.isEmpty ? nil : AgentClient(rawValue: skillClientRaw) },
            set: { skillClientRaw = $0?.rawValue ?? "" }
        )
    }

    private var mcpClientFilter: Binding<AgentClient?> {
        Binding(
            get: { mcpClientRaw.isEmpty ? nil : AgentClient(rawValue: mcpClientRaw) },
            set: { mcpClientRaw = $0?.rawValue ?? "" }
        )
    }

    var body: some View {
        NavigationSplitView {
            List(SidebarSection.allCases, selection: selectionBinding) { section in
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
                ScanStatusView(snapshot: store.snapshot, isScanning: store.isScanning, progress: store.scanProgress, automaticMessage: store.automaticRescanMessage, scanError: store.scanError, cancel: store.cancelScan)
                    .padding(12)
            }
        } detail: {
            Group {
                switch selection {
                case .overview: OverviewView(store: store) { destination, client, risksOnly in
                    if let client {
                        switch destination {
                        case .skills: skillClientRaw = client.rawValue
                        case .mcpServers: mcpClientRaw = client.rawValue
                        default: break
                        }
                    }
                    if destination == .mcpServers { mcpRiskOnly = risksOnly }
                    selectionRaw = destination.rawValue
                }
                case .skills: SkillBrowserView(store: store, clientFilter: skillClientFilter)
                case .mcpServers: MCPBrowserView(store: store, clientFilter: mcpClientFilter, riskOnly: $mcpRiskOnly)
                case .plugins: PluginBrowserView(store: store)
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
            store.scanIfNeeded()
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
    let progress: InventoryScanProgress?
    let automaticMessage: String?
    let scanError: String?
    let cancel: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if isScanning {
                HStack(spacing: 8) {
                    if let progress {
                        ProgressView(value: progress.fractionComplete) {
                            Text("Scanning sources…")
                        } currentValueLabel: {
                            Text("\(progress.completedSources)/\(progress.totalSources)")
                        }
                        .controlSize(.small)
                        .accessibilityValue("\(progress.completedSources) of \(progress.totalSources) sources")
                    } else {
                        ProgressView("Preparing sources…")
                            .controlSize(.small)
                    }
                    Spacer()
                    Button("Cancel", action: cancel)
                        .buttonStyle(.borderless)
                        .font(.caption)
                }
                if let progress {
                    Text(progress.currentSource)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                        .textSelection(.enabled)
                }
            } else {
                Label("Read-only inventory", systemImage: "lock.shield")
                    .font(.caption.weight(.medium))
                Text("\(snapshot.scannedSources) sources scanned")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                if let scanError {
                    Label("Inventory scan failed", systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(.orange)
                    Text(scanError)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .lineLimit(3)
                        .textSelection(.enabled)
                    Text("Use Rescan Inventory to try again.")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                } else if let automaticMessage {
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
                    Text("A local, read-only view of skills, MCP configurations, plugins, and marketplace catalogs across supported clients.")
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
                    Button { onNavigate(.plugins, nil, false) } label: {
                        MetricCard(title: "Installed plugins", value: store.snapshot.plugins.filter(\.isInstalled).count, symbol: "puzzlepiece.extension", tint: .purple)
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
                        Text("This review build reads local configuration, plugin manifests/catalogs, and SKILL.md metadata only. It never executes plugin or MCP code, starts servers, sends network traffic, or stores secret values.")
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
                            let pluginCount = store.snapshot.plugins.filter { $0.supports(client) }.count
                            HStack {
                                ClientLogo(client: client, size: 22)
                                Text(client.rawValue)
                                Spacer()
                                Text("\(skillCount) skills · \(mcpCount) MCP · \(pluginCount) plugins")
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
    @State private var detailClient: AgentClient?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Compare static evidence across supported clients. Counts are occurrences, not connection state.")
                .font(.callout)
                .foregroundStyle(.secondary)
                .padding(.horizontal, 20)
                .padding(.vertical, 12)

            Divider()

            ScrollView([.horizontal, .vertical]) {
                Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 12) {
                    GridRow {
                        Text("Client").bold()
                        Text("Skills").bold()
                        Text("Global").bold()
                        Text("Workspace").bold()
                        Text("MCP").bold()
                        Text("Plugins").bold()
                        Text("Marketplaces").bold()
                        Text("Risk").bold()
                        Text("Diagnostics").bold()
                    }
                    .accessibilityElement(children: .combine)

                    Divider()
                        .gridCellUnsizedAxes(.horizontal)

                    ForEach(AgentClient.allCases) { client in
                        let skills = snapshot.skills.filter { $0.supports(client) }
                        let mcp = snapshot.mcps.filter { $0.client == client }
                        let plugins = snapshot.plugins.filter { $0.supports(client) }
                        let marketplaces = snapshot.marketplaces.filter { $0.client == client }
                        let diagnostics = snapshot.diagnostics.filter { $0.client == client }
                        GridRow {
                            Button { detailClient = client } label: {
                                HStack(spacing: 8) {
                                    ClientLogo(client: client, size: 24)
                                    Text(client.rawValue)
                                }
                            }
                            .buttonStyle(.plain)
                            Text("\(skills.count)")
                            Text("\(skills.filter { $0.scope == .global }.count)")
                            Text("\(skills.filter { $0.scope == .workspace }.count)")
                            Text("\(mcp.count)")
                            Text("\(plugins.filter(\.isInstalled).count)/\(plugins.count)")
                            Text("\(marketplaces.filter(\.catalogLoaded).count)/\(marketplaces.count)")
                            Text("\(mcp.filter(\.hasSecretRisk).count)")
                            Text("\(diagnostics.count)")
                        }
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel("\(client.rawValue): \(skills.count) skills, \(mcp.count) MCP configurations, \(plugins.filter(\.isInstalled).count) installed of \(plugins.count) plugin evidence, \(marketplaces.filter(\.catalogLoaded).count) catalogs of \(marketplaces.count) marketplace references, \(mcp.filter(\.hasSecretRisk).count) secret-risk values, \(diagnostics.count) diagnostics")
                    }
                }
                .padding(20)
            }

            Divider()

            VStack(alignment: .leading, spacing: 8) {
                Text("Skill availability by client")
                    .font(.headline)
                Text("A check means the discovered skill path is native to or compatible with that client.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                ScrollView([.horizontal, .vertical]) {
                    Grid(alignment: .leading, horizontalSpacing: 18, verticalSpacing: 10) {
                        GridRow {
                            Text("Skill").bold()
                            ForEach(AgentClient.allCases) { client in
                                Text(client.rawValue).bold()
                            }
                        }
                        ForEach(Array(Set(snapshot.skills.map(\.name))).sorted(), id: \.self) { skillName in
                            GridRow {
                                Text(skillName)
                                ForEach(AgentClient.allCases) { client in
                                    let available = snapshot.skills.contains { $0.name == skillName && $0.supports(client) }
                                    Image(systemName: available ? "checkmark.circle.fill" : "minus")
                                        .foregroundStyle(available ? .green : .secondary)
                                        .accessibilityLabel("\(client.rawValue): \(available ? "available" : "not detected")")
                                }
                            }
                            .accessibilityElement(children: .combine)
                            .accessibilityLabel("\(skillName): " + AgentClient.allCases.map { client in
                                let available = snapshot.skills.contains { $0.name == skillName && $0.supports(client) }
                                return "\(client.rawValue) \(available ? "available" : "not detected")"
                            }.joined(separator: ", "))
                        }
                    }
                    .padding(.vertical, 4)
                }
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 14)
        }
        .navigationTitle("Clients")
        .sheet(item: $detailClient) { client in
            ClientDetailView(client: client, snapshot: snapshot)
                .frame(minWidth: 640, minHeight: 560)
        }
    }
}

private struct ClientDetailView: View {
    @Environment(\.dismiss) private var dismiss
    let client: AgentClient
    let snapshot: InventorySnapshot
    private let registry = ClientAdapterRegistry()
    private let sourceRegistry = ClientSourceRegistry()

    private var profile: StaticClientProfile { registry.profile(for: client) }
    private var skills: [SkillItem] { snapshot.skills.filter { $0.supports(client) } }
    private var mcps: [MCPItem] { snapshot.mcps.filter { $0.client == client } }
    private var diagnostics: [InventoryDiagnostic] { snapshot.diagnostics.filter { $0.client == client } }
    private var observedPaths: [String] {
        Set(skills.map(\.path) + mcps.map(\.path)).sorted()
    }
    private var candidatePaths: [String] {
        let global = sourceRegistry.globalMCPConfigSources(
            home: FileManager.default.homeDirectoryForCurrentUser,
            environment: ProcessInfo.processInfo.environment
        )[client, default: []].map(\.path)
        let project = sourceRegistry.projectMCPConfigPaths(for: client).map { "Workspace root/\($0)" }
        return Array(Set(global + project)).sorted()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: 14) {
                ClientLogo(client: client, size: 42)
                VStack(alignment: .leading, spacing: 5) {
                    Text(client.rawValue).font(.largeTitle.bold())
                    Text("Static source and adapter evidence")
                        .font(.title3)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button("Done") { dismiss() }
                    .buttonStyle(.bordered)
            }
            .padding(24)

            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    GroupBox("Evidence summary") {
                        Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 9) {
                            ClientDetailRow(label: "Skills", value: "\(skills.count)")
                            ClientDetailRow(label: "MCP configurations", value: "\(mcps.count)")
                            ClientDetailRow(label: "Plugins", value: "\(snapshot.plugins.filter { $0.supports(client) && $0.isInstalled }.count) installed · \(snapshot.plugins.filter { $0.supports(client) }.count) evidence")
                            ClientDetailRow(label: "Marketplaces", value: "\(snapshot.marketplaces.filter { $0.client == client && $0.catalogLoaded }.count) catalogs · \(snapshot.marketplaces.filter { $0.client == client }.count) refs")
                            ClientDetailRow(label: "Diagnostics", value: "\(diagnostics.count)")
                            ClientDetailRow(label: "Version", value: profile.versionNote)
                            ClientDetailRow(label: "Runtime", value: "Not probed")
                        }
                        .padding(4)
                    }

                    GroupBox("Known static source rules") {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach(candidatePaths, id: \.self) { path in
                                Label(path, systemImage: "doc.text")
                                    .font(.caption.monospaced())
                                    .textSelection(.enabled)
                            }
                            if candidatePaths.isEmpty {
                                Text("No stable local configuration path is defined for this client.")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                        .padding(4)
                    }

                    GroupBox("Observed source evidence") {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach(observedPaths, id: \.self) { path in
                                Label(path, systemImage: "checkmark.circle")
                                    .font(.caption.monospaced())
                                    .textSelection(.enabled)
                            }
                            if observedPaths.isEmpty {
                                Text("No readable static occurrence was found for this client.")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                        .padding(4)
                    }

                    GroupBox("Suggested next steps") {
                        VStack(alignment: .leading, spacing: 7) {
                            if observedPaths.isEmpty {
                                Label("Add a workspace or configure a known local source, then rescan.", systemImage: "arrow.clockwise")
                            } else if !diagnostics.isEmpty {
                                Label("Review this client’s diagnostics before treating any definition as loadable.", systemImage: "exclamationmark.triangle")
                            } else {
                                Label("Open an occurrence to inspect precedence, redaction, and static loadability evidence.", systemImage: "magnifyingglass")
                            }
                            Text(profile.limitation)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        .padding(4)
                    }

                    GroupBox("Plugin support") {
                        Text(profile.pluginSupport)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(4)
                    }

                    GroupBox("Marketplace support") {
                        Text(profile.marketplaceSupport)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(4)
                    }

                    if let documentationURL = profile.documentationURL {
                        GroupBox("Documentation") {
                            Link(destination: documentationURL) {
                                Label("Open official \(client.rawValue) documentation", systemImage: "arrow.up.right.square")
                            }
                            .padding(4)
                        }
                    }
                }
                .padding(24)
            }
        }
        .navigationTitle(client.rawValue)
    }
}

private struct ClientDetailRow: View {
    let label: String
    let value: String

    var body: some View {
        GridRow {
            Text(label).foregroundStyle(.secondary)
            Text(value).textSelection(.enabled)
        }
    }
}

private struct WorkspacesView: View {
    @Bindable var store: InventoryStore
    @State private var editingWorkspace: Workspace?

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
                        Button { editingWorkspace = workspace } label: {
                            Image(systemName: "slider.horizontal.3")
                        }
                        .buttonStyle(.borderless)
                        .accessibilityLabel("Edit \(workspace.name)")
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
        .sheet(item: $editingWorkspace) { workspace in
            WorkspaceEditorView(workspace: workspace) { name, enabledClients in
                store.updateWorkspace(workspace, name: name, enabledClients: enabledClients)
                editingWorkspace = nil
            }
            .frame(width: 440, height: 520)
        }
    }
}

private struct WorkspaceEditorView: View {
    @Environment(\.dismiss) private var dismiss
    let workspace: Workspace
    let save: (String, Set<AgentClient>) -> Void
    @State private var name: String
    @State private var enabledClients: Set<AgentClient>

    init(workspace: Workspace, save: @escaping (String, Set<AgentClient>) -> Void) {
        self.workspace = workspace
        self.save = save
        _name = State(initialValue: workspace.name)
        _enabledClients = State(initialValue: workspace.enabledClients)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Workspace settings").font(.title2.bold())
            Form {
                TextField("Name", text: $name)
                LabeledContent("Folder", value: workspace.path)
                Section("Scan clients") {
                    ForEach(AgentClient.allCases) { client in
                        Toggle(isOn: clientBinding(for: client)) {
                            Label(client.rawValue, systemImage: client.symbolName)
                        }
                    }
                }
            }
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }
                Button("Save") { save(name, enabledClients) }
                    .keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
    }

    private func clientBinding(for client: AgentClient) -> Binding<Bool> {
        Binding(
            get: { enabledClients.contains(client) },
            set: { enabled in
                if enabled { enabledClients.insert(client) } else { enabledClients.remove(client) }
            }
        )
    }
}

private struct DiagnosticsView: View {
    let snapshot: InventorySnapshot
    @SceneStorage("skills-mcp-visualizer.diagnostics-search") private var search = ""
    @SceneStorage("skills-mcp-visualizer.diagnostics-severity") private var severityRaw = ""
    @SceneStorage("skills-mcp-visualizer.diagnostics-client") private var clientRaw = ""

    private var filteredDiagnostics: [InventoryDiagnostic] {
        let severity = severityRaw.isEmpty ? nil : DiagnosticSeverity(rawValue: severityRaw)
        let client = clientRaw.isEmpty ? nil : AgentClient(rawValue: clientRaw)
        return snapshot.diagnostics.filter { diagnostic in
            let matchesSearch = search.isEmpty || diagnostic.message.localizedCaseInsensitiveContains(search) || diagnostic.path.localizedCaseInsensitiveContains(search)
            let matchesSeverity = severity == nil || diagnostic.severity == severity
            let matchesClient = client == nil || diagnostic.client == client
            return matchesSearch && matchesSeverity && matchesClient
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                TextField("Filter diagnostics", text: $search)
                    .textFieldStyle(.roundedBorder)
                    .accessibilityLabel("Filter diagnostics")
                Picker("Severity", selection: $severityRaw) {
                    Text("All severities").tag("")
                    ForEach(DiagnosticSeverity.allCases, id: \.rawValue) { severity in
                        Text(severity.rawValue).tag(severity.rawValue)
                    }
                }
                .frame(width: 150)
                Picker("Client", selection: $clientRaw) {
                    Text("All clients").tag("")
                    ForEach(AgentClient.allCases) { client in
                        Text(client.rawValue).tag(client.rawValue)
                    }
                }
                .frame(width: 180)
                if !search.isEmpty || !severityRaw.isEmpty || !clientRaw.isEmpty {
                    Button("Clear") {
                        search = ""
                        severityRaw = ""
                        clientRaw = ""
                    }
                    .buttonStyle(.borderless)
                }
            }
            .padding(.horizontal)
            .padding(.vertical, 8)
            .background(.bar)

            List(filteredDiagnostics) { diagnostic in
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
                .accessibilityElement(children: .combine)
                .accessibilityLabel("\(diagnostic.severity.rawValue): \(diagnostic.message), \(diagnostic.path)")
            }
            .overlay { EmptyState(count: filteredDiagnostics.count, title: "No diagnostics match", message: "Try clearing a filter or run a fresh scan.", symbol: "checkmark.seal") }
        }
        .navigationTitle("Diagnostics (\(filteredDiagnostics.count))")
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
    var body: some View {
        TabView {
            Form {
                Text("Inventory scans run when you choose Rescan Inventory. On launch, cached data is reused until it is 24 hours old, then refreshed automatically.")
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

            MarketplaceCatalogSettingsView(store: store)
                .tabItem { Label("Marketplaces", systemImage: "shippingbox") }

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

                Divider()

                VStack(alignment: .leading, spacing: 8) {
                    Text("Workspace discovery")
                        .font(.headline)
                    Toggle(
                        "Scan the Developer folder for workspace skills",
                        isOn: Binding(
                            get: { store.developerFolderScanEnabled },
                            set: { enabled in store.setDeveloperFolderScanEnabled(enabled) }
                        )
                    )
                    LabeledContent("Folder", value: store.developerFolderURL.path)
                        .font(.caption)
                    Text("When enabled, the app finds Git repositories under this folder and reads their known workspace skill paths. These records appear with Workspace scope, not Global scope. Rescanning starts automatically when you change this setting.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    if !FileManager.default.fileExists(atPath: store.developerFolderURL.path) {
                        Label("The Developer folder is not available at this path.", systemImage: "exclamationmark.triangle")
                            .font(.caption)
                            .foregroundStyle(.orange)
                    }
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
                Text("Runtime MCP probing and config editing remain outside this build. Optional network access is limited to read-only marketplace catalog metadata after explicit opt-in.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .padding(20)
            .tabItem { Label("Advanced", systemImage: "slider.horizontal.3") }
        }
        .frame(width: 620, height: 500)
    }
}

private struct MarketplaceCatalogSettingsView: View {
    @Bindable var store: InventoryStore

    private var accountSelection: Binding<String> {
        Binding(
            get: { store.selectedGitHubAccountKey ?? "" },
            set: { value in
                store.selectGitHubAccount(store.githubAccounts.first { $0.id == value })
            }
        )
    }

    var body: some View {
        Form {
            Section("Read-only catalog refresh") {
                Toggle(
                    "Allow marketplace catalog refresh",
                    isOn: Binding(
                        get: { store.catalogRefreshEnabled },
                        set: { store.setCatalogRefreshEnabled($0) }
                    )
                )
                Text("Off by default. When enabled, the app fetches marketplace.json metadata only; it never installs, clones, imports, or executes plugin code.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Button {
                    store.refreshCatalogs()
                } label: {
                    if store.isRefreshingCatalogs {
                        ProgressView()
                            .controlSize(.small)
                        Text("Refreshing…")
                    } else {
                        Label("Refresh known catalogs", systemImage: "arrow.clockwise")
                    }
                }
                .disabled(!store.catalogRefreshEnabled || store.isRefreshingCatalogs)
                if let progress = store.catalogRefreshProgress, store.isRefreshingCatalogs {
                    ProgressView(value: progress.fractionComplete) {
                        Text("Catalog refresh")
                    } currentValueLabel: {
                        Text("\(progress.completed)/\(progress.total)")
                    }
                    .controlSize(.small)
                    Text(progress.message)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                }
            }

            Section("GitHub CLI account") {
                Text("Private GitHub catalogs use the selected, already-active account through read-only `gh api` calls. The app reads account names with `gh auth status`; it never asks for, stores, or displays a token or changes your gh login.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Button {
                    store.discoverGitHubAccounts()
                } label: {
                    if store.isDiscoveringGitHubAccounts {
                        ProgressView()
                            .controlSize(.small)
                        Text("Checking gh…")
                    } else {
                        Label("Discover GitHub accounts", systemImage: "person.crop.circle.badge.checkmark")
                    }
                }
                .disabled(store.isDiscoveringGitHubAccounts || store.isRefreshingCatalogs)
                if let message = store.githubAccountMessage {
                    HStack(spacing: 8) {
                        if store.isDiscoveringGitHubAccounts {
                            ProgressView()
                                .controlSize(.small)
                                .accessibilityLabel("Checking GitHub CLI")
                        }
                        Text(message)
                            .font(.caption)
                            .foregroundStyle(store.githubAccounts.isEmpty && !store.isDiscoveringGitHubAccounts ? .orange : .secondary)
                            .textSelection(.enabled)
                    }
                } else if store.githubAccounts.isEmpty {
                    Text("No accounts discovered yet. Public GitHub and URL catalogs do not require an account.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                if !store.githubAccounts.isEmpty {
                    Picker("Account", selection: accountSelection) {
                        Text("No selected account").tag("")
                        ForEach(store.githubAccounts) { account in
                            Text(account.label + (account.isActive ? " · active" : ""))
                                .tag(account.id)
                        }
                    }
                }
            }

            if store.catalogRefreshMessage != nil || !store.catalogRefreshOutcomes.isEmpty || !store.catalogRefreshMessages.isEmpty {
                Section("Refresh status") {
                    if let progress = store.catalogRefreshProgress, store.isRefreshingCatalogs {
                        ProgressView(value: progress.fractionComplete) {
                            Text("Refreshing catalogs…")
                        } currentValueLabel: {
                            Text("\(progress.completed)/\(progress.total)")
                        }
                        .controlSize(.small)
                    }
                    if let message = store.catalogRefreshMessage {
                        HStack(spacing: 8) {
                            if store.isRefreshingCatalogs {
                                ProgressView()
                                    .controlSize(.small)
                                    .accessibilityLabel("Refreshing catalogs")
                            }
                            Text(message)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .textSelection(.enabled)
                        }
                    }
                    ForEach(store.catalogRefreshOutcomes) { outcome in
                        HStack(alignment: .top, spacing: 8) {
                            Image(systemName: outcome.state.symbolName)
                                .foregroundStyle(outcome.state == .loaded ? .green : .orange)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(outcome.marketplaceName)
                                    .font(.caption.weight(.medium))
                                Text(outcome.detail)
                                    .font(.caption2)
                                    .foregroundStyle(.secondary)
                                Text(outcome.source)
                                    .font(.caption2.monospaced())
                                    .foregroundStyle(.tertiary)
                                    .lineLimit(2)
                                    .textSelection(.enabled)
                            }
                        }
                    }
                    if !store.catalogRefreshMessages.isEmpty {
                        VStack(alignment: .leading, spacing: 3) {
                            Text("Diagnostics")
                                .font(.caption.weight(.medium))
                            ForEach(store.catalogRefreshMessages, id: \.self) { message in
                                Text(message)
                                    .font(.caption2)
                                    .foregroundStyle(.secondary)
                                    .textSelection(.enabled)
                            }
                        }
                    }
                }
            }

            Section("Boundary") {
                Text("The refresh is intentionally catalog-only. Relative plugin sources remain catalog evidence until the client itself installs them locally; generic Git URLs are reported as unsupported rather than cloned.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .padding(12)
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
