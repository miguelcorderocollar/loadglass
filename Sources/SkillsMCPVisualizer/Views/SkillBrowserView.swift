import SwiftUI

struct SkillBrowserView: View {
    @Bindable var store: InventoryStore
    @State private var search = ""
    @State private var client: AgentClient?
    @State private var scope: InventoryScope?
    @State private var favoritesOnly = false
    @State private var selection: SkillItem.ID?

    private var items: [SkillItem] {
        store.snapshot.skills.filter { item in
            let matchesSearch = search.isEmpty || item.name.localizedCaseInsensitiveContains(search) || item.summary.localizedCaseInsensitiveContains(search) || item.path.localizedCaseInsensitiveContains(search)
            return matchesSearch && (client == nil || item.client == client) && (scope == nil || item.scope == scope) && (!favoritesOnly || store.isFavorite(item))
        }
        .sorted { left, right in
            let leftPinned = store.isFavorite(left)
            let rightPinned = store.isFavorite(right)
            if leftPinned != rightPinned { return leftPinned }
            return left.name.localizedStandardCompare(right.name) == .orderedAscending
        }
    }

    private var selected: SkillItem? { items.first { $0.id == selection } }

    var body: some View {
        VStack(spacing: 0) {
            InventoryFilterBar(client: $client, scope: $scope, favoritesOnly: $favoritesOnly)
            NavigationSplitView {
                List(items, selection: $selection) { item in
                    SkillRow(item: item, favorite: store.isFavorite(item))
                        .tag(item.id)
                        .contextMenu { SkillActions(skill: item, store: store) }
                }
                .overlay { EmptyState(count: items.count, title: "No skills match", message: "Adjust the filters, add a workspace, or check that skill folders contain SKILL.md.", symbol: "sparkles") }
            } detail: {
                if let selected {
                    SkillDetailView(skill: selected, store: store)
                } else {
                    ContentUnavailableView("Select a skill", systemImage: "sparkles", description: Text("Choose a skill to inspect its metadata, folder structure, and actions."))
                }
            }
        }
        .searchable(text: $search, prompt: "Search skills")
        .navigationTitle("Skills (\(store.snapshot.skills.count))")
    }
}

private struct SkillRow: View {
    let item: SkillItem
    let favorite: Bool

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            ClientLogo(client: item.client)
            VStack(alignment: .leading, spacing: 4) {
                HStack {
                    Text(item.name).font(.headline)
                    if favorite { Image(systemName: "star.fill").foregroundStyle(.yellow).accessibilityLabel("Favorite") }
                }
                Text(item.summary).lineLimit(1).foregroundStyle(.secondary)
                HStack(spacing: 7) {
                    ClientBadge(client: item.client)
                    ScopeBadge(scope: item.scope)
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
    @State private var confirmTrash = false

    private var folderNodes: [FolderNode] { FolderOutline.load(forSkillAt: skill.path) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                HStack(alignment: .top, spacing: 14) {
                    ClientLogo(client: skill.client, size: 38)
                    VStack(alignment: .leading, spacing: 5) {
                        Text(skill.name).font(.largeTitle.bold())
                        Text(skill.summary).font(.title3).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button { store.toggleFavorite(skill) } label: {
                        Label(store.isFavorite(skill) ? "Unfavorite" : "Favorite", systemImage: store.isFavorite(skill) ? "star.fill" : "star")
                    }
                    .buttonStyle(.bordered)
                }

                GroupBox("Metadata") {
                    Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 9) {
                        MetadataRow(label: "Client", value: skill.client.rawValue)
                        MetadataRow(label: "Scope", value: skill.scope.rawValue)
                        MetadataRow(label: "Version", value: skill.version ?? "Not declared")
                        MetadataRow(label: "Status", value: skill.status.rawValue)
                        MetadataRow(label: "Symlink", value: skill.isSymlink ? "Yes" : "No")
                        if let workspace = skill.workspaceName { MetadataRow(label: "Workspace", value: workspace) }
                        if let hint = skill.sourceHint { MetadataRow(label: "Source", value: hint) }
                    }
                    .padding(4)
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
