import SwiftUI

struct MCPBrowserView: View {
    @Bindable var store: InventoryStore
    @Binding var clientFilter: AgentClient?
    @Binding var riskOnly: Bool
    @SceneStorage("skills-mcp-visualizer.mcp-search") private var search = ""
    @SceneStorage("skills-mcp-visualizer.mcp-scope") private var scopeRaw = ""
    @SceneStorage("skills-mcp-visualizer.mcp-origin") private var originRaw = ""
    @SceneStorage("skills-mcp-visualizer.mcp-favorites-only") private var favoritesOnly = false
    @State private var selectedMCPID: UUID?

    private var selectedScope: InventoryScope? { scopeRaw.isEmpty ? nil : InventoryScope(rawValue: scopeRaw) }
    private var selectedOrigin: InventoryOriginFilter? { originRaw.isEmpty ? nil : InventoryOriginFilter(rawValue: originRaw) }

    private var scopeBinding: Binding<InventoryScope?> {
        Binding(
            get: { selectedScope },
            set: { scopeRaw = $0?.rawValue ?? "" }
        )
    }

    private var originBinding: Binding<InventoryOriginFilter?> {
        Binding(get: { selectedOrigin }, set: { originRaw = $0?.rawValue ?? "" })
    }

    private var items: [MCPItem] {
        store.snapshot.mcps.filter { item in
            let matchesSearch = search.isEmpty || item.name.localizedCaseInsensitiveContains(search) || item.endpoint.localizedCaseInsensitiveContains(search) || item.path.localizedCaseInsensitiveContains(search)
            let matchesOrigin = selectedOrigin?.matches(item.origin) ?? true
            return matchesSearch && (clientFilter == nil || item.client == clientFilter) && (selectedScope == nil || item.scope == selectedScope) && matchesOrigin && (!favoritesOnly || store.isFavorite(item)) && (!riskOnly || item.hasSecretRisk)
        }
        .sorted { left, right in
            let leftPinned = store.isFavorite(left)
            let rightPinned = store.isFavorite(right)
            if leftPinned != rightPinned { return leftPinned }
            return left.name.localizedStandardCompare(right.name) == .orderedAscending
        }
    }

    var body: some View {
        HStack(spacing: 0) {
            VStack(spacing: 0) {
                InventoryFilterBar(client: $clientFilter, scope: scopeBinding, favoritesOnly: $favoritesOnly, availableClients: store.snapshot.activeClients, origin: originBinding, riskOnly: $riskOnly)
                List(selection: $selectedMCPID) {
                    ForEach(items) { item in
                        MCPRow(item: item, favorite: store.isFavorite(item))
                            .tag(item.id)
                            .contextMenu {
                                Button(store.isFavorite(item) ? "Remove Favorite" : "Add to Favorites") { store.toggleFavorite(item) }
                                Button("Copy Configuration Path") { store.copyToPasteboard(item.path) }
                                Button("Copy Endpoint") { store.copyToPasteboard(item.endpoint) }
                                Button("Reveal Configuration in Finder") { store.revealInFinder(path: item.path) }
                            }
                    }
                }
                .listStyle(.inset)
                .overlay { EmptyState(count: items.count, title: "No MCP configurations match", message: "Adjust the filters or add a workspace with MCP configuration.", symbol: "point.3.connected.trianglepath.dotted") }
            }
            .frame(maxWidth: .infinity)

            if let selectedMCP {
                Divider()
                MCPDetailView(store: store, item: selectedMCP)
                    .frame(minWidth: 390, idealWidth: 520, maxWidth: 680)
            }
        }
        .searchable(text: $search, prompt: "Search MCP servers")
        .navigationTitle("MCP Servers (\(store.snapshot.mcps.count))")
        .onChange(of: store.snapshot.activeClients) { _, clients in
            if let clientFilter, !clients.contains(clientFilter) {
                self.clientFilter = nil
            }
        }
    }

    private var selectedMCP: MCPItem? {
        guard let selectedMCPID else { return nil }
        return items.first { $0.id == selectedMCPID } ?? store.snapshot.mcps.first { $0.id == selectedMCPID }
    }
}

private struct MCPRow: View {
    let item: MCPItem
    let favorite: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack {
                ClientLogo(client: item.client)
                Label(item.name, systemImage: item.transport.symbolName).font(.headline)
                if favorite { Image(systemName: "star.fill").foregroundStyle(.yellow).accessibilityLabel("Favorite") }
                Spacer()
                Text(item.transport.rawValue).font(.caption.weight(.medium)).padding(.horizontal, 7).padding(.vertical, 3).background(.blue.opacity(0.13), in: Capsule())
                StatusBadge(status: item.status)
            }
            Text(item.endpoint).font(.subheadline.monospaced()).foregroundStyle(.secondary).textSelection(.enabled)
            HStack(spacing: 8) {
                ClientBadge(client: item.client)
                ScopeBadge(scope: item.scope)
                OriginBadge(origin: item.origin)
                if item.hasSecretRisk { Label("Redacted", systemImage: "eye.slash") }
                Text(item.path).font(.caption.monospaced()).foregroundStyle(.tertiary).textSelection(.enabled)
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(item.name), \(item.transport.rawValue), \(item.status.rawValue), \(item.client.rawValue)")
    }
}
