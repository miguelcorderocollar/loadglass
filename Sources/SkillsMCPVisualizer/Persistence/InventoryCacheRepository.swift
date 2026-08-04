import CryptoKit
import Foundation

struct InventoryCacheSourceRecord: Codable, Hashable, Sendable {
    let path: String
    let byteCount: Int64?
    let modifiedAt: Date?
    let fingerprint: String
}

struct InventoryCacheState: Codable, Sendable {
    static let currentSchemaVersion = 1

    let schemaVersion: Int
    let savedAt: Date
    let lastScanDuration: TimeInterval?
    let snapshot: SanitizedInventoryExport
    let sources: [InventoryCacheSourceRecord]

    var inventorySnapshot: InventorySnapshot {
        snapshot.inventorySnapshot()
    }
}

protocol InventoryCachePersisting {
    func load() -> InventoryCacheState?
    func save(snapshot: InventorySnapshot, lastScanDuration: TimeInterval?) throws
    func clear() throws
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
        return state
    }

    func save(snapshot: InventorySnapshot, lastScanDuration: TimeInterval?) throws {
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
    }

    func clear() throws {
        guard fileManager.fileExists(atPath: cacheURL.path) else { return }
        try fileManager.removeItem(at: cacheURL)
    }

    private func sourceRecords(for snapshot: InventorySnapshot) -> [InventoryCacheSourceRecord] {
        let paths = Set(snapshot.skills.map(\.path) + snapshot.mcps.map(\.path) + snapshot.diagnostics.map(\.path))
        return paths.sorted().map(sourceRecord(for:))
    }

    private func sourceRecord(for path: String) -> InventoryCacheSourceRecord {
        let url = URL(fileURLWithPath: path)
        let values = try? url.resourceValues(forKeys: [.fileSizeKey, .contentModificationDateKey, .isRegularFileKey])
        let byteCount = values?.fileSize.map(Int64.init)
        let modifiedAt = values?.contentModificationDate
        var components = [path, byteCount.map(String.init) ?? "", modifiedAt.map(String.init) ?? ""]
        if values?.isRegularFile == true, let data = try? Data(contentsOf: url, options: .mappedIfSafe), data.count <= 2_000_000 {
            let contentHash = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
            components.append(contentHash)
        }
        return InventoryCacheSourceRecord(path: path, byteCount: byteCount, modifiedAt: modifiedAt, fingerprint: InventoryFingerprint.make(components))
    }

    private static func defaultCacheURL(fileManager: FileManager) -> URL {
        let base = fileManager.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? fileManager.temporaryDirectory
        return base.appendingPathComponent("SkillsMCPVisualizer", isDirectory: true).appendingPathComponent("inventory-cache.json")
    }
}

extension InventoryCacheRepository: InventoryCachePersisting {}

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
            guard let primaryClient = AgentClient(rawValue: skill.primaryClient),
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
                compatibleClients: skill.compatibleClients.compactMap(AgentClient.init(rawValue:)),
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
            guard let client = AgentClient(rawValue: mcp.client),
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
                fingerprint: mcp.fingerprint
            )
        }
        let diagnostics = diagnostics.map { diagnostic in
            InventoryDiagnostic(
                severity: DiagnosticSeverity(rawValue: diagnostic.severity) ?? .warning,
                client: diagnostic.client.flatMap(AgentClient.init(rawValue:)),
                message: diagnostic.message,
                path: diagnostic.path
            )
        }
        return InventorySnapshot(scannedAt: scannedAt, skills: skills, mcps: mcps, diagnostics: diagnostics, scannedSources: scannedSources)
    }
}
