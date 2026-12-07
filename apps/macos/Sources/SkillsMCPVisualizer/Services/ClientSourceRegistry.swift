import Foundation

struct ClientSkillSource: Sendable {
    let url: URL
    let scope: InventoryScope
    let primaryClient: AgentClient
    let compatibleClients: [AgentClient]
    let hint: String
    let origin: InventoryOrigin

    init(
        url: URL,
        scope: InventoryScope,
        primaryClient: AgentClient,
        compatibleClients: [AgentClient],
        hint: String,
        origin: InventoryOrigin = .native
    ) {
        self.url = url
        self.scope = scope
        self.primaryClient = primaryClient
        self.compatibleClients = compatibleClients
        self.hint = hint
        self.origin = origin
    }
}

enum PluginSourceLocationKind: Sendable {
    case directory
    case settings
}

struct ClientPluginSource: Sendable {
    let url: URL
    let scope: InventoryScope
    let primaryClient: AgentClient
    let compatibleClients: [AgentClient]
    let kind: PluginSourceLocationKind
    let hint: String
    let origin: InventoryOrigin
}

protocol ClientAdapter: Sendable {
    var client: AgentClient { get }
    var expectedJSONContainer: String? { get }
    var supportedTransports: Set<MCPTransport> { get }
}

struct StaticClientAdapter: ClientAdapter, Hashable, Sendable {
    let client: AgentClient
    let expectedJSONContainer: String?
    let supportedTransports: Set<MCPTransport>
}

struct StaticClientProfile: Hashable, Sendable {
    let client: AgentClient
    let documentationURL: URL?
    let versionNote: String
    let limitation: String
    let pluginSupport: String
    let marketplaceSupport: String
}

struct ClientAdapterRegistry: Sendable {
    private let adapters: [AgentClient: StaticClientAdapter]

    init() {
        adapters = [
            .codex: StaticClientAdapter(client: .codex, expectedJSONContainer: nil, supportedTransports: [.stdio, .http]),
            .claude: StaticClientAdapter(client: .claude, expectedJSONContainer: "mcpServers", supportedTransports: [.stdio, .http, .sse, .webSocket]),
            .cursor: StaticClientAdapter(client: .cursor, expectedJSONContainer: "mcpServers", supportedTransports: [.stdio, .http, .sse]),
            .vscode: StaticClientAdapter(client: .vscode, expectedJSONContainer: "servers", supportedTransports: [.stdio, .http, .sse]),
            .copilot: StaticClientAdapter(client: .copilot, expectedJSONContainer: "mcpServers", supportedTransports: [.stdio, .http, .sse]),
            .opencode: StaticClientAdapter(client: .opencode, expectedJSONContainer: "mcp", supportedTransports: [.stdio, .http, .sse, .webSocket]),
            .cowork: StaticClientAdapter(client: .cowork, expectedJSONContainer: nil, supportedTransports: [])
        ]
    }

    func adapter(for client: AgentClient) -> StaticClientAdapter {
        adapters[client] ?? StaticClientAdapter(client: client, expectedJSONContainer: nil, supportedTransports: [])
    }

    func profile(for client: AgentClient) -> StaticClientProfile {
        switch client {
        case .shared:
            StaticClientProfile(client: client, documentationURL: nil, versionNote: "Shared roots do not identify a native client.", limitation: "A shared record shows static filesystem evidence only; compatible clients are retained separately.", pluginSupport: "Shared roots are not scanned as plugin registries.", marketplaceSupport: "Shared roots do not establish marketplace ownership.")
        case .codex:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://developers.openai.com/codex/mcp"), versionNote: "Version is not probed in static-only mode.", limitation: "Codex project trust and runtime approval state are not readable from the normalized snapshot.", pluginSupport: "Reads local .codex-plugin/plugin.json manifests and bundled component markers.", marketplaceSupport: "Reads local .agents/plugins/marketplace.json catalogs; registered GitHub/URL sources can be refreshed only through explicit catalog opt-in.")
        case .claude:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://code.claude.com/docs/en/plugins"), versionNote: "Version is not probed in static-only mode.", limitation: "Claude approval, connector, and managed policy state remain outside static plugin manifests.", pluginSupport: "Reads marketplace/cache plugin.json manifests and workspace plugin catalogs.", marketplaceSupport: "Reads known local marketplace clones and .claude-plugin/marketplace.json; registered GitHub/URL sources can be refreshed only through explicit catalog opt-in.")
        case .cursor:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://cursor.com/blog/marketplace"), versionNote: "Version is not probed in static-only mode.", limitation: "Cursor editor/CLI runtime behavior and built-in providers are not inferred from static files.", pluginSupport: "No stable local Cursor plugin manifest path is currently indexed.", marketplaceSupport: "Cursor Marketplace is remote; the app records this gap and does not fetch its catalog.")
        case .vscode:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://code.visualstudio.com/docs/agent-customization/agent-plugins"), versionNote: "Version and profile metadata are not probed in static-only mode.", limitation: "Remote, extension-contributed, and dev-container providers remain explicit gaps unless a readable local manifest exists.", pluginSupport: "Reads chat.pluginLocations and Copilot CLI-installed plugin manifests when local.", marketplaceSupport: "Reads chat.plugins.marketplaces registrations and local marketplace manifests; registered GitHub/URL sources can be refreshed only through explicit catalog opt-in.")
        case .copilot:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-plugin-reference"), versionNote: "Version is not probed in static-only mode.", limitation: "Copilot managed policy and session overrides remain runtime or administrator state.", pluginSupport: "Reads ~/.copilot/installed-plugins and cross-tool plugin manifests without executing them.", marketplaceSupport: "Reads local marketplace.json catalogs when available; registered GitHub/URL refs can be refreshed only through explicit catalog opt-in.")
        case .opencode:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://opencode.ai/docs/plugins/"), versionNote: "Version is not probed in static-only mode.", limitation: "Remote organization and runtime content sources are shown only when explicit local evidence exists.", pluginSupport: "Reads local .opencode/plugins files and plugin package references in opencode.json(c).", marketplaceSupport: "OpenCode documents npm/ecosystem discovery rather than a local marketplace registry; no remote catalog is fetched.")
        case .cowork:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://help.openai.com/en/articles/20001256-plugins-in-codex/"), versionNote: "Version is not probed.", limitation: "Cowork workspace plugin availability and app permissions are not represented by local skill folders.", pluginSupport: "No stable local Cowork plugin manifest is indexed; workspace-managed availability is explicit in the UI limitation.", marketplaceSupport: "The Codex/Cowork plugin directory is remote or workspace-managed; no network catalog fetch is performed.")
        }
    }
}

/// The local, evidence-backed source catalogue. It describes where a client
/// may load static files; it does not claim that the client is installed or
/// that a definition is effective at runtime.
struct ClientSourceRegistry: Sendable {
    func globalPluginSources(home: URL, environment: [String: String]) -> [ClientPluginSource] {
        let configHome = environment["XDG_CONFIG_HOME"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".config", isDirectory: true)
        let codexHome = environment["CODEX_HOME"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".codex", isDirectory: true)
        let copilotHome = environment["COPILOT_HOME"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".copilot", isDirectory: true)
        let claudeHome = environment["CLAUDE_CONFIG_DIR"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".claude", isDirectory: true)
        return [
            ClientPluginSource(url: home.appendingPathComponent(".agents/plugins", isDirectory: true), scope: .global, primaryClient: .codex, compatibleClients: [], kind: .directory, hint: "Codex plugin and marketplace sources", origin: .plugin),
            ClientPluginSource(url: codexHome.appendingPathComponent("plugins/cache", isDirectory: true), scope: .global, primaryClient: .codex, compatibleClients: [], kind: .directory, hint: "Codex client-managed plugin cache", origin: .managed),
            ClientPluginSource(url: codexHome.appendingPathComponent("plugins", isDirectory: true), scope: .global, primaryClient: .codex, compatibleClients: [], kind: .directory, hint: "Codex installed plugin sources", origin: .plugin),
            ClientPluginSource(url: claudeHome.appendingPathComponent("plugins", isDirectory: true), scope: .global, primaryClient: .claude, compatibleClients: [], kind: .directory, hint: "Claude Code plugin sources", origin: .plugin),
            ClientPluginSource(url: copilotHome.appendingPathComponent("installed-plugins", isDirectory: true), scope: .global, primaryClient: .copilot, compatibleClients: [.vscode], kind: .directory, hint: "Copilot CLI installed plugins", origin: .plugin),
            ClientPluginSource(url: configHome.appendingPathComponent("opencode/plugins", isDirectory: true), scope: .global, primaryClient: .opencode, compatibleClients: [], kind: .directory, hint: "OpenCode global plugins", origin: .plugin),
            ClientPluginSource(url: home.appendingPathComponent("Library/Application Support/Code/User/settings.json"), scope: .global, primaryClient: .vscode, compatibleClients: [], kind: .settings, hint: "VS Code plugin settings", origin: .native)
        ]
    }

    func globalMarketplaceFiles(home: URL, environment: [String: String]) -> [(url: URL, client: AgentClient, scope: InventoryScope, hint: String)] {
        let claudeHome = environment["CLAUDE_CONFIG_DIR"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".claude", isDirectory: true)
        return [
            (home.appendingPathComponent(".agents/plugins/marketplace.json"), .codex, .global, "Codex personal marketplace"),
            (claudeHome.appendingPathComponent("plugins/marketplaces", isDirectory: true), .claude, .global, "Claude local marketplace directory")
        ]
    }

    func projectMarketplaceFiles(roots: [URL]) -> [(url: URL, client: AgentClient, hint: String)] {
        roots.flatMap { root in
            [
                (root.appendingPathComponent(".agents/plugins/marketplace.json"), .codex, "Codex workspace marketplace"),
                (root.appendingPathComponent(".claude-plugin/marketplace.json"), .claude, "Claude workspace marketplace"),
                (root.appendingPathComponent(".github/plugin/marketplace.json"), .copilot, "Copilot workspace marketplace"),
                (root.appendingPathComponent(".github/plugins/marketplace.json"), .vscode, "VS Code workspace marketplace")
            ]
        }
    }

    func globalSkillSources(
        home: URL,
        environment: [String: String],
        cloudRoots: [URL],
        includeSystemSources: Bool
    ) -> [ClientSkillSource] {
        let configHome = environment["XDG_CONFIG_HOME"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".config", isDirectory: true)
        let copilotHome = environment["COPILOT_HOME"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".copilot", isDirectory: true)
        let claudeHome = environment["CLAUDE_CONFIG_DIR"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".claude", isDirectory: true)
        let codexHome = environment["CODEX_HOME"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".codex", isDirectory: true)
        let configuredCopilotRoots = (environment["COPILOT_SKILLS_DIRS"] ?? "")
            .split(separator: ":")
            .map { URL(fileURLWithPath: String($0), isDirectory: true) }

        var sources: [ClientSkillSource] = [
            ClientSkillSource(url: copilotHome.appendingPathComponent("skills", isDirectory: true), scope: .global, primaryClient: .copilot, compatibleClients: [.vscode], hint: "Copilot personal skills"),
            ClientSkillSource(url: claudeHome.appendingPathComponent("skills", isDirectory: true), scope: .global, primaryClient: .claude, compatibleClients: [.vscode, .opencode], hint: "Claude personal skills"),
            ClientSkillSource(url: home.appendingPathComponent(".agents/skills", isDirectory: true), scope: .global, primaryClient: .shared, compatibleClients: [.claude, .codex, .copilot, .cursor, .opencode, .vscode], hint: "Shared Agent Skills", origin: .shared),
            ClientSkillSource(url: codexHome.appendingPathComponent("skills", isDirectory: true), scope: .global, primaryClient: .codex, compatibleClients: [], hint: "Codex installer skills", origin: .installer),
            ClientSkillSource(url: home.appendingPathComponent(".cursor/skills", isDirectory: true), scope: .global, primaryClient: .cursor, compatibleClients: [], hint: "Cursor personal skills"),
            ClientSkillSource(url: configHome.appendingPathComponent("opencode/skills", isDirectory: true), scope: .global, primaryClient: .opencode, compatibleClients: [], hint: "OpenCode global skills"),
            ClientSkillSource(url: home.appendingPathComponent("Documents/Cowork/skills", isDirectory: true), scope: .global, primaryClient: .cowork, compatibleClients: [], hint: "Cowork personal skills")
        ]
        sources += configuredCopilotRoots.map {
            ClientSkillSource(url: $0, scope: .global, primaryClient: .copilot, compatibleClients: [.vscode], hint: "Copilot configured skills")
        }
        sources += cloudRoots.map {
            ClientSkillSource(url: $0.appendingPathComponent("Documents/Cowork/skills", isDirectory: true), scope: .global, primaryClient: .cowork, compatibleClients: [], hint: "Cowork cloud skills")
        }
        if includeSystemSources {
            sources.append(ClientSkillSource(url: URL(fileURLWithPath: "/etc/codex/skills", isDirectory: true), scope: .global, primaryClient: .codex, compatibleClients: [], hint: "Codex admin skills", origin: .system))
        }
        return sources
    }

    func projectSkillSources(roots: [URL]) -> [ClientSkillSource] {
        roots.flatMap { ancestor in
            [
                ClientSkillSource(url: ancestor.appendingPathComponent(".codex/skills", isDirectory: true), scope: .workspace, primaryClient: .codex, compatibleClients: [], hint: "Codex workspace skills"),
                ClientSkillSource(url: ancestor.appendingPathComponent(".github/skills", isDirectory: true), scope: .workspace, primaryClient: .copilot, compatibleClients: [.vscode], hint: "GitHub workspace skills"),
                ClientSkillSource(url: ancestor.appendingPathComponent(".claude/skills", isDirectory: true), scope: .workspace, primaryClient: .claude, compatibleClients: [.copilot, .vscode, .opencode], hint: "Claude workspace skills"),
                ClientSkillSource(url: ancestor.appendingPathComponent(".agents/skills", isDirectory: true), scope: .workspace, primaryClient: .shared, compatibleClients: [.claude, .codex, .copilot, .cursor, .opencode, .vscode], hint: "Shared workspace Agent Skills", origin: .shared),
                ClientSkillSource(url: ancestor.appendingPathComponent(".cursor/skills", isDirectory: true), scope: .workspace, primaryClient: .cursor, compatibleClients: [], hint: "Cursor workspace skills"),
                ClientSkillSource(url: ancestor.appendingPathComponent(".opencode/skills", isDirectory: true), scope: .workspace, primaryClient: .opencode, compatibleClients: [], hint: "OpenCode workspace skills"),
                ClientSkillSource(url: ancestor.appendingPathComponent("Cowork/skills", isDirectory: true), scope: .workspace, primaryClient: .cowork, compatibleClients: [], hint: "Cowork workspace skills")
            ]
        }
    }

    func globalMCPConfigSources(home: URL, environment: [String: String], fileManager: FileManager = .default) -> [AgentClient: [URL]] {
        let configHome = environment["XDG_CONFIG_HOME"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".config", isDirectory: true)
        let vscodeUserDirectory = home.appendingPathComponent("Library/Application Support/Code/User", isDirectory: true)
        let vscodeProfilesDirectory = vscodeUserDirectory.appendingPathComponent("profiles", isDirectory: true)
        let vscodeProfileConfigs = ((try? fileManager.contentsOfDirectory(at: vscodeProfilesDirectory, includingPropertiesForKeys: [.isDirectoryKey], options: [.skipsHiddenFiles])) ?? [])
            .filter { (try? $0.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true }
            .map { $0.appendingPathComponent("mcp.json") }
        return [
            .codex: [environment["CODEX_HOME"].map { URL(fileURLWithPath: $0).appendingPathComponent("config.toml") } ?? home.appendingPathComponent(".codex/config.toml")],
            .claude: [environment["CLAUDE_CONFIG_DIR"].map { URL(fileURLWithPath: $0).appendingPathComponent(".claude.json") } ?? home.appendingPathComponent(".claude.json")],
            .cursor: [home.appendingPathComponent(".cursor/mcp.json")],
            .vscode: [vscodeUserDirectory.appendingPathComponent("mcp.json")] + vscodeProfileConfigs,
            .copilot: [environment["COPILOT_HOME"].map { URL(fileURLWithPath: $0).appendingPathComponent("mcp-config.json") } ?? home.appendingPathComponent(".copilot/mcp-config.json")],
            .opencode: [
                configHome.appendingPathComponent("opencode/opencode.json"),
                configHome.appendingPathComponent("opencode/opencode.jsonc")
            ] + (environment["OPENCODE_CONFIG"].map { [URL(fileURLWithPath: $0)] } ?? []),
            .cowork: []
        ]
    }

    func projectMCPConfigPaths(for client: AgentClient) -> [String] {
        switch client {
        case .shared: []
        case .codex: [".codex/config.toml"]
        case .claude: [".mcp.json"]
        case .cursor: [".cursor/mcp.json"]
        case .vscode: [".vscode/mcp.json"]
        case .copilot: [".mcp.json", ".github/mcp.json"]
        case .opencode: ["opencode.json", "opencode.jsonc"]
        case .cowork: []
        }
    }
}
