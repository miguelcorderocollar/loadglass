import CryptoKit
import Foundation

enum SharedInventorySnapshotAdapter {
    static func inventorySnapshot(from shared: SharedInventorySnapshotV3) -> InventorySnapshot {
        let skills = shared.skills.compactMap { skill -> SkillItem? in
            guard let primaryClient = AgentClient(schemaSlug: skill.primaryClient),
                  let scope = InventoryScope(schemaSlug: skill.scope) else { return nil }
            let sourceHint = skill.sourceHint
                ?? shared.sources.first(where: { source in
                    source.kind == "skill"
                        && source.client == skill.primaryClient
                        && isPath(skill.path, inside: source.path)
                })?.hint
            return SkillItem(
                id: stableID("skill|\(skill.id)"),
                name: skill.name,
                summary: skill.summary,
                version: skill.version,
                primaryClient: primaryClient,
                compatibleClients: skill.compatibleClients.compactMap(AgentClient.init(schemaSlug:)),
                scope: scope,
                status: artifactStatus(skill.status),
                path: skill.path,
                workspaceName: skill.workspaceName,
                isSymlink: skill.isSymlink,
                canonicalPath: skill.canonicalPath,
                sourceHint: sourceHint,
                origin: inventoryOrigin(skill.origin),
                lockfileProvenance: skill.lockfileProvenance.map(lockfileProvenance),
                fingerprint: skill.fingerprint
            )
        }

        let mcps = shared.mcps.compactMap { mcp -> MCPItem? in
            guard let client = AgentClient(schemaSlug: mcp.client),
                  let scope = InventoryScope(schemaSlug: mcp.scope) else { return nil }
            return MCPItem(
                id: stableID("mcp|\(mcp.id)"),
                name: mcp.name,
                client: client,
                scope: scope,
                status: artifactStatus(mcp.status),
                transport: MCPTransport(schemaSlug: mcp.transport),
                endpoint: mcp.endpoint,
                path: mcp.path,
                workspaceName: mcp.workspaceName,
                environmentKeys: mcp.environmentKeys,
                headerKeys: mcp.headerKeys,
                queryKeys: mcp.queryKeys,
                hasSecretRisk: mcp.hasSecretRisk,
                origin: inventoryOrigin(mcp.origin),
                sourcePrecedence: mcp.sourcePrecedence,
                fingerprint: mcp.fingerprint
            )
        }

        let plugins = shared.plugins.compactMap { plugin -> PluginItem? in
            guard let client = AgentClient(schemaSlug: plugin.client),
                  let scope = InventoryScope(schemaSlug: plugin.scope) else { return nil }
            let installed = plugin.isInstalled ?? true
            let status = artifactStatus(plugin.status)
            let origin = inventoryOrigin(plugin.origin)
            let sourceKindSlug = plugin.sourceKind
                ?? (plugin.origin.lowercased() == "marketplace" ? "marketplace" : "local")
            let installations = plugin.installations?.map { installation in
                PluginInstallation(
                    version: installation.version,
                    path: installation.path,
                    manifestPath: installation.manifestPath,
                    status: artifactStatus(installation.status),
                    enabled: installation.enabled,
                    origin: inventoryOrigin(installation.origin)
                )
            }
            return PluginItem(
                id: stableID("plugin|\(plugin.id)"),
                name: plugin.name,
                summary: plugin.summary ?? "No plugin description",
                version: plugin.version,
                primaryClient: client,
                compatibleClients: (plugin.compatibleClients ?? []).compactMap(AgentClient.init(schemaSlug:)),
                scope: scope,
                status: status,
                path: plugin.path,
                manifestPath: plugin.manifestPath,
                workspaceName: plugin.workspaceName,
                marketplaceName: plugin.marketplaceName,
                source: plugin.source,
                sourceKind: PluginSourceKind(schemaSlug: sourceKindSlug),
                capabilities: (plugin.capabilities ?? []).compactMap { PluginCapability(schemaSlug: $0) },
                enabled: plugin.enabled,
                isInstalled: installed,
                origin: origin,
                installations: installations,
                fingerprint: plugin.fingerprint
            )
        }

        let marketplaces = shared.marketplaces.compactMap { marketplace -> MarketplaceItem? in
            guard let client = AgentClient(schemaSlug: marketplace.client),
                  let scope = InventoryScope(schemaSlug: marketplace.scope) else { return nil }
            return MarketplaceItem(
                id: stableID("marketplace|\(marketplace.id)"),
                name: marketplace.name,
                owner: marketplace.owner,
                version: marketplace.version,
                client: client,
                scope: scope,
                status: artifactStatus(marketplace.status),
                path: marketplace.path,
                source: marketplace.source,
                pluginNames: marketplace.pluginNames ?? [],
                catalogLoaded: marketplace.catalogLoaded ?? marketplace.isLocal ?? true,
                isLocal: marketplace.isLocal ?? true,
                isRegistered: marketplace.isRegistered ?? true,
                origin: inventoryOrigin(marketplace.origin),
                fingerprint: marketplace.fingerprint
            )
        }

        let diagnostics = shared.diagnostics.map { diagnostic in
            InventoryDiagnostic(
                id: stableID("diagnostic|\(diagnostic.id)"),
                severity: diagnostic.severity.lowercased() == "error" ? .error : .warning,
                client: diagnostic.client.flatMap(AgentClient.init(schemaSlug:)),
                code: diagnostic.code,
                message: diagnostic.message,
                path: diagnostic.path,
                recovery: diagnostic.recovery
            )
        }

        return InventorySnapshot(
            scannedAt: date(from: shared.scan.completedAt) ?? .now,
            skills: skills,
            mcps: mcps,
            plugins: plugins,
            marketplaces: marketplaces,
            diagnostics: diagnostics,
            scannedSources: shared.scan.scannedSources
        )
    }

    private static func artifactStatus(_ value: String) -> ArtifactStatus {
        switch value.lowercased() {
        case "available": return .available
        case "disabled": return .disabled
        case "invalid", "unknown": return .invalid
        case "inaccessible", "missing", "unsupported": return .inaccessible
        default: return .configured
        }
    }

    private static func inventoryOrigin(_ value: String) -> InventoryOrigin {
        switch value.lowercased() {
        case "shared": return .shared
        case "native": return .native
        case "compatibility": return .compatibility
        case "installer": return .installer
        case "system": return .system
        case "authorized": return .authorized
        case "managed": return .managed
        case "plugin", "marketplace": return .plugin
        case "runtime", "runtime-only": return .runtimeOnly
        default: return .unknown
        }
    }

    private static func lockfileProvenance(_ value: SharedSkillLockProvenanceV3) -> SkillLockProvenance {
        SkillLockProvenance(
            source: value.source,
            sourceURL: value.sourceURL,
            sourceType: value.sourceType,
            reference: value.reference,
            contentHash: value.contentHash,
            skillPath: value.skillPath,
            pluginName: value.pluginName,
            lockfilePath: value.lockfilePath
        )
    }

    private static func date(from value: String) -> Date? {
        ISO8601DateFormatter().date(from: value)
    }

    private static func stableID(_ seed: String) -> UUID {
        let digest = Array(SHA256.hash(data: Data(seed.utf8)))
        return UUID(uuid: (
            digest[0], digest[1], digest[2], digest[3],
            digest[4], digest[5], digest[6], digest[7],
            digest[8], digest[9], digest[10], digest[11],
            digest[12], digest[13], digest[14], digest[15]
        ))
    }

    private static func isPath(_ path: String, inside root: String) -> Bool {
        let child = URL(fileURLWithPath: path).standardizedFileURL.path
        let parent = URL(fileURLWithPath: root).standardizedFileURL.path
        return child == parent || child.hasPrefix(parent.hasSuffix("/") ? parent : parent + "/")
    }
}

private extension AgentClient {
    init?(schemaSlug: String) {
        switch schemaSlug.lowercased() {
        case "shared": self = .shared
        case "copilot", "github copilot": self = .copilot
        case "vscode", "vs code": self = .vscode
        case "claude", "claude code": self = .claude
        case "codex": self = .codex
        case "cursor": self = .cursor
        case "opencode", "open code": self = .opencode
        case "cowork": self = .cowork
        default: return nil
        }
    }
}

private extension InventoryScope {
    init?(schemaSlug: String) {
        switch schemaSlug.lowercased() {
        case "global", "user": self = .global
        case "workspace", "project": self = .workspace
        default: return nil
        }
    }
}

private extension MCPTransport {
    init(schemaSlug: String) {
        switch schemaSlug.lowercased() {
        case "stdio": self = .stdio
        case "http", "streamable-http": self = .http
        case "sse": self = .sse
        case "websocket", "web socket": self = .webSocket
        default: self = .unknown
        }
    }
}

private extension PluginSourceKind {
    init(schemaSlug: String?) {
        switch schemaSlug?.lowercased() {
        case "local": self = .local
        case "github": self = .github
        case "git", "url": self = .git
        case "npm": self = .npm
        case "marketplace": self = .marketplace
        case "runtime": self = .runtime
        default: self = .unknown
        }
    }
}

private extension PluginCapability {
    init?(schemaSlug: String) {
        switch schemaSlug.lowercased() {
        case "skills": self = .skills
        case "mcp servers", "mcpservers", "mcp_servers", "mcp-servers": self = .mcpServers
        case "agents": self = .agents
        case "commands": self = .commands
        case "hooks": self = .hooks
        case "apps": self = .apps
        case "app templates", "apptemplates", "app_templates": self = .appTemplates
        default: return nil
        }
    }
}
