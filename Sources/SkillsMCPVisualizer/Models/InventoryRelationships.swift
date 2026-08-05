import Foundation

struct SkillBrowserIndex: Sendable {
    let snapshotDate: Date?
    let pluginIDBySkillID: [UUID: UUID]
    let activePluginIDs: [UUID]

    static let empty = SkillBrowserIndex(snapshotDate: nil, pluginIDBySkillID: [:], activePluginIDs: [])

    init(snapshot: InventorySnapshot) {
        let activePlugins = snapshot.plugins
            .filter { $0.isActive && ($0.origin == .plugin || $0.origin == .managed) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        let normalizedSkillPaths = snapshot.skills.reduce(into: [UUID: String]()) { result, skill in
            result[skill.id] = URL(fileURLWithPath: skill.path).standardizedFileURL.path
        }
        var pluginIDBySkillID: [UUID: UUID] = [:]
        for plugin in activePlugins {
            let pluginRoot = URL(fileURLWithPath: plugin.path).standardizedFileURL.path
            for skill in snapshot.skills where pluginIDBySkillID[skill.id] == nil {
                guard let skillPath = normalizedSkillPaths[skill.id] else { continue }
                if skillPath == pluginRoot || skillPath.hasPrefix(pluginRoot + "/") {
                    pluginIDBySkillID[skill.id] = plugin.id
                }
            }
        }

        self.init(
            snapshotDate: snapshot.scannedAt,
            pluginIDBySkillID: pluginIDBySkillID,
            activePluginIDs: activePlugins.map(\.id)
        )
    }

    private init(snapshotDate: Date?, pluginIDBySkillID: [UUID: UUID], activePluginIDs: [UUID]) {
        self.snapshotDate = snapshotDate
        self.pluginIDBySkillID = pluginIDBySkillID
        self.activePluginIDs = activePluginIDs
    }

    func isReady(for snapshot: InventorySnapshot) -> Bool {
        snapshot.skills.isEmpty || snapshotDate == snapshot.scannedAt
    }
}

extension InventorySnapshot {
    func activePlugins(containing skill: SkillItem) -> [PluginItem] {
        activePlugins(containingPath: skill.path)
    }

    func activePlugins(containing mcp: MCPItem) -> [PluginItem] {
        activePlugins(containingPath: mcp.path)
    }

    func bundledSkills(for plugin: PluginItem) -> [SkillItem] {
        guard plugin.isActive else { return [] }
        return skills
            .filter { ($0.origin == .plugin || $0.origin == .managed) && contains($0.path, inside: plugin.path) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    func bundledMCPs(for plugin: PluginItem) -> [MCPItem] {
        guard plugin.isActive else { return [] }
        return mcps
            .filter { ($0.origin == .plugin || $0.origin == .managed) && contains($0.path, inside: plugin.path) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private func activePlugins(containingPath path: String) -> [PluginItem] {
        plugins
            .filter { $0.isActive && ($0.origin == .plugin || $0.origin == .managed) && contains(path, inside: $0.path) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private func contains(_ child: String, inside root: String) -> Bool {
        let childPath = URL(fileURLWithPath: child).standardizedFileURL.path
        let rootPath = URL(fileURLWithPath: root).standardizedFileURL.path
        return childPath == rootPath || childPath.hasPrefix(rootPath.hasSuffix("/") ? rootPath : rootPath + "/")
    }
}
