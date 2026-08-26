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
        var pluginsByRoot: [String: [UUID]] = [:]
        for plugin in activePlugins {
            let root = URL(fileURLWithPath: plugin.path).standardizedFileURL.path
            pluginsByRoot[root, default: []].append(plugin.id)
        }
        var pluginIDBySkillID: [UUID: UUID] = [:]
        for skill in snapshot.skills {
            var skillPath = URL(fileURLWithPath: skill.path).standardizedFileURL
            while true {
                if let pluginIDs = pluginsByRoot[skillPath.path], let pluginID = pluginIDs.first {
                    pluginIDBySkillID[skill.id] = pluginID
                    break
                }
                if skillPath.path == "/" { break }
                skillPath.deleteLastPathComponent()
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
