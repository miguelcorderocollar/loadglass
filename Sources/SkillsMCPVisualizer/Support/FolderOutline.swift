import Foundation

struct FolderNode: Identifiable {
    let id: String
    let name: String
    let isDirectory: Bool
    let children: [FolderNode]?
}

enum FolderOutline {
    static func load(forSkillAt skillPath: String, maximumDepth: Int = 3, maximumNodes: Int = 80) -> [FolderNode] {
        var budget = maximumNodes
        return children(at: URL(fileURLWithPath: skillPath).deletingLastPathComponent(), depth: maximumDepth, budget: &budget)
    }

    private static func children(at url: URL, depth: Int, budget: inout Int) -> [FolderNode] {
        guard depth >= 0, budget > 0 else { return [] }
        let manager = FileManager.default
        let urls = (try? manager.contentsOfDirectory(at: url, includingPropertiesForKeys: [.isDirectoryKey], options: [.skipsHiddenFiles])) ?? []
        return urls.sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }.compactMap { child in
            guard budget > 0 else { return nil }
            budget -= 1
            let isDirectory = (try? child.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
            return FolderNode(
                id: child.path,
                name: child.lastPathComponent,
                isDirectory: isDirectory,
                children: isDirectory ? children(at: child, depth: depth - 1, budget: &budget) : nil
            )
        }
    }
}
