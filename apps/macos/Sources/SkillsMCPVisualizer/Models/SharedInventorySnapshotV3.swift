import Foundation

/// The UI-facing decode boundary for the cross-platform `skills-mcp-visualizer` CLI.
///
/// This intentionally remains separate from the app's richer live model: the
/// CLI payload is a sanitized, stable interchange contract and may contain
/// evidence from hosts that the macOS app does not have installed.
struct SharedInventorySnapshotV3: Codable, Sendable {
    let schemaVersion: Int
    let producer: SharedProducerV3
    let scan: SharedScanV3
    let sources: [SharedSourceV3]
    let skills: [SharedSkillV3]
    let mcps: [SharedMCPV3]
    let plugins: [SharedPluginV3]
    let marketplaces: [SharedMarketplaceV3]
    let diagnostics: [SharedDiagnosticV3]
}

struct SharedProducerV3: Codable, Sendable {
    let name: String
    let version: String
    let os: String
    let arch: String
}

struct SharedScanV3: Codable, Sendable {
    let status: String
    let startedAt: String
    let completedAt: String
    let cwd: String
    let workspaces: [String]
    let limits: SharedLimitsV3
    let scannedSources: Int
}

struct SharedLimitsV3: Codable, Sendable {
    let maxFileBytes: Int
    let maxEntriesPerSource: Int
    let maxDepth: Int
    let timeoutMs: Int
}

struct SharedSourceV3: Codable, Sendable {
    let id: String
    let client: String
    let scope: String
    let origin: String
    let kind: String
    let path: String
    let canonicalPath: String?
    let workspaceName: String?
    let sourcePrecedence: Int
    let status: String
    let hint: String?
}

struct SharedSkillV3: Codable, Sendable {
    let id: String
    let name: String
    let summary: String
    let version: String?
    let primaryClient: String
    let compatibleClients: [String]
    let scope: String
    let status: String
    let path: String
    let canonicalPath: String
    let workspaceName: String?
    let isSymlink: Bool
    let origin: String
    let sourcePrecedence: Int
    let fingerprint: String
    let contentFingerprint: String?
    let identity: SharedIdentityV3?
    let sourceHint: String?
    let lockfileProvenance: SharedSkillLockProvenanceV3?
}

struct SharedIdentityV3: Codable, Sendable {
    let nativeClient: String?
    let discoveredBy: [String]
    let compatibleClients: [String]
    let runtimeAvailability: String
}

struct SharedMCPV3: Codable, Sendable {
    let id: String
    let name: String
    let client: String
    let scope: String
    let status: String
    let transport: String
    let endpoint: String
    let path: String
    let workspaceName: String?
    let environmentKeys: [String]
    let headerKeys: [String]
    let queryKeys: [String]
    let hasSecretRisk: Bool
    let origin: String
    let sourcePrecedence: Int
    let fingerprint: String
    let identity: SharedIdentityV3?
}

struct SharedPluginV3: Codable, Sendable {
    let id: String
    let name: String
    let summary: String?
    let version: String?
    let client: String
    let scope: String
    let status: String
    let path: String
    let origin: String
    let sourcePrecedence: Int
    let fingerprint: String
    let compatibleClients: [String]?
    let manifestPath: String?
    let workspaceName: String?
    let marketplaceName: String?
    let source: String?
    let sourceKind: String?
    let capabilities: [String]?
    let enabled: Bool?
    let isInstalled: Bool?
    let installations: [SharedPluginInstallationV3]?
}

struct SharedPluginInstallationV3: Codable, Sendable {
    let version: String?
    let path: String
    let manifestPath: String?
    let status: String
    let enabled: Bool?
    let origin: String
}

struct SharedMarketplaceV3: Codable, Sendable {
    let id: String
    let name: String
    let client: String
    let scope: String
    let status: String
    let path: String
    let origin: String
    let sourcePrecedence: Int
    let fingerprint: String
    let owner: String?
    let version: String?
    let source: String?
    let pluginNames: [String]?
    let catalogLoaded: Bool?
    let isLocal: Bool?
    let isRegistered: Bool?
}

struct SharedSkillLockProvenanceV3: Codable, Sendable {
    let source: String?
    let sourceURL: String?
    let sourceType: String?
    let reference: String?
    let contentHash: String?
    let skillPath: String?
    let pluginName: String?
    let lockfilePath: String
}

struct SharedDiagnosticV3: Codable, Sendable {
    let id: String
    let severity: String
    let code: String
    let client: String?
    let message: String
    let path: String
    let recovery: String?
}
