import Foundation
import CryptoKit

enum AgentClient: String, CaseIterable, Codable, Identifiable, Hashable, Sendable {
    // `shared` is a neutral identity for generic roots. It is intentionally
    // excluded from `allCases` so it cannot become a selectable client or a
    // source-scanning adapter of its own.
    case shared = "Shared / neutral"
    case copilot = "GitHub Copilot"
    case vscode = "VS Code"
    case claude = "Claude Code"
    case codex = "Codex"
    case cursor = "Cursor"
    case opencode = "OpenCode"
    case cowork = "Cowork"

    static let allCases: [AgentClient] = [
        .copilot, .vscode, .claude, .codex, .cursor, .opencode, .cowork
    ]

    var id: String { rawValue }

    var symbolName: String {
        switch self {
        case .shared: "person.2"
        case .copilot: "sparkles"
        case .vscode: "chevron.left.forwardslash.chevron.right"
        case .claude: "text.bubble"
        case .codex: "bolt.horizontal.circle"
        case .cursor: "cursorarrow.rays"
        case .opencode: "terminal"
        case .cowork: "sparkles"
        }
    }

    var schemaSlug: String {
        switch self {
        case .shared: "shared"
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
        case .shared: nil
        case .claude, .cursor, .copilot: "mcpServers"
        case .vscode: "servers"
        case .opencode: "mcp"
        case .codex, .cowork: nil
        }
    }

    static func fromSchemaValue(_ value: String) -> AgentClient? {
        if let raw = AgentClient(rawValue: value) { return raw }
        return switch value.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "shared": .shared
        case "copilot", "github copilot": .copilot
        case "vscode", "vs code", "visual studio code": .vscode
        case "claude", "claude code": .claude
        case "codex": .codex
        case "cursor": .cursor
        case "opencode", "open code": .opencode
        case "cowork": .cowork
        default: nil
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
    case shared = "Shared"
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
        case .shared: "person.2"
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

    var displayName: String {
        self == .managed ? "Client-managed" : rawValue
    }

    var compactDisplayName: String {
        self == .managed ? "Managed" : rawValue
    }

    static func resolvedPluginOrigin(
        client: AgentClient,
        path: String,
        reported: InventoryOrigin,
        isInstalled: Bool
    ) -> InventoryOrigin {
        guard client == .codex, isInstalled else { return reported }
        let components = URL(fileURLWithPath: path).standardizedFileURL.pathComponents.map { $0.lowercased() }
        guard let cacheIndex = components.lastIndex(of: "cache"),
              cacheIndex > 0,
              components[cacheIndex - 1] == "plugins",
              components.indices.contains(cacheIndex + 1) else {
            return reported
        }
        let marketplace = components[cacheIndex + 1]
        let managedNamespaces = [
            "openai-bundled",
            "openai-primary-runtime",
            "openai-curated",
            "openai-curated-remote"
        ]
        return managedNamespaces.contains(marketplace) ? .managed : .plugin
    }
}

enum InventoryOriginFilter: String, CaseIterable, Identifiable, Sendable {
    case clientManaged = "Client-managed"
    case pluginBundled = "Plugin-bundled"
    case native = "Native / standalone"
    case other = "Other evidence"

    var id: String { rawValue }

    func matches(_ origin: InventoryOrigin) -> Bool {
        switch self {
        case .clientManaged:
            origin == .managed
        case .pluginBundled:
            origin == .plugin
        case .native:
            origin == .native || origin == .compatibility || origin == .installer
        case .other:
            ![.managed, .plugin, .native, .compatibility, .installer].contains(origin)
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

enum PluginCapability: String, Codable, CaseIterable, Hashable, Sendable {
    case skills = "Skills"
    case mcpServers = "MCP servers"
    case agents = "Agents"
    case commands = "Commands"
    case hooks = "Hooks"
    case apps = "Apps"
    case appTemplates = "App templates"

    var symbolName: String {
        switch self {
        case .skills: "sparkles"
        case .mcpServers: "point.3.connected.trianglepath.dotted"
        case .agents: "person.crop.circle.badge.checkmark"
        case .commands: "command"
        case .hooks: "arrow.triangle.branch"
        case .apps: "rectangle.3.group"
        case .appTemplates: "doc.badge.gearshape"
        }
    }
}

enum PluginSourceKind: String, Codable, Hashable, Sendable {
    case local = "Local"
    case github = "GitHub"
    case git = "Git"
    case npm = "npm"
    case marketplace = "Marketplace"
    case runtime = "Runtime"
    case unknown = "Unknown"
}

struct PluginInstallation: Codable, Hashable, Identifiable, Sendable {
    let version: String?
    let path: String
    let manifestPath: String?
    let status: ArtifactStatus
    let enabled: Bool?
    let origin: InventoryOrigin

    var id: String {
        "\(version ?? "")|\(path)"
    }

    var versionLabel: String {
        version.map { "v\($0)" } ?? "Version not declared"
    }

    var isActive: Bool {
        enabled != false && status == .available
    }
}

struct PluginItem: Identifiable, Hashable, Sendable {
    let id: UUID
    let name: String
    let summary: String
    let version: String?
    let primaryClient: AgentClient
    let compatibleClients: [AgentClient]
    let scope: InventoryScope
    let status: ArtifactStatus
    let path: String
    let manifestPath: String?
    let workspaceName: String?
    let marketplaceName: String?
    let source: String?
    let sourceKind: PluginSourceKind
    let capabilities: [PluginCapability]
    let enabled: Bool?
    let isInstalled: Bool
    let origin: InventoryOrigin
    let installations: [PluginInstallation]
    let fingerprint: String

    init(
        id: UUID? = nil,
        name: String,
        summary: String = "No plugin description",
        version: String? = nil,
        primaryClient: AgentClient,
        compatibleClients: [AgentClient] = [],
        scope: InventoryScope,
        status: ArtifactStatus = .available,
        path: String,
        manifestPath: String? = nil,
        workspaceName: String? = nil,
        marketplaceName: String? = nil,
        source: String? = nil,
        sourceKind: PluginSourceKind = .local,
        capabilities: [PluginCapability] = [],
        enabled: Bool? = nil,
        isInstalled: Bool = true,
        origin: InventoryOrigin = .plugin,
        installations: [PluginInstallation]? = nil,
        fingerprint: String? = nil
    ) {
        self.id = id ?? UUID()
        self.name = name
        self.summary = summary
        self.version = version
        self.primaryClient = primaryClient
        self.compatibleClients = compatibleClients.filter { $0 != primaryClient }.uniqued()
        self.scope = scope
        self.status = status
        self.path = path
        self.manifestPath = manifestPath
        self.workspaceName = workspaceName
        self.marketplaceName = marketplaceName
        self.source = source
        self.sourceKind = sourceKind
        self.capabilities = capabilities.uniqued().sorted { $0.rawValue < $1.rawValue }
        self.enabled = enabled
        self.isInstalled = isInstalled
        self.origin = origin
        let initialInstallation = isInstalled
            ? [PluginInstallation(version: version, path: path, manifestPath: manifestPath, status: status, enabled: enabled, origin: origin)]
            : []
        self.installations = Self.uniqueInstallations(installations ?? initialInstallation)
        self.fingerprint = fingerprint ?? InventoryFingerprint.make([
            "plugin",
            name,
            primaryClient.rawValue,
            scope.rawValue,
            marketplaceName ?? "",
            path,
            version ?? ""
        ])
    }

    var allClients: [AgentClient] { [primaryClient] + compatibleClients }

    var isActive: Bool {
        isInstalled && enabled != false && status == .available
    }

    var isClientManaged: Bool { origin == .managed }

    /// The default browser view is about plugins installed by the user. A
    /// client-managed bundle can be installed on disk while still being
    /// provisioned by the client, so it remains available through the
    /// explicit all-evidence view and the managed-origin filter.
    var isUserInstalled: Bool {
        isInstalled && origin == .plugin
    }

    var installedVersionLabels: [String] {
        installations
            .map(\.versionLabel)
            .uniqued()
            .sorted { $0.localizedStandardCompare($1) == .orderedDescending }
    }

    var installedVersionSummary: String {
        guard isInstalled else { return version.map { "v\($0)" } ?? "Catalog" }
        let labels = installedVersionLabels
        guard !labels.isEmpty else { return "Installed" }
        if labels.count == 1 { return labels[0] }
        return "\(labels[0]) · \(labels.count) versions"
    }

    var identityMarketplaceKey: String {
        if let marketplaceName {
            let normalized = marketplaceName.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            if !normalized.isEmpty { return normalized }
        }
        let components = URL(fileURLWithPath: path).standardizedFileURL.pathComponents.map { $0.lowercased() }
        if primaryClient == .codex,
           let cacheIndex = components.lastIndex(of: "cache"),
           cacheIndex > 0,
           components[cacheIndex - 1] == "plugins",
           components.indices.contains(cacheIndex + 1) {
            return components[cacheIndex + 1]
        }
        return "__direct__"
    }

    func supports(_ client: AgentClient) -> Bool {
        primaryClient == client || compatibleClients.contains(client)
    }

    func merged(with other: PluginItem) -> PluginItem {
        PluginItem(
            id: id,
            name: name,
            summary: summary == "No plugin description" ? other.summary : summary,
            version: version ?? other.version,
            primaryClient: primaryClient,
            compatibleClients: compatibleClients + other.compatibleClients + [other.primaryClient],
            scope: scope,
            status: isInstalled ? status : other.status,
            path: isInstalled ? path : other.path,
            manifestPath: manifestPath ?? other.manifestPath,
            workspaceName: workspaceName ?? other.workspaceName,
            marketplaceName: marketplaceName ?? other.marketplaceName,
            source: source ?? other.source,
            sourceKind: isInstalled ? sourceKind : other.sourceKind,
            capabilities: capabilities + other.capabilities,
            enabled: enabled ?? other.enabled,
            isInstalled: isInstalled || other.isInstalled,
            origin: origin == .managed || other.origin == .managed ? .managed : origin,
            installations: installations + other.installations,
            fingerprint: fingerprint
        )
    }

    private static func uniqueInstallations(_ values: [PluginInstallation]) -> [PluginInstallation] {
        var seen = Set<String>()
        return values.filter { seen.insert($0.id).inserted }
    }
}

struct MarketplaceItem: Identifiable, Hashable, Sendable {
    let id: UUID
    let name: String
    let owner: String?
    let version: String?
    let client: AgentClient
    let scope: InventoryScope
    let status: ArtifactStatus
    let path: String
    let source: String?
    let pluginNames: [String]
    let catalogLoaded: Bool
    let isLocal: Bool
    let isRegistered: Bool
    let origin: InventoryOrigin
    let fingerprint: String

    init(
        id: UUID? = nil,
        name: String,
        owner: String? = nil,
        version: String? = nil,
        client: AgentClient,
        scope: InventoryScope,
        status: ArtifactStatus = .available,
        path: String,
        source: String? = nil,
        pluginNames: [String] = [],
        catalogLoaded: Bool? = nil,
        isLocal: Bool = true,
        isRegistered: Bool = true,
        origin: InventoryOrigin = .plugin,
        fingerprint: String? = nil
    ) {
        self.id = id ?? UUID()
        self.name = name
        self.owner = owner
        self.version = version
        self.client = client
        self.scope = scope
        self.status = status
        self.path = path
        self.source = source
        self.pluginNames = pluginNames.uniqued().sorted()
        self.catalogLoaded = catalogLoaded ?? isLocal
        self.isLocal = isLocal
        self.isRegistered = isRegistered
        self.origin = origin
        self.fingerprint = fingerprint ?? InventoryFingerprint.make([
            "marketplace",
            name,
            client.rawValue,
            scope.rawValue,
            path,
            source ?? ""
        ])
    }

    var catalogPluginCount: Int? {
        catalogLoaded ? pluginNames.count : nil
    }

    func merged(with other: MarketplaceItem) -> MarketplaceItem {
        let preferredCatalog = catalogLoaded || !other.catalogLoaded ? self : other
        return MarketplaceItem(
            id: id,
            name: name,
            owner: owner ?? other.owner,
            version: version ?? other.version,
            client: client,
            scope: scope,
            status: status,
            path: preferredCatalog.path,
            source: source ?? other.source,
            pluginNames: catalogLoaded && pluginNames.count >= other.pluginNames.count ? pluginNames : other.pluginNames,
            catalogLoaded: catalogLoaded || other.catalogLoaded,
            isLocal: isLocal || other.isLocal,
            isRegistered: isRegistered || other.isRegistered,
            origin: origin,
            fingerprint: preferredCatalog.fingerprint
        )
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
        id: UUID? = nil,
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
        self.id = id ?? UUID()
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

    // Keep the pre-v2 call-site order source-compatible for integrations that
    // construct shared skills directly.
    init(
        id: UUID? = nil,
        name: String,
        summary: String,
        version: String? = nil,
        primaryClient: AgentClient,
        compatibleClients: [AgentClient] = [],
        scope: InventoryScope,
        origin: InventoryOrigin,
        path: String,
        workspaceName: String? = nil,
        isSymlink: Bool = false,
        canonicalPath: String? = nil,
        sourceHint: String? = nil,
        lockfileProvenance: SkillLockProvenance? = nil,
        fingerprint: String? = nil
    ) {
        self.init(
            id: id,
            name: name,
            summary: summary,
            version: version,
            primaryClient: primaryClient,
            compatibleClients: compatibleClients,
            scope: scope,
            path: path,
            workspaceName: workspaceName,
            isSymlink: isSymlink,
            canonicalPath: canonicalPath,
            sourceHint: sourceHint,
            origin: origin,
            lockfileProvenance: lockfileProvenance,
            fingerprint: fingerprint
        )
    }

    var allClients: [AgentClient] {
        [primaryClient] + compatibleClients
    }

    func supports(_ client: AgentClient) -> Bool {
        primaryClient == client || compatibleClients.contains(client)
    }

    var isClientManaged: Bool { origin == .managed }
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
        id: UUID? = nil,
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
        self.id = id ?? UUID()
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

    var isClientManaged: Bool { origin == .managed }
}

enum DiagnosticSeverity: String, CaseIterable, Sendable {
    case warning = "Warning"
    case error = "Error"
}

struct InventoryDiagnostic: Identifiable, Hashable, Sendable {
    let id: UUID
    let severity: DiagnosticSeverity
    let client: AgentClient?
    let code: String?
    let message: String
    let path: String
    let recovery: String?

    init(
        id: UUID? = nil,
        severity: DiagnosticSeverity,
        client: AgentClient? = nil,
        code: String? = nil,
        message: String,
        path: String,
        recovery: String? = nil
    ) {
        self.id = id ?? UUID()
        self.severity = severity
        self.client = client
        self.code = code
        self.message = message
        self.path = path
        self.recovery = recovery
    }
}

struct InventorySnapshot: Sendable {
    let scannedAt: Date
    let skills: [SkillItem]
    let mcps: [MCPItem]
    let plugins: [PluginItem]
    let marketplaces: [MarketplaceItem]
    let diagnostics: [InventoryDiagnostic]
    let scannedSources: Int

    init(
        scannedAt: Date,
        skills: [SkillItem],
        mcps: [MCPItem],
        plugins: [PluginItem] = [],
        marketplaces: [MarketplaceItem] = [],
        diagnostics: [InventoryDiagnostic],
        scannedSources: Int
    ) {
        self.scannedAt = scannedAt
        self.skills = skills
        self.mcps = Self.uniqueMCPs(mcps)
        self.plugins = Self.mergePluginEvidence(plugins)
        self.marketplaces = marketplaces
        self.diagnostics = diagnostics
        self.scannedSources = scannedSources
    }

    static let empty = InventorySnapshot(scannedAt: .now, skills: [], mcps: [], plugins: [], marketplaces: [], diagnostics: [], scannedSources: 0)

    private static func uniqueMCPs(_ values: [MCPItem]) -> [MCPItem] {
        var seen = Set<MCPOccurrenceKey>()
        return values.filter { seen.insert(MCPOccurrenceKey($0)).inserted }
    }

    var uniqueSkillCount: Int { Set(skills.map(\.name)).count }
    var uniqueMCPCount: Int { Set(mcps.map(\.name)).count }
    var activeClients: [AgentClient] {
        let observedClients = Set(
            skills.map(\.primaryClient)
                + mcps.map(\.client)
                + plugins.map(\.primaryClient)
                + marketplaces.map(\.client)
                + diagnostics.compactMap(\.client)
        )
        return AgentClient.allCases.filter(observedClients.contains)
    }

    var invalidCount: Int {
        skills.filter { $0.status == .invalid }.count
            + mcps.filter { $0.status == .invalid }.count
            + plugins.filter { $0.status == .invalid }.count
            + marketplaces.filter { $0.status == .invalid }.count
    }

    var disabledCount: Int {
        skills.filter { $0.status == .disabled }.count
            + mcps.filter { $0.status == .disabled }.count
            + plugins.filter { $0.status == .disabled }.count
            + marketplaces.filter { $0.status == .disabled }.count
    }

    var secretRiskCount: Int {
        mcps.filter(\.hasSecretRisk).count
    }

    private static func mergePluginEvidence(_ values: [PluginItem]) -> [PluginItem] {
        var merged: [String: PluginItem] = [:]
        for value in values {
            let key = "\(value.primaryClient.rawValue)|\(value.scope.rawValue)|\(value.identityMarketplaceKey)|\(value.name.lowercased())"
            if let existing = merged[key] {
                merged[key] = existing.isInstalled ? existing.merged(with: value) : value.merged(with: existing)
            } else {
                merged[key] = value
            }
        }
        return merged.values.sorted { ($0.name, $0.primaryClient.rawValue, $0.path) < ($1.name, $1.primaryClient.rawValue, $1.path) }
    }
}

private struct MCPOccurrenceKey: Hashable {
    let name: String
    let client: AgentClient
    let scope: InventoryScope
    let path: String
    let workspaceName: String?
    let sourcePrecedence: Int
    let fingerprint: String
    let origin: InventoryOrigin

    init(_ item: MCPItem) {
        name = item.name.lowercased()
        client = item.client
        scope = item.scope
        path = item.path
        workspaceName = item.workspaceName
        sourcePrecedence = item.sourcePrecedence
        fingerprint = item.fingerprint
        origin = item.origin
    }
}

struct InventoryScanProgress: Sendable, Equatable {
    let completedSources: Int
    let totalSources: Int
    let currentSource: String
    let completedItems: Int
    let totalItems: Int
    let isIndeterminate: Bool

    init(
        completedSources: Int,
        totalSources: Int,
        currentSource: String,
        completedItems: Int = 0,
        totalItems: Int = 0,
        isIndeterminate: Bool = false
    ) {
        self.completedSources = completedSources
        self.totalSources = totalSources
        self.currentSource = currentSource
        self.completedItems = completedItems
        self.totalItems = totalItems
        self.isIndeterminate = isIndeterminate
    }

    var fractionComplete: Double {
        guard totalSources > 0 else { return 0 }
        let itemProgress = totalItems > 0
            ? min(1, max(0, Double(completedItems) / Double(totalItems)))
            : 0
        return min(1, max(0, (Double(completedSources) + itemProgress) / Double(totalSources)))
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
