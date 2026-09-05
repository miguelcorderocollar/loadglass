import SwiftUI

struct SkillBrowserView: View {
    @Bindable var store: InventoryStore
    @Binding var clientFilter: AgentClient?
    @SceneStorage("skills-mcp-visualizer.skills-search") private var search = ""
    @SceneStorage("skills-mcp-visualizer.skills-mode") private var modeRaw = SkillBrowserMode.all.rawValue
    @SceneStorage("skills-mcp-visualizer.skills-scope") private var scopeRaw = ""
    @SceneStorage("skills-mcp-visualizer.skills-origin") private var originRaw = ""
    @SceneStorage("skills-mcp-visualizer.skills-favorites-only") private var favoritesOnly = false
    @State private var selectedSkillID: UUID?
    @State private var expandedPluginGroups: Set<String> = []
    @State private var expandedWorkspaceGroups: Set<String> = []

    private var mode: SkillBrowserMode {
        SkillBrowserMode(rawValue: modeRaw) ?? .all
    }

    private var selectedScope: InventoryScope? { scopeRaw.isEmpty ? nil : InventoryScope(rawValue: scopeRaw) }
    private var selectedOrigin: InventoryOriginFilter? { originRaw.isEmpty ? nil : InventoryOriginFilter(rawValue: originRaw) }

    private var modeBinding: Binding<SkillBrowserMode> {
        Binding(get: { mode }, set: { modeRaw = $0.rawValue })
    }

    private var scopeBinding: Binding<InventoryScope?> {
        Binding(
            get: { selectedScope },
            set: { scopeRaw = $0?.rawValue ?? "" }
        )
    }

    private var originBinding: Binding<InventoryOriginFilter?> {
        Binding(
            get: { selectedOrigin },
            set: { originRaw = $0?.rawValue ?? "" }
        )
    }

    var body: some View {
        let content = makeContent()
        let selectedSkill = selectedSkill(in: content.visibleItems)
        let indexReady = store.skillBrowserIndex.isReady(for: store.snapshot)

        return HStack(spacing: 0) {
            VStack(spacing: 0) {
                SkillModeFilterBar(mode: modeBinding, isPreparing: !indexReady)
                InventoryFilterBar(client: $clientFilter, scope: scopeBinding, favoritesOnly: $favoritesOnly, availableClients: store.snapshot.activeClients, origin: originBinding)
                if indexReady {
                    List(selection: $selectedSkillID) {
                        if mode == .all || mode == .plugins {
                            ForEach(content.pluginGroups) { group in
                                DisclosureGroup(isExpanded: expansionBinding(for: group.id)) {
                                    ForEach(group.skills) { item in
                                        SkillRow(item: item, favorite: store.isFavorite(item), visibleClients: store.snapshot.activeClients)
                                            .tag(item.id)
                                            .contextMenu { SkillActions(skill: item, store: store) }
                                    }
                                } label: {
                                    SkillPluginGroupRow(plugin: group.plugin, skillCount: group.skills.count)
                                }
                            }
                        }

                        if (mode == .all || mode == .standalone) && !content.standaloneItems.isEmpty {
                            Section("Standalone skills") {
                                ForEach(content.standaloneItems) { item in
                                    SkillRow(item: item, favorite: store.isFavorite(item), visibleClients: store.snapshot.activeClients)
                                        .tag(item.id)
                                        .contextMenu { SkillActions(skill: item, store: store) }
                                }
                            }
                        }

                        if (mode == .all || mode == .workspaces) && !content.workspaceGroups.isEmpty {
                            Section("Workspace skills") {
                                ForEach(content.workspaceGroups) { group in
                                    DisclosureGroup(isExpanded: workspaceExpansionBinding(for: group.id)) {
                                        ForEach(group.skills) { item in
                                            SkillRow(item: item, favorite: store.isFavorite(item), visibleClients: store.snapshot.activeClients)
                                                .tag(item.id)
                                                .contextMenu { SkillActions(skill: item, store: store) }
                                        }
                                    } label: {
                                        SkillWorkspaceGroupRow(workspaceName: group.workspaceName, skillCount: group.skills.count)
                                    }
                                }
                            }
                        }
                    }
                    .listStyle(.inset)
                    .overlay {
                        EmptyState(count: content.visibleItems.count, title: "No skills match", message: "Adjust the filters, add a workspace, or check that skill folders contain SKILL.md.", symbol: "sparkles")
                    }
                } else {
                    VStack(spacing: 10) {
                        ProgressView()
                            .controlSize(.small)
                        Text("Preparing skill groups…")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
            .frame(maxWidth: .infinity)

            if let selectedSkill {
                Divider()
                SkillDetailView(skill: selectedSkill, store: store, visibleClients: store.snapshot.activeClients)
                    .frame(minWidth: 390, idealWidth: 520, maxWidth: 680)
            }
        }
        .searchable(text: $search, prompt: "Search skills")
        .navigationTitle("Skills (\(store.snapshot.skills.count))")
        .onChange(of: store.snapshot.activeClients) { _, clients in
            if let clientFilter, !clients.contains(clientFilter) {
                self.clientFilter = nil
            }
        }
    }

    private func makeContent() -> SkillBrowserContent {
        let normalizedSearch = search.trimmingCharacters(in: .whitespacesAndNewlines)
        let favoritePaths = store.favoriteSkillPaths
        let filteredItems = store.snapshot.skills.filter { item in
            let matchesSearch = normalizedSearch.isEmpty || [item.name, item.summary, item.path]
                .joined(separator: " ")
                .localizedCaseInsensitiveContains(normalizedSearch)
            let matchesClient = clientFilter.map { item.supports($0) } ?? true
            let matchesOrigin = selectedOrigin?.matches(item.origin) ?? true
            let matchesScope = selectedScope.map { item.scope == $0 } ?? true
            return matchesSearch && matchesClient && matchesScope && matchesOrigin && (!favoritesOnly || favoritePaths.contains(item.path))
        }
        .sorted { left, right in
            let leftPinned = favoritePaths.contains(left.path)
            let rightPinned = favoritePaths.contains(right.path)
            if leftPinned != rightPinned { return leftPinned }
            return left.name.localizedStandardCompare(right.name) == .orderedAscending
        }

        let index = store.skillBrowserIndex
        let activePluginIDs = Set(index.activePluginIDs)
        let activePlugins = store.snapshot.plugins
            .filter { activePluginIDs.contains($0.id) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        var skillsByPluginID: [UUID: [SkillItem]] = [:]
        var standaloneItems: [SkillItem] = []
        let workspaceItems = filteredItems.filter { $0.scope == .workspace }
        for item in filteredItems where item.scope != .workspace {
            if let pluginID = index.pluginIDBySkillID[item.id] {
                skillsByPluginID[pluginID, default: []].append(item)
            } else {
                standaloneItems.append(item)
            }
        }
        let groups = activePlugins.compactMap { plugin -> SkillPluginGroup? in
            let skills = skillsByPluginID[plugin.id] ?? []
            guard !skills.isEmpty else { return nil }
            return SkillPluginGroup(plugin: plugin, skills: skills)
        }
        let workspaceGroups = Dictionary(grouping: workspaceItems) { $0.workspaceName ?? "Workspace" }
            .map { SkillWorkspaceGroup(workspaceName: $0.key, skills: $0.value) }
            .sorted { $0.workspaceName.localizedStandardCompare($1.workspaceName) == .orderedAscending }
        let visibleItems: [SkillItem]
        switch mode {
        case .all: visibleItems = filteredItems
        case .plugins: visibleItems = groups.flatMap(\.skills)
        case .standalone: visibleItems = standaloneItems
        case .workspaces: visibleItems = workspaceItems
        }
        return SkillBrowserContent(visibleItems: visibleItems, pluginGroups: groups, standaloneItems: standaloneItems, workspaceGroups: workspaceGroups)
    }

    private func selectedSkill(in items: [SkillItem]) -> SkillItem? {
        guard let selectedSkillID else { return nil }
        return items.first { $0.id == selectedSkillID } ?? store.snapshot.skills.first { $0.id == selectedSkillID }
    }

    private func expansionBinding(for id: String) -> Binding<Bool> {
        Binding(
            get: { expandedPluginGroups.contains(id) },
            set: { isExpanded in
                if isExpanded {
                    expandedPluginGroups.insert(id)
                } else {
                    expandedPluginGroups.remove(id)
                }
            }
        )
    }

    private func workspaceExpansionBinding(for id: String) -> Binding<Bool> {
        Binding(
            get: { expandedWorkspaceGroups.contains(id) },
            set: { isExpanded in
                if isExpanded {
                    expandedWorkspaceGroups.insert(id)
                } else {
                    expandedWorkspaceGroups.remove(id)
                }
            }
        )
    }
}

private struct SkillBrowserContent {
    let visibleItems: [SkillItem]
    let pluginGroups: [SkillPluginGroup]
    let standaloneItems: [SkillItem]
    let workspaceGroups: [SkillWorkspaceGroup]
}

private enum SkillBrowserMode: String, CaseIterable, Identifiable {
    case all = "All"
    case plugins = "Plugins"
    case standalone = "Standalone"
    case workspaces = "Workspace"

    var id: String { rawValue }
}

private struct SkillModeFilterBar: View {
    @Binding var mode: SkillBrowserMode
    let isPreparing: Bool

    var body: some View {
        HStack {
            Picker("View", selection: $mode) {
                ForEach(SkillBrowserMode.allCases) { mode in
                    Text(mode.rawValue).tag(mode)
                }
            }
            .pickerStyle(.segmented)
            .frame(width: 330)
            if isPreparing {
                ProgressView()
                    .controlSize(.small)
                    .accessibilityLabel("Preparing skill groups")
                Text("Preparing skill groups…")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(.bar)
    }
}

private struct SkillPluginGroup: Identifiable {
    let plugin: PluginItem
    let skills: [SkillItem]

    var id: String { plugin.fingerprint }
}

private struct SkillWorkspaceGroup: Identifiable {
    let workspaceName: String
    let skills: [SkillItem]

    var id: String { workspaceName }
}

private struct SkillPluginGroupRow: View {
    let plugin: PluginItem
    let skillCount: Int

    var body: some View {
        HStack(spacing: 9) {
            Image(systemName: "puzzlepiece.extension")
                .foregroundStyle(plugin.isClientManaged ? .orange : .purple)
            VStack(alignment: .leading, spacing: 2) {
                Text(plugin.name).font(.headline)
                HStack(spacing: 7) {
                    Text(String(skillCount) + " skill" + (skillCount == 1 ? "" : "s"))
                    Text(plugin.isClientManaged ? "Client-managed" : "Plugin-bundled")
                }
                .font(.caption)
                .foregroundStyle(.secondary)
            }
            Spacer()
            if let marketplace = plugin.marketplaceName {
                Text(marketplace).font(.caption).foregroundStyle(.tertiary)
            }
        }
        .padding(.vertical, 3)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(plugin.name + ", " + String(skillCount) + " bundled skills, " + (plugin.isClientManaged ? "client-managed" : "plugin-bundled"))
    }
}

private struct SkillWorkspaceGroupRow: View {
    let workspaceName: String
    let skillCount: Int

    var body: some View {
        HStack(spacing: 9) {
            Image(systemName: "folder")
                .foregroundStyle(.green)
            VStack(alignment: .leading, spacing: 2) {
                Text(workspaceName).font(.headline)
                Text(String(skillCount) + " skill" + (skillCount == 1 ? "" : "s"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
        }
        .padding(.vertical, 3)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(workspaceName + ", " + String(skillCount) + " workspace skills")
    }
}

private struct SkillRow: View {
    let item: SkillItem
    let favorite: Bool
    let visibleClients: [AgentClient]

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            ClientLogo(client: item.primaryClient)
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text(item.name).font(.headline)
                    if favorite { Image(systemName: "star.fill").foregroundStyle(.yellow).accessibilityLabel("Favorite") }
                }
                Text(item.summary).lineLimit(1).foregroundStyle(.secondary)
                HStack(spacing: 7) {
                    ClientBadge(client: item.primaryClient)
                    CompatibleClientLogos(clients: item.compatibleClients.filter(visibleClients.contains))
                    ScopeBadge(scope: item.scope)
                    StatusBadge(status: item.status)
                    OriginBadge(origin: item.origin)
                    if let version = item.version { Text("v\(version)").font(.caption).foregroundStyle(.secondary) }
                }
            }
        }
        .padding(.vertical, 4)
    }
}

private struct SkillDetailView: View {
    let skill: SkillItem
    @Bindable var store: InventoryStore
    let visibleClients: [AgentClient]
    @State private var confirmTrash = false
    @State private var preview: RedactedSkillPreview?
    @State private var previewError: String?

    private var folderNodes: [FolderNode] { FolderOutline.load(forSkillAt: skill.path) }
    private var occurrences: [SkillItem] {
        store.snapshot.skills.filter { $0.name.caseInsensitiveCompare(skill.name) == .orderedSame }
    }
    private var relatedDiagnostics: [InventoryDiagnostic] {
        let folderPath = URL(fileURLWithPath: skill.path).deletingLastPathComponent().path
        return store.snapshot.diagnostics.filter { $0.path == skill.path || $0.path == folderPath }
    }

    private var relatedPlugins: [PluginItem] {
        store.snapshot.activePlugins(containing: skill)
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                HStack(alignment: .top, spacing: 14) {
                    ClientLogo(client: skill.primaryClient, size: 38)
                    VStack(alignment: .leading, spacing: 5) {
                        Text(skill.name).font(.largeTitle.bold())
                        Text(skill.summary).font(.title3).foregroundStyle(.secondary)
                        HStack(spacing: 8) {
                            ClientBadge(client: skill.primaryClient)
                            CompatibleClientLogos(clients: skill.compatibleClients.filter(visibleClients.contains), logoSize: 18, showsLabel: true)
                            StatusBadge(status: skill.status, emphasis: true)
                            OriginBadge(origin: skill.origin)
                        }
                    }
                    Spacer()
                    Button { store.toggleFavorite(skill) } label: {
                        Label(store.isFavorite(skill) ? "Unfavorite" : "Favorite", systemImage: store.isFavorite(skill) ? "star.fill" : "star")
                    }
                    .buttonStyle(.bordered)
                }

                GroupBox("Metadata") {
                    Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 9) {
                        MetadataRow(label: "Primary Client", value: skill.primaryClient.rawValue)
                        MetadataRow(label: "Compatible Clients", value: skill.compatibleClients.filter(visibleClients.contains).map(\.rawValue).joined(separator: ", ").nilIfEmpty ?? "None detected")
                        MetadataRow(label: "Scope", value: skill.scope.rawValue)
                        MetadataRow(label: "Version", value: skill.version ?? "Not declared")
                        MetadataRow(label: "Status", value: skill.status.rawValue)
                        MetadataRow(label: "Origin", value: skill.origin.displayName)
                        MetadataRow(label: "Fingerprint", value: skill.fingerprint)
                        MetadataRow(label: "Symlink", value: skill.isSymlink ? "Yes" : "No")
                        MetadataRow(label: "Canonical Target", value: skill.canonicalPath)
                        if let workspace = skill.workspaceName { MetadataRow(label: "Workspace", value: workspace) }
                        if let hint = skill.sourceHint { MetadataRow(label: "Source", value: hint) }
                        if let provenance = skill.lockfileProvenance {
                            MetadataRow(label: "Lockfile", value: provenance.lockfilePath)
                            if let source = provenance.source { MetadataRow(label: "Locked Source", value: source) }
                            if let sourceType = provenance.sourceType { MetadataRow(label: "Source Type", value: sourceType) }
                            if let reference = provenance.reference { MetadataRow(label: "Reference", value: reference) }
                            if let contentHash = provenance.contentHash { MetadataRow(label: "Content Hash", value: contentHash) }
                        }
                    }
                    .padding(4)
                }

                GroupBox("Related active plugins") {
                    if relatedPlugins.isEmpty {
                        Text("This skill is not currently linked to an active installed plugin.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(relatedPlugins) { plugin in
                                InventoryRelationshipRow(name: plugin.name, detail: plugin.path, symbol: "puzzlepiece.extension")
                            }
                        }
                        .padding(4)
                    }
                }

                GroupBox("Canonical target and provenance") {
                    VStack(alignment: .leading, spacing: 8) {
                        MetadataRow(label: "Discovered path", value: skill.path)
                        MetadataRow(label: "Canonical target", value: skill.canonicalPath)
                        MetadataRow(label: "Symlink", value: skill.isSymlink ? "Yes — target tracked" : "No")
                        MetadataRow(label: "Origin", value: skill.origin.displayName)
                        if let source = skill.sourceHint {
                            MetadataRow(label: "Source", value: source)
                        }
                        if let lockfile = skill.lockfileProvenance {
                            MetadataRow(label: "Lock provenance", value: lockfile.lockfilePath)
                            if let reference = lockfile.reference {
                                MetadataRow(label: "Locked reference", value: reference)
                            }
                            if let contentHash = lockfile.contentHash {
                                MetadataRow(label: "Locked content hash", value: contentHash)
                            }
                        } else {
                            Text("No skills-lock provenance was found for this occurrence.")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                    .padding(4)
                }

                GroupBox("On-demand redacted preview") {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("The preview reads only this SKILL.md file when requested, caps the read at 128 KB, and redacts recognizable secret values before display. It is not persisted.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                        HStack {
                            Button(preview == nil ? "Show Redacted Preview" : "Hide Preview") {
                                if preview == nil {
                                    do {
                                        preview = try SkillPreviewLoader.load(path: skill.path)
                                        previewError = nil
                                    } catch {
                                        previewError = "Could not read the skill preview: \(error.localizedDescription)"
                                    }
                                } else {
                                    preview = nil
                                }
                            }
                            .buttonStyle(.bordered)
                            if preview != nil {
                                Button("Clear Preview") {
                                    preview = nil
                                    previewError = nil
                                }
                                .buttonStyle(.bordered)
                            }
                        }
                        if let preview {
                            VStack(alignment: .leading, spacing: 6) {
                                Text(preview.wasTruncated ? "Preview truncated at 128 KB." : "Full SKILL.md loaded within the preview limit.")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                if preview.redactedValueCount > 0 {
                                    Label("Recognizable secret values were redacted.", systemImage: "lock.shield")
                                        .font(.caption)
                                        .foregroundStyle(.orange)
                                }
                                ScrollView {
                                    Text(preview.text)
                                        .font(.caption.monospaced())
                                        .textSelection(.enabled)
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                }
                                .frame(maxHeight: 260)
                                .padding(8)
                                .background(.quaternary, in: RoundedRectangle(cornerRadius: 8))
                            }
                        }
                        if let previewError {
                            Label(previewError, systemImage: "exclamationmark.triangle")
                                .font(.caption)
                                .foregroundStyle(.orange)
                        }
                    }
                    .padding(4)
                }

                GroupBox("Occurrences") {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("This name appears in \(occurrences.count) discovered location\(occurrences.count == 1 ? "" : "s").")
                            .foregroundStyle(.secondary)
                        ForEach(occurrences) { occurrence in
                            HStack(alignment: .top, spacing: 8) {
                                ClientLogo(client: occurrence.primaryClient, size: 18)
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(occurrence.path).font(.caption.monospaced()).textSelection(.enabled)
                                    HStack(spacing: 8) {
                                        ScopeBadge(scope: occurrence.scope)
                                        StatusBadge(status: occurrence.status)
                                        if occurrence.isSymlink { Label("Symlink", systemImage: "link") }
                                        if occurrence.canonicalPath != occurrence.path { Label("Canonical target tracked", systemImage: "target") }
                                    }
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                }
                            }
                        }
                    }
                    .padding(4)
                }

                if !relatedDiagnostics.isEmpty {
                    GroupBox("Supporting diagnostics") {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach(relatedDiagnostics) { diagnostic in
                                Label(diagnostic.message, systemImage: diagnostic.severity == .error ? "xmark.octagon" : "exclamationmark.triangle")
                                    .font(.caption)
                            }
                        }
                        .padding(4)
                    }
                }

                GroupBox("Location") {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(skill.path).font(.callout.monospaced()).textSelection(.enabled)
                        HStack {
                            Button { store.revealInFinder(path: skill.path) } label: { Label("Reveal in Finder", systemImage: "folder") }
                            Button { store.copyToPasteboard(skill.path) } label: { Label("Copy Path", systemImage: "doc.on.doc") }
                            Button(role: .destructive) { confirmTrash = true } label: { Label("Move Skill to Trash", systemImage: "trash") }
                        }
                        .buttonStyle(.bordered)
                    }
                    .padding(4)
                }

                GroupBox("Folder structure") {
                    if folderNodes.isEmpty {
                        Text("The folder is unavailable or empty.").foregroundStyle(.secondary)
                    } else {
                        OutlineGroup(folderNodes, children: \.children) { node in
                            Label(node.name, systemImage: node.isDirectory ? "folder" : "doc")
                                .font(.callout.monospaced())
                        }
                    }
                }
            }
            .padding(28)
        }
        .navigationTitle(skill.name)
        .confirmationDialog("Move \(skill.name) to the Trash?", isPresented: $confirmTrash, titleVisibility: .visible) {
            Button("Move to Trash", role: .destructive) { store.trashSkill(skill) }
        } message: {
            Text("This moves the entire skill folder to the macOS Trash. It can be restored from there.")
        }
    }
}

private struct CompatibleClientLogos: View {
    let clients: [AgentClient]
    var logoSize: CGFloat = 14
    var showsLabel = false

    var body: some View {
        if !clients.isEmpty {
            HStack(spacing: 5) {
                if showsLabel {
                    Text("Also available in")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                } else {
                    Image(systemName: "plus")
                        .font(.caption2)
                        .foregroundStyle(.tertiary)
                }
                ForEach(clients) { client in
                    ClientLogo(client: client, size: logoSize)
                        .help(client.rawValue)
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Also available in \(clients.map(\.rawValue).joined(separator: ", "))")
        }
    }
}

private extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}

private struct MetadataRow: View {
    let label: String
    let value: String
    var body: some View {
        GridRow {
            Text(label).foregroundStyle(.secondary)
            Text(value).textSelection(.enabled)
        }
    }
}

private struct SkillActions: View {
    let skill: SkillItem
    @Bindable var store: InventoryStore
    @State private var confirmTrash = false

    var body: some View {
        Button(store.isFavorite(skill) ? "Remove Favorite" : "Add to Favorites") { store.toggleFavorite(skill) }
        Button("Copy Path") { store.copyToPasteboard(skill.path) }
        Button("Reveal in Finder") { store.revealInFinder(path: skill.path) }
        Divider()
        Button("Move Skill to Trash…", role: .destructive) { confirmTrash = true }
            .confirmationDialog("Move \(skill.name) to the Trash?", isPresented: $confirmTrash) {
                Button("Move to Trash", role: .destructive) { store.trashSkill(skill) }
            }
    }
}
