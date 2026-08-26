import SwiftUI

struct WorkspacesView: View {
    @Bindable var store: InventoryStore
    @State private var selectedWorkspaceID: String?
    @State private var editingWorkspace: Workspace?
    @State private var workspaceSummaryCache: [WorkspaceSummary] = []

    private var workspaceSummaries: [WorkspaceSummary] {
        workspaceSummaryCache
    }

    private func makeWorkspaceSummaries() -> [WorkspaceSummary] {
        let configured = store.workspaces.map { workspace in
            WorkspaceSummary(
                id: workspace.id.uuidString,
                name: workspace.name,
                path: workspace.path,
                isConfigured: true,
                enabledClients: workspace.enabledClients,
                skills: skills(for: workspace.name),
                mcps: mcps(for: workspace.name),
                plugins: plugins(for: workspace.name),
                diagnosticCount: diagnosticCount(in: workspace.path),
                configuredWorkspace: workspace
            )
        }

        let configuredNames = Set(configured.map { normalizedName($0.name) })
        let discoveredNames = Set(
            store.snapshot.skills.compactMap(workspaceName(for:))
                + store.snapshot.mcps.compactMap(workspaceName(for:))
                + store.snapshot.plugins.compactMap(workspaceName(for:))
        )

        let discovered = discoveredNames
            .filter { !configuredNames.contains(normalizedName($0)) }
            .map { name in
                WorkspaceSummary(
                    id: "discovered-" + normalizedName(name),
                    name: name,
                    path: nil,
                    isConfigured: false,
                    enabledClients: [],
                    skills: skills(for: name),
                    mcps: mcps(for: name),
                    plugins: plugins(for: name),
                    diagnosticCount: 0,
                    configuredWorkspace: nil
                )
            }

        return (configured + discovered).sorted { left, right in
            if left.isConfigured != right.isConfigured { return left.isConfigured }
            return left.name.localizedStandardCompare(right.name) == .orderedAscending
        }
    }

    private var selectedSummary: WorkspaceSummary? {
        if let selectedWorkspaceID, let selected = workspaceSummaries.first(where: { $0.id == selectedWorkspaceID }) {
            return selected
        }
        return workspaceSummaries.first
    }

    var body: some View {
        Group {
            if workspaceSummaries.isEmpty {
                ContentUnavailableView(
                    "No workspaces found",
                    systemImage: "folder.badge.plus",
                    description: Text("Add a repository or folder to inspect its workspace skills, MCP configurations, and plugins.")
                )
            } else {
                HStack(spacing: 0) {
                    List(selection: $selectedWorkspaceID) {
                        Section("Inventory by workspace") {
                            ForEach(workspaceSummaries) { summary in
                                WorkspaceListRow(summary: summary)
                                    .tag(summary.id)
                                    .contextMenu {
                                        if let path = summary.path {
                                            Button("Reveal in Finder") { store.revealInFinder(path: path) }
                                            Button("Copy Path") { store.copyToPasteboard(path) }
                                        }
                                        if let workspace = summary.configuredWorkspace {
                                            Divider()
                                            Button("Edit Workspace…") { editingWorkspace = workspace }
                                            Button("Remove Workspace", role: .destructive) { store.removeWorkspace(workspace) }
                                        }
                                    }
                            }
                        }
                    }
                    .listStyle(.sidebar)
                    .frame(minWidth: 260, idealWidth: 320, maxWidth: 380)

                    Divider()

                    if let selectedSummary {
                        WorkspaceDetailView(summary: selectedSummary, store: store) { workspace in
                            editingWorkspace = workspace
                        }
                    } else {
                        ContentUnavailableView("Select a workspace", systemImage: "folder", description: Text("Choose a workspace to review its inventory."))
                    }
                }
            }
        }
        .navigationTitle("Workspaces")
        .onAppear {
            rebuildWorkspaceSummaries()
            selectFirstWorkspaceIfNeeded()
        }
        .onChange(of: store.snapshot.scannedAt) { _, _ in
            rebuildWorkspaceSummaries()
        }
        .onChange(of: store.workspaces.map(\.id)) { _, _ in
            rebuildWorkspaceSummaries()
        }
        .onChange(of: workspaceSummaries.map(\.id)) { _, _ in
            selectFirstWorkspaceIfNeeded()
        }
        .sheet(item: $editingWorkspace) { workspace in
            WorkspaceEditorView(workspace: workspace) { name, enabledClients in
                store.updateWorkspace(workspace, name: name, enabledClients: enabledClients)
                editingWorkspace = nil
            }
            .frame(width: 440, height: 520)
        }
    }

    private func rebuildWorkspaceSummaries() {
        workspaceSummaryCache = makeWorkspaceSummaries()
    }

    private func selectFirstWorkspaceIfNeeded() {
        guard let first = workspaceSummaries.first else {
            selectedWorkspaceID = nil
            return
        }
        if selectedWorkspaceID == nil || !workspaceSummaries.contains(where: { $0.id == selectedWorkspaceID }) {
            selectedWorkspaceID = first.id
        }
    }

    private func skills(for name: String) -> [SkillItem] {
        store.snapshot.skills
            .filter { $0.scope == .workspace && $0.workspaceName.map { normalizedName($0) == normalizedName(name) } == true }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private func mcps(for name: String) -> [MCPItem] {
        store.snapshot.mcps
            .filter { $0.scope == .workspace && $0.workspaceName.map { normalizedName($0) == normalizedName(name) } == true }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private func plugins(for name: String) -> [PluginItem] {
        store.snapshot.plugins
            .filter { $0.scope == .workspace && $0.workspaceName.map { normalizedName($0) == normalizedName(name) } == true }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private func diagnosticCount(in workspacePath: String) -> Int {
        let root = URL(fileURLWithPath: workspacePath).standardizedFileURL.path
        return store.snapshot.diagnostics.filter { diagnostic in
            let path = URL(fileURLWithPath: diagnostic.path).standardizedFileURL.path
            return path == root || path.hasPrefix(root.hasSuffix("/") ? root : root + "/")
        }.count
    }

    private func workspaceName(for skill: SkillItem) -> String? {
        skill.scope == .workspace ? skill.workspaceName : nil
    }

    private func workspaceName(for mcp: MCPItem) -> String? {
        mcp.scope == .workspace ? mcp.workspaceName : nil
    }

    private func workspaceName(for plugin: PluginItem) -> String? {
        plugin.scope == .workspace ? plugin.workspaceName : nil
    }

    private func normalizedName(_ name: String) -> String {
        name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }
}

private struct WorkspaceSummary: Identifiable {
    let id: String
    let name: String
    let path: String?
    let isConfigured: Bool
    let enabledClients: Set<AgentClient>
    let skills: [SkillItem]
    let mcps: [MCPItem]
    let plugins: [PluginItem]
    let diagnosticCount: Int
    let configuredWorkspace: Workspace?

    var artifactCount: Int { skills.count + mcps.count + plugins.count }

    var clients: [AgentClient] {
        let artifactClients = Set(skills.flatMap(\.allClients) + mcps.map(\.client) + plugins.flatMap(\.allClients))
        let relevantClients = isConfigured ? enabledClients.union(artifactClients) : artifactClients
        return Array(relevantClients).sorted { $0.rawValue.localizedStandardCompare($1.rawValue) == .orderedAscending }
    }

    var issueCount: Int {
        skills.filter { $0.status == .invalid || $0.status == .disabled || $0.status == .inaccessible }.count
            + mcps.filter { $0.status == .invalid || $0.status == .disabled || $0.status == .inaccessible }.count
            + plugins.filter { $0.status == .invalid || $0.status == .disabled || $0.status == .inaccessible }.count
            + diagnosticCount
    }
}

private struct WorkspaceListRow: View {
    let summary: WorkspaceSummary

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: summary.isConfigured ? "folder" : "folder.badge.magnifyingglass")
                .foregroundStyle(summary.isConfigured ? Color.accentColor : .secondary)
                .frame(width: 18)

            VStack(alignment: .leading, spacing: 2) {
                Text(summary.name)
                    .lineLimit(1)
                Text(summary.detailLine)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(summary.name), \(summary.detailLine)")
    }
}

private extension WorkspaceSummary {
    var detailLine: String {
        let artifactLabel = artifactCount == 1 ? "artifact" : "artifacts"
        if isConfigured {
            return "\(artifactCount) \(artifactLabel) · \(enabledClients.count) clients enabled"
        }
        return "\(artifactCount) \(artifactLabel) · discovered automatically"
    }
}

private struct WorkspaceDetailView: View {
    let summary: WorkspaceSummary
    @Bindable var store: InventoryStore
    let onEdit: (Workspace) -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 12) {
                        Image(systemName: summary.isConfigured ? "folder.fill" : "folder.badge.magnifyingglass")
                            .font(.title2)
                            .foregroundStyle(summary.isConfigured ? Color.accentColor : .secondary)
                        Text(summary.name)
                            .font(.largeTitle.bold())
                        Spacer()
                        if summary.isConfigured {
                            Button("Edit…") {
                                if let workspace = summary.configuredWorkspace {
                                    onEdit(workspace)
                                }
                            }
                                .buttonStyle(.bordered)
                        }
                    }

                    if let path = summary.path {
                        Label {
                            Text(path)
                                .font(.caption.monospaced())
                                .textSelection(.enabled)
                                .lineLimit(2)
                        } icon: {
                            Image(systemName: "point.topleft.down.to.point.bottomright.curvepath")
                        }
                        .foregroundStyle(.secondary)
                    } else {
                        Label("Found during the automatic Developer folder scan", systemImage: "sparkles")
                            .foregroundStyle(.secondary)
                    }

                    Text(summary.isConfigured
                         ? "This workspace is selected for read-only scanning. Its workspace-scoped artifacts are grouped below."
                         : "This workspace has workspace-scoped artifacts in the current scan. Add its folder if you want to control its client coverage.")
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }

                WorkspaceMetrics(summary: summary)

                if !summary.clients.isEmpty {
                    GroupBox(summary.isConfigured ? "Enabled clients" : "Clients found") {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 150), alignment: .leading)], alignment: .leading, spacing: 8) {
                            ForEach(summary.clients) { client in
                                HStack(spacing: 8) {
                                    ClientLogo(client: client, size: 20)
                                    Text(client.rawValue)
                                }
                            }
                        }
                        .padding(4)
                    }
                }

                WorkspaceArtifactSection(title: "Skills", count: summary.skills.count, symbol: "sparkles", tint: .purple) {
                    ForEach(summary.skills) { skill in
                        WorkspaceSkillRow(skill: skill, store: store)
                    }
                }

                WorkspaceArtifactSection(title: "MCP configurations", count: summary.mcps.count, symbol: "point.3.connected.trianglepath.dotted", tint: .blue) {
                    ForEach(summary.mcps) { mcp in
                        WorkspaceMCPRow(mcp: mcp, store: store)
                    }
                }

                WorkspaceArtifactSection(title: "Plugins", count: summary.plugins.count, symbol: "puzzlepiece.extension", tint: .orange) {
                    ForEach(summary.plugins) { plugin in
                        WorkspacePluginRow(plugin: plugin, store: store)
                    }
                }

                if summary.artifactCount == 0 {
                    ContentUnavailableView(
                        "No workspace artifacts found",
                        systemImage: "folder",
                        description: Text("The scan did not find known skills, MCP configurations, or plugins in this workspace.")
                    )
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 24)
                }

                if summary.issueCount > 0 {
                    Label("\(summary.issueCount) item\(summary.issueCount == 1 ? "" : "s") need review", systemImage: "exclamationmark.triangle")
                        .font(.callout.weight(.medium))
                        .foregroundStyle(.orange)
                }

                Text("Inventory is read-only. The app reads known configuration files and SKILL.md metadata, but never starts an MCP server or executes plugin code.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(28)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

private struct WorkspaceMetrics: View {
    let summary: WorkspaceSummary

    var body: some View {
        HStack(spacing: 12) {
            WorkspaceMetric(value: summary.skills.count, label: "Skills", symbol: "sparkles", tint: .purple)
            WorkspaceMetric(value: summary.mcps.count, label: "MCP", symbol: "point.3.connected.trianglepath.dotted", tint: .blue, usesMCPLogo: true)
            WorkspaceMetric(value: summary.plugins.count, label: "Plugins", symbol: "puzzlepiece.extension", tint: .orange)
        }
    }
}

private struct WorkspaceMetric: View {
    let value: Int
    let label: String
    let symbol: String
    let tint: Color
    var usesMCPLogo = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if usesMCPLogo {
                ProtocolLogo(size: 20)
            } else {
                Image(systemName: symbol)
                    .foregroundStyle(tint)
            }
            Text("\(value)")
                .font(.title2.bold())
            Text(label)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12)
        .background(.quaternary, in: RoundedRectangle(cornerRadius: 10))
    }
}

private struct WorkspaceArtifactSection<Content: View>: View {
    let title: String
    let count: Int
    let symbol: String
    let tint: Color
    @ViewBuilder let content: () -> Content

    var body: some View {
        if count > 0 {
            GroupBox {
                VStack(alignment: .leading, spacing: 0, content: content)
            } label: {
                Label("\(title) · \(count)", systemImage: symbol)
                    .foregroundStyle(tint)
            }
        }
    }
}

private struct WorkspaceSkillRow: View {
    let skill: SkillItem
    @Bindable var store: InventoryStore

    var body: some View {
        WorkspaceArtifactRow(
            path: skill.path,
            copyPath: { store.copyToPasteboard(skill.path) },
            revealPath: { store.revealInFinder(path: skill.path) }
        ) {
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text(skill.name).font(.headline)
                    Spacer()
                    StatusBadge(status: skill.status)
                }
                Text(skill.summary)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                HStack(spacing: 6) {
                    ClientBadge(client: skill.primaryClient)
                    OriginBadge(origin: skill.origin)
                    Text(skill.path)
                        .font(.caption.monospaced())
                        .foregroundStyle(.tertiary)
                        .lineLimit(1)
                }
            }
        } actions: {
            Button(store.isFavorite(skill) ? "Remove Favorite" : "Add to Favorites") { store.toggleFavorite(skill) }
        }
    }
}

private struct WorkspaceMCPRow: View {
    let mcp: MCPItem
    @Bindable var store: InventoryStore

    var body: some View {
        WorkspaceArtifactRow(
            path: mcp.path,
            copyPath: { store.copyToPasteboard(mcp.path) },
            revealPath: { store.revealInFinder(path: mcp.path) }
        ) {
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    HStack(spacing: 8) {
                        ClientLogo(client: mcp.client, size: 18)
                        Text(mcp.name).font(.headline)
                    }
                    Spacer()
                    StatusBadge(status: mcp.status)
                }
                Text(mcp.endpoint)
                    .font(.subheadline.monospaced())
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    ClientBadge(client: mcp.client)
                    OriginBadge(origin: mcp.origin)
                    if mcp.hasSecretRisk {
                        Label("Redacted", systemImage: "eye.slash")
                            .foregroundStyle(.orange)
                    }
                    Text(mcp.path)
                        .font(.caption.monospaced())
                        .foregroundStyle(.tertiary)
                        .lineLimit(1)
                }
            }
        } actions: {
            Button(store.isFavorite(mcp) ? "Remove Favorite" : "Add to Favorites") { store.toggleFavorite(mcp) }
        }
    }
}

private struct WorkspacePluginRow: View {
    let plugin: PluginItem
    @Bindable var store: InventoryStore

    var body: some View {
        WorkspaceArtifactRow(
            path: plugin.path,
            copyPath: { store.copyToPasteboard(plugin.path) },
            revealPath: { store.revealInFinder(path: plugin.path) }
        ) {
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text(plugin.name).font(.headline)
                    Spacer()
                    StatusBadge(status: plugin.status)
                }
                Text(plugin.summary)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                HStack(spacing: 6) {
                    ClientBadge(client: plugin.primaryClient)
                    OriginBadge(origin: plugin.origin)
                    if !plugin.capabilities.isEmpty {
                        Text(plugin.capabilities.map(\.rawValue).joined(separator: " · "))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Text(plugin.path)
                        .font(.caption.monospaced())
                        .foregroundStyle(.tertiary)
                        .lineLimit(1)
                }
            }
        } actions: {
            EmptyView()
        }
    }
}

private struct WorkspaceArtifactRow<Content: View, Actions: View>: View {
    let path: String
    let copyPath: () -> Void
    let revealPath: () -> Void
    @ViewBuilder let content: () -> Content
    @ViewBuilder let actions: () -> Actions

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            content()
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, 10)
        .contentShape(Rectangle())
        .contextMenu {
            actions()
            Button("Copy Path") {
                copyPath()
            }
            Button("Reveal in Finder") {
                revealPath()
            }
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
            Text("Workspace settings")
                .font(.title2.bold())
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
                if enabled {
                    enabledClients.insert(client)
                } else {
                    enabledClients.remove(client)
                }
            }
        )
    }
}
