import SwiftUI

struct MCPBrowserView: View {
    @Bindable var store: InventoryStore
    @State private var search = ""
    @State private var client: AgentClient?
    @State private var scope: InventoryScope?
    @State private var favoritesOnly = false

    private var items: [MCPItem] {
        store.snapshot.mcps.filter { item in
            let matchesSearch = search.isEmpty || item.name.localizedCaseInsensitiveContains(search) || item.endpoint.localizedCaseInsensitiveContains(search) || item.path.localizedCaseInsensitiveContains(search)
            return matchesSearch && (client == nil || item.client == client) && (scope == nil || item.scope == scope) && (!favoritesOnly || store.isFavorite(item))
        }
        .sorted { left, right in
            let leftPinned = store.isFavorite(left)
            let rightPinned = store.isFavorite(right)
            if leftPinned != rightPinned { return leftPinned }
            return left.name.localizedStandardCompare(right.name) == .orderedAscending
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            InventoryFilterBar(client: $client, scope: $scope, favoritesOnly: $favoritesOnly)
            List(items) { item in
                VStack(alignment: .leading, spacing: 5) {
                    HStack {
                        ProtocolLogo(size: 20)
                        ClientLogo(client: item.client)
                        Label(item.name, systemImage: item.transport.symbolName).font(.headline)
                        if store.isFavorite(item) { Image(systemName: "star.fill").foregroundStyle(.yellow).accessibilityLabel("Favorite") }
                        Spacer()
                        Text(item.transport.rawValue).font(.caption.weight(.medium)).padding(.horizontal, 7).padding(.vertical, 3).background(.blue.opacity(0.13), in: Capsule())
                        ClientBadge(client: item.client)
                        ScopeBadge(scope: item.scope)
                    }
                    Text(item.endpoint).font(.subheadline.monospaced()).foregroundStyle(.secondary).textSelection(.enabled)
                    Text(item.path).font(.caption.monospaced()).foregroundStyle(.tertiary).textSelection(.enabled)
                }
                .padding(.vertical, 4)
                .contextMenu {
                    Button(store.isFavorite(item) ? "Remove Favorite" : "Add to Favorites") { store.toggleFavorite(item) }
                    Button("Copy Configuration Path") { store.copyToPasteboard(item.path) }
                    Button("Copy Endpoint") { store.copyToPasteboard(item.endpoint) }
                    Button("Reveal Configuration in Finder") { store.revealInFinder(path: item.path) }
                }
            }
            .overlay { EmptyState(count: items.count, title: "No MCP configurations match", message: "Adjust the filters or add a workspace with MCP configuration.", symbol: "point.3.connected.trianglepath.dotted") }
        }
        .searchable(text: $search, prompt: "Search MCP servers")
        .navigationTitle("MCP Servers (\(store.snapshot.mcps.count))")
    }
}
