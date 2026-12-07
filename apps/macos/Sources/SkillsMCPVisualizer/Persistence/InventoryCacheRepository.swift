import CryptoKit
import Foundation

struct InventoryCacheSourceRecord: Codable, Hashable, Sendable {
    let path: String
    let byteCount: Int64?
    let modifiedAt: Date?
    let fingerprint: String

    static func current(path: String, fileManager: FileManager) -> Self {
        let url = URL(fileURLWithPath: path)
        let values = try? url.resourceValues(forKeys: [.fileSizeKey, .contentModificationDateKey, .isRegularFileKey])
        let byteCount = values?.fileSize.map(Int64.init)
        let modifiedAt = values?.contentModificationDate
        var components = [path, byteCount.map(String.init) ?? "", modifiedAt.map(String.init) ?? ""]
        if values?.isRegularFile == true, let data = try? Data(contentsOf: url, options: .mappedIfSafe), data.count <= 2_000_000 {
            let contentHash = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
            components.append(contentHash)
        }
        return Self(path: path, byteCount: byteCount, modifiedAt: modifiedAt, fingerprint: InventoryFingerprint.make(components))
    }

    func matchesCurrentFile(using fileManager: FileManager) -> Bool {
        fingerprint == Self.current(path: path, fileManager: fileManager).fingerprint
    }
}

struct InventoryCacheState: Codable, Sendable {
    static let currentSchemaVersion = 3

    let schemaVersion: Int
    let savedAt: Date
    let lastScanDuration: TimeInterval?
    let snapshot: SanitizedInventoryExport
    let sources: [InventoryCacheSourceRecord]

    var inventorySnapshot: InventorySnapshot {
        snapshot.inventorySnapshot()
    }
}

/// Reuses parsed evidence during one scan. A scan is sequential, so the
/// validation memo is deliberately scoped to this instance rather than being
/// persisted across scans.
final class InventoryCacheReuse: @unchecked Sendable {
    private let snapshot: InventorySnapshot
    private let sourceRecords: [String: InventoryCacheSourceRecord]
    private let invalidatedPaths: Set<String>
    private let skillsByPath: [String: [SkillItem]]
    private let mcpsByPath: [String: [MCPItem]]
    private let pluginsByPath: [String: [PluginItem]]
    private let diagnosticsByPath: [String: [InventoryDiagnostic]]
    private var validationResults: [String: Bool] = [:]

    init(state: InventoryCacheState, invalidatedPaths: Set<String>) {
        snapshot = state.inventorySnapshot
        sourceRecords = Dictionary(uniqueKeysWithValues: state.sources.map { ($0.path, $0) })
        self.invalidatedPaths = invalidatedPaths
        skillsByPath = Dictionary(grouping: snapshot.skills, by: \.path)
        mcpsByPath = Dictionary(grouping: snapshot.mcps, by: \.path)
        pluginsByPath = Dictionary(grouping: snapshot.plugins, by: { $0.manifestPath ?? $0.path })
        diagnosticsByPath = Dictionary(grouping: snapshot.diagnostics, by: \.path)
    }

    func skills(for path: String, fileManager: FileManager) -> [SkillItem]? {
        guard canReuse(path: path, fileManager: fileManager) else { return nil }
        return skillsByPath[path] ?? []
    }

    func mcps(for path: String, fileManager: FileManager) -> [MCPItem]? {
        guard canReuse(path: path, fileManager: fileManager) else { return nil }
        return mcpsByPath[path] ?? []
    }

    func plugins(for path: String, fileManager: FileManager) -> [PluginItem]? {
        guard canReuse(path: path, fileManager: fileManager) else { return nil }
        return pluginsByPath[path] ?? []
    }

    func diagnostics(for path: String, fileManager: FileManager) -> [InventoryDiagnostic] {
        guard canReuse(path: path, fileManager: fileManager) else { return [] }
        return diagnosticsByPath[path] ?? []
    }

    private func canReuse(path: String, fileManager: FileManager) -> Bool {
        guard !invalidatedPaths.contains(where: { path == $0 || path.hasPrefix($0.hasSuffix("/") ? $0 : $0 + "/") }),
              let record = sourceRecords[path] else { return false }
        if let result = validationResults[path] {
            return result
        }
        let result = record.matchesCurrentFile(using: fileManager)
        validationResults[path] = result
        return result
    }
}

protocol InventoryCachePersisting: Sendable {
    func load() -> InventoryCacheState?
    @discardableResult
    func save(snapshot: InventorySnapshot, lastScanDuration: TimeInterval?) throws -> InventoryCacheState
    func clear() throws
}

actor InventoryCachePersistenceCoordinator {
    private let repository: any InventoryCachePersisting

    init(repository: any InventoryCachePersisting) {
        self.repository = repository
    }

    func load() -> InventoryCacheState? {
        repository.load()
    }

    func save(snapshot: InventorySnapshot, lastScanDuration: TimeInterval?) throws -> InventoryCacheState {
        try repository.save(snapshot: snapshot, lastScanDuration: lastScanDuration)
    }

    func clear() throws {
        try repository.clear()
    }
}

struct InventoryCacheRepository {
    private let fileManager: FileManager
    let cacheURL: URL

    init(fileManager: FileManager = .default, cacheURL: URL? = nil) {
        self.fileManager = fileManager
        self.cacheURL = cacheURL ?? Self.defaultCacheURL(fileManager: fileManager)
    }

    func load() -> InventoryCacheState? {
        guard let data = try? Data(contentsOf: cacheURL) else { return nil }
        guard let state = try? JSONDecoder.inventoryCache.decode(InventoryCacheState.self, from: data), state.schemaVersion == InventoryCacheState.currentSchemaVersion else {
            return nil
        }
        // Normalize older cache entries in memory so a relaunch immediately benefits
        // from plugin deduplication and corrected client-managed classification.
        let normalizedSnapshot = state.inventorySnapshot
        return InventoryCacheState(
            schemaVersion: state.schemaVersion,
            savedAt: state.savedAt,
            lastScanDuration: state.lastScanDuration,
            snapshot: SanitizedInventoryExport(snapshot: normalizedSnapshot),
            sources: state.sources
        )
    }

    @discardableResult
    func save(snapshot: InventorySnapshot, lastScanDuration: TimeInterval?) throws -> InventoryCacheState {
        let state = InventoryCacheState(
            schemaVersion: InventoryCacheState.currentSchemaVersion,
            savedAt: .now,
            lastScanDuration: lastScanDuration,
            snapshot: SanitizedInventoryExport(snapshot: snapshot),
            sources: sourceRecords(for: snapshot)
        )
        let data = try JSONEncoder.inventoryCache.encode(state)
        try fileManager.createDirectory(at: cacheURL.deletingLastPathComponent(), withIntermediateDirectories: true)
        try data.write(to: cacheURL, options: .atomic)
        return state
    }

    func clear() throws {
        guard fileManager.fileExists(atPath: cacheURL.path) else { return }
        try fileManager.removeItem(at: cacheURL)
    }

    private func sourceRecords(for snapshot: InventorySnapshot) -> [InventoryCacheSourceRecord] {
        let pluginPaths = snapshot.plugins.flatMap { plugin in
            [plugin.path, plugin.manifestPath].compactMap { $0 }
                + plugin.installations.flatMap { [$0.path, $0.manifestPath].compactMap { $0 } }
        }
        let marketplacePaths = snapshot.marketplaces.map(\.path)
        let paths = Set(snapshot.skills.map(\.path) + snapshot.mcps.map(\.path) + pluginPaths + marketplacePaths + snapshot.diagnostics.map(\.path))
        return paths.sorted().map(sourceRecord(for:))
    }

    private func sourceRecord(for path: String) -> InventoryCacheSourceRecord {
        InventoryCacheSourceRecord.current(path: path, fileManager: fileManager)
    }

    private static func defaultCacheURL(fileManager: FileManager) -> URL {
        let base = fileManager.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? fileManager.temporaryDirectory
        return base.appendingPathComponent("SkillsMCPVisualizer", isDirectory: true).appendingPathComponent("inventory-cache.json")
    }
}

extension InventoryCacheRepository: InventoryCachePersisting {}
extension InventoryCacheRepository: @unchecked Sendable {}

private extension JSONEncoder {
    static var inventoryCache: JSONEncoder {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        encoder.dateEncodingStrategy = .iso8601
        return encoder
    }
}

private extension JSONDecoder {
    static var inventoryCache: JSONDecoder {
        let decoder = JSONDecoder()
        decoder.dateDecodingStrategy = .iso8601
        return decoder
    }
}

private extension SanitizedInventoryExport {
    func inventorySnapshot() -> InventorySnapshot {
        let skills = skills.compactMap { skill -> SkillItem? in
            guard let primaryClient = AgentClient.fromSchemaValue(skill.primaryClient),
                  let scope = InventoryScope(rawValue: skill.scope),
                  let status = ArtifactStatus(rawValue: skill.status),
                  let origin = InventoryOrigin(rawValue: skill.origin) else { return nil }
            let provenance: SkillLockProvenance?
            if let lockfile = skill.lockfile {
                provenance = SkillLockProvenance(
                    source: skill.lockedSource,
                    sourceURL: skill.lockedSourceURL,
                    sourceType: skill.lockSourceType,
                    reference: skill.lockReference,
                    contentHash: skill.lockContentHash,
                    skillPath: skill.lockSkillPath,
                    pluginName: skill.lockPluginName,
                    lockfilePath: lockfile
                )
            } else {
                provenance = nil
            }
            return SkillItem(
                name: skill.name,
                summary: skill.summary,
                version: skill.version,
                primaryClient: primaryClient,
                compatibleClients: skill.compatibleClients.compactMap(AgentClient.fromSchemaValue),
                scope: scope,
                status: status,
                path: skill.path,
                workspaceName: skill.workspaceName,
                canonicalPath: skill.canonicalPath,
                origin: origin,
                lockfileProvenance: provenance,
                fingerprint: skill.fingerprint
            )
        }
        let mcps = mcps.compactMap { mcp -> MCPItem? in
            guard let client = AgentClient.fromSchemaValue(mcp.client),
                  let scope = InventoryScope(rawValue: mcp.scope),
                  let status = ArtifactStatus(rawValue: mcp.status),
                  let transport = MCPTransport(rawValue: mcp.transport),
                  let origin = InventoryOrigin(rawValue: mcp.origin) else { return nil }
            return MCPItem(
                name: mcp.name,
                client: client,
                scope: scope,
                status: status,
                transport: transport,
                endpoint: mcp.endpoint,
                path: mcp.path,
                workspaceName: mcp.workspaceName,
                environmentKeys: mcp.environmentKeys,
                headerKeys: mcp.headerKeys,
                queryKeys: mcp.queryKeys,
                hasSecretRisk: mcp.hasSecretRisk,
                origin: origin,
                sourcePrecedence: mcp.sourcePrecedence,
                fingerprint: mcp.fingerprint
            )
        }
        let plugins = plugins.compactMap { plugin -> PluginItem? in
            guard let primaryClient = AgentClient.fromSchemaValue(plugin.primaryClient),
                  let scope = InventoryScope(rawValue: plugin.scope),
                  let status = ArtifactStatus(rawValue: plugin.status),
                  let sourceKind = PluginSourceKind(rawValue: plugin.sourceKind),
                  let origin = InventoryOrigin(rawValue: plugin.origin) else { return nil }
            let installations = plugin.installations?.compactMap { installation -> PluginInstallation? in
                guard let status = ArtifactStatus(rawValue: installation.status),
                      let origin = InventoryOrigin(rawValue: installation.origin) else { return nil }
                return PluginInstallation(
                    version: installation.version,
                    path: installation.path,
                    manifestPath: installation.manifestPath,
                    status: status,
                    enabled: installation.enabled,
                    origin: InventoryOrigin.resolvedPluginOrigin(
                        client: primaryClient,
                        path: installation.path,
                        reported: origin,
                        isInstalled: plugin.isInstalled
                    )
                )
            }
            let effectiveOrigin = InventoryOrigin.resolvedPluginOrigin(
                client: primaryClient,
                path: plugin.path,
                reported: origin,
                isInstalled: plugin.isInstalled
            )
            let normalizedOrigin = installations?.contains(where: { $0.origin == .managed }) == true ? .managed : effectiveOrigin
            return PluginItem(
                name: plugin.name,
                summary: plugin.summary,
                version: plugin.version,
                primaryClient: primaryClient,
                compatibleClients: plugin.compatibleClients.compactMap(AgentClient.fromSchemaValue),
                scope: scope,
                status: status,
                path: plugin.path,
                manifestPath: plugin.manifestPath,
                workspaceName: plugin.workspaceName,
                marketplaceName: plugin.marketplaceName,
                source: plugin.source,
                sourceKind: sourceKind,
                capabilities: plugin.capabilities.compactMap(PluginCapability.init(rawValue:)),
                enabled: plugin.enabled,
                isInstalled: plugin.isInstalled,
                origin: normalizedOrigin,
                installations: installations,
                fingerprint: plugin.fingerprint
            )
        }
        let marketplaces = marketplaces.compactMap { marketplace -> MarketplaceItem? in
            guard let client = AgentClient.fromSchemaValue(marketplace.client),
                  let scope = InventoryScope(rawValue: marketplace.scope),
                  let status = ArtifactStatus(rawValue: marketplace.status),
                  let origin = InventoryOrigin(rawValue: marketplace.origin) else { return nil }
            return MarketplaceItem(
                name: marketplace.name,
                owner: marketplace.owner,
                version: marketplace.version,
                client: client,
                scope: scope,
                status: status,
                path: marketplace.path,
                source: marketplace.source,
                pluginNames: marketplace.pluginNames,
                catalogLoaded: marketplace.catalogLoaded,
                isLocal: marketplace.isLocal,
                isRegistered: marketplace.isRegistered,
                origin: origin,
                fingerprint: marketplace.fingerprint
            )
        }
        let diagnostics = diagnostics.map { diagnostic in
            InventoryDiagnostic(
                severity: DiagnosticSeverity(rawValue: diagnostic.severity) ?? .warning,
                client: diagnostic.client.flatMap(AgentClient.fromSchemaValue),
                code: diagnostic.code,
                message: diagnostic.message,
                path: diagnostic.path,
                recovery: diagnostic.recovery
            )
        }
        return InventorySnapshot(scannedAt: scannedAt, skills: skills, mcps: mcps, plugins: plugins, marketplaces: marketplaces, diagnostics: diagnostics, scannedSources: scannedSources)
    }
}
