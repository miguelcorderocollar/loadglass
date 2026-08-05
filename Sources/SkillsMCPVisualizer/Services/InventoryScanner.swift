import Foundation

struct InventoryScanner {
    private let fileManager: FileManager
    private let homeDirectory: URL
    private let environment: [String: String]
    private let includeSystemSources: Bool
    private let parser: any InventoryTextParser = InventoryParser()
    private let lockParser = SkillsLockParser()
    private let sourceRegistry = ClientSourceRegistry()
    private let maximumFileSize = 2_000_000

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
        cache: InventoryCacheState? = nil,
        invalidatedPaths: Set<String> = [],
        progress: (@Sendable (InventoryScanProgress) -> Void)? = nil
    ) throws -> InventorySnapshot {
        var skills: [SkillItem] = []
        var mcps: [MCPItem] = []
        var diagnostics: [InventoryDiagnostic] = []
        var sourceCount = 0
        let cacheReuse = cache.map { InventoryCacheReuse(state: $0, invalidatedPaths: invalidatedPaths) }
        let totalSources = max(1, globalSkillSources().count
            + AgentClient.allCases.reduce(0) { $0 + globalMCPConfigSources(for: $1).count }
            + authorizedCoworkSkillRoots.count
            + workspaces.reduce(0) { total, workspace in
                let root = URL(fileURLWithPath: workspace.path, isDirectory: true)
                let ancestors = relevantAncestorRoots(for: root)
                return total
                    + projectSkillSources(in: root).count
                    + AgentClient.allCases.reduce(0) { $0 + projectMCPConfigPaths(for: $1).count * ancestors.count }
            })
        var completedSources = 0
        progress?(InventoryScanProgress(completedSources: 0, totalSources: totalSources, currentSource: "Preparing known sources…"))

        func report(_ label: String) {
            completedSources += 1
            progress?(InventoryScanProgress(completedSources: completedSources, totalSources: totalSources, currentSource: label))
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
                sourceCount: &sourceCount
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
                report("MCP · \(client.rawValue) · \(url.lastPathComponent)")
            }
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
                sourceCount: &sourceCount
            )
            report("Skills · Authorized Cowork folder")
        }

        for workspace in workspaces {
            try Task.checkCancellation()
            let root = URL(fileURLWithPath: workspace.path, isDirectory: true)
            for source in projectSkillSources(in: root) where workspace.enabledClients.contains(source.primaryClient) {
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
                    sourceCount: &sourceCount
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
                        report("MCP · \(client.rawValue) · \(relativePath) in \(workspace.name)")
                    }
                }
            }
        }

        var seenSkillSources = Set<String>()
        let uniqueSkills = skills.filter { skill in
            seenSkillSources.insert(skill.path).inserted
        }

        return InventorySnapshot(
            scannedAt: .now,
            skills: uniqueSkills.sorted { ($0.name, $0.primaryClient.rawValue, $0.path) < ($1.name, $1.primaryClient.rawValue, $1.path) },
            mcps: mcps.sorted { ($0.name, $0.client.rawValue, $0.path) < ($1.name, $1.client.rawValue, $1.path) },
            diagnostics: diagnostics.sorted { ($0.severity.rawValue, $0.message) < ($1.severity.rawValue, $1.message) },
            scannedSources: sourceCount
        )
    }

    private typealias SkillSource = ClientSkillSource

    private func globalSkillSources() -> [SkillSource] {
        let cloudRoots = (try? fileManager.contentsOfDirectory(at: homeDirectory.appendingPathComponent("Library/CloudStorage", isDirectory: true), includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])) ?? []
        return sourceRegistry.globalSkillSources(home: homeDirectory, environment: environment, cloudRoots: cloudRoots, includeSystemSources: includeSystemSources)
    }

    private func projectSkillSources(in root: URL) -> [SkillSource] {
        return sourceRegistry.projectSkillSources(roots: relevantAncestorRoots(for: root))
    }

    private func globalMCPConfigSources(for client: AgentClient) -> [URL] {
        sourceRegistry.globalMCPConfigSources(home: homeDirectory, environment: environment, fileManager: fileManager)[client] ?? []
    }

    private func projectMCPConfigPaths(for client: AgentClient) -> [String] {
        sourceRegistry.projectMCPConfigPaths(for: client)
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
        sourceCount: inout Int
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
            for entry in entries {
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

    private func directoryExists(_ url: URL) -> Bool {
        var isDirectory: ObjCBool = false
        return fileManager.fileExists(atPath: url.path, isDirectory: &isDirectory) && isDirectory.boolValue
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
