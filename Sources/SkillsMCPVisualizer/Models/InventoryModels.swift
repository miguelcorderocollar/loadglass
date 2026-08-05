import Foundation
import CryptoKit

enum AgentClient: String, CaseIterable, Codable, Identifiable, Hashable, Sendable {
    case copilot = "GitHub Copilot"
    case vscode = "VS Code"
    case claude = "Claude Code"
    case codex = "Codex"
    case cursor = "Cursor"
    case opencode = "OpenCode"
    case cowork = "Cowork"

    var id: String { rawValue }

    var symbolName: String {
        switch self {
        case .copilot: "sparkles"
        case .vscode: "chevron.left.forwardslash.chevron.right"
        case .claude: "text.bubble"
        case .codex: "bolt.horizontal.circle"
        case .cursor: "cursorarrow.rays"
        case .opencode: "terminal"
        case .cowork: "person.3"
        }
    }

    var schemaSlug: String {
        switch self {
        case .copilot: "copilot"
        case .vscode: "vscode"
        case .claude: "claude"
        case .codex: "codex"
        case .cursor: "cursor"
        case .opencode: "opencode"
        case .cowork: "cowork"
        }
    }

    var expectedJSONContainer: String? {
        switch self {
        case .claude, .cursor, .copilot: "mcpServers"
        case .vscode: "servers"
        case .opencode: "mcp"
        case .codex, .cowork: nil
        }
    }
}

enum InventoryScope: String, Codable, CaseIterable, Sendable {
    case global = "Global"
    case workspace = "Workspace"

    var symbolName: String {
        switch self {
        case .global: "person.crop.circle"
        case .workspace: "folder"
        }
    }
}

enum InventoryOrigin: String, Codable, CaseIterable, Hashable, Sendable {
    case native = "Native"
    case compatibility = "Compatibility"
    case installer = "Installer-specific"
    case system = "System"
    case authorized = "Authorized folder"
    case managed = "Managed"
    case plugin = "Plugin"
    case runtimeOnly = "Runtime-only"
    case unknown = "Unknown"

    var symbolName: String {
        switch self {
        case .native: "checkmark.seal"
        case .compatibility: "arrow.triangle.branch"
        case .installer: "shippingbox"
        case .system: "gearshape.2"
        case .authorized: "lock.open"
        case .managed: "building.2"
        case .plugin: "puzzlepiece.extension"
        case .runtimeOnly: "bolt.horizontal"
        case .unknown: "questionmark"
        }
    }
}

enum ArtifactStatus: String, Codable, Sendable {
    case available = "Available"
    case configured = "Configured / unverified"
    case disabled = "Disabled"
    case invalid = "Invalid"
    case inaccessible = "Inaccessible"

    var symbolName: String {
        switch self {
        case .available: "checkmark.circle.fill"
        case .configured: "gearshape.fill"
        case .disabled: "pause.circle.fill"
        case .invalid: "exclamationmark.triangle.fill"
        case .inaccessible: "lock.fill"
        }
    }
}

struct SkillLockProvenance: Hashable, Sendable {
    let source: String?
    let sourceURL: String?
    let sourceType: String?
    let reference: String?
    let contentHash: String?
    let skillPath: String?
    let pluginName: String?
    let lockfilePath: String
}

struct Workspace: Identifiable, Codable, Hashable, Sendable {
    let id: UUID
    var name: String
    var path: String
    var enabledClients: Set<AgentClient>

    init(id: UUID = UUID(), name: String? = nil, path: String, enabledClients: Set<AgentClient> = Set(AgentClient.allCases)) {
        self.id = id
        self.path = path
        self.name = name ?? URL(fileURLWithPath: path).lastPathComponent
        self.enabledClients = enabledClients
    }

    private enum CodingKeys: String, CodingKey {
        case id
        case name
        case path
        case enabledClients
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        id = try container.decode(UUID.self, forKey: .id)
        name = try container.decode(String.self, forKey: .name)
        path = try container.decode(String.self, forKey: .path)
        enabledClients = try container.decodeIfPresent(Set<AgentClient>.self, forKey: .enabledClients) ?? Set(AgentClient.allCases)
    }
}

struct SkillItem: Identifiable, Hashable, Sendable {
    let id: UUID
    let name: String
    let summary: String
    let version: String?
    let primaryClient: AgentClient
    let compatibleClients: [AgentClient]
    let scope: InventoryScope
    let status: ArtifactStatus
    let path: String
    let workspaceName: String?
    let isSymlink: Bool
    let canonicalPath: String
    let sourceHint: String?
    let origin: InventoryOrigin
    let fingerprint: String
    let lockfileProvenance: SkillLockProvenance?

    init(
        name: String,
        summary: String,
        version: String? = nil,
        primaryClient: AgentClient,
        compatibleClients: [AgentClient] = [],
        scope: InventoryScope,
        status: ArtifactStatus = .available,
        path: String,
        workspaceName: String? = nil,
        isSymlink: Bool = false,
        canonicalPath: String? = nil,
        sourceHint: String? = nil,
        origin: InventoryOrigin = .native,
        lockfileProvenance: SkillLockProvenance? = nil,
        fingerprint: String? = nil
    ) {
        self.id = UUID()
        self.name = name
        self.summary = summary
        self.version = version
        self.primaryClient = primaryClient
        self.compatibleClients = compatibleClients
            .filter { $0 != primaryClient }
            .uniqued()
        self.scope = scope
        self.status = status
        self.path = path
        self.workspaceName = workspaceName
        self.isSymlink = isSymlink
        self.canonicalPath = canonicalPath ?? URL(fileURLWithPath: path).resolvingSymlinksInPath().path
        self.sourceHint = sourceHint
        self.origin = origin
        self.lockfileProvenance = lockfileProvenance
        self.fingerprint = fingerprint ?? InventoryFingerprint.make([
            "skill",
            name,
            summary,
            version ?? "",
            primaryClient.rawValue,
            scope.rawValue,
            path
        ])
    }

    var allClients: [AgentClient] {
        [primaryClient] + compatibleClients
    }

    func supports(_ client: AgentClient) -> Bool {
        primaryClient == client || compatibleClients.contains(client)
    }
}

enum MCPTransport: String, Codable, Hashable, Sendable {
    case stdio = "stdio"
    case http = "HTTP"
    case sse = "SSE"
    case webSocket = "WebSocket"
    case unknown = "Unknown"

    var symbolName: String {
        switch self {
        case .stdio: "terminal"
        case .http: "network"
        case .sse: "dot.radiowaves.left.and.right"
        case .webSocket: "arrow.left.arrow.right"
        case .unknown: "questionmark.circle"
        }
    }
}

struct MCPItem: Identifiable, Hashable, Sendable {
    let id: UUID
    let name: String
    let client: AgentClient
    let scope: InventoryScope
    let status: ArtifactStatus
    let transport: MCPTransport
    let endpoint: String
    let path: String
    let workspaceName: String?
    let details: [String]
    let environmentKeys: [String]
    let headerKeys: [String]
    let queryKeys: [String]
    let hasSecretRisk: Bool
    let origin: InventoryOrigin
    let sourcePrecedence: Int
    let fingerprint: String

    init(
        name: String,
        client: AgentClient,
        scope: InventoryScope,
        status: ArtifactStatus = .configured,
        transport: MCPTransport,
        endpoint: String,
        path: String,
        workspaceName: String? = nil,
        details: [String] = [],
        environmentKeys: [String] = [],
        headerKeys: [String] = [],
        queryKeys: [String] = [],
        hasSecretRisk: Bool = false,
        origin: InventoryOrigin = .native,
        sourcePrecedence: Int = 0,
        fingerprint: String? = nil
    ) {
        self.id = UUID()
        self.name = name
        self.client = client
        self.scope = scope
        self.status = status
        self.transport = transport
        self.endpoint = endpoint
        self.path = path
        self.workspaceName = workspaceName
        self.details = details
        self.environmentKeys = environmentKeys
        self.headerKeys = headerKeys
        self.queryKeys = queryKeys
        self.hasSecretRisk = hasSecretRisk
        self.origin = origin
        self.sourcePrecedence = sourcePrecedence
        self.fingerprint = fingerprint ?? InventoryFingerprint.make([
            "mcp",
            name,
            client.rawValue,
            transport.rawValue,
            endpoint,
            environmentKeys.sorted().joined(separator: ","),
            headerKeys.sorted().joined(separator: ","),
            queryKeys.sorted().joined(separator: ","),
            details.sorted().joined(separator: "|")
        ])
    }

    func withSourcePrecedence(_ precedence: Int) -> MCPItem {
        MCPItem(
            name: name,
            client: client,
            scope: scope,
            status: status,
            transport: transport,
            endpoint: endpoint,
            path: path,
            workspaceName: workspaceName,
            details: details,
            environmentKeys: environmentKeys,
            headerKeys: headerKeys,
            queryKeys: queryKeys,
            hasSecretRisk: hasSecretRisk,
            origin: origin,
            sourcePrecedence: precedence,
            fingerprint: fingerprint
        )
    }
}

enum DiagnosticSeverity: String, CaseIterable, Sendable {
    case warning = "Warning"
    case error = "Error"
}

struct InventoryDiagnostic: Identifiable, Hashable, Sendable {
    let id: UUID
    let severity: DiagnosticSeverity
    let client: AgentClient?
    let message: String
    let path: String

    init(severity: DiagnosticSeverity, client: AgentClient? = nil, message: String, path: String) {
        self.id = UUID()
        self.severity = severity
        self.client = client
        self.message = message
        self.path = path
    }
}

struct InventorySnapshot: Sendable {
    let scannedAt: Date
    let skills: [SkillItem]
    let mcps: [MCPItem]
    let diagnostics: [InventoryDiagnostic]
    let scannedSources: Int

    static let empty = InventorySnapshot(scannedAt: .now, skills: [], mcps: [], diagnostics: [], scannedSources: 0)

    var uniqueSkillCount: Int { Set(skills.map(\.name)).count }
    var uniqueMCPCount: Int { Set(mcps.map(\.name)).count }
    var activeClients: [AgentClient] {
        AgentClient.allCases.filter { client in
            skills.contains(where: { $0.supports(client) }) || mcps.contains(where: { $0.client == client })
        }
    }

    var invalidCount: Int {
        skills.filter { $0.status == .invalid }.count + mcps.filter { $0.status == .invalid }.count
    }

    var disabledCount: Int {
        skills.filter { $0.status == .disabled }.count + mcps.filter { $0.status == .disabled }.count
    }

    var secretRiskCount: Int {
        mcps.filter(\.hasSecretRisk).count
    }
}

struct InventoryScanProgress: Sendable, Equatable {
    let completedSources: Int
    let totalSources: Int
    let currentSource: String

    var fractionComplete: Double {
        guard totalSources > 0 else { return 0 }
        return min(1, max(0, Double(completedSources) / Double(totalSources)))
    }
}

private extension Sequence where Element: Hashable {
    func uniqued() -> [Element] {
        var seen = Set<Element>()
        return filter { seen.insert($0).inserted }
    }
}

enum InventoryFingerprint {
    static func make(_ components: [String]) -> String {
        let input = components.joined(separator: "\u{1F}")
        return SHA256.hash(data: Data(input.utf8)).map { String(format: "%02x", $0) }.joined()
    }
}
