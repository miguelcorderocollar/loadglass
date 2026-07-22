import AppKit
import Foundation
import Observation
import OSLog

@MainActor
@Observable
final class InventoryStore {
    private let logger = Logger(subsystem: "com.skillsmcpvisualizer.app", category: "Scan")
    private static let workspaceKey = "skills-mcp-visualizer.workspaces"

    private(set) var snapshot: InventorySnapshot = .empty
    private(set) var isScanning = false
    private(set) var scanError: String?
    var workspaces: [Workspace]

    init() {
        workspaces = Self.loadWorkspaces()
    }

    func scan() {
        guard !isScanning else { return }
        isScanning = true
        scanError = nil
        let workspaceSnapshot = workspaces
        logger.info("Started read-only inventory scan for \(workspaceSnapshot.count, privacy: .public) workspaces")

        Task {
            let result = await Task.detached(priority: .userInitiated) {
                InventoryScanner().scan(workspaces: workspaceSnapshot)
            }.value
            snapshot = result
            isScanning = false
            logger.info("Completed inventory scan with \(result.skills.count, privacy: .public) skill occurrences and \(result.mcps.count, privacy: .public) MCP occurrences")
        }
    }

    func chooseWorkspace() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        panel.prompt = "Add Workspaces"
        panel.message = "Choose repositories or folders to inspect. Sources remain read-only."
        guard panel.runModal() == .OK else { return }
        for url in panel.urls {
            addWorkspace(path: url.standardizedFileURL.path)
        }
        scan()
    }

    func addWorkspace(path: String) {
        let standardized = URL(fileURLWithPath: path).standardizedFileURL.path
        guard !workspaces.contains(where: { $0.path == standardized }) else { return }
        workspaces.append(Workspace(path: standardized))
        persistWorkspaces()
    }

    func removeWorkspace(_ workspace: Workspace) {
        workspaces.removeAll { $0.id == workspace.id }
        persistWorkspaces()
        scan()
    }

    private func persistWorkspaces() {
        guard let data = try? JSONEncoder().encode(workspaces) else { return }
        UserDefaults.standard.set(data, forKey: Self.workspaceKey)
    }

    private static func loadWorkspaces() -> [Workspace] {
        guard let data = UserDefaults.standard.data(forKey: workspaceKey), let stored = try? JSONDecoder().decode([Workspace].self, from: data) else {
            return []
        }
        return stored.filter { FileManager.default.fileExists(atPath: $0.path) }
    }
}
