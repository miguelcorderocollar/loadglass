import SwiftUI

struct PluginBrowserView: View {
    @Bindable var store: InventoryStore
    @SceneStorage("skills-mcp-visualizer.plugin-search") private var query = ""
    @SceneStorage("skills-mcp-visualizer.plugin-mode") private var modeRaw = PluginBrowserMode.plugins.rawValue
    @SceneStorage("skills-mcp-visualizer.plugin-client") private var clientRaw = ""
    @SceneStorage("skills-mcp-visualizer.plugin-scope") private var scopeRaw = ""
    @SceneStorage("skills-mcp-visualizer.plugin-origin") private var originRaw = ""
    @SceneStorage("skills-mcp-visualizer.plugin-marketplace") private var marketplaceRaw = ""
    @SceneStorage("skills-mcp-visualizer.plugin-capability") private var capabilityRaw = ""
    // Version the key so a previous session that opted into catalog/all-entry
    // mode cannot make the corrected user-installed default appear broken.
    @SceneStorage("skills-mcp-visualizer.plugin-show-catalog-v2") private var showCatalogEntries = false
    @State private var selectedPluginID: UUID?
    @State private var selectedMarketplaceID: UUID?

    private var mode: PluginBrowserMode {
        PluginBrowserMode(rawValue: modeRaw) ?? .plugins
    }

    private var selectedClient: AgentClient? {
        clientRaw.isEmpty ? nil : AgentClient(rawValue: clientRaw)
    }

    private var selectedScope: InventoryScope? {
        scopeRaw.isEmpty ? nil : InventoryScope(rawValue: scopeRaw)
    }

    private var selectedOrigin: InventoryOriginFilter? {
        originRaw.isEmpty ? nil : InventoryOriginFilter(rawValue: originRaw)
    }

    private var selectedCapability: PluginCapability? {
        capabilityRaw.isEmpty ? nil : PluginCapability(rawValue: capabilityRaw)
    }

    private var filteredPlugins: [PluginItem] {
        let normalizedQuery = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return store.snapshot.plugins.filter { plugin in
            let matchesQuery = normalizedQuery.isEmpty || [
                plugin.name,
                plugin.summary,
                plugin.primaryClient.rawValue,
                plugin.marketplaceName ?? "",
                plugin.source ?? ""
            ].joined(separator: " ").localizedCaseInsensitiveContains(normalizedQuery)
            let matchesClient = selectedClient.map(plugin.supports) ?? true
            let matchesScope = selectedScope.map { plugin.scope == $0 } ?? true
            let matchesOrigin = selectedOrigin?.matches(plugin.origin) ?? true
            let matchesMarketplace = marketplaceRaw.isEmpty
                || (marketplaceRaw == "__direct__" ? plugin.marketplaceName == nil : plugin.marketplaceName == marketplaceRaw)
            let matchesCapability = selectedCapability.map { plugin.capabilities.contains($0) } ?? true
            let matchesInstallState = showCatalogEntries || plugin.isUserInstalled
            return matchesQuery && matchesClient && matchesScope && matchesOrigin && matchesMarketplace && matchesCapability && matchesInstallState
        }
        .sorted { left, right in
            if left.isUserInstalled != right.isUserInstalled { return left.isUserInstalled }
            if left.isInstalled != right.isInstalled { return left.isInstalled }
            if left.isActive != right.isActive { return left.isActive }
            return left.name.localizedStandardCompare(right.name) == .orderedAscending
        }
    }

    private var filteredMarketplaces: [MarketplaceItem] {
        let normalizedQuery = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return store.snapshot.marketplaces.filter { marketplace in
            let matchesQuery = normalizedQuery.isEmpty || [
                marketplace.name,
                marketplace.owner ?? "",
                marketplace.client.rawValue,
                marketplace.source ?? ""
            ].joined(separator: " ").localizedCaseInsensitiveContains(normalizedQuery)
            let matchesClient = selectedClient.map { marketplace.client == $0 } ?? true
            let matchesScope = selectedScope.map { marketplace.scope == $0 } ?? true
            return matchesQuery && matchesClient && matchesScope
        }
        .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private var selectedPlugin: PluginItem? {
        guard let selectedPluginID else { return nil }
        return filteredPluginForSelection(id: selectedPluginID)
    }

    private var selectedMarketplace: MarketplaceItem? {
        guard let selectedMarketplaceID else { return nil }
        return filteredMarketplaces.first { $0.id == selectedMarketplaceID }
    }

    var body: some View {
        VStack(spacing: 0) {
            PluginFilterBar(
                mode: modeBinding,
                client: clientBinding,
                scope: scopeBinding,
                origin: originBinding,
                marketplace: marketplaceBinding,
                capability: capabilityBinding,
                activeClients: store.snapshot.activeClients,
                marketplaceNames: marketplaceNames,
                showCatalogEntries: $showCatalogEntries,
                installedPluginCount: userInstalledPluginCount,
                catalogPluginCount: catalogPluginCount
            )

            HStack(spacing: 0) {
                List(selection: selectionBinding) {
                    if mode != .marketplaces {
                        Section {
                            ForEach(filteredPlugins) { plugin in
                                PluginRow(plugin: plugin)
                                    .tag(PluginSelection.plugin(plugin.id))
                            }
                        } header: {
                            Text(pluginSectionTitle)
                        }
                    }

                    if mode != .plugins {
                        Section("Marketplaces · (filteredMarketplaces.count)") {
                            ForEach(filteredMarketplaces) { marketplace in
                                MarketplaceRow(
                                    marketplace: marketplace,
                                    installedCount: installedPluginCount(in: marketplace)
                                )
                                .tag(PluginSelection.marketplace(marketplace.id))
                            }
                        }
                    }
                }
                .listStyle(.inset)
                .frame(minWidth: 340, idealWidth: 430)

                if let selectedPlugin {
                    Divider()
                    PluginDetail(
                        plugin: selectedPlugin,
                        snapshot: store.snapshot,
                        reveal: { store.revealInFinder(path: $0) }
                    )
                    .frame(minWidth: 390, idealWidth: 500, maxWidth: 650)
                } else if let selectedMarketplace {
                    Divider()
                    MarketplaceDetail(
                        marketplace: selectedMarketplace,
                        plugins: marketplacePlugins(for: selectedMarketplace),
                        installedCount: installedPluginCount(in: selectedMarketplace),
                        selectPlugin: selectPlugin,
                        reveal: { store.revealInFinder(path: $0) }
                    )
                    .frame(minWidth: 390, idealWidth: 500, maxWidth: 650)
                }
            }
        }
        .navigationTitle("Plugins & Marketplaces")
        .searchable(text: $query, placement: .toolbar, prompt: "Search plugins and marketplaces")
        .onChange(of: modeRaw) { _, newValue in
            if newValue == PluginBrowserMode.plugins.rawValue { selectedMarketplaceID = nil }
            if newValue == PluginBrowserMode.marketplaces.rawValue { selectedPluginID = nil }
        }
        .onChange(of: store.snapshot.activeClients) { _, clients in
            guard let selected = AgentClient(rawValue: clientRaw), !clients.contains(selected) else { return }
            clientRaw = ""
        }
    }

    private var pluginSectionTitle: String {
        if showCatalogEntries {
            return "Plugins · \(filteredPlugins.count) shown · \(userInstalledPluginCount) user-installed · \(installedPluginCount) local · \(catalogPluginCount) evidence"
        }
        return "Plugins · \(filteredPlugins.count) user-installed · \(installedPluginCount) local · \(catalogPluginCount) evidence"
    }

    private var installedPluginCount: Int {
        store.snapshot.plugins.filter { $0.isInstalled }.count
    }

    private var userInstalledPluginCount: Int {
        store.snapshot.plugins.filter(\.isUserInstalled).count
    }

    private var catalogPluginCount: Int {
        store.snapshot.plugins.count
    }

    private var marketplaceNames: [String] {
        Array(Set(store.snapshot.marketplaces.map(\.name))).sorted {
            $0.localizedStandardCompare($1) == .orderedAscending
        }
    }

    private func installedPluginCount(in marketplace: MarketplaceItem) -> Int {
        let plugins = marketplacePlugins(for: marketplace)
        return plugins.filter(\.isUserInstalled).count
    }

    private func marketplacePlugins(for marketplace: MarketplaceItem) -> [PluginItem] {
        let matching = store.snapshot.plugins.filter {
            $0.primaryClient == marketplace.client
                && $0.scope == marketplace.scope
                && $0.marketplaceName?.caseInsensitiveCompare(marketplace.name) == .orderedSame
        }
        guard marketplace.catalogLoaded else { return matching.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending } }
        let byName = Dictionary(grouping: matching, by: { $0.name.lowercased() })
        return marketplace.pluginNames.compactMap { byName[$0.lowercased()]?.first }
    }

    private func filteredPluginForSelection(id: UUID) -> PluginItem? {
        if let item = filteredPlugins.first(where: { $0.id == id }) { return item }
        guard showCatalogEntries else { return nil }
        return store.snapshot.plugins.first { $0.id == id }
    }

    private func selectPlugin(_ plugin: PluginItem) {
        modeRaw = PluginBrowserMode.plugins.rawValue
        showCatalogEntries = true
        selectedMarketplaceID = nil
        selectedPluginID = plugin.id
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

    private var modeBinding: Binding<PluginBrowserMode> {
        Binding(get: { mode }, set: { modeRaw = $0.rawValue })
    }

    private var clientBinding: Binding<AgentClient?> {
        Binding(get: { selectedClient }, set: { clientRaw = $0?.rawValue ?? "" })
    }

    private var scopeBinding: Binding<InventoryScope?> {
        Binding(get: { selectedScope }, set: { scopeRaw = $0?.rawValue ?? "" })
    }

    private var originBinding: Binding<InventoryOriginFilter?> {
        Binding(get: { selectedOrigin }, set: { originRaw = $0?.rawValue ?? "" })
    }

    private var marketplaceBinding: Binding<String?> {
        Binding(get: { marketplaceRaw.isEmpty ? nil : marketplaceRaw }, set: { marketplaceRaw = $0 ?? "" })
    }

    private var capabilityBinding: Binding<PluginCapability?> {
        Binding(get: { selectedCapability }, set: { capabilityRaw = $0?.rawValue ?? "" })
    }
}

private enum PluginBrowserMode: String, CaseIterable, Identifiable {
    case plugins = "Plugins"
    case marketplaces = "Marketplaces"
    case all = "All"

    var id: String { rawValue }
}

private enum PluginSelection: Hashable {
    case plugin(UUID)
    case marketplace(UUID)
}

private struct PluginFilterBar: View {
    @Binding var mode: PluginBrowserMode
    @Binding var client: AgentClient?
    @Binding var scope: InventoryScope?
    @Binding var origin: InventoryOriginFilter?
    @Binding var marketplace: String?
    @Binding var capability: PluginCapability?
    let activeClients: [AgentClient]
    let marketplaceNames: [String]
    @Binding var showCatalogEntries: Bool
    let installedPluginCount: Int
    let catalogPluginCount: Int

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 10) {
                Picker("View", selection: $mode) {
                    ForEach(PluginBrowserMode.allCases) { mode in
                        Text(mode.rawValue).tag(mode)
                    }
                }
                .pickerStyle(.segmented)
                .frame(width: 245)

                Picker("Client", selection: $client) {
                    Text("All clients").tag(AgentClient?.none)
                    Divider()
                    ForEach(activeClients) { client in
                        Text(client.rawValue).tag(AgentClient?.some(client))
                    }
                }
                .labelsHidden()
                .frame(width: 150)

                Picker("Scope", selection: $scope) {
                    Text("All scopes").tag(InventoryScope?.none)
                    Divider()
                    ForEach(InventoryScope.allCases, id: \.self) { scope in
                        Text(scope.rawValue).tag(InventoryScope?.some(scope))
                    }
                }
                .labelsHidden()
                .frame(width: 130)

                Picker("Origin", selection: $origin) {
                    Text("All origins").tag(InventoryOriginFilter?.none)
                    Divider()
                    ForEach(InventoryOriginFilter.allCases) { filter in
                        Text(filter.rawValue).tag(InventoryOriginFilter?.some(filter))
                    }
                }
                .labelsHidden()
                .frame(width: 155)

                Picker("Marketplace", selection: $marketplace) {
                    Text("All marketplaces").tag(String?.none)
                    Divider()
                    Text("Direct / local").tag(String?.some("__direct__"))
                    ForEach(marketplaceNames, id: \.self) { name in
                        Text(name).tag(String?.some(name))
                    }
                }
                .labelsHidden()
                .frame(width: 150)
                .onAppear { }

                Picker("Capability", selection: $capability) {
                    Text("All capabilities").tag(PluginCapability?.none)
                    Divider()
                    ForEach(PluginCapability.allCases, id: \.self) { capability in
                        Text(capability.rawValue).tag(PluginCapability?.some(capability))
                    }
                }
                .labelsHidden()
                .frame(width: 155)

                Toggle(isOn: $showCatalogEntries) {
                    Label(
                        showCatalogEntries ? "All evidence" : "User-installed only",
                        systemImage: showCatalogEntries ? "rectangle.stack" : "checkmark.circle"
                    )
                }
                .toggleStyle(.button)
                .help("User-installed: \(installedPluginCount) · all evidence: \(catalogPluginCount)")
            }
            .padding(.horizontal)
            .padding(.vertical, 8)
        }
        .background(.bar)
    }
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
                    Text(installationLabel)
                        .font(.caption2.weight(.medium))
                        .foregroundStyle(plugin.isUserInstalled ? .green : .secondary)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 2)
                        .background(.quaternary, in: Capsule())
                }
                Text(plugin.primaryClient.rawValue + (plugin.marketplaceName.map { " · \($0)" } ?? "Direct/local"))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    StatusBadge(status: plugin.status)
                    OriginBadge(origin: plugin.origin)
                    if plugin.isInstalled || plugin.version != nil {
                        Text(plugin.installedVersionSummary).font(.caption2).foregroundStyle(.secondary)
                    }
                    if !plugin.capabilities.isEmpty {
                        Text(plugin.capabilities.map(\.rawValue).joined(separator: " · "))
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                }
            }
        }
        .padding(.vertical, 3)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Plugin \(plugin.name), \(plugin.status.rawValue), \(installationLabel.lowercased()), \(plugin.origin.displayName)")
    }

    private var installationLabel: String {
        if !plugin.isInstalled { return "Catalog" }
        return plugin.isUserInstalled ? "User-installed" : "Client-managed"
    }
}

private struct MarketplaceRow: View {
    let marketplace: MarketplaceItem
    let installedCount: Int

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: "shippingbox")
                .foregroundStyle(.orange)
                .frame(width: 20)
            VStack(alignment: .leading, spacing: 3) {
                Text(marketplace.name)
                    .font(.headline)
                    .lineLimit(1)
                Text(marketplaceSummary)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                HStack(spacing: 6) {
                    StatusBadge(status: marketplace.status)
                    if !marketplace.isLocal {
                        Text("Registered")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                }
            }
        }
        .padding(.vertical, 3)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Marketplace \(marketplace.name), \(marketplaceSummary), \(marketplace.status.rawValue)")
    }

    private var marketplaceSummary: String {
        if let total = marketplace.catalogPluginCount {
            return "\(marketplace.client.rawValue) · \(installedCount) user-installed of \(total) catalog plugins"
        }
        return "\(marketplace.client.rawValue) · \(installedCount) user-installed · catalog not fetched"
    }
}

private struct PluginDetail: View {
    let plugin: PluginItem
    let snapshot: InventorySnapshot
    let reveal: (String) -> Void

    private var bundledSkills: [SkillItem] { snapshot.bundledSkills(for: plugin) }
    private var bundledMCPs: [MCPItem] { snapshot.bundledMCPs(for: plugin) }
    private var installedInstallations: [PluginInstallation] {
        plugin.installations.sorted { left, right in
            if left.versionLabel != right.versionLabel {
                return left.versionLabel.localizedStandardCompare(right.versionLabel) == .orderedDescending
            }
            return left.path.localizedStandardCompare(right.path) == .orderedAscending
        }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                detailHeader
                GroupBox("Identity") {
                    VStack(alignment: .leading, spacing: 7) {
                        DetailLine(label: "Client", value: plugin.allClients.map(\.rawValue).joined(separator: ", "))
                        DetailLine(label: "Scope", value: plugin.scope.rawValue)
                        DetailLine(label: "Version", value: plugin.installedVersionSummary)
                        DetailLine(label: "Marketplace", value: plugin.marketplaceName ?? "Direct/local")
                        DetailLine(label: "Source kind", value: plugin.sourceKind.rawValue)
                        DetailLine(label: "Origin", value: plugin.origin.displayName)
                        DetailLine(label: "State", value: plugin.isActive ? "Installed and active" : (plugin.isInstalled ? "Installed but disabled" : "Catalog entry only"))
                    }
                    .padding(4)
                }

                GroupBox("Installed versions") {
                    if !plugin.isInstalled {
                        Text("This entry exists only in marketplace/catalog evidence.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        VStack(alignment: .leading, spacing: 10) {
                            ForEach(installedInstallations) { installation in
                                VStack(alignment: .leading, spacing: 5) {
                                    HStack(spacing: 7) {
                                        Text(installation.versionLabel)
                                            .font(.headline)
                                        StatusBadge(status: installation.status)
                                        if installation.isActive {
                                            Text("Active")
                                                .font(.caption)
                                                .foregroundStyle(.green)
                                        }
                                    }
                                    EvidencePath(label: "Plugin root", path: installation.path, reveal: reveal)
                                    if let manifestPath = installation.manifestPath {
                                        EvidencePath(label: "Manifest", path: manifestPath, reveal: reveal)
                                    }
                                }
                                .padding(.vertical, 2)
                            }
                        }
                        .padding(4)
                    }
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

                GroupBox("Active bundled components") {
                    if !plugin.isActive {
                        Text("This plugin is not active, so no active skill or MCP relationship is reported.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else if bundledSkills.isEmpty && bundledMCPs.isEmpty {
                        Text("No bundled SKILL.md or MCP configuration was found under this plugin root.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        if !bundledSkills.isEmpty {
                            Text("Skills").font(.caption.weight(.semibold))
                            ForEach(bundledSkills) { skill in
                                InventoryRelationshipRow(name: skill.name, detail: skill.path, symbol: "sparkles")
                            }
                        }
                        if !bundledMCPs.isEmpty {
                            Text("MCP servers").font(.caption.weight(.semibold))
                            ForEach(bundledMCPs) { mcp in
                                InventoryRelationshipRow(name: mcp.name, detail: mcp.path, symbol: "point.3.connected.trianglepath.dotted")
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
                Text(plugin.isInstalled ? installedSubtitle : "Marketplace catalog entry")
                    .foregroundStyle(.secondary)
            }
            Spacer()
            StatusBadge(status: plugin.status, emphasis: true)
        }
    }

    private var installedSubtitle: String {
        let count = plugin.installedVersionLabels.count
        return count > 1 ? "Installed plugin · \(count) versions" : "Installed plugin"
    }
}

private struct MarketplaceDetail: View {
    let marketplace: MarketplaceItem
    let plugins: [PluginItem]
    let installedCount: Int
    let selectPlugin: (PluginItem) -> Void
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
                        Text(marketplace.isLocal ? "Local marketplace catalog" : "Registered marketplace reference")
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
                        DetailLine(label: "Installed", value: "\(installedCount)")
                        DetailLine(label: "Catalog total", value: marketplace.catalogPluginCount.map(String.init) ?? "Not fetched")
                        DetailLine(label: "State", value: marketplace.catalogLoaded ? "Local catalog read" : "Registered reference; catalog not fetched")
                        if let source = marketplace.source { DetailLine(label: "Source", value: source) }
                    }
                    .padding(4)
                }

                GroupBox("Plugins inside marketplace") {
                    if !marketplace.catalogLoaded {
                        Text("The marketplace is registered, but its catalog has not been fetched or is not available locally. User-installed plugins that identify this marketplace are shown below when possible.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else if marketplace.pluginNames.isEmpty {
                        Text("The catalog contains zero plugin entries.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        VStack(alignment: .leading, spacing: 7) {
                            ForEach(marketplace.pluginNames, id: \.self) { name in
                                if let plugin = plugins.first(where: { $0.name.caseInsensitiveCompare(name) == .orderedSame }) {
                                    Button { selectPlugin(plugin) } label: {
                                        MarketplacePluginRow(plugin: plugin)
                                    }
                                    .buttonStyle(.plain)
                                } else {
                                    MarketplacePluginRow(name: name)
                                }
                            }
                        }
                    }
                }

                GroupBox("Static evidence") {
                    EvidencePath(label: "Catalog / registration", path: marketplace.path, reveal: reveal)
                        .padding(4)
                }
            }
            .padding(26)
        }
    }
}

private struct MarketplacePluginRow: View {
    let name: String
    let isInstalled: Bool
    let status: ArtifactStatus?
    let versionSummary: String?

    init(plugin: PluginItem) {
        name = plugin.name
        isInstalled = plugin.isInstalled
        status = plugin.status
        versionSummary = plugin.isInstalled ? plugin.installedVersionSummary : nil
    }

    init(name: String) {
        self.name = name
        isInstalled = false
        status = nil
        versionSummary = nil
    }

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "puzzlepiece.extension")
                .foregroundStyle(.purple)
            Text(name)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(isInstalled ? "Installed" : "Catalog")
                .font(.caption)
                .foregroundStyle(isInstalled ? .green : .secondary)
            if let versionSummary {
                Text(versionSummary)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            if let status {
                StatusBadge(status: status)
            }
        }
        .padding(.vertical, 2)
        .contentShape(Rectangle())
    }
}

struct InventoryRelationshipRow: View {
    let name: String
    let detail: String
    let symbol: String

    var body: some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: symbol)
                .frame(width: 16)
            VStack(alignment: .leading, spacing: 2) {
                Text(name).font(.caption.weight(.medium))
                Text(detail).font(.caption2.monospaced()).foregroundStyle(.secondary).textSelection(.enabled)
            }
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
