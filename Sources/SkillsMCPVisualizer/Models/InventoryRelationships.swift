import Foundation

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
