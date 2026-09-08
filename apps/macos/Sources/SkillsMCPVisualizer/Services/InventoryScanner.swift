import Foundation

struct InventoryScanner {
    private static let developerWorkspaceDiscoveryCache = DeveloperWorkspaceDiscoveryCache()
    private let fileManager: FileManager
    private let homeDirectory: URL
    private let environment: [String: String]
    private let includeSystemSources: Bool
    private let parser = InventoryParser()
    private let lockParser = SkillsLockParser()
    private let sourceRegistry = ClientSourceRegistry()
    private let maximumFileSize = 2_000_000
    private let maximumDirectoryEntries = 20_000
    private let maximumDeveloperEntries = 100_000

    init(
        fileManager: FileManager = .default,
        homeDirectory: URL? = nil,
        environment: [String: String] = ProcessInfo.processInfo.environment,
        includeSystemSources: Bool = true
    ) {
        self.fileManager = fileManager
        self.homeDirectory = homeDirectory ?? fileManager.homeDirectoryForCurrentUser
        self.environment = environment
        self.includeSystemSources = includeSystemSources
    }

    func scan(
        workspaces: [Workspace],
        authorizedCoworkSkillRoots: [Workspace] = [],
        developerRoot: URL? = nil,
        cache: InventoryCacheState? = nil,
        invalidatedPaths: Set<String> = [],
        progress: (@Sendable (InventoryScanProgress) -> Void)? = nil
    ) throws -> InventorySnapshot {
        var skills: [SkillItem] = []
        var mcps: [MCPItem] = []
        var plugins: [PluginItem] = []
        var marketplaces: [MarketplaceItem] = []
        var diagnostics: [InventoryDiagnostic] = []
        var sourceCount = 0
        let cacheReuse = cache.map { InventoryCacheReuse(state: $0, invalidatedPaths: invalidatedPaths) }
        if let developerRoot {
            progress?(InventoryScanProgress(completedSources: 0, totalSources: 1, currentSource: "Discovering workspace repositories in \(developerRoot.path)…"))
        }
        let scanWorkspaces = try workspaceTargets(explicit: workspaces, developerRoot: developerRoot, diagnostics: &diagnostics)
        let totalSources = max(1, globalSkillSources().count
            + AgentClient.allCases.reduce(0) { $0 + globalMCPConfigSources(for: $1).count }
            + sourceRegistry.globalPluginSources(home: homeDirectory, environment: environment).count
            + sourceRegistry.globalMarketplaceFiles(home: homeDirectory, environment: environment).count
            + authorizedCoworkSkillRoots.count
            + scanWorkspaces.reduce(0) { total, workspace in
                let root = URL(fileURLWithPath: workspace.path, isDirectory: true)
                let ancestors = relevantAncestorRoots(for: root)
                return total
                    + projectSkillSources(in: root).count
                    + AgentClient.allCases.reduce(0) { $0 + projectMCPConfigPaths(for: $1).count * ancestors.count }
                    + sourceRegistry.projectMarketplaceFiles(roots: ancestors).count
            })
        var completedSources = 0
        progress?(InventoryScanProgress(completedSources: 0, totalSources: totalSources, currentSource: "Preparing known sources…"))

        func report(_ label: String) {
            completedSources += 1
            progress?(InventoryScanProgress(completedSources: completedSources, totalSources: totalSources, currentSource: label))
        }

        func reportDetail(_ label: String, completedItems: Int, totalItems: Int) {
            progress?(InventoryScanProgress(
                completedSources: completedSources,
                totalSources: totalSources,
                currentSource: label,
                completedItems: completedItems,
                totalItems: totalItems
            ))
        }

        for source in globalSkillSources() {
            try Task.checkCancellation()
            try scanSkillDirectory(
                source.url,
                primaryClient: source.primaryClient,
                compatibleClients: source.compatibleClients,
                scope: source.scope,
                workspaceName: nil,
                sourceHint: source.hint,
                origin: source.origin,
                cacheReuse: cacheReuse,
                skills: &skills,
                diagnostics: &diagnostics,
                sourceCount: &sourceCount,
                progress: reportDetail
            )
            report("Skills · \(source.hint)")
        }

        for client in AgentClient.allCases {
            for (sourcePrecedence, url) in globalMCPConfigSources(for: client).enumerated() {
                try Task.checkCancellation()
                try scanMCPConfig(
                    url,
                    client: client,
                    scope: .global,
                    workspaceName: nil,
                    sourcePrecedence: sourcePrecedence,
                    cacheReuse: cacheReuse,
                    mcps: &mcps,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
                if client == .opencode {
                    try scanOpenCodePluginConfig(
                        url,
                        scope: .global,
                        workspaceName: nil,
                        plugins: &plugins,
                        diagnostics: &diagnostics
                    )
                }
                report("MCP · \(client.rawValue) · \(url.lastPathComponent)")
            }
        }

        for source in sourceRegistry.globalPluginSources(home: homeDirectory, environment: environment) {
            try Task.checkCancellation()
            if source.kind == .settings {
                try scanPluginSettings(
                    source.url,
                    client: source.primaryClient,
                    compatibleClients: source.compatibleClients,
                    scope: source.scope,
                    workspaceName: nil,
                    cacheReuse: cacheReuse,
                    plugins: &plugins,
                    skills: &skills,
                    mcps: &mcps,
                    marketplaces: &marketplaces,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            } else if source.origin == .managed && source.primaryClient == .codex {
                try scanCodexManagedPluginCache(
                    source.url,
                    scope: source.scope,
                    cacheReuse: cacheReuse,
                    plugins: &plugins,
                    skills: &skills,
                    mcps: &mcps,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            } else if source.primaryClient == .opencode {
                try scanOpenCodePluginDirectory(
                    source.url,
                    scope: source.scope,
                    workspaceName: nil,
                    plugins: &plugins,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            } else if source.primaryClient == .claude {
                try scanPluginDirectory(
                    source.url.appendingPathComponent("cache", isDirectory: true),
                    client: source.primaryClient,
                    compatibleClients: source.compatibleClients,
                    scope: source.scope,
                    workspaceName: nil,
                    marketplaceName: nil,
                    source: nil,
                    sourceKind: .local,
                    origin: source.origin,
                    cacheReuse: cacheReuse,
                    plugins: &plugins,
                    skills: &skills,
                    mcps: &mcps,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            } else {
                try scanPluginDirectory(
                    source.url,
                    client: source.primaryClient,
                    compatibleClients: source.compatibleClients,
                    scope: source.scope,
                    workspaceName: nil,
                    marketplaceName: nil,
                    source: nil,
                    sourceKind: .local,
                    origin: source.origin,
                    cacheReuse: cacheReuse,
                    plugins: &plugins,
                    skills: &skills,
                    mcps: &mcps,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            }
            report("Plugins · \(source.hint)")
        }

        for marketplaceSource in sourceRegistry.globalMarketplaceFiles(home: homeDirectory, environment: environment) {
            try Task.checkCancellation()
            if directoryExists(marketplaceSource.url) {
                try scanMarketplaceDirectory(
                    marketplaceSource.url,
                    client: marketplaceSource.client,
                    scope: marketplaceSource.scope,
                    workspaceName: nil,
                    hint: marketplaceSource.hint,
                    cacheReuse: cacheReuse,
                    plugins: &plugins,
                    skills: &skills,
                    mcps: &mcps,
                    marketplaces: &marketplaces,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            } else {
                try scanMarketplace(
                    marketplaceSource.url,
                    client: marketplaceSource.client,
                    scope: marketplaceSource.scope,
                    workspaceName: nil,
                    source: nil,
                    isLocal: true,
                    isRegistered: true,
                    cacheReuse: cacheReuse,
                    plugins: &plugins,
                    skills: &skills,
                    mcps: &mcps,
                    marketplaces: &marketplaces,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            }
            report("Marketplaces · \(marketplaceSource.hint)")
        }

        for root in authorizedCoworkSkillRoots {
            try Task.checkCancellation()
            let selectedURL = URL(fileURLWithPath: root.path, isDirectory: true)
            let skillsURL = selectedURL.lastPathComponent == "skills" ? selectedURL : selectedURL.appendingPathComponent("skills", isDirectory: true)
            try scanSkillDirectory(
                skillsURL,
                primaryClient: .cowork,
                compatibleClients: [],
                scope: .global,
                workspaceName: nil,
                sourceHint: "Authorized Cowork folder: \(root.path)",
                origin: .authorized,
                cacheReuse: cacheReuse,
                skills: &skills,
                diagnostics: &diagnostics,
                sourceCount: &sourceCount,
                progress: reportDetail
            )
            report("Skills · Authorized Cowork folder")
        }

        for workspace in scanWorkspaces {
            try Task.checkCancellation()
            let root = URL(fileURLWithPath: workspace.path, isDirectory: true)
            for source in projectSkillSources(in: root)
                where source.primaryClient == .shared || workspace.enabledClients.contains(source.primaryClient) {
                try Task.checkCancellation()
                try scanSkillDirectory(
                    source.url,
                    primaryClient: source.primaryClient,
                    compatibleClients: source.compatibleClients,
                    scope: .workspace,
                    workspaceName: workspace.name,
                    sourceHint: "\(source.hint) in \(workspace.name)",
                    origin: source.origin,
                    cacheReuse: cacheReuse,
                    skills: &skills,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount,
                    progress: reportDetail
                )
                report("Skills · \(source.hint) in \(workspace.name)")
            }

            for client in AgentClient.allCases where workspace.enabledClients.contains(client) {
                for ancestor in relevantAncestorRoots(for: root) {
                    for (sourcePrecedence, relativePath) in projectMCPConfigPaths(for: client).enumerated() {
                        try Task.checkCancellation()
                        try scanMCPConfig(
                            URL(fileURLWithPath: relativePath, relativeTo: ancestor).standardizedFileURL,
                            client: client,
                            scope: .workspace,
                            workspaceName: workspace.name,
                            sourcePrecedence: 100 + sourcePrecedence,
                            cacheReuse: cacheReuse,
                            mcps: &mcps,
                            diagnostics: &diagnostics,
                            sourceCount: &sourceCount
                        )
                        if client == .opencode {
                            try scanOpenCodePluginConfig(
                                URL(fileURLWithPath: relativePath, relativeTo: ancestor).standardizedFileURL,
                                scope: .workspace,
                                workspaceName: workspace.name,
                                plugins: &plugins,
                                diagnostics: &diagnostics
                            )
                        }
                        report("MCP · \(client.rawValue) · \(relativePath) in \(workspace.name)")
                    }
                }
            }

            let ancestors = relevantAncestorRoots(for: root)
            for marketplaceSource in sourceRegistry.projectMarketplaceFiles(roots: ancestors) where workspace.enabledClients.contains(marketplaceSource.client) {
                try Task.checkCancellation()
                try scanMarketplace(
                    marketplaceSource.url,
                    client: marketplaceSource.client,
                    scope: .workspace,
                    workspaceName: workspace.name,
                    source: nil,
                    isLocal: true,
                    isRegistered: true,
                    cacheReuse: cacheReuse,
                    plugins: &plugins,
                    skills: &skills,
                    mcps: &mcps,
                    marketplaces: &marketplaces,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
                report("Marketplaces · \(marketplaceSource.hint) in \(workspace.name)")
            }

            for pluginDirectory in projectPluginDirectories(in: root) where workspace.enabledClients.contains(pluginDirectory.primaryClient) {
                try Task.checkCancellation()
                if pluginDirectory.primaryClient == .opencode {
                    try scanOpenCodePluginDirectory(
                        pluginDirectory.url,
                        scope: .workspace,
                        workspaceName: workspace.name,
                        plugins: &plugins,
                        diagnostics: &diagnostics,
                        sourceCount: &sourceCount
                    )
                } else {
                    try scanPluginDirectory(
                        pluginDirectory.url,
                        client: pluginDirectory.primaryClient,
                        compatibleClients: pluginDirectory.compatibleClients,
                        scope: .workspace,
                        workspaceName: workspace.name,
                        marketplaceName: nil,
                        source: nil,
                        sourceKind: .local,
                        origin: .plugin,
                        cacheReuse: cacheReuse,
                        plugins: &plugins,
                        skills: &skills,
                        mcps: &mcps,
                        diagnostics: &diagnostics,
                        sourceCount: &sourceCount
                    )
                }
                report("Plugins · \(pluginDirectory.hint) in \(workspace.name)")
            }
        }

        var seenSkillSources = Set<String>()
        let uniqueSkills = skills.filter { skill in
            seenSkillSources.insert(skill.path).inserted
        }

        let uniquePlugins = mergePlugins(plugins)
        let uniqueMarketplaces = mergeMarketplaces(marketplaces)

        return InventorySnapshot(
            scannedAt: .now,
            skills: uniqueSkills.sorted { ($0.name, $0.primaryClient.rawValue, $0.path) < ($1.name, $1.primaryClient.rawValue, $1.path) },
            mcps: mcps.sorted { ($0.name, $0.client.rawValue, $0.path) < ($1.name, $1.client.rawValue, $1.path) },
            plugins: uniquePlugins.sorted { ($0.name, $0.primaryClient.rawValue, $0.path) < ($1.name, $1.primaryClient.rawValue, $1.path) },
            marketplaces: uniqueMarketplaces.sorted { ($0.name, $0.client.rawValue, $0.path) < ($1.name, $1.client.rawValue, $1.path) },
            diagnostics: diagnostics.sorted { ($0.severity.rawValue, $0.message) < ($1.severity.rawValue, $1.message) },
            scannedSources: sourceCount
        )
    }

    func discoveredWorkspaces(explicit workspaces: [Workspace], developerRoot: URL?) throws -> [Workspace] {
        var diagnostics: [InventoryDiagnostic] = []
        return try workspaceTargets(explicit: workspaces, developerRoot: developerRoot, diagnostics: &diagnostics)
    }

    private typealias SkillSource = ClientSkillSource

    private func globalSkillSources() -> [SkillSource] {
        let cloudRoots = (try? fileManager.contentsOfDirectory(at: homeDirectory.appendingPathComponent("Library/CloudStorage", isDirectory: true), includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])) ?? []
        return sourceRegistry.globalSkillSources(home: homeDirectory, environment: environment, cloudRoots: cloudRoots, includeSystemSources: includeSystemSources)
    }

    private func projectSkillSources(in root: URL) -> [SkillSource] {
        return sourceRegistry.projectSkillSources(roots: relevantAncestorRoots(for: root))
    }

    private func workspaceTargets(
        explicit workspaces: [Workspace],
        developerRoot: URL?,
        diagnostics: inout [InventoryDiagnostic]
    ) throws -> [Workspace] {
        var targets: [Workspace] = []
        var targetIndexes: [String: Int] = [:]
        for workspace in workspaces {
            let path = URL(fileURLWithPath: workspace.path).standardizedFileURL.resolvingSymlinksInPath().path
            if let index = targetIndexes[path] {
                // Preserve a single workspace target while retaining any client
                // selections from duplicate legacy records.
                targets[index].enabledClients.formUnion(workspace.enabledClients)
            } else {
                targetIndexes[path] = targets.count
                targets.append(workspace)
            }
        }
        guard let developerRoot else { return targets }

        let discovered = try discoverDeveloperWorkspaces(in: developerRoot, diagnostics: &diagnostics)
        let existingPaths = Set(targets.map { URL(fileURLWithPath: $0.path).standardizedFileURL.resolvingSymlinksInPath().path })
        targets.append(contentsOf: discovered.filter {
            !existingPaths.contains(URL(fileURLWithPath: $0.path).standardizedFileURL.resolvingSymlinksInPath().path)
        })
        return targets
    }

    private func discoverDeveloperWorkspaces(
        in root: URL,
        diagnostics: inout [InventoryDiagnostic]
    ) throws -> [Workspace] {
        let root = root.standardizedFileURL
        guard directoryExists(root) else { return [] }
        if let cached = Self.developerWorkspaceDiscoveryCache.value(for: root) {
            return cached
        }

        var workspacePaths = Set<String>()
        if fileManager.fileExists(atPath: root.appendingPathComponent(".git").path) {
            workspacePaths.insert(root.path)
        }

        guard let enumerator = fileManager.enumerator(
            at: root,
            includingPropertiesForKeys: [.isDirectoryKey],
            options: [.skipsPackageDescendants]
        ) else {
            diagnostics.append(InventoryDiagnostic(
                severity: .warning,
                client: .codex,
                message: "Could not enumerate the Developer folder. Check Files and Folders access in System Settings.",
                path: root.path
            ))
            return []
        }

        let skippedDirectoryNames: Set<String> = [
            ".build", ".cache", ".git", ".swiftpm", "DerivedData", "Pods", "build", "dist", "node_modules", "vendor"
        ]

        var enumeratedEntries = 0
        for case let entry as URL in enumerator {
            try Task.checkCancellation()
            enumeratedEntries += 1
            if enumeratedEntries > maximumDeveloperEntries {
                diagnostics.append(InventoryDiagnostic(
                    severity: .warning,
                    client: .codex,
                    message: "Developer folder discovery reached its 100,000-entry limit. Narrow the folder or run discovery again after reducing unrelated files.",
                    path: root.path
                ))
                break
            }
            let name = entry.lastPathComponent
            if name == ".git" {
                workspacePaths.insert(entry.deletingLastPathComponent().standardizedFileURL.path)
                if (try? entry.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true {
                    enumerator.skipDescendants()
                }
                continue
            }
            if skippedDirectoryNames.contains(name), (try? entry.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true {
                enumerator.skipDescendants()
            }
        }

        let workspaces = workspacePaths
            .map { path in Workspace(path: path) }
            .sorted { $0.path.localizedStandardCompare($1.path) == .orderedAscending }
        Self.developerWorkspaceDiscoveryCache.store(workspaces, for: root)
        return workspaces
    }

    private func globalMCPConfigSources(for client: AgentClient) -> [URL] {
        sourceRegistry.globalMCPConfigSources(home: homeDirectory, environment: environment, fileManager: fileManager)[client] ?? []
    }

    private func projectMCPConfigPaths(for client: AgentClient) -> [String] {
        sourceRegistry.projectMCPConfigPaths(for: client)
    }

    private func projectPluginDirectories(in root: URL) -> [ClientPluginSource] {
        [
            ClientPluginSource(url: root.appendingPathComponent(".opencode/plugins", isDirectory: true), scope: .workspace, primaryClient: .opencode, compatibleClients: [], kind: .directory, hint: "OpenCode workspace plugins", origin: .plugin)
        ]
    }

    private func relevantAncestorRoots(for root: URL) -> [URL] {
        var roots: [URL] = []
        var current = root.standardizedFileURL
        while true {
            roots.append(current)
            let isGitRoot = fileManager.fileExists(atPath: current.appendingPathComponent(".git").path)
            let parent = current.deletingLastPathComponent()
            if isGitRoot { return roots }
            if parent.path == current.path { return [root.standardizedFileURL] }
            current = parent
        }
    }

    private func scanSkillDirectory(
        _ directory: URL,
        primaryClient: AgentClient,
        compatibleClients: [AgentClient],
        scope: InventoryScope,
        workspaceName: String?,
        sourceHint: String,
        origin: InventoryOrigin = .native,
        cacheReuse: InventoryCacheReuse?,
        skills: inout [SkillItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int,
        progress: ((String, Int, Int) -> Void)? = nil
    ) throws {
        guard directoryExists(directory) else { return }
        sourceCount += 1
        let lockfileProvenance = loadSkillLockProvenance(
            near: directory,
            client: primaryClient,
            diagnostics: &diagnostics
        )

        do {
            let entries = try fileManager.contentsOfDirectory(at: directory, includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey], options: [.skipsHiddenFiles])
            if entries.count > maximumDirectoryEntries {
                diagnostics.append(InventoryDiagnostic(
                    severity: .warning,
                    client: primaryClient,
                    message: "Skipped entries after the 20,000-item directory limit.",
                    path: directory.path
                ))
            }
            let boundedEntries = Array(entries.prefix(maximumDirectoryEntries))
            progress?(sourceHint, 0, boundedEntries.count)
            for (index, entry) in boundedEntries.enumerated() {
                defer { progress?(sourceHint, index + 1, boundedEntries.count) }
                try Task.checkCancellation()
                let isSymlink = (try? fileManager.destinationOfSymbolicLink(atPath: entry.path)) != nil || ((try? entry.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) ?? false)
                let skillFile = entry.appendingPathComponent("SKILL.md")
                guard fileManager.fileExists(atPath: skillFile.path) else {
                    if isSymlink {
                        diagnostics.append(InventoryDiagnostic(severity: .warning, client: primaryClient, message: "Skipped broken skill symlink.", path: entry.path))
                    }
                    continue
                }
                if isSymlink {
                    let resolvedDirectory = entry.resolvingSymlinksInPath().standardizedFileURL.path
                    let resolvedRoot = directory.resolvingSymlinksInPath().standardizedFileURL.path
                    guard isPath(resolvedDirectory, inside: resolvedRoot) else {
                        diagnostics.append(InventoryDiagnostic(severity: .warning, client: primaryClient, message: "Skipped skill symlink that escapes the approved source root.", path: entry.path))
                        continue
                    }
                }
                if let cachedSkills = cacheReuse?.skills(for: skillFile.path, fileManager: fileManager) {
                    skills.append(contentsOf: cachedSkills)
                    diagnostics.append(contentsOf: cacheReuse?.diagnostics(for: skillFile.path, fileManager: fileManager) ?? [])
                    continue
                }
                guard let text = boundedText(at: skillFile, client: primaryClient, diagnostics: &diagnostics) else { continue }
                let metadataResult = parser.parseSkillMetadataResult(text)
                let metadata = metadataResult.value
                let displayName = metadata.name.isEmpty ? entry.lastPathComponent : metadata.name
                let status: ArtifactStatus = metadata.isValid ? .available : .invalid
                for issue in metadataResult.issues {
                    diagnostics.append(InventoryDiagnostic(
                        severity: issue.severity,
                        client: primaryClient,
                        message: issue.message,
                        path: skillFile.path
                    ))
                }
                skills.append(SkillItem(
                    name: displayName,
                    summary: metadata.description.isEmpty ? "No skill description" : metadata.description,
                    version: metadata.version,
                    primaryClient: primaryClient,
                    compatibleClients: compatibleClients,
                    scope: scope,
                    status: status,
                    path: skillFile.path,
                    workspaceName: workspaceName,
                    isSymlink: isSymlink,
                    canonicalPath: skillFile.resolvingSymlinksInPath().standardizedFileURL.path,
                    sourceHint: sourceHint,
                    origin: origin,
                    lockfileProvenance: lockfileProvenance[displayName]
                ))
            }
        } catch is CancellationError {
            throw CancellationError()
        } catch {
            diagnostics.append(InventoryDiagnostic(severity: .warning, client: primaryClient, message: "Could not read skills directory: \(error.localizedDescription)", path: directory.path))
        }
    }

    private func scanMCPConfig(
        _ file: URL,
        client: AgentClient,
        scope: InventoryScope,
        workspaceName: String?,
        origin: InventoryOrigin = .native,
        sourcePrecedence: Int = 0,
        cacheReuse: InventoryCacheReuse?,
        mcps: inout [MCPItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) throws {
        guard fileManager.fileExists(atPath: file.path) else { return }
        try Task.checkCancellation()
        sourceCount += 1
        if let cachedMCPs = cacheReuse?.mcps(for: file.path, fileManager: fileManager) {
            mcps.append(contentsOf: cachedMCPs)
            diagnostics.append(contentsOf: cacheReuse?.diagnostics(for: file.path, fileManager: fileManager) ?? [])
            return
        }
        guard let text = boundedText(at: file, client: client, diagnostics: &diagnostics) else { return }

        let result = parser.parseMCPConfiguration(
            text,
            client: client,
            scope: scope,
            workspaceName: workspaceName,
            path: file.path,
            origin: origin
        )
        for issue in result.issues {
            diagnostics.append(InventoryDiagnostic(severity: issue.severity, client: client, message: issue.message, path: file.path))
        }
        mcps.append(contentsOf: result.value.map { $0.withSourcePrecedence(sourcePrecedence) })
    }

    private func scanPluginDirectory(
        _ directory: URL,
        client: AgentClient,
        compatibleClients: [AgentClient],
        scope: InventoryScope,
        workspaceName: String?,
        marketplaceName: String?,
        source: String?,
        sourceKind: PluginSourceKind,
        isInstalled: Bool = true,
        origin: InventoryOrigin,
        cacheReuse: InventoryCacheReuse? = nil,
        plugins: inout [PluginItem],
        skills: inout [SkillItem],
        mcps: inout [MCPItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) throws {
        guard directoryExists(directory) else { return }
        sourceCount += 1
        if client == .codex,
           origin == .plugin,
           fileManager.fileExists(atPath: directory.appendingPathComponent("marketplace.json").path) {
            // ~/.agents/plugins can be both the Codex marketplace checkout
            // and the broad plugin source. The marketplace parser owns its
            // child entries; do not turn catalog manifests into installs.
            return
        }
        var excludedDirectories = Set<String>()
        if client == .codex && origin == .plugin { excludedDirectories.insert("cache") }
        if client == .claude && origin == .plugin { excludedDirectories.insert("marketplaces") }
        let manifestCandidates = try boundedPluginManifestPaths(in: directory, maximumDepth: 6, excluding: excludedDirectories)
        var manifestsByRoot: [String: URL] = [:]
        for manifest in manifestCandidates {
            let root = pluginRoot(for: manifest).resolvingSymlinksInPath().standardizedFileURL.path
            if let current = manifestsByRoot[root] {
                if preferredPluginManifest(manifest, over: current, client: client) {
                    manifestsByRoot[root] = manifest
                }
            } else {
                manifestsByRoot[root] = manifest
            }
        }
        let manifests = manifestsByRoot.values.sorted { $0.path < $1.path }
        var scannedBundledRoots = Set<String>()
        for manifest in manifests {
            try Task.checkCancellation()
            let pluginRoot = pluginRoot(for: manifest)
            let effectiveOrigin = InventoryOrigin.resolvedPluginOrigin(
                client: client,
                path: pluginRoot.path,
                reported: origin,
                isInstalled: isInstalled
            )
            let effectiveMarketplaceName = marketplaceName ?? inferredMarketplaceName(for: pluginRoot, client: client)
            let parsedItem: PluginItem
            if let cachedPlugins = cacheReuse?.plugins(for: manifest.path, fileManager: fileManager), let cachedPlugin = cachedPlugins.first {
                parsedItem = cachedPlugin
                diagnostics.append(contentsOf: cacheReuse?.diagnostics(for: manifest.path, fileManager: fileManager) ?? [])
            } else {
                guard let text = boundedText(at: manifest, client: client, diagnostics: &diagnostics) else { continue }
                let result = parser.parsePluginManifest(
                    text,
                    client: client,
                    compatibleClients: compatibleClients,
                    scope: scope,
                    workspaceName: workspaceName,
                    pluginRoot: pluginRoot.path,
                    manifestPath: manifest.path,
                    marketplaceName: effectiveMarketplaceName,
                    source: source,
                    sourceKind: sourceKind,
                    isInstalled: isInstalled,
                    origin: effectiveOrigin
                )
                for issue in result.issues {
                    diagnostics.append(InventoryDiagnostic(severity: issue.severity, client: client, message: issue.message, path: manifest.path))
                }
                guard let parsedPlugin = result.value else { continue }
                parsedItem = parsedPlugin
            }
            var item = parsedItem
            item = addCompanionCapabilities(item, pluginRoot: pluginRoot)
            plugins.append(item)

            // Bundled components are only active evidence when the plugin itself is installed.
            // Catalog source folders may be readable locally, but they must not create active
            // skill/MCP occurrences merely because a marketplace entry points at them.
            guard isInstalled, scannedBundledRoots.insert(pluginRoot.standardizedFileURL.path).inserted else { continue }
            let bundledSkillsRoot = pluginRoot.appendingPathComponent("skills", isDirectory: true)
            try scanSkillDirectory(
                bundledSkillsRoot,
                primaryClient: client,
                compatibleClients: compatibleClients,
                scope: scope,
                workspaceName: workspaceName,
                sourceHint: effectiveOrigin == .managed ? "Client-managed plugin \(item.name)" : "Bundled by plugin \(item.name)",
                origin: effectiveOrigin,
                cacheReuse: cacheReuse,
                skills: &skills,
                diagnostics: &diagnostics,
                sourceCount: &sourceCount
            )
            for configName in [".mcp.json", "mcp.json"] {
                let config = pluginRoot.appendingPathComponent(configName)
                guard fileManager.fileExists(atPath: config.path) else { continue }
                try scanMCPConfig(
                    config,
                    client: client,
                    scope: scope,
                    workspaceName: workspaceName,
                    origin: origin,
                    sourcePrecedence: 0,
                    cacheReuse: cacheReuse,
                    mcps: &mcps,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            }
        }
    }

    private func scanCodexManagedPluginCache(
        _ directory: URL,
        scope: InventoryScope,
        cacheReuse: InventoryCacheReuse? = nil,
        plugins: inout [PluginItem],
        skills: inout [SkillItem],
        mcps: inout [MCPItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) throws {
        guard directoryExists(directory) else { return }
        sourceCount += 1
        let marketplaces = readableDirectoryContents(at: directory, diagnostics: &diagnostics)
            .filter { directoryExists($0) && !isSymbolicLink($0) }

        for marketplaceDirectory in marketplaces {
            let pluginDirectories = readableDirectoryContents(at: marketplaceDirectory, diagnostics: &diagnostics)
                .filter { directoryExists($0) && !isSymbolicLink($0) }
            for pluginDirectory in pluginDirectories {
                let versionDirectories = readableDirectoryContents(at: pluginDirectory, diagnostics: &diagnostics)
                    .filter {
                        directoryExists($0)
                            && !isSymbolicLink($0)
                            && !["skills", "agents", "commands", "hooks", "assets"].contains($0.lastPathComponent)
                    }
                let roots = versionDirectories.isEmpty ? [pluginDirectory] : versionDirectories
                for pluginRoot in roots {
                    try Task.checkCancellation()
                    let pluginName = pluginDirectory.lastPathComponent
                    let source = marketplaceDirectory.lastPathComponent + "/" + pluginName
                    let manifests: [URL]
                    do {
                        manifests = try boundedPluginManifestPaths(in: pluginRoot, maximumDepth: 3)
                    } catch is CancellationError {
                        throw CancellationError()
                    } catch {
                        recordUnreadableSource(pluginRoot, error: error, client: .codex, diagnostics: &diagnostics)
                        continue
                    }
                    if !manifests.isEmpty {
                        do {
                            try scanPluginDirectory(
                                pluginRoot,
                                client: .codex,
                                compatibleClients: [],
                                scope: scope,
                                workspaceName: nil,
                                marketplaceName: marketplaceDirectory.lastPathComponent,
                                source: source,
                                sourceKind: .local,
                                origin: .managed,
                                cacheReuse: cacheReuse,
                                plugins: &plugins,
                                skills: &skills,
                                mcps: &mcps,
                                diagnostics: &diagnostics,
                                sourceCount: &sourceCount
                            )
                        } catch is CancellationError {
                            throw CancellationError()
                        } catch {
                            recordUnreadableSource(pluginRoot, error: error, client: .codex, diagnostics: &diagnostics)
                        }
                    } else {
                        let version = versionDirectories.isEmpty ? nil : pluginRoot.lastPathComponent
                        let effectiveOrigin = InventoryOrigin.resolvedPluginOrigin(
                            client: .codex,
                            path: pluginRoot.path,
                            reported: .managed,
                            isInstalled: true
                        )
                        var item = PluginItem(
                            name: pluginName,
                            summary: effectiveOrigin == .managed
                                ? "Codex client-managed plugin bundle; no local plugin manifest was found."
                                : "Codex cached plugin bundle; no local plugin manifest was found.",
                            version: version,
                            primaryClient: .codex,
                            scope: scope,
                            path: pluginRoot.path,
                            marketplaceName: marketplaceDirectory.lastPathComponent,
                            source: source,
                            sourceKind: .local,
                            enabled: true,
                            isInstalled: true,
                            origin: effectiveOrigin
                        )
                        item = addCompanionCapabilities(item, pluginRoot: pluginRoot)
                        plugins.append(item)
                        do {
                            try scanManagedPluginChildren(
                                pluginRoot,
                                pluginName: pluginName,
                                scope: scope,
                                origin: effectiveOrigin,
                                cacheReuse: cacheReuse,
                                skills: &skills,
                                mcps: &mcps,
                                diagnostics: &diagnostics,
                                sourceCount: &sourceCount
                            )
                        } catch is CancellationError {
                            throw CancellationError()
                        } catch {
                            recordUnreadableSource(pluginRoot, error: error, client: .codex, diagnostics: &diagnostics)
                        }
                    }
                }
            }
        }
    }

    private func readableDirectoryContents(
        at directory: URL,
        diagnostics: inout [InventoryDiagnostic]
    ) -> [URL] {
        do {
            return try fileManager.contentsOfDirectory(
                at: directory,
                includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey],
                options: [.skipsHiddenFiles]
            )
        } catch {
            recordUnreadableSource(directory, error: error, client: .codex, diagnostics: &diagnostics)
            return []
        }
    }

    private func recordUnreadableSource(
        _ url: URL,
        error: Error,
        client: AgentClient,
        diagnostics: inout [InventoryDiagnostic]
    ) {
        diagnostics.append(InventoryDiagnostic(
            severity: .warning,
            client: client,
            message: "Skipped an unreadable source during inventory scan: \(error.localizedDescription)",
            path: url.path
        ))
    }

    private func scanManagedPluginChildren(
        _ pluginRoot: URL,
        pluginName: String,
        scope: InventoryScope,
        origin: InventoryOrigin,
        cacheReuse: InventoryCacheReuse? = nil,
        skills: inout [SkillItem],
        mcps: inout [MCPItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) throws {
        try scanSkillDirectory(
            pluginRoot.appendingPathComponent("skills", isDirectory: true),
            primaryClient: .codex,
            compatibleClients: [],
            scope: scope,
            workspaceName: nil,
            sourceHint: origin == .managed ? "Client-managed plugin (pluginName)" : "Bundled plugin (pluginName)",
            origin: origin,
            cacheReuse: cacheReuse,
            skills: &skills,
            diagnostics: &diagnostics,
            sourceCount: &sourceCount
        )
        for configName in [".mcp.json", "mcp.json"] {
            let config = pluginRoot.appendingPathComponent(configName)
            guard fileManager.fileExists(atPath: config.path) else { continue }
            try scanMCPConfig(
                config,
                client: .codex,
                scope: scope,
                workspaceName: nil,
                origin: origin,
                sourcePrecedence: 0,
                cacheReuse: cacheReuse,
                mcps: &mcps,
                diagnostics: &diagnostics,
                sourceCount: &sourceCount
            )
        }
    }

    private func scanOpenCodePluginDirectory(
        _ directory: URL,
        scope: InventoryScope,
        workspaceName: String?,
        plugins: inout [PluginItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) throws {
        guard directoryExists(directory) else { return }
        sourceCount += 1
        let entries = try fileManager.contentsOfDirectory(at: directory, includingPropertiesForKeys: [.isRegularFileKey], options: [.skipsHiddenFiles])
        for entry in entries where ["js", "mjs", "cjs", "ts", "mts", "cts"].contains(entry.pathExtension.lowercased()) {
            try Task.checkCancellation()
            let name = entry.deletingPathExtension().lastPathComponent
            plugins.append(PluginItem(
                name: name,
                summary: "Local OpenCode JavaScript/TypeScript plugin",
                primaryClient: .opencode,
                scope: scope,
                path: entry.path,
                manifestPath: nil,
                workspaceName: workspaceName,
                source: entry.path,
                sourceKind: .local,
                capabilities: [],
                enabled: true,
                isInstalled: true,
                origin: .plugin
            ))
        }
    }

    private func scanOpenCodePluginConfig(
        _ file: URL,
        scope: InventoryScope,
        workspaceName: String?,
        plugins: inout [PluginItem],
        diagnostics: inout [InventoryDiagnostic]
    ) throws {
        guard fileManager.fileExists(atPath: file.path), let text = boundedText(at: file, client: .opencode, diagnostics: &diagnostics), let object = parser.parseJSONObject(text) else { return }
        let values = (object["plugins"] as? [Any]) ?? (object["plugin"] as? [Any]) ?? []
        for rawValue in values {
            let value: String
            if let string = rawValue as? String {
                value = string
            } else if let dictionary = rawValue as? [String: Any], let package = dictionary["package"] as? String {
                value = package
            } else {
                continue
            }
            let disabled = value.hasPrefix("-")
            let normalized = disabled ? String(value.dropFirst()) : value
            guard !normalized.isEmpty else { continue }
            let sourceKind: PluginSourceKind = normalized.hasPrefix("./") || normalized.hasPrefix("../") || normalized.hasPrefix("/") ? .local : .npm
            let pluginPath = sourceKind == .local
                ? URL(fileURLWithPath: normalized, relativeTo: file.deletingLastPathComponent()).standardizedFileURL.path
                : file.path
            plugins.append(PluginItem(
                name: normalized,
                summary: sourceKind == .npm ? "OpenCode npm plugin reference" : "OpenCode local plugin reference",
                primaryClient: .opencode,
                scope: scope,
                status: disabled ? .disabled : .available,
                path: pluginPath,
                workspaceName: workspaceName,
                source: parser.redactPluginSource(normalized),
                sourceKind: sourceKind,
                enabled: !disabled,
                isInstalled: sourceKind == .local,
                origin: .plugin
            ))
        }
    }

    private func scanPluginSettings(
        _ file: URL,
        client: AgentClient,
        compatibleClients: [AgentClient],
        scope: InventoryScope,
        workspaceName: String?,
        cacheReuse: InventoryCacheReuse? = nil,
        plugins: inout [PluginItem],
        skills: inout [SkillItem],
        mcps: inout [MCPItem],
        marketplaces: inout [MarketplaceItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) throws {
        guard fileManager.fileExists(atPath: file.path) else { return }
        sourceCount += 1
        guard let text = boundedText(at: file, client: client, diagnostics: &diagnostics), let object = parser.parseJSONObject(text) else {
            diagnostics.append(InventoryDiagnostic(severity: .error, client: client, message: "Could not parse plugin settings JSON/JSONC.", path: file.path))
            return
        }

        var pluginLocations: [String: Any] = [:]
        if let locations = object["chat.pluginLocations"] as? [String: Any] {
            pluginLocations = locations
        } else if let locations = object["chat.pluginLocations"] as? NSDictionary {
            for (key, value) in locations {
                if let key = key as? String { pluginLocations[key] = value }
            }
        }
        for (path, rawEnabled) in pluginLocations {
                let pluginURL = URL(fileURLWithPath: path).standardizedFileURL
                guard directoryExists(pluginURL) else {
                    diagnostics.append(InventoryDiagnostic(severity: .warning, client: client, message: "Configured plugin location is not readable.", path: path))
                    continue
                }
                try scanPluginDirectory(
                    pluginURL,
                    client: client,
                    compatibleClients: compatibleClients,
                    scope: scope,
                    workspaceName: workspaceName,
                    marketplaceName: nil,
                    source: path,
                    sourceKind: .local,
                    origin: .plugin,
                    cacheReuse: cacheReuse,
                    plugins: &plugins,
                    skills: &skills,
                    mcps: &mcps,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
                if let enabled = (rawEnabled as? Bool) ?? (rawEnabled as? NSNumber).map(\.boolValue) {
                    let canonicalPluginPath = pluginURL.resolvingSymlinksInPath().standardizedFileURL.path
                    plugins = plugins.map { item in
                        guard URL(fileURLWithPath: item.path).resolvingSymlinksInPath().standardizedFileURL.path == canonicalPluginPath else { return item }
                        return PluginItem(
                            name: item.name,
                            summary: item.summary,
                            version: item.version,
                            primaryClient: item.primaryClient,
                            compatibleClients: item.compatibleClients,
                            scope: item.scope,
                            status: enabled ? .available : .disabled,
                            path: item.path,
                            manifestPath: item.manifestPath,
                            workspaceName: item.workspaceName,
                            marketplaceName: item.marketplaceName,
                            source: item.source,
                            sourceKind: item.sourceKind,
                            capabilities: item.capabilities,
                            enabled: enabled,
                            isInstalled: item.isInstalled,
                            origin: item.origin,
                            installations: item.installations,
                            fingerprint: item.fingerprint
                        )
                    }
                }
        }

        let marketplaceKeys = ["chat.plugins.marketplaces", "extraKnownMarketplaces"]
        for key in marketplaceKeys {
            if let refs = object[key] as? [String] {
                for ref in refs {
                    marketplaces.append(MarketplaceItem(name: marketplaceName(from: ref), client: client, scope: scope, path: file.path, source: parser.redactPluginSource(ref), pluginNames: [], isLocal: false, isRegistered: true))
                }
            } else if let refs = object[key] as? [String: Any] {
                for (name, value) in refs {
                    let source = (value as? [String: Any])?["source"] as? String ?? (value as? String)
                    marketplaces.append(MarketplaceItem(name: name, client: client, scope: scope, path: file.path, source: source.map(parser.redactPluginSource), pluginNames: [], isLocal: false, isRegistered: true))
                }
            }
        }
    }

    private func scanMarketplaceDirectory(
        _ directory: URL,
        client: AgentClient,
        scope: InventoryScope,
        workspaceName: String?,
        hint: String,
        cacheReuse: InventoryCacheReuse? = nil,
        plugins: inout [PluginItem],
        skills: inout [SkillItem],
        mcps: inout [MCPItem],
        marketplaces: inout [MarketplaceItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) throws {
        guard directoryExists(directory) else { return }
        let files = try boundedFiles(in: directory, names: ["marketplace.json"], maximumDepth: 4)
        for file in files {
            try scanMarketplace(file, client: client, scope: scope, workspaceName: workspaceName, source: nil, isLocal: true, isRegistered: true, cacheReuse: cacheReuse, plugins: &plugins, skills: &skills, mcps: &mcps, marketplaces: &marketplaces, diagnostics: &diagnostics, sourceCount: &sourceCount)
        }
    }

    private func scanMarketplace(
        _ file: URL,
        client: AgentClient,
        scope: InventoryScope,
        workspaceName: String?,
        source: String?,
        isLocal: Bool,
        isRegistered: Bool,
        cacheReuse: InventoryCacheReuse? = nil,
        plugins: inout [PluginItem],
        skills: inout [SkillItem],
        mcps: inout [MCPItem],
        marketplaces: inout [MarketplaceItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) throws {
        guard fileManager.fileExists(atPath: file.path), file.pathExtension.lowercased() == "json" else { return }
        sourceCount += 1
        guard let text = boundedText(at: file, client: client, diagnostics: &diagnostics) else { return }
        let result = parser.parseMarketplace(text, client: client, scope: scope, workspaceName: workspaceName, path: file.path, source: source, isLocal: isLocal, isRegistered: isRegistered)
        for issue in result.issues {
            diagnostics.append(InventoryDiagnostic(severity: issue.severity, client: client, message: issue.message, path: file.path))
        }
        guard let parsed = result.value else { return }
        marketplaces.append(parsed.marketplace)
        plugins.append(contentsOf: parsed.plugins)

        let root = marketplaceRoot(for: file)
        for catalogPlugin in parsed.plugins {
            guard catalogPlugin.sourceKind == .local, let relativeSource = catalogPlugin.source else { continue }
            let candidate = URL(fileURLWithPath: relativeSource, relativeTo: root).standardizedFileURL
            guard isPath(candidate.path, inside: root.standardizedFileURL.path) else {
                diagnostics.append(InventoryDiagnostic(severity: .warning, client: client, message: "Skipped marketplace plugin source outside the catalog root.", path: candidate.path))
                continue
            }
            guard directoryExists(candidate) else {
                diagnostics.append(InventoryDiagnostic(severity: .warning, client: client, message: "Marketplace plugin source is not available locally.", path: candidate.path))
                continue
            }
            try scanPluginDirectory(
                candidate,
                client: client,
                compatibleClients: [],
                scope: scope,
                workspaceName: workspaceName,
                marketplaceName: parsed.marketplace.name,
                source: catalogPlugin.source,
                sourceKind: .local,
                isInstalled: false,
                origin: .plugin,
                cacheReuse: cacheReuse,
                plugins: &plugins,
                skills: &skills,
                mcps: &mcps,
                diagnostics: &diagnostics,
                sourceCount: &sourceCount
            )
        }
    }

    private func boundedPluginManifestPaths(in root: URL, maximumDepth: Int, excluding: Set<String> = []) throws -> [URL] {
        let names = ["plugin.json", ".codex-plugin/plugin.json", ".claude-plugin/plugin.json", ".github/plugin/plugin.json", ".cursor-plugin/plugin.json"]
        return try boundedFiles(in: root, names: names, maximumDepth: maximumDepth, excluding: excluding)
    }

    private func boundedFiles(in root: URL, names: [String], maximumDepth: Int, excluding: Set<String> = []) throws -> [URL] {
        guard directoryExists(root) else { return [] }
        var results: [URL] = []
        for name in names {
            let candidate = root.appendingPathComponent(name)
            if fileManager.fileExists(atPath: candidate.path) { results.append(candidate) }
        }
        var visitedEntries = 0
        var reachedEntryLimit = false
        func walk(_ directory: URL, depth: Int) throws {
            guard depth <= maximumDepth else { return }
            try Task.checkCancellation()
            for entry in try fileManager.contentsOfDirectory(at: directory, includingPropertiesForKeys: [.isDirectoryKey], options: []) {
                visitedEntries += 1
                if visitedEntries > maximumDirectoryEntries {
                    reachedEntryLimit = true
                    return
                }
                let relative = entry.path.replacingOccurrences(of: root.path + "/", with: "")
                if names.contains(where: { relative == $0 || relative.hasSuffix("/\($0)") }) {
                    if !results.contains(where: { $0.standardizedFileURL.path == entry.standardizedFileURL.path }) {
                        results.append(entry)
                    }
                    continue
                }
                guard !excluding.contains(entry.lastPathComponent), entry.lastPathComponent != ".git", entry.lastPathComponent != "node_modules", entry.lastPathComponent != ".cache", (try? entry.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true else { continue }
                try walk(entry, depth: depth + 1)
            }
        }
        try walk(root, depth: 0)
        if reachedEntryLimit {
            throw InventoryTraversalLimitError(path: root.path, limit: maximumDirectoryEntries)
        }
        return results.sorted { $0.path < $1.path }
    }

    private func pluginRoot(for manifest: URL) -> URL {
        let parent = manifest.deletingLastPathComponent()
        switch parent.lastPathComponent {
        case ".codex-plugin", ".claude-plugin", ".cursor-plugin", ".plugin":
            return parent.deletingLastPathComponent()
        case "plugin" where parent.deletingLastPathComponent().lastPathComponent == ".github":
            return parent.deletingLastPathComponent().deletingLastPathComponent()
        default:
            return parent
        }
    }

    private func preferredPluginManifest(_ candidate: URL, over current: URL, client: AgentClient) -> Bool {
        func rank(_ manifest: URL) -> Int {
            let parent = manifest.deletingLastPathComponent().lastPathComponent
            switch (client, parent) {
            case (.codex, ".codex-plugin"), (.claude, ".claude-plugin"), (.cursor, ".cursor-plugin"), (.copilot, "plugin"):
                return 0
            case (_, ".codex-plugin"), (_, ".claude-plugin"), (_, ".cursor-plugin"), (_, ".plugin"):
                return 1
            default:
                return 2
            }
        }
        let candidateRank = rank(candidate)
        let currentRank = rank(current)
        return candidateRank < currentRank
            || (candidateRank == currentRank && candidate.path < current.path)
    }

    private func marketplaceRoot(for file: URL) -> URL {
        let parent = file.deletingLastPathComponent()
        if parent.lastPathComponent == ".claude-plugin" {
            return parent.deletingLastPathComponent()
        }
        if parent.lastPathComponent == "plugin", parent.deletingLastPathComponent().lastPathComponent == ".github" {
            return parent.deletingLastPathComponent().deletingLastPathComponent()
        }
        if parent.lastPathComponent == "plugins" && parent.deletingLastPathComponent().lastPathComponent == ".agents" {
            return parent.deletingLastPathComponent().deletingLastPathComponent()
        }
        return parent
    }

    private func addCompanionCapabilities(_ item: PluginItem, pluginRoot: URL) -> PluginItem {
        var capabilities = item.capabilities
        if fileManager.fileExists(atPath: pluginRoot.appendingPathComponent("skills", isDirectory: true).path) { capabilities.append(.skills) }
        if fileManager.fileExists(atPath: pluginRoot.appendingPathComponent(".mcp.json").path) || fileManager.fileExists(atPath: pluginRoot.appendingPathComponent("mcp.json").path) { capabilities.append(.mcpServers) }
        if fileManager.fileExists(atPath: pluginRoot.appendingPathComponent("agents", isDirectory: true).path) { capabilities.append(.agents) }
        if fileManager.fileExists(atPath: pluginRoot.appendingPathComponent("commands", isDirectory: true).path) { capabilities.append(.commands) }
        if fileManager.fileExists(atPath: pluginRoot.appendingPathComponent("hooks", isDirectory: true).path) || fileManager.fileExists(atPath: pluginRoot.appendingPathComponent("hooks.json").path) { capabilities.append(.hooks) }
        return PluginItem(
            name: item.name,
            summary: item.summary,
            version: item.version,
            primaryClient: item.primaryClient,
            compatibleClients: item.compatibleClients,
            scope: item.scope,
            status: item.status,
            path: item.path,
            manifestPath: item.manifestPath,
            workspaceName: item.workspaceName,
            marketplaceName: item.marketplaceName,
            source: item.source,
            sourceKind: item.sourceKind,
            capabilities: capabilities,
            enabled: item.enabled,
            isInstalled: item.isInstalled,
            origin: item.origin,
            installations: item.installations,
            fingerprint: item.fingerprint
        )
    }

    private func marketplaceName(from reference: String) -> String {
        let trimmed = reference.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        if let last = trimmed.split(separator: "/").last, !last.isEmpty { return String(last).replacingOccurrences(of: ".git", with: "") }
        return trimmed.isEmpty ? "Registered marketplace" : trimmed
    }

    private func inferredMarketplaceName(for pluginRoot: URL, client: AgentClient) -> String? {
        let components = pluginRoot.standardizedFileURL.pathComponents
        let marker: String
        switch client {
        case .shared: return nil
        case .codex: marker = "cache"
        case .claude: marker = "cache"
        case .copilot: marker = "installed-plugins"
        default: return nil
        }
        guard let index = components.lastIndex(of: marker), components.count > index + 1 else { return nil }
        let name = components[index + 1]
        return name.isEmpty ? nil : name
    }

    private func mergePlugins(_ values: [PluginItem]) -> [PluginItem] {
        var merged: [String: PluginItem] = [:]
        for value in values {
            let key = "\(value.primaryClient.rawValue)|\(value.scope.rawValue)|\(value.identityMarketplaceKey)|\(value.name.lowercased())"
            if let existing = merged[key] {
                merged[key] = existing.isInstalled ? existing.merged(with: value) : value.merged(with: existing)
            } else {
                merged[key] = value
            }
        }
        return Array(merged.values)
    }

    private func mergeMarketplaces(_ values: [MarketplaceItem]) -> [MarketplaceItem] {
        var merged: [String: MarketplaceItem] = [:]
        for value in values {
            let key = "\(value.client.rawValue)|\(value.scope.rawValue)|\(value.name.lowercased())"
            if let existing = merged[key] {
                merged[key] = existing.merged(with: value)
            } else {
                merged[key] = value
            }
        }
        return Array(merged.values)
    }

    private func directoryExists(_ url: URL) -> Bool {
        var isDirectory: ObjCBool = false
        return fileManager.fileExists(atPath: url.path, isDirectory: &isDirectory) && isDirectory.boolValue
    }

    private func isSymbolicLink(_ url: URL) -> Bool {
        (try? fileManager.destinationOfSymbolicLink(atPath: url.path)) != nil
            || ((try? url.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) ?? false)
    }

    private func loadSkillLockProvenance(
        near directory: URL,
        client: AgentClient,
        diagnostics: inout [InventoryDiagnostic]
    ) -> [String: SkillLockProvenance] {
        let candidates = [
            directory.appendingPathComponent("skills-lock.json"),
            directory.deletingLastPathComponent().appendingPathComponent("skills-lock.json"),
            directory.deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("skills-lock.json")
        ]
        var entries: [String: SkillLockProvenance] = [:]
        var seenPaths = Set<String>()
        for candidate in candidates where seenPaths.insert(candidate.standardizedFileURL.path).inserted {
            guard fileManager.fileExists(atPath: candidate.path) else { continue }
            guard let text = boundedText(at: candidate, client: client, diagnostics: &diagnostics) else { continue }
            let result = lockParser.parse(text, lockfilePath: candidate.path)
            for issue in result.issues {
                diagnostics.append(InventoryDiagnostic(severity: issue.severity, client: client, message: issue.message, path: candidate.path))
            }
            for (name, provenance) in result.value where entries[name] == nil {
                entries[name] = provenance
            }
        }
        return entries
    }

    private func isPath(_ path: String, inside root: String) -> Bool {
        path == root || path.hasPrefix(root.hasSuffix("/") ? root : root + "/")
    }

    private func boundedText(at url: URL, client: AgentClient, diagnostics: inout [InventoryDiagnostic]) -> String? {
        let size = (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
        guard size <= maximumFileSize else {
            diagnostics.append(InventoryDiagnostic(severity: .warning, client: client, message: "Skipped file larger than 2 MB.", path: url.path))
            return nil
        }
        do {
            return try String(contentsOf: url, encoding: .utf8)
        } catch {
            diagnostics.append(InventoryDiagnostic(severity: .warning, client: client, message: "Could not read source: \(error.localizedDescription)", path: url.path))
            return nil
        }
    }
}

private struct InventoryTraversalLimitError: LocalizedError {
    let path: String
    let limit: Int

    var errorDescription: String? {
        "Inventory traversal exceeded the \(limit)-entry limit at \(path). Narrow the source or retry after reducing unrelated files."
    }
}

private final class DeveloperWorkspaceDiscoveryCache: @unchecked Sendable {
    private struct Entry {
        let rootModificationDate: Date?
        let workspaces: [Workspace]
    }

    private let lock = NSLock()
    private var entries: [String: Entry] = [:]

    func value(for root: URL) -> [Workspace]? {
        let currentDate = (try? root.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate)
        lock.lock()
        defer { lock.unlock() }
        guard let entry = entries[root.path], entry.rootModificationDate == currentDate else {
            entries.removeValue(forKey: root.path)
            return nil
        }
        return entry.workspaces
    }

    func store(_ workspaces: [Workspace], for root: URL) {
        let modificationDate = (try? root.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate)
        lock.lock()
        entries[root.path] = Entry(rootModificationDate: modificationDate, workspaces: workspaces)
        lock.unlock()
    }
}
