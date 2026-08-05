import AppKit
import Foundation
import Observation
import OSLog
import UniformTypeIdentifiers

@MainActor
@Observable
final class InventoryStore {
    private let logger = Logger(subsystem: "com.skillsmcpvisualizer.app", category: "Scan")
    private let signpostLog = OSLog(subsystem: "com.skillsmcpvisualizer.app", category: "Scan")
    private static let workspaceKey = "skills-mcp-visualizer.workspaces"
    private static let favoriteSkillKey = "skills-mcp-visualizer.favorite-skill-paths"
    private static let favoriteMCPKey = "skills-mcp-visualizer.favorite-mcp-keys"
    private static let coworkRootKey = "skills-mcp-visualizer.authorized-cowork-skill-roots"
    private static let watchSourcesKey = "skills-mcp-visualizer.watch-sources"

    private let cacheRepository: any InventoryCachePersisting
    private(set) var snapshot: InventorySnapshot = .empty
    private(set) var isScanning = false
    private(set) var scanError: String?
    private(set) var lastScanDuration: TimeInterval?
    private(set) var automaticRescanMessage: String?
    private(set) var cacheSavedAt: Date?
    private(set) var scanProgress: InventoryScanProgress?
    var workspaces: [Workspace]
    var authorizedCoworkSkillRoots: [Workspace]
    private(set) var favoriteSkillPaths: Set<String>
    private(set) var favoriteMCPKeys: Set<String>
    private var scanTask: Task<Void, Never>?
    private var watchDebounceTask: Task<Void, Never>?
    private var scanRequestedWhileBusy = false
    private var fileWatcher: InventoryFileWatcher?
    private var cacheState: InventoryCacheState?
    private var pendingInvalidatedPaths = Set<String>()

    init(cacheRepository: any InventoryCachePersisting = InventoryCacheRepository()) {
        self.cacheRepository = cacheRepository
        workspaces = Self.loadWorkspaces()
        authorizedCoworkSkillRoots = Self.loadCoworkSkillRoots()
        favoriteSkillPaths = Set(UserDefaults.standard.stringArray(forKey: Self.favoriteSkillKey) ?? [])
        favoriteMCPKeys = Set(UserDefaults.standard.stringArray(forKey: Self.favoriteMCPKey) ?? [])
        if let cached = cacheRepository.load() {
            cacheState = cached
            snapshot = cached.inventorySnapshot
            cacheSavedAt = cached.savedAt
            lastScanDuration = cached.lastScanDuration
            automaticRescanMessage = "Showing sanitized cached inventory from \(cached.savedAt.formatted(date: .abbreviated, time: .shortened)); a fresh scan will verify it."
        }
    }

    func scan() {
        guard !isScanning else {
            scanRequestedWhileBusy = true
            return
        }
        isScanning = true
        scanError = nil
        let startedAt = Date()
        let workspaceSnapshot = workspaces
        let coworkRootSnapshot = authorizedCoworkSkillRoots
        let cacheSnapshot = cacheState
        let invalidatedPaths = pendingInvalidatedPaths
        pendingInvalidatedPaths.removeAll()
        scanProgress = InventoryScanProgress(completedSources: 0, totalSources: 1, currentSource: "Preparing known sources…")
        let progressHandler: @Sendable (InventoryScanProgress) -> Void = { [weak self] progress in
            Task { @MainActor [weak self] in
                self?.scanProgress = progress
            }
        }
        let signpostID = OSSignpostID(log: signpostLog)
        os_signpost(.begin, log: signpostLog, name: "Inventory Scan", signpostID: signpostID)
        logger.info("Started read-only inventory scan for \(workspaceSnapshot.count, privacy: .public) workspaces and \(coworkRootSnapshot.count, privacy: .public) authorized Cowork roots")

        scanTask = Task { [workspaceSnapshot, coworkRootSnapshot] in
            defer {
                os_signpost(.end, log: signpostLog, name: "Inventory Scan", signpostID: signpostID)
                isScanning = false
                scanProgress = nil
                scanTask = nil
                if scanRequestedWhileBusy {
                    scanRequestedWhileBusy = false
                    scan()
                }
            }
            do {
                let worker = Task.detached(priority: .userInitiated) {
                    try InventoryScanner().scan(
                        workspaces: workspaceSnapshot,
                        authorizedCoworkSkillRoots: coworkRootSnapshot,
                        cache: cacheSnapshot,
                        invalidatedPaths: invalidatedPaths,
                        progress: progressHandler
                    )
                }
                let result = try await withTaskCancellationHandler {
                    try await worker.value
                } onCancel: {
                    worker.cancel()
                }
                try Task.checkCancellation()
                snapshot = result
                scanProgress = nil
                let duration = Date().timeIntervalSince(startedAt)
                lastScanDuration = duration
                automaticRescanMessage = nil
                do {
                    try cacheRepository.save(snapshot: result, lastScanDuration: duration)
                    cacheState = cacheRepository.load()
                    cacheSavedAt = .now
                } catch {
                    logger.warning("Could not persist sanitized inventory cache: \(error.localizedDescription, privacy: .public)")
                }
                if UserDefaults.standard.object(forKey: Self.watchSourcesKey) as? Bool ?? true {
                    startWatchingKnownRoots()
                }
                logger.info("Completed inventory scan with \(result.skills.count, privacy: .public) skills and \(result.mcps.count, privacy: .public) MCP occurrences")
            } catch is CancellationError {
                logger.info("Cancelled inventory scan")
            } catch {
                scanError = "Inventory scan failed: \(error.localizedDescription)"
                logger.error("Inventory scan failed: \(error.localizedDescription, privacy: .public)")
            }
        }
    }

    func cancelScan() {
        guard isScanning else { return }
        scanTask?.cancel()
    }

    func setWatchingSources(_ enabled: Bool) {
        UserDefaults.standard.set(enabled, forKey: Self.watchSourcesKey)
        if enabled {
            startWatchingKnownRoots()
        } else {
            fileWatcher?.stop()
            fileWatcher = nil
            watchDebounceTask?.cancel()
            automaticRescanMessage = nil
        }
    }

    func stopWatchingSources() {
        fileWatcher?.stop()
        fileWatcher = nil
        watchDebounceTask?.cancel()
    }

    func clearCachedInventory() {
        do {
            try cacheRepository.clear()
            cacheSavedAt = nil
            automaticRescanMessage = "Cached inventory cleared; the current live snapshot is unchanged."
        } catch {
            scanError = "Could not clear the cached inventory: \(error.localizedDescription)"
        }
    }

    func exportJSON() {
        saveSnapshot(data: try? SanitizedInventoryExport(snapshot: snapshot).jsonData(), fileExtension: "json", contentType: "public.json")
    }

    func exportMarkdown() {
        let data = SanitizedInventoryExport(snapshot: snapshot).markdown().data(using: .utf8)
        saveSnapshot(data: data, fileExtension: "md", contentType: "net.daringfireball.markdown")
    }

    private func saveSnapshot(data: Data?, fileExtension: String, contentType: String) {
        guard let data else {
            scanError = "Could not serialize the sanitized inventory snapshot."
            return
        }
        let panel = NSSavePanel()
        panel.canCreateDirectories = true
        panel.nameFieldStringValue = "skills-mcp-visualizer-snapshot.\(fileExtension)"
        panel.prompt = "Export Snapshot"
        panel.allowedContentTypes = [UTType(importedAs: contentType)]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        do {
            try data.write(to: url, options: .atomic)
        } catch {
            scanError = "Could not export the snapshot: \(error.localizedDescription)"
        }
    }

    private func startWatchingKnownRoots() {
        guard !workspaces.isEmpty || !authorizedCoworkSkillRoots.isEmpty || !snapshot.skills.isEmpty || !snapshot.mcps.isEmpty else { return }
        let home = FileManager.default.homeDirectoryForCurrentUser
        var paths = [
            home.appendingPathComponent(".agents").path,
            home.appendingPathComponent(".claude").path,
            home.appendingPathComponent(".codex").path,
            home.appendingPathComponent(".copilot").path,
            home.appendingPathComponent(".cursor").path,
            home.appendingPathComponent(".config/opencode").path,
            home.appendingPathComponent("Library/Application Support/Code/User").path
        ]
        paths.append(contentsOf: workspaces.map(\.path))
        paths.append(contentsOf: authorizedCoworkSkillRoots.map(\.path))
        if fileWatcher == nil {
            fileWatcher = InventoryFileWatcher(onChangePath: { [weak self] path in
                self?.scheduleAutomaticRescan(for: path)
            }
            )
        }
        fileWatcher?.start(paths: paths)
    }

    private func scheduleAutomaticRescan(for path: String) {
        pendingInvalidatedPaths.insert(path)
        watchDebounceTask?.cancel()
        automaticRescanMessage = "A known source changed; waiting to rescan…"
        watchDebounceTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(500))
            guard !Task.isCancelled else { return }
            guard let self else { return }
            automaticRescanMessage = "Rescanning changed sources…"
            scan()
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

    func updateWorkspace(_ workspace: Workspace, name: String, enabledClients: Set<AgentClient>) {
        guard let index = workspaces.firstIndex(where: { $0.id == workspace.id }) else { return }
        let trimmedName = name.trimmingCharacters(in: .whitespacesAndNewlines)
        workspaces[index].name = trimmedName.isEmpty ? URL(fileURLWithPath: workspaces[index].path).lastPathComponent : trimmedName
        workspaces[index].enabledClients = enabledClients
        persistWorkspaces()
        scan()
    }

    func removeWorkspace(_ workspace: Workspace) {
        workspaces.removeAll { $0.id == workspace.id }
        persistWorkspaces()
        scan()
    }

    func chooseCoworkSkillRoot() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = true
        panel.prompt = "Authorize Cowork Skills"
        panel.message = "Select the Cowork skills folder (for example, OneDrive/Documents/Cowork/skills). The app reads only SKILL.md metadata."
        guard panel.runModal() == .OK else { return }
        for url in panel.urls {
            addCoworkSkillRoot(path: url.standardizedFileURL.path)
        }
        scan()
    }

    func addCoworkSkillRoot(path: String) {
        let standardized = URL(fileURLWithPath: path).standardizedFileURL.path
        guard !authorizedCoworkSkillRoots.contains(where: { $0.path == standardized }) else { return }
        authorizedCoworkSkillRoots.append(Workspace(name: URL(fileURLWithPath: standardized).lastPathComponent, path: standardized))
        persistCoworkSkillRoots()
    }

    func removeCoworkSkillRoot(_ root: Workspace) {
        authorizedCoworkSkillRoots.removeAll { $0.id == root.id }
        persistCoworkSkillRoots()
        scan()
    }

    func isFavorite(_ skill: SkillItem) -> Bool {
        favoriteSkillPaths.contains(skill.path)
    }

    func isFavorite(_ mcp: MCPItem) -> Bool {
        favoriteMCPKeys.contains(mcpFavoriteKey(mcp))
    }

    func toggleFavorite(_ skill: SkillItem) {
        if !favoriteSkillPaths.insert(skill.path).inserted { favoriteSkillPaths.remove(skill.path) }
        UserDefaults.standard.set(Array(favoriteSkillPaths).sorted(), forKey: Self.favoriteSkillKey)
    }

    func toggleFavorite(_ mcp: MCPItem) {
        let key = mcpFavoriteKey(mcp)
        if !favoriteMCPKeys.insert(key).inserted { favoriteMCPKeys.remove(key) }
        UserDefaults.standard.set(Array(favoriteMCPKeys).sorted(), forKey: Self.favoriteMCPKey)
    }

    func copyToPasteboard(_ value: String) {
        let pasteboard = NSPasteboard.general
        pasteboard.clearContents()
        pasteboard.setString(value, forType: .string)
    }

    func revealInFinder(path: String) {
        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
    }

    func openSystemSettings() {
        NSWorkspace.shared.open(URL(fileURLWithPath: "/System/Applications/System Settings.app"))
    }

    func trashSkill(_ skill: SkillItem) {
        let skillFile = URL(fileURLWithPath: skill.path)
        let directory = skillFile.deletingLastPathComponent()
        guard skillFile.lastPathComponent == "SKILL.md", FileManager.default.fileExists(atPath: directory.path) else {
            scanError = "The selected skill folder is no longer available."
            return
        }
        do {
            _ = try FileManager.default.trashItem(at: directory, resultingItemURL: nil)
            favoriteSkillPaths.remove(skill.path)
            UserDefaults.standard.set(Array(favoriteSkillPaths).sorted(), forKey: Self.favoriteSkillKey)
            scan()
        } catch {
            scanError = "Could not move \(skill.name) to the Trash: \(error.localizedDescription)"
        }
    }

    private func persistWorkspaces() {
        guard let data = try? JSONEncoder().encode(workspaces) else { return }
        UserDefaults.standard.set(data, forKey: Self.workspaceKey)
    }

    private func persistCoworkSkillRoots() {
        guard let data = try? JSONEncoder().encode(authorizedCoworkSkillRoots) else { return }
        UserDefaults.standard.set(data, forKey: Self.coworkRootKey)
    }

    private func mcpFavoriteKey(_ mcp: MCPItem) -> String {
        "\(mcp.client.rawValue)|\(mcp.name)|\(mcp.path)|\(mcp.workspaceName ?? "")"
    }

    private static func loadWorkspaces() -> [Workspace] {
        guard let data = UserDefaults.standard.data(forKey: workspaceKey), let stored = try? JSONDecoder().decode([Workspace].self, from: data) else {
            return []
        }
        return stored.filter { FileManager.default.fileExists(atPath: $0.path) }
    }

    private static func loadCoworkSkillRoots() -> [Workspace] {
        guard let data = UserDefaults.standard.data(forKey: coworkRootKey), let stored = try? JSONDecoder().decode([Workspace].self, from: data) else {
            return []
        }
        return stored.filter { FileManager.default.fileExists(atPath: $0.path) }
    }
}
