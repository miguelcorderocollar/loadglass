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
        case .codex:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://developers.openai.com/codex/mcp"), versionNote: "Version is not probed in static-only mode.", limitation: "Codex project trust and runtime approval state are not readable from the normalized snapshot.")
        case .claude:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://docs.anthropic.com/en/docs/claude-code/mcp"), versionNote: "Version is not probed in static-only mode.", limitation: "Claude approval, connector, and plugin state require client-specific metadata that is not always local.")
        case .cursor:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://docs.cursor.com/context/mcp"), versionNote: "Version is not probed in static-only mode.", limitation: "Cursor editor/CLI runtime behavior and built-in providers are not inferred from static files.")
        case .vscode:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://code.visualstudio.com/docs/copilot/chat/mcp-servers"), versionNote: "Version and profile metadata are not probed in static-only mode.", limitation: "Remote, extension-contributed, and dev-container providers remain explicit gaps unless a readable local manifest exists.")
        case .copilot:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://docs.github.com/en/copilot/customizing-copilot/extending-copilot-chat-with-mcp"), versionNote: "Version is not probed in static-only mode.", limitation: "Copilot managed policy, session overrides, and installed plugin registries are not inferred.")
        case .opencode:
            StaticClientProfile(client: client, documentationURL: URL(string: "https://opencode.ai/docs/mcp/"), versionNote: "Version is not probed in static-only mode.", limitation: "Remote organization and runtime content sources are shown only when explicit local evidence exists.")
        case .cowork:
            StaticClientProfile(client: client, documentationURL: nil, versionNote: "Version is not probed.", limitation: "Cowork skills are read only from standard or explicitly authorized folders; no runtime provider is inferred.")
        }
    }
}

/// The local, evidence-backed source catalogue. It describes where a client
/// may load static files; it does not claim that the client is installed or
/// that a definition is effective at runtime.
struct ClientSourceRegistry: Sendable {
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
            ClientSkillSource(url: home.appendingPathComponent(".agents/skills", isDirectory: true), scope: .global, primaryClient: .codex, compatibleClients: [.copilot, .vscode, .cursor, .opencode], hint: "Shared Agent Skills"),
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
                ClientSkillSource(url: ancestor.appendingPathComponent(".github/skills", isDirectory: true), scope: .workspace, primaryClient: .copilot, compatibleClients: [.vscode], hint: "GitHub project skills"),
                ClientSkillSource(url: ancestor.appendingPathComponent(".claude/skills", isDirectory: true), scope: .workspace, primaryClient: .claude, compatibleClients: [.copilot, .vscode, .opencode], hint: "Claude project skills"),
                ClientSkillSource(url: ancestor.appendingPathComponent(".agents/skills", isDirectory: true), scope: .workspace, primaryClient: .codex, compatibleClients: [.copilot, .vscode, .cursor, .opencode], hint: "Shared project Agent Skills"),
                ClientSkillSource(url: ancestor.appendingPathComponent(".cursor/skills", isDirectory: true), scope: .workspace, primaryClient: .cursor, compatibleClients: [], hint: "Cursor project skills"),
                ClientSkillSource(url: ancestor.appendingPathComponent(".opencode/skills", isDirectory: true), scope: .workspace, primaryClient: .opencode, compatibleClients: [], hint: "OpenCode project skills"),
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
