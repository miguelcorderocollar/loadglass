import Foundation

extension InventorySnapshot {
    func merging(catalogs: [MarketplaceCatalogPayload]) -> InventorySnapshot {
        guard !catalogs.isEmpty else { return self }
        var mergedMarketplaces = marketplaces
        var mergedPlugins = plugins

        for catalog in catalogs {
            let marketplaceIndex = mergedMarketplaces.firstIndex { existing in
                sameMarketplace(existing, as: catalog.registration)
                    || sameMarketplace(existing, as: catalog.marketplace)
            }
            if let marketplaceIndex {
                mergedMarketplaces[marketplaceIndex] = mergedMarketplaces[marketplaceIndex].merged(with: catalog.marketplace)
            } else {
                mergedMarketplaces.append(catalog.marketplace)
            }

            for catalogPlugin in catalog.plugins {
                if let pluginIndex = mergedPlugins.firstIndex(where: { samePlugin($0, as: catalogPlugin) }) {
                    mergedPlugins[pluginIndex] = mergedPlugins[pluginIndex].merged(with: catalogPlugin)
                } else {
                    mergedPlugins.append(catalogPlugin)
                }
            }
        }

        return InventorySnapshot(
            scannedAt: scannedAt,
            skills: skills,
            mcps: mcps,
            plugins: mergedPlugins.sorted { ($0.name, $0.primaryClient.rawValue, $0.path) < ($1.name, $1.primaryClient.rawValue, $1.path) },
            marketplaces: mergedMarketplaces.sorted { ($0.name, $0.client.rawValue, $0.path) < ($1.name, $1.client.rawValue, $1.path) },
            diagnostics: diagnostics,
            scannedSources: scannedSources
        )
    }

    func mergingCatalogEvidence(from previous: InventorySnapshot) -> InventorySnapshot {
        let payloads = previous.marketplaces
            .filter { !$0.isLocal && $0.catalogLoaded }
            .compactMap { previousMarketplace -> MarketplaceCatalogPayload? in
                guard let currentMarketplace = marketplaces.first(where: { sameMarketplace($0, as: previousMarketplace) }) else { return nil }
                let previousPlugins = previous.plugins.filter { plugin in
                    plugin.primaryClient == previousMarketplace.client
                        && plugin.scope == previousMarketplace.scope
                        && plugin.marketplaceName?.caseInsensitiveCompare(previousMarketplace.name) == .orderedSame
                }
                return MarketplaceCatalogPayload(
                    registration: currentMarketplace,
                    marketplace: previousMarketplace,
                    plugins: previousPlugins
                )
            }
        return merging(catalogs: payloads)
    }

    private func sameMarketplace(_ left: MarketplaceItem, as right: MarketplaceItem) -> Bool {
        if let leftSource = left.source, let rightSource = right.source, leftSource.caseInsensitiveCompare(rightSource) == .orderedSame {
            return left.client == right.client && left.scope == right.scope
        }
        return left.client == right.client
            && left.scope == right.scope
            && left.name.caseInsensitiveCompare(right.name) == .orderedSame
    }

    private func samePlugin(_ left: PluginItem, as right: PluginItem) -> Bool {
        left.primaryClient == right.primaryClient
            && left.scope == right.scope
            && left.name.caseInsensitiveCompare(right.name) == .orderedSame
            && left.marketplaceName?.caseInsensitiveCompare(right.marketplaceName ?? "") == .orderedSame
    }
}
