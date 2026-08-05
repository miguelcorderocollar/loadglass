import SwiftUI

struct PluginBrowserView: View {
    @Bindable var store: InventoryStore
    @State private var query = ""
    @State private var selectedPluginID: UUID?
    @State private var selectedMarketplaceID: UUID?

    private var filteredPlugins: [PluginItem] {
        let query = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return store.snapshot.plugins }
        return store.snapshot.plugins.filter { plugin in
            [plugin.name, plugin.summary, plugin.primaryClient.rawValue, plugin.marketplaceName ?? "", plugin.source ?? ""]
                .joined(separator: " ")
                .localizedCaseInsensitiveContains(query)
        }
    }

    private var filteredMarketplaces: [MarketplaceItem] {
        let query = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !query.isEmpty else { return store.snapshot.marketplaces }
        return store.snapshot.marketplaces.filter { marketplace in
            [marketplace.name, marketplace.owner ?? "", marketplace.client.rawValue, marketplace.source ?? ""]
                .joined(separator: " ")
                .localizedCaseInsensitiveContains(query)
        }
    }

    private var selectedPlugin: PluginItem? {
        guard let selectedPluginID else { return nil }
        return store.snapshot.plugins.first { $0.id == selectedPluginID }
    }

    private var selectedMarketplace: MarketplaceItem? {
        guard let selectedMarketplaceID else { return nil }
        return store.snapshot.marketplaces.first { $0.id == selectedMarketplaceID }
    }

    var body: some View {
        HStack(spacing: 0) {
            List(selection: selectionBinding) {
                Section("Plugins · \(filteredPlugins.count)") {
                    ForEach(filteredPlugins) { plugin in
                        PluginRow(plugin: plugin)
                            .tag(PluginSelection.plugin(plugin.id))
                    }
                }

                Section("Marketplaces · \(filteredMarketplaces.count)") {
                    ForEach(filteredMarketplaces) { marketplace in
                        MarketplaceRow(marketplace: marketplace)
                            .tag(PluginSelection.marketplace(marketplace.id))
                    }
                }
            }
            .listStyle(.sidebar)
            .frame(minWidth: 340, idealWidth: 390)

            Divider()

            Group {
                if let selectedPlugin {
                    PluginDetail(plugin: selectedPlugin) { path in
                        store.revealInFinder(path: path)
                    }
                } else if let selectedMarketplace {
                    MarketplaceDetail(marketplace: selectedMarketplace) { path in
                        store.revealInFinder(path: path)
                    }
                } else {
                    PluginEmptyState(snapshot: store.snapshot)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
        .navigationTitle("Plugins & Marketplaces")
        .searchable(text: $query, placement: .toolbar, prompt: "Search plugins and marketplaces")
    }

    private var selectionBinding: Binding<PluginSelection?> {
        Binding(
            get: {
                if let selectedPluginID { return .plugin(selectedPluginID) }
                if let selectedMarketplaceID { return .marketplace(selectedMarketplaceID) }
                return nil
            },
            set: { value in
                switch value {
                case .plugin(let id):
                    selectedPluginID = id
                    selectedMarketplaceID = nil
                case .marketplace(let id):
                    selectedMarketplaceID = id
                    selectedPluginID = nil
                case nil:
                    selectedPluginID = nil
                    selectedMarketplaceID = nil
                }
            }
        )
    }
}

private enum PluginSelection: Hashable {
    case plugin(UUID)
    case marketplace(UUID)
}

private struct PluginRow: View {
    let plugin: PluginItem

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "puzzlepiece.extension")
                .foregroundStyle(.purple)
                .frame(width: 20)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(plugin.name)
                        .font(.headline)
                        .lineLimit(1)
                    if !plugin.isInstalled {
                        Text("Catalog")
                            .font(.caption2.weight(.medium))
                            .foregroundStyle(.secondary)
                            .padding(.horizontal, 5)
                            .padding(.vertical, 2)
                            .background(.quaternary, in: Capsule())
                    }
                }
                Text(plugin.primaryClient.rawValue + (plugin.marketplaceName.map { " · \($0)" } ?? ""))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    StatusBadge(status: plugin.status)
                    if let version = plugin.version { Text("v\(version)").font(.caption2).foregroundStyle(.secondary) }
                }
            }
        }
        .padding(.vertical, 3)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Plugin \(plugin.name), \(plugin.status.rawValue), \(plugin.isInstalled ? "installed" : "catalog entry")")
    }
}

private struct MarketplaceRow: View {
    let marketplace: MarketplaceItem

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "shippingbox")
                .foregroundStyle(.orange)
                .frame(width: 20)
            VStack(alignment: .leading, spacing: 3) {
                Text(marketplace.name)
                    .font(.headline)
                    .lineLimit(1)
                Text("\(marketplace.client.rawValue) · \(marketplace.pluginNames.count) plugin entries")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    StatusBadge(status: marketplace.status)
                    if !marketplace.isLocal {
                        Text("Not fetched")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                }
            }
        }
        .padding(.vertical, 3)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Marketplace \(marketplace.name), \(marketplace.pluginNames.count) plugin entries, \(marketplace.status.rawValue)")
    }
}

private struct PluginEmptyState: View {
    let snapshot: InventorySnapshot

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Image(systemName: "puzzlepiece.extension")
                .font(.system(size: 34))
                .foregroundStyle(.purple)
            Text("Plugin evidence")
                .font(.title.bold())
            Text("The scanner reads local plugin manifests, marketplace catalogs, and registered remote references without executing plugin code or refreshing a marketplace.")
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Text("\(snapshot.plugins.count) plugins · \(snapshot.marketplaces.count) marketplaces")
                .font(.headline)
            if snapshot.plugins.isEmpty && snapshot.marketplaces.isEmpty {
                Text("No local plugin or marketplace evidence was found for the known client paths.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(34)
        .frame(maxWidth: 560, alignment: .leading)
    }
}

private struct PluginDetail: View {
    let plugin: PluginItem
    let reveal: (String) -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                detailHeader
                GroupBox("Identity") {
                    VStack(alignment: .leading, spacing: 7) {
                        DetailLine(label: "Client", value: plugin.allClients.map(\.rawValue).joined(separator: ", "))
                        DetailLine(label: "Scope", value: plugin.scope.rawValue)
                        DetailLine(label: "Version", value: plugin.version ?? "Not declared")
                        DetailLine(label: "Marketplace", value: plugin.marketplaceName ?? "Direct/local")
                        DetailLine(label: "Source kind", value: plugin.sourceKind.rawValue)
                        DetailLine(label: "State", value: plugin.isInstalled ? "Installed locally" : "Catalog entry only")
                    }
                    .padding(4)
                }

                GroupBox("Capabilities") {
                    if plugin.capabilities.isEmpty {
                        Text("No component declarations were found in the manifest or companion folders.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 145), alignment: .leading)], alignment: .leading, spacing: 8) {
                            ForEach(plugin.capabilities, id: \.self) { capability in
                                Label(capability.rawValue, systemImage: capability.symbolName)
                                    .font(.caption)
                            }
                        }
                    }
                }

                GroupBox("Description") {
                    Text(plugin.summary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .textSelection(.enabled)
                }

                GroupBox("Static evidence") {
                    VStack(alignment: .leading, spacing: 8) {
                        EvidencePath(label: "Plugin root", path: plugin.path, reveal: reveal)
                        if let manifestPath = plugin.manifestPath {
                            EvidencePath(label: "Manifest", path: manifestPath, reveal: reveal)
                        }
                        if let source = plugin.source {
                            DetailLine(label: "Declared source", value: source)
                        }
                    }
                    .padding(4)
                }
            }
            .padding(26)
        }
    }

    private var detailHeader: some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: "puzzlepiece.extension")
                .font(.title)
                .foregroundStyle(.purple)
            VStack(alignment: .leading, spacing: 5) {
                Text(plugin.name)
                    .font(.largeTitle.bold())
                Text("Plugin occurrence")
                    .foregroundStyle(.secondary)
            }
            Spacer()
            StatusBadge(status: plugin.status, emphasis: true)
        }
    }
}

private struct MarketplaceDetail: View {
    let marketplace: MarketplaceItem
    let reveal: (String) -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                HStack(alignment: .top, spacing: 12) {
                    Image(systemName: "shippingbox")
                        .font(.title)
                        .foregroundStyle(.orange)
                    VStack(alignment: .leading, spacing: 5) {
                        Text(marketplace.name)
                            .font(.largeTitle.bold())
                        Text("Marketplace catalog")
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    StatusBadge(status: marketplace.status, emphasis: true)
                }

                GroupBox("Catalog evidence") {
                    VStack(alignment: .leading, spacing: 7) {
                        DetailLine(label: "Client", value: marketplace.client.rawValue)
                        DetailLine(label: "Scope", value: marketplace.scope.rawValue)
                        DetailLine(label: "Owner", value: marketplace.owner ?? "Not declared")
                        DetailLine(label: "Version", value: marketplace.version ?? "Not declared")
                        DetailLine(label: "State", value: marketplace.isLocal ? "Local catalog read" : "Registered reference; not fetched")
                        if let source = marketplace.source { DetailLine(label: "Source", value: source) }
                    }
                    .padding(4)
                }

                GroupBox("Plugins (\(marketplace.pluginNames.count))") {
                    if marketplace.pluginNames.isEmpty {
                        Text("The catalog is registered, but its plugin entries are not available locally.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        Text(marketplace.pluginNames.joined(separator: ", "))
                            .textSelection(.enabled)
                    }
                }

                GroupBox("Static evidence") {
                    EvidencePath(label: "Catalog", path: marketplace.path, reveal: reveal)
                        .padding(4)
                }
            }
            .padding(26)
        }
    }
}

private struct EvidencePath: View {
    let label: String
    let path: String
    let reveal: (String) -> Void

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                Text(label).font(.caption.weight(.semibold))
                Text(path).font(.caption.monospaced()).textSelection(.enabled)
            }
            Spacer()
            Button("Reveal", action: { reveal(path) })
                .buttonStyle(.borderless)
        }
    }
}

private struct DetailLine: View {
    let label: String
    let value: String

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 14) {
            Text(label)
                .font(.caption.weight(.semibold))
                .frame(width: 110, alignment: .leading)
            Text(value)
                .font(.caption)
                .foregroundStyle(.secondary)
                .textSelection(.enabled)
        }
    }
}
