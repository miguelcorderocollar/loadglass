import AppKit
import Foundation
import Observation
import OSLog
import UniformTypeIdentifiers

enum InventoryRefreshPolicy {
    static let cacheMaxAge: TimeInterval = 24 * 60 * 60

    static func shouldRefreshCache(savedAt: Date?, now: Date) -> Bool {
        guard let savedAt else { return true }
        return now.timeIntervalSince(savedAt) >= cacheMaxAge
    }
}

@MainActor
@Observable
final class InventoryStore {
    private let logger = Logger(subsystem: "com.skillsmcpvisualizer.app", category: "Scan")
    private let signpostLog = OSLog(subsystem: "com.skillsmcpvisualizer.app", category: "Scan")
    private static let workspaceKey = "skills-mcp-visualizer.workspaces"
    private static let favoriteSkillKey = "skills-mcp-visualizer.favorite-skill-paths"
    private static let favoriteMCPKey = "skills-mcp-visualizer.favorite-mcp-keys"
    private static let coworkRootKey = "skills-mcp-visualizer.authorized-cowork-skill-roots"
    private static let developerFolderScanEnabledKey = "skills-mcp-visualizer.developer-folder-scan-enabled"
    private static let catalogRefreshEnabledKey = "skills-mcp-visualizer.catalog-refresh-enabled"
    private static let catalogGitHubAccountKey = "skills-mcp-visualizer.catalog-github-account"

    private let cachePersistence: InventoryCachePersistenceCoordinator
    private(set) var snapshot: InventorySnapshot = .empty
    private(set) var skillBrowserIndex: SkillBrowserIndex = .empty
    private(set) var isScanning = false
    private(set) var scanError: String?
    private(set) var lastScanDuration: TimeInterval?
    private(set) var automaticRescanMessage: String?
    private(set) var cacheSavedAt: Date?
    private(set) var scanProgress: InventoryScanProgress?
    private(set) var isRestoringCache = false
    private(set) var isPersistingCache = false
    private(set) var isClearingCache = false
    private(set) var cachePersistenceError: String?
    private(set) var catalogRefreshEnabled: Bool
    private(set) var githubAccounts: [GitHubAccount] = []
    private(set) var selectedGitHubAccountKey: String?
    private(set) var isDiscoveringGitHubAccounts = false
    private(set) var githubAccountMessage: String?
    private(set) var isRefreshingCatalogs = false
    private(set) var catalogRefreshMessage: String?
    private(set) var catalogRefreshProgress: MarketplaceCatalogRefreshProgress?
    private(set) var catalogRefreshOutcomes: [MarketplaceCatalogRefreshOutcome] = []
    private(set) var catalogRefreshMessages: [String] = []
    private(set) var developerFolderScanEnabled: Bool
    var workspaces: [Workspace]
    var authorizedCoworkSkillRoots: [Workspace]
    private(set) var favoriteSkillPaths: Set<String>
    private(set) var favoriteMCPKeys: Set<String>
    private var scanTask: Task<Void, Never>?
    private var skillBrowserIndexTask: Task<Void, Never>?
    private var staleCacheTask: Task<Void, Never>?
    private var scanRequestedWhileBusy = false
    private var cacheState: InventoryCacheState?
    private var cacheRestoreTask: Task<Void, Never>?
    private var cachePersistenceTask: Task<InventoryCacheState, Error>?
    private var catalogRefreshTask: Task<Void, Never>?

    init(cacheRepository: any InventoryCachePersisting = InventoryCacheRepository()) {
        cachePersistence = InventoryCachePersistenceCoordinator(repository: cacheRepository)
        workspaces = Self.loadWorkspaces()
        authorizedCoworkSkillRoots = Self.loadCoworkSkillRoots()
        let defaultDeveloperFolder = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Developer", isDirectory: true)
        developerFolderScanEnabled = UserDefaults.standard.object(forKey: Self.developerFolderScanEnabledKey) as? Bool
            ?? FileManager.default.fileExists(atPath: defaultDeveloperFolder.path)
        favoriteSkillPaths = Set(UserDefaults.standard.stringArray(forKey: Self.favoriteSkillKey) ?? [])
        favoriteMCPKeys = Set(UserDefaults.standard.stringArray(forKey: Self.favoriteMCPKey) ?? [])
        catalogRefreshEnabled = UserDefaults.standard.bool(forKey: Self.catalogRefreshEnabledKey)
        selectedGitHubAccountKey = UserDefaults.standard.string(forKey: Self.catalogGitHubAccountKey)
        isRestoringCache = true
        automaticRescanMessage = "Loading cached inventory…"
        let persistence = cachePersistence
        cacheRestoreTask = Task { [weak self] in
            let cached = await persistence.load()
            guard let self, !Task.isCancelled else { return }
            if let cached {
                cacheState = cached
                snapshot = cached.inventorySnapshot
                cacheSavedAt = cached.savedAt
                lastScanDuration = cached.lastScanDuration
                automaticRescanMessage = "Using cached inventory from \(cached.savedAt.formatted(date: .abbreviated, time: .shortened)); it refreshes automatically after 24 hours."
            } else {
                automaticRescanMessage = "No cached inventory is available."
            }
            isRestoringCache = false
            cacheRestoreTask = nil
            prepareSkillBrowserIndex(for: snapshot)
            scanIfNeeded()
        }
    }

    func scanIfNeeded(now: Date = .now) {
        guard !isRestoringCache else { return }
        guard !isScanning else { return }
        guard let cacheState else {
            automaticRescanMessage = "No cached inventory is available; scanning…"
            scan()
            return
        }

        let cacheAge = max(0, now.timeIntervalSince(cacheState.savedAt))
        guard InventoryRefreshPolicy.shouldRefreshCache(savedAt: cacheState.savedAt, now: now) else {
            scheduleStaleCacheRefresh(after: InventoryRefreshPolicy.cacheMaxAge - cacheAge)
            return
        }

        automaticRescanMessage = "Cached inventory is older than 24 hours; refreshing…"
        scan()
    }

    func scan() {
        guard !isRestoringCache else {
            automaticRescanMessage = "Loading cached inventory…"
            return
        }
        guard !isScanning else {
            scanRequestedWhileBusy = true
            return
        }
        staleCacheTask?.cancel()
        staleCacheTask = nil
        isScanning = true
        scanError = nil
        let startedAt = Date()
        let workspaceSnapshot = workspaces
        let coworkRootSnapshot = authorizedCoworkSkillRoots
        let developerRootSnapshot = developerFolderScanEnabled ? developerFolderURL : nil
        let catalogEvidenceSnapshot = snapshot
        scanProgress = InventoryScanProgress(completedSources: 0, totalSources: 1, currentSource: "Preparing known sources…")
        let progressHandler: @Sendable (InventoryScanProgress) -> Void = { [weak self] progress in
            Task { @MainActor [weak self] in
                self?.scanProgress = progress
            }
        }
        let signpostID = OSSignpostID(log: signpostLog)
        os_signpost(.begin, log: signpostLog, name: "Inventory Scan", signpostID: signpostID)
        let developerScanState = developerRootSnapshot == nil ? "off" : "on"
        logger.info("Started read-only inventory scan for \(workspaceSnapshot.count, privacy: .public) selected workspaces, Developer folder scanning \(developerScanState, privacy: .public), and \(coworkRootSnapshot.count, privacy: .public) authorized Cowork roots")

        scanTask = Task { [workspaceSnapshot, coworkRootSnapshot, developerRootSnapshot, catalogEvidenceSnapshot] in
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
                    let scanWorkspaces = try InventoryScanner().discoveredWorkspaces(
                        explicit: workspaceSnapshot,
                        developerRoot: developerRootSnapshot
                    )
                    return try await CLIInventoryProvider().scan(
                        workspaces: scanWorkspaces,
                        authorizedSkillRoots: coworkRootSnapshot,
                        includeSystemSources: true,
                        progress: progressHandler
                    )
                }
                let result = try await withTaskCancellationHandler {
                    try await worker.value
                } onCancel: {
                    worker.cancel()
                }
                try Task.checkCancellation()
                let resultWithCatalogs = result.snapshot.mergingCatalogEvidence(from: catalogEvidenceSnapshot)
                snapshot = resultWithCatalogs
                prepareSkillBrowserIndex(for: resultWithCatalogs)
                scanProgress = nil
                let duration = Date().timeIntervalSince(startedAt)
                lastScanDuration = duration
                if result.status == .partial {
                    automaticRescanMessage = "Scan completed partially; review diagnostics and rescan after fixing the reported sources. The partial snapshot is not saved as cache."
                    logger.warning("Completed partial inventory scan with \(result.snapshot.diagnostics.count, privacy: .public) diagnostics")
                } else {
                    automaticRescanMessage = nil
                    await persist(snapshot: resultWithCatalogs, lastScanDuration: duration)
                    scheduleStaleCacheRefresh(after: InventoryRefreshPolicy.cacheMaxAge)
                    logger.info("Completed inventory scan with \(result.snapshot.skills.count, privacy: .public) skills and \(result.snapshot.mcps.count, privacy: .public) MCP occurrences")
                }
            } catch is CancellationError {
                logger.info("Cancelled inventory scan")
            } catch {
                scanError = "Inventory scan failed: \(error.localizedDescription)"
                automaticRescanMessage = nil
                logger.error("Inventory scan failed: \(error.localizedDescription, privacy: .public)")
            }
        }
    }

    private func persist(snapshot: InventorySnapshot, lastScanDuration: TimeInterval?) async {
        cachePersistenceTask?.cancel()
        isPersistingCache = true
        cachePersistenceError = nil
        let persistence = cachePersistence
        let task = Task.detached(priority: .utility) {
            try await persistence.save(snapshot: snapshot, lastScanDuration: lastScanDuration)
        }
        cachePersistenceTask = task
        defer {
            isPersistingCache = false
            cachePersistenceTask = nil
        }
        do {
            let savedState = try await task.value
            guard !Task.isCancelled else { return }
            cacheState = savedState
            cacheSavedAt = savedState.savedAt
        } catch is CancellationError {
            logger.info("Cancelled cache persistence")
        } catch {
            cachePersistenceError = "Could not save the sanitized inventory cache: \(error.localizedDescription)"
            logger.warning("Could not persist sanitized inventory cache: \(error.localizedDescription, privacy: .public)")
        }
    }

    func cancelScan() {
        guard isScanning else { return }
        scanTask?.cancel()
    }

    var developerFolderURL: URL {
        FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Developer", isDirectory: true)
    }

    func setDeveloperFolderScanEnabled(_ enabled: Bool) {
        guard developerFolderScanEnabled != enabled else { return }
        developerFolderScanEnabled = enabled
        UserDefaults.standard.set(enabled, forKey: Self.developerFolderScanEnabledKey)
        scan()
    }

    private func prepareSkillBrowserIndex(for snapshot: InventorySnapshot) {
        skillBrowserIndexTask?.cancel()
        let worker = Task.detached(priority: .utility) {
            SkillBrowserIndex(snapshot: snapshot)
        }
        skillBrowserIndexTask = Task { [weak self] in
            let index = await worker.value
            guard !Task.isCancelled else { return }
            self?.skillBrowserIndex = index
        }
    }

    func setCatalogRefreshEnabled(_ enabled: Bool) {
        catalogRefreshEnabled = enabled
        UserDefaults.standard.set(enabled, forKey: Self.catalogRefreshEnabledKey)
        if !enabled {
            catalogRefreshMessage = "Marketplace catalog refresh is disabled."
        }
    }

    func selectGitHubAccount(_ account: GitHubAccount?) {
        selectedGitHubAccountKey = account?.id
        UserDefaults.standard.set(account?.id, forKey: Self.catalogGitHubAccountKey)
        if let account {
            githubAccountMessage = account.isActive
                ? "Selected \(account.label). This account is active in gh and ready for catalog refresh."
                : "Selected \(account.label), but it is not active in gh. Refresh will report an authentication error until gh is switched to this account."
        } else {
            githubAccountMessage = "No GitHub account selected. Public catalogs can still refresh without an account."
        }
    }

    func discoverGitHubAccounts() {
        guard !isDiscoveringGitHubAccounts else { return }
        isDiscoveringGitHubAccounts = true
        githubAccountMessage = "Checking GitHub CLI authentication…"
        Task { [weak self] in
            let report = await MarketplaceCatalogService().discoverGitHubAccounts()
            guard let self else { return }
            isDiscoveringGitHubAccounts = false
            githubAccounts = report.accounts
            if let selectedGitHubAccountKey, !report.accounts.contains(where: { $0.id == selectedGitHubAccountKey }) {
                selectGitHubAccount(nil)
            }
            githubAccountMessage = report.message
        }
    }

    func refreshCatalogs() {
        guard catalogRefreshEnabled else {
            catalogRefreshMessage = "Enable read-only catalog refresh in Settings first."
            return
        }
        guard !isRefreshingCatalogs else { return }
        let remoteMarketplaces = snapshot.marketplaces.filter { !$0.isLocal && $0.source != nil }
        guard !remoteMarketplaces.isEmpty else {
            catalogRefreshMessage = "No registered remote marketplace sources were found in the current inventory."
            return
        }

        isRefreshingCatalogs = true
        catalogRefreshMessage = "Preparing catalog refresh…"
        catalogRefreshProgress = nil
        catalogRefreshOutcomes = []
        catalogRefreshMessages = []
        let selectedAccount = githubAccounts.first { $0.id == selectedGitHubAccountKey }
        let progressHandler: @Sendable (MarketplaceCatalogRefreshProgress) -> Void = { [weak self] progress in
            Task { @MainActor [weak self] in
                self?.catalogRefreshProgress = progress
                self?.catalogRefreshOutcomes = progress.outcomes
                self?.catalogRefreshMessage = progress.message
            }
        }
        catalogRefreshTask = Task { [weak self] in
            let report = await MarketplaceCatalogService().refresh(marketplaces: remoteMarketplaces, selectedGitHubAccount: selectedAccount, progress: progressHandler)
            guard let self else { return }
            defer {
                isRefreshingCatalogs = false
                catalogRefreshTask = nil
            }
            guard !Task.isCancelled else {
                catalogRefreshMessage = "Catalog refresh cancelled."
                return
            }
            catalogRefreshProgress = MarketplaceCatalogRefreshProgress(completed: remoteMarketplaces.count, total: remoteMarketplaces.count, message: "Catalog refresh complete.", outcomes: report.outcomes)
            catalogRefreshOutcomes = report.outcomes
            catalogRefreshMessages = report.messages
            let refreshedSnapshot = snapshot.merging(catalogs: report.catalogs)
            snapshot = refreshedSnapshot
            prepareSkillBrowserIndex(for: refreshedSnapshot)
            await persist(snapshot: refreshedSnapshot, lastScanDuration: lastScanDuration)
            let success = report.outcomes.filter { $0.state == .loaded }.count
            let failed = report.outcomes.filter { $0.state == .failed }.count
            catalogRefreshMessage = "Refresh complete: \(success) loaded, \(failed) failed."
        }
    }

    func cancelCatalogRefresh() {
        guard isRefreshingCatalogs else { return }
        catalogRefreshMessage = "Cancelling catalog refresh…"
        catalogRefreshTask?.cancel()
    }

    func clearCachedInventory() {
        guard !isClearingCache else { return }
        isClearingCache = true
        let persistence = cachePersistence
        Task { [weak self] in
            defer { self?.isClearingCache = false }
            do {
                try await persistence.clear()
                guard let self, !Task.isCancelled else { return }
                cacheState = nil
                cacheSavedAt = nil
                staleCacheTask?.cancel()
                staleCacheTask = nil
                automaticRescanMessage = "Cached inventory cleared; the current live snapshot is unchanged."
            } catch {
                self?.scanError = "Could not clear the cached inventory: \(error.localizedDescription)"
            }
        }
    }

    func exportJSON() {
        let snapshot = snapshot
        Task { [weak self] in
            let data = await Task.detached(priority: .utility) {
                try? SanitizedInventoryExport(snapshot: snapshot).jsonData()
            }.value
            guard let self else { return }
            await saveSnapshot(data: data, fileExtension: "json", contentType: "public.json")
        }
    }

    func exportMarkdown() {
        let snapshot = snapshot
        Task { [weak self] in
            let data = await Task.detached(priority: .utility) {
                SanitizedInventoryExport(snapshot: snapshot).markdown().data(using: .utf8)
            }.value
            guard let self else { return }
            await saveSnapshot(data: data, fileExtension: "md", contentType: "net.daringfireball.markdown")
        }
    }

    private func saveSnapshot(data: Data?, fileExtension: String, contentType: String) async {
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
            try await Task.detached(priority: .utility) {
                try data.write(to: url, options: .atomic)
            }.value
        } catch {
            scanError = "Could not export the snapshot: \(error.localizedDescription)"
        }
    }

    private func scheduleStaleCacheRefresh(after delay: TimeInterval) {
        guard staleCacheTask == nil else { return }
        let delay = max(0, delay)
        staleCacheTask = Task { [weak self] in
            do {
                try await Task.sleep(for: .seconds(delay))
            } catch {
                return
            }
            guard let self else { return }
            staleCacheTask = nil
            scanIfNeeded()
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
