import Foundation
import Testing
@testable import SkillsMCPVisualizer

private final class ScanProgressRecorder: @unchecked Sendable {
    private let lock = NSLock()
    private var recorded: [InventoryScanProgress] = []

    func append(_ progress: InventoryScanProgress) {
        lock.lock()
        recorded.append(progress)
        lock.unlock()
    }

    var values: [InventoryScanProgress] {
        lock.lock()
        defer { lock.unlock() }
        return recorded
    }
}

private final class ScanProgressGate: @unchecked Sendable {
    private let semaphore = DispatchSemaphore(value: 0)

    func signal() {
        semaphore.signal()
    }

    func wait() {
        semaphore.wait()
    }
}

@Test func snapshotCountsUseUniqueNames() {
    let skills = [
        SkillItem(name: "release-notes", summary: "A", primaryClient: .codex, compatibleClients: [.cursor, .opencode], scope: .global, path: "/tmp/one/SKILL.md"),
        SkillItem(name: "release-notes", summary: "B", primaryClient: .cursor, scope: .workspace, path: "/tmp/two/SKILL.md"),
        SkillItem(name: "diagram", summary: "C", primaryClient: .claude, scope: .global, path: "/tmp/three/SKILL.md")
    ]
    let mcps = [
        MCPItem(name: "github", client: .codex, scope: .global, transport: .stdio, endpoint: "github-mcp", path: "/tmp/config.toml"),
        MCPItem(name: "github", client: .cursor, scope: .workspace, transport: .http, endpoint: "https://example.test", path: "/tmp/mcp.json")
    ]
    let snapshot = InventorySnapshot(scannedAt: .now, skills: skills, mcps: mcps, diagnostics: [], scannedSources: 4)

    #expect(snapshot.uniqueSkillCount == 2)
    #expect(snapshot.uniqueMCPCount == 1)
    #expect(snapshot.activeClients == [.claude, .codex, .cursor])
}

@Test func snapshotActiveClientsIgnoreCompatibilityOnlyEvidence() {
    let snapshot = InventorySnapshot(
        scannedAt: .now,
        skills: [
            SkillItem(
                name: "shared",
                summary: "Shared skill",
                primaryClient: .codex,
                compatibleClients: [.cowork, .cursor],
                scope: .global,
                path: "/tmp/shared/SKILL.md"
            )
        ],
        mcps: [],
        diagnostics: [],
        scannedSources: 1
    )

    #expect(snapshot.activeClients == [.codex])
}

@Test func skillSeparatesPrimaryAndCompatibleClients() {
    let skill = SkillItem(
        name: "release-notes",
        summary: "Writes release notes",
        primaryClient: .codex,
        compatibleClients: [.cursor, .codex, .cursor, .opencode],
        scope: .global,
        path: "/tmp/release-notes/SKILL.md"
    )

    #expect(skill.primaryClient == .codex)
    #expect(skill.compatibleClients == [.cursor, .opencode])
    #expect(skill.supports(.codex))
    #expect(skill.supports(.cursor))
    #expect(!skill.supports(.claude))
}

@Test func sharedSkillIdentityDoesNotFabricateClientOwnership() {
    let skill = SkillItem(
        name: "shared",
        summary: "Shared skill",
        primaryClient: .shared,
        compatibleClients: [.claude, .codex, .copilot, .cursor, .opencode, .vscode],
        scope: .global,
        origin: .shared,
        path: "/tmp/.agents/skills/shared/SKILL.md"
    )

    #expect(skill.primaryClient == .shared)
    #expect(skill.compatibleClients.count == 6)
    #expect(!AgentClient.allCases.contains(.shared))
    #expect(!skill.supports(.cowork))
}

@Test func coworkIsAFirstClassInventoryClient() {
    #expect(AgentClient.allCases.contains(.cowork))
    #expect(AgentClient.cowork.symbolName == "sparkles")
}

@Test func workspacePersistenceDefaultsOlderRecordsToAllClients() throws {
    let workspace = Workspace(name: "Fixture", path: "/fixture/workspace", enabledClients: [.cursor])
    let encoder = JSONEncoder()
    let decoder = JSONDecoder()
    let current = try encoder.encode(workspace)
    let currentObject = try #require(JSONSerialization.jsonObject(with: current) as? [String: Any])
    var legacyObject = currentObject
    legacyObject.removeValue(forKey: "enabledClients")
    let legacy = try JSONSerialization.data(withJSONObject: legacyObject)
    let restoredLegacy = try decoder.decode(Workspace.self, from: legacy)
    let restoredCurrent = try decoder.decode(Workspace.self, from: current)

    #expect(restoredLegacy.enabledClients == Set(AgentClient.allCases))
    #expect(restoredCurrent.enabledClients == [.cursor])
}

@Test func scannerHonorsWorkspaceClientEnablement() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-workspace-filter-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }
    let home = root.appendingPathComponent("home", isDirectory: true)
    let workspaceRoot = root.appendingPathComponent("workspace", isDirectory: true)
    let cursorDirectory = workspaceRoot.appendingPathComponent(".cursor", isDirectory: true)
    try fileManager.createDirectory(at: cursorDirectory, withIntermediateDirectories: true)
    try Data("{\"mcpServers\":{\"fixture\":{\"command\":\"cursor-server\"}}}".utf8)
        .write(to: cursorDirectory.appendingPathComponent("mcp.json"))

    let scanner = InventoryScanner(homeDirectory: home, environment: [:], includeSystemSources: false)
    let disabledSnapshot = try scanner.scan(workspaces: [Workspace(path: workspaceRoot.path, enabledClients: [.codex])])
    let enabledSnapshot = try scanner.scan(workspaces: [Workspace(path: workspaceRoot.path, enabledClients: [.cursor])])

    #expect(!disabledSnapshot.mcps.contains { $0.client == .cursor })
    #expect(enabledSnapshot.mcps.contains { $0.client == .cursor && $0.name == "fixture" })
}

@Test func scannerCollapsesDuplicateWorkspaceTargetsAndMCPOccurrences() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-duplicate-workspace-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }
    let workspace = root.appendingPathComponent("workspace", isDirectory: true)
    let cursorDirectory = workspace.appendingPathComponent(".cursor", isDirectory: true)
    try fileManager.createDirectory(at: cursorDirectory, withIntermediateDirectories: true)
    try Data("{\"mcpServers\":{\"fixture\":{\"url\":\"https://example.test/mcp\"}}}".utf8)
        .write(to: cursorDirectory.appendingPathComponent("mcp.json"))

    let duplicateTargets = [Workspace(path: workspace.path), Workspace(path: workspace.path)]
    let snapshot = try InventoryScanner(homeDirectory: root, environment: [:], includeSystemSources: false)
        .scan(workspaces: duplicateTargets)

    #expect(snapshot.mcps.filter { $0.name == "fixture" && $0.client == .cursor }.count == 1)
}

@Test func scannerDiscoversWorkspaceSkillsFromDeveloperRoot() throws {
    let fileManager = FileManager.default
    let developerRoot = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-developer-\(UUID().uuidString)", isDirectory: true)
    let repository = developerRoot.appendingPathComponent("personal/scorm-testing", isDirectory: true)
    let skillsDirectory = repository.appendingPathComponent(".agents/skills/scorm-development", isDirectory: true)
    defer { try? fileManager.removeItem(at: developerRoot) }

    try fileManager.createDirectory(at: repository.appendingPathComponent(".git", isDirectory: true), withIntermediateDirectories: true)
    try fileManager.createDirectory(at: skillsDirectory, withIntermediateDirectories: true)
    try Data("---\nname: scorm-development\ndescription: Build SCORM courses\n---\n".utf8)
        .write(to: skillsDirectory.appendingPathComponent("SKILL.md"))

    let snapshot = try InventoryScanner(
        homeDirectory: developerRoot.appendingPathComponent("home", isDirectory: true),
        environment: [:],
        includeSystemSources: false
    ).scan(workspaces: [], developerRoot: developerRoot)

    let skill = try #require(snapshot.skills.first { $0.name == "scorm-development" })
    #expect(skill.scope == .workspace)
    #expect(skill.workspaceName == "scorm-testing")
    #expect(skill.path.hasSuffix("/personal/scorm-testing/.agents/skills/scorm-development/SKILL.md"))
}

@Test func skillPreviewIsBoundedAndRedactsRecognizableSecrets() throws {
    let result = SkillPreviewLoader.redact("token=literal-secret\nAuthorization: Bearer literal-token\nsk-live-secret")

    #expect(!result.text.contains("literal-secret"))
    #expect(!result.text.contains("literal-token"))
    #expect(!result.text.contains("sk-live-secret"))
    #expect(result.count > 0)
}

@Test func parsesMultilineYAMLDescriptions() {
    let foldedMetadata = InventoryParser().parseSkillMetadata("""
    ---
    name: svgl-logo-fetch
    description: >-
      Fetches real tech company and product brand logos as SVG from the SVGL API
      (svgl.app), including names such as Figma | Stripe | GitHub.
    cowork:
      category: custom
    ---
    """)

    let literalMetadata = InventoryParser().parseSkillMetadata("""
    ---
    name: multiline
    description: |
      A description with
      multiple lines.
    ---
    """)

    #expect(foldedMetadata.name == "svgl-logo-fetch")
    #expect(foldedMetadata.description == "Fetches real tech company and product brand logos as SVG from the SVGL API (svgl.app), including names such as Figma | Stripe | GitHub.")
    #expect(literalMetadata.description == "A description with multiple lines.")
}

@Test func parserReturnsTypedDiagnosticsForMalformedInputs() {
    let parser = InventoryParser()
    let invalidSkill = parser.parseSkillMetadataResult("---\nname: missing-description\n---")
    let invalidJSON = parser.parseMCPConfiguration(
        "{\"mcpServers\":",
        client: .cursor,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/mcp.json",
        origin: .native
    )
    let invalidTOML = parser.parseMCPConfiguration(
        "[mcp_servers.fixture\ncommand = \"fixture-server\"",
        client: .codex,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/config.toml",
        origin: .native
    )

    #expect(invalidSkill.issues.map(\.code) == ["skill.frontmatter.invalid"])
    #expect(invalidJSON.value.isEmpty)
    #expect(invalidJSON.issues.map(\.code) == ["mcp.json.invalid"])
    #expect(invalidTOML.value.isEmpty)
    #expect(invalidTOML.issues.map(\.code) == ["mcp.toml.no_servers"])
    #expect(!invalidJSON.issues.map(\.message).joined().contains("fixture-server"))
}

@Test func clientSchemaFixturesNormalizeAcrossSixFamilies() {
    let parser = InventoryParser()
    let clients: [(AgentClient, String, String)] = [
        (.codex, "[mcp_servers.fixture]\ncommand = \"fixture-server\"", "/fixture/config.toml"),
        (.claude, "{\"mcpServers\":{\"fixture\":{\"command\":\"fixture-server\"}}}", "/fixture/mcp.json"),
        (.cursor, "{\"mcpServers\":{\"fixture\":{\"url\":\"https://example.test/mcp\"}}}", "/fixture/mcp.json"),
        (.vscode, "{\"servers\":{\"fixture\":{\"type\":\"sse\",\"url\":\"https://example.test/events\"}}}", "/fixture/mcp.json"),
        (.copilot, "{\"mcpServers\":{\"fixture\":{\"command\":\"fixture-server\",\"enabled\":false}}}", "/fixture/mcp.json"),
        (.opencode, "{\"mcp\":{\"fixture\":{\"type\":\"remote\",\"url\":\"https://example.test/mcp\"}}}", "/fixture/mcp.json")
    ]

    for (client, text, path) in clients {
        let result = parser.parseMCPConfiguration(text, client: client, scope: .global, workspaceName: nil, path: path, origin: .native)
        #expect(result.issues.isEmpty)
        #expect(result.value.count == 1)
        #expect(result.value.first?.client == client)
        #expect(result.value.first?.name == "fixture")
    }
}

@Test func parserReportsClientSpecificSchemaDiagnostics() {
    let parser = InventoryParser()
    let result = parser.parseMCPConfiguration(
        "{\"servers\":{\"fixture\":{\"command\":\"fixture-server\"}}}",
        client: .cursor,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/mcp.json",
        origin: .native
    )

    #expect(result.value.count == 1)
    #expect(result.issues.map(\.code) == ["mcp.cursor.schema.missing_mcpServers"])
}

@Test func clientAdaptersReportTransportAndEndpointLoadability() {
    let registry = ClientAdapterRegistry()
    #expect(registry.adapter(for: .cursor).expectedJSONContainer == "mcpServers")
    #expect(!registry.adapter(for: .cursor).supportedTransports.contains(.webSocket))

    let parser = InventoryParser()
    let unsupported = parser.parseMCPConfiguration(
        "{\"mcpServers\":{\"fixture\":{\"type\":\"ws\",\"url\":\"wss://example.test/mcp\"}}}",
        client: .cursor,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/mcp.json",
        origin: .native
    )
    let missingEndpoint = parser.parseMCPConfiguration(
        "{\"mcpServers\":{\"fixture\":{\"type\":\"http\"}}}",
        client: .cursor,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/mcp.json",
        origin: .native
    )

    #expect(unsupported.issues.map(\.code) == ["mcp.cursor.schema.transport_unsupported"])
    #expect(missingEndpoint.issues.map(\.code) == ["mcp.cursor.schema.invalid_endpoint"])
    #expect(missingEndpoint.value.first?.status == .invalid)
}

@Test func resolverFiltersDefinitionsTheAdapterCannotLoad() {
    let invalid = MCPItem(name: "fixture", client: .cursor, scope: .global, status: .invalid, transport: .http, endpoint: "No command or URL", path: "/fixture/mcp.json")
    let unsupported = MCPItem(name: "remote", client: .cursor, scope: .global, transport: .webSocket, endpoint: "wss://example.test/mcp", path: "/fixture/mcp.json")

    let results = InventoryResolver().resolveMCP(
        [invalid, unsupported],
        in: ResolutionContext(client: .cursor)
    )

    #expect(results.first(where: { $0.item.id == invalid.id })?.state == .invalid)
    #expect(results.first(where: { $0.item.id == unsupported.id })?.state == .unknown)
    #expect(results.first(where: { $0.item.id == unsupported.id })?.evidence.first?.contains("cannot confirm") == true)
}

@Test func clientSourceRegistryCoversSupportedFamiliesAndOverrides() throws {
    let registry = ClientSourceRegistry()
    let home = URL(fileURLWithPath: "/fixture/home", isDirectory: true)
    let environment = [
        "CODEX_HOME": "/fixture/codex",
        "CLAUDE_CONFIG_DIR": "/fixture/claude",
        "COPILOT_HOME": "/fixture/copilot",
        "XDG_CONFIG_HOME": "/fixture/config",
        "OPENCODE_CONFIG": "/fixture/custom-opencode.json"
    ]
    let supported: Set<AgentClient> = [.codex, .claude, .cursor, .vscode, .copilot, .opencode]
    let mcpSources = registry.globalMCPConfigSources(home: home, environment: environment)

    #expect(Set(mcpSources.keys) == supported.union([.cowork]))
    #expect(mcpSources[.codex]?.first?.path == "/fixture/codex/config.toml")
    #expect(mcpSources[.claude]?.first?.path == "/fixture/claude/.claude.json")
    #expect(mcpSources[.copilot]?.first?.path == "/fixture/copilot/mcp-config.json")
    #expect(mcpSources[.opencode]?.last?.path == "/fixture/custom-opencode.json")

    let projectSources = registry.projectSkillSources(roots: [URL(fileURLWithPath: "/fixture/repo", isDirectory: true)])
    #expect(Set(projectSources.map(\.primaryClient)) == Set([AgentClient.shared, .codex, .claude, .cursor, .copilot, .opencode, .cowork]))
    #expect(registry.projectMCPConfigPaths(for: .copilot) == [".mcp.json", ".github/mcp.json"])
    #expect(registry.projectMCPConfigPaths(for: .cowork).isEmpty)

    let profileHome = FileManager.default.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-vscode-profile-\(UUID().uuidString)", isDirectory: true)
    defer { try? FileManager.default.removeItem(at: profileHome) }
    let profileDirectory = profileHome.appendingPathComponent("Library/Application Support/Code/User/profiles/profile-one", isDirectory: true)
    try FileManager.default.createDirectory(at: profileDirectory, withIntermediateDirectories: true)
    let profileSources = registry.globalMCPConfigSources(home: profileHome, environment: [:], fileManager: .default)[.vscode] ?? []
    #expect(profileSources.contains { $0.path.hasSuffix("profiles/profile-one/mcp.json") })
}

@Test func scannerPreservesOpenCodeLayerOrderForResolution() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-opencode-(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }
    let globalDirectory = root.appendingPathComponent(".config/opencode", isDirectory: true)
    try fileManager.createDirectory(at: globalDirectory, withIntermediateDirectories: true)
    let globalURL = globalDirectory.appendingPathComponent("opencode.json")
    let customURL = root.appendingPathComponent("custom-opencode.json")
    try Data("{\"mcp\":{\"fixture\":{\"command\":\"global-server\"}}}".utf8).write(to: globalURL)
    try Data("{\"mcp\":{\"fixture\":{\"url\":\"https://custom.example/mcp\"}}}".utf8).write(to: customURL)

    let snapshot = try InventoryScanner(
        homeDirectory: root,
        environment: ["OPENCODE_CONFIG": customURL.path],
        includeSystemSources: false
    ).scan(workspaces: [])
    let occurrences = snapshot.mcps.filter { $0.client == .opencode && $0.name == "fixture" }
    let merged = InventoryResolver().resolveOpenCodeMCP(occurrences, in: ResolutionContext(client: .opencode))

    #expect(occurrences.count == 2)
    #expect(occurrences.map(\.sourcePrecedence).sorted() == [0, 2])
    #expect(merged.first?.item.endpoint == "https://custom.example/mcp")
    #expect(merged.first?.fieldEvidence.contains { $0.field == "Endpoint" && $0.sourcePath == customURL.path } == true)
}

@Test func scannerReportsBoundedSourceProgress() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-progress-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }
    let cursorDirectory = root.appendingPathComponent(".cursor", isDirectory: true)
    try fileManager.createDirectory(at: cursorDirectory, withIntermediateDirectories: true)
    try Data("{\"mcpServers\":{\"fixture\":{\"command\":\"fixture-server\"}}}".utf8).write(to: cursorDirectory.appendingPathComponent("mcp.json"))
    let recorder = ScanProgressRecorder()

    let snapshot = try InventoryScanner(homeDirectory: root, environment: [:], includeSystemSources: false).scan(workspaces: [], progress: recorder.append)
    let values = recorder.values

    #expect(snapshot.mcps.contains { $0.name == "fixture" })
    #expect(values.first?.completedSources == 0)
    #expect(values.last?.completedSources == values.last?.totalSources)
    #expect(values.last?.fractionComplete == 1)
    #expect(values.contains { $0.currentSource.contains("MCP") })
}

@Test func scannerReportsProgressWithinLargeSkillSource() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-detail-progress-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }
    let skillsRoot = root.appendingPathComponent(".config/opencode/skills", isDirectory: true)
    try fileManager.createDirectory(at: skillsRoot, withIntermediateDirectories: true)
    for index in 0..<3 {
        let skillDirectory = skillsRoot.appendingPathComponent("fixture-\(index)", isDirectory: true)
        try fileManager.createDirectory(at: skillDirectory, withIntermediateDirectories: true)
        try Data("---\nname: fixture-\(index)\ndescription: Progress fixture\n---\n".utf8)
            .write(to: skillDirectory.appendingPathComponent("SKILL.md"))
    }
    let recorder = ScanProgressRecorder()

    _ = try InventoryScanner(homeDirectory: root, environment: [:], includeSystemSources: false)
        .scan(workspaces: [], progress: recorder.append)

    #expect(recorder.values.contains {
        $0.currentSource == "OpenCode global skills" && $0.totalItems == 3 && $0.completedItems == 2
    })
}

@Test func scannerHonorsCancellationDuringSourceRead() async throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-cancellation-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }
    let skillsRoot = root.appendingPathComponent(".agents/skills", isDirectory: true)
    try fileManager.createDirectory(at: skillsRoot, withIntermediateDirectories: true)
    for index in 0..<600 {
        let skillDirectory = skillsRoot.appendingPathComponent("fixture-\(index)", isDirectory: true)
        try fileManager.createDirectory(at: skillDirectory, withIntermediateDirectories: true)
        try Data("---\nname: fixture-\(index)\ndescription: Cancellation fixture\n---\n".utf8)
            .write(to: skillDirectory.appendingPathComponent("SKILL.md"))
    }

    let gate = ScanProgressGate()
    let scanner = InventoryScanner(homeDirectory: root, environment: [:], includeSystemSources: false)
    let task = Task {
        try scanner.scan(workspaces: [], progress: { progress in
            if progress.completedSources == 0 { gate.signal() }
        })
    }
    gate.wait()
    task.cancel()

    do {
        _ = try await task.value
        Issue.record("Expected the scanner task to honor cancellation during source processing")
    } catch is CancellationError {
        // Expected: the scanner checks cancellation between bounded entries.
    }
}

@Test func skillsLockParserRetainsSafeProvenanceAndRedactsCanaries() {
    let result = SkillsLockParser().parse("""
    {
      "version": 3,
      "skills": {
        "release-notes": {
          "source": "example/repo",
          "sourceUrl": "https://example.test/skills?token=lock-secret&ref=main",
          "sourceType": "github",
          "ref": "v1.2.3",
          "computedHash": "abc123",
          "skillPath": "skills/release-notes",
          "plugin": "release-plugin"
        }
      }
    }
    """, lockfilePath: "/fixture/.agents/skills-lock.json")

    let provenance = result.value["release-notes"]
    #expect(result.issues.isEmpty)
    #expect(provenance?.source == "example/repo")
    #expect(provenance?.sourceURL == "https://example.test/skills?token=…&ref=…")
    #expect(provenance?.contentHash == "abc123")
    #expect(provenance?.pluginName == "release-plugin")
    #expect(!String(describing: provenance).contains("lock-secret"))
}

@Test func scannerJoinsSkillsLockProvenanceWithoutMakingItAuthoritative() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-lock-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }
    let skillDirectory = root.appendingPathComponent(".agents/skills/release-notes", isDirectory: true)
    try fileManager.createDirectory(at: skillDirectory, withIntermediateDirectories: true)
    try Data("""
    ---
    name: release-notes
    description: Writes release notes
    ---
    """.utf8).write(to: skillDirectory.appendingPathComponent("SKILL.md"))
    try Data("""
    {"skills":{"release-notes":{"source":"example/repo","computedHash":"abc123"}}}
    """.utf8).write(to: root.appendingPathComponent(".agents/skills-lock.json"))

    let snapshot = try InventoryScanner(homeDirectory: root, environment: [:], includeSystemSources: false).scan(workspaces: [])
    let skill = snapshot.skills.first { $0.name == "release-notes" }
    #expect(skill?.lockfileProvenance?.source == "example/repo")
    #expect(skill?.status == .available)
}

@Test func scannerReparsesSourcesWhenCachedContentChanges() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-reuse-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }
    let cursorDirectory = root.appendingPathComponent(".cursor", isDirectory: true)
    try fileManager.createDirectory(at: cursorDirectory, withIntermediateDirectories: true)
    let configURL = cursorDirectory.appendingPathComponent("mcp.json")
    try Data("{\"mcpServers\":{\"fixture\":{\"command\":\"first-server\"}}}".utf8).write(to: configURL)

    let scanner = InventoryScanner(homeDirectory: root, environment: [:], includeSystemSources: false)
    let firstSnapshot = try scanner.scan(workspaces: [])
    let cacheURL = root.appendingPathComponent("inventory-cache.json")
    let repository = InventoryCacheRepository(cacheURL: cacheURL)
    try repository.save(snapshot: firstSnapshot, lastScanDuration: nil)
    guard let cachedState = repository.load() else {
        Issue.record("Expected the fixture cache to load")
        return
    }
    let reusableMCPs = InventoryCacheReuse(state: cachedState, invalidatedPaths: []).mcps(for: configURL.path, fileManager: fileManager)
    #expect(reusableMCPs?.first?.endpoint == "first-server")
    let invalidatedReuse = InventoryCacheReuse(state: cachedState, invalidatedPaths: [cursorDirectory.path])
    #expect(invalidatedReuse.mcps(for: configURL.path, fileManager: fileManager) == nil)

    try Data("{\"mcpServers\":{\"fixture\":{\"command\":\"second-server\"}}}".utf8).write(to: configURL)
    let secondSnapshot = try scanner.scan(workspaces: [], cache: cachedState)

    #expect(secondSnapshot.mcps.first(where: { $0.name == "fixture" })?.endpoint == "second-server")
}

@Test func redactsMCPSecretsAndKeepsSafeKeyEvidence() {
    let parser = InventoryParser()
    let item = parser.makeMCPItem(
        name: "remote",
        configuration: [
            "type": "http",
            "url": "https://mcp.example.test/stream?token=literal-secret&region=eu",
            "headers": ["Authorization": "Bearer literal-secret", "X-Region": "eu"],
            "env": ["API_TOKEN": "literal-secret"]
        ],
        client: .cursor,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/mcp.json"
    )

    #expect(!item.endpoint.contains("literal-secret"))
    #expect(item.endpoint.contains("token=…"))
    #expect(item.queryKeys == ["region", "token"])
    #expect(item.environmentKeys == ["API_TOKEN"])
    #expect(item.headerKeys == ["Authorization", "X-Region"])
    #expect(item.hasSecretRisk)
}

@Test func redactsFlagValuePairsWithoutDroppingCommandShape() {
    let parser = InventoryParser()
    let redacted = parser.redactArguments(["server", "--api-key", "literal-secret", "--region=eu"])

    #expect(redacted == ["server", "--api-key", "••••••", "--region=eu"])
    #expect(!redacted.joined(separator: " ").contains("literal-secret"))
}

@Test func scannerUsesIsolatedHomeAndEnvironmentOverrides() throws {
    let fileManager = FileManager.default
    let fixtureRoot = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-fixture-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: fixtureRoot) }

    let copilotHome = fixtureRoot.appendingPathComponent("custom-copilot", isDirectory: true)
    let skillDirectory = copilotHome.appendingPathComponent("skills/release-notes", isDirectory: true)
    try fileManager.createDirectory(at: skillDirectory, withIntermediateDirectories: true)
    try Data("""
    ---
    name: release-notes
    description: Writes release notes
    ---
    """.utf8).write(to: skillDirectory.appendingPathComponent("SKILL.md"))
    let aliasDirectory = copilotHome.appendingPathComponent("skills/release-notes-alias", isDirectory: true)
    try fileManager.createSymbolicLink(at: aliasDirectory, withDestinationURL: skillDirectory)
    let outsideDirectory = fixtureRoot.appendingPathComponent("outside-skill", isDirectory: true)
    try fileManager.createDirectory(at: outsideDirectory, withIntermediateDirectories: true)
    try Data("""
    ---
    name: escaping-skill
    description: Must not be read through an escaping link
    ---
    """.utf8).write(to: outsideDirectory.appendingPathComponent("SKILL.md"))
    let escapingDirectory = copilotHome.appendingPathComponent("skills/escaping-skill", isDirectory: true)
    try fileManager.createSymbolicLink(at: escapingDirectory, withDestinationURL: outsideDirectory)

    let cursorDirectory = fixtureRoot.appendingPathComponent(".cursor", isDirectory: true)
    try fileManager.createDirectory(at: cursorDirectory, withIntermediateDirectories: true)
    try Data("""
    {
      // JSONC comments are accepted by the static scanner.
      "mcpServers": {
        "fixture": { "command": "fixture-server", "args": ["--token", "literal-secret"] }
      }
    }
    """.utf8).write(to: cursorDirectory.appendingPathComponent("mcp.json"))

    let worktree = fixtureRoot.appendingPathComponent("worktree", isDirectory: true)
    let nestedWorkspace = worktree.appendingPathComponent("Sources/Feature", isDirectory: true)
    let ancestorSkillDirectory = worktree.appendingPathComponent(".github/skills/ancestor-skill", isDirectory: true)
    try fileManager.createDirectory(at: nestedWorkspace, withIntermediateDirectories: true)
    try fileManager.createDirectory(at: worktree.appendingPathComponent(".git"), withIntermediateDirectories: true)
    try fileManager.createDirectory(at: ancestorSkillDirectory, withIntermediateDirectories: true)
    try Data("""
    ---
    name: ancestor-skill
    description: Comes from the worktree boundary
    ---
    """.utf8).write(to: ancestorSkillDirectory.appendingPathComponent("SKILL.md"))

    let scanner = InventoryScanner(
        homeDirectory: fixtureRoot,
        environment: ["COPILOT_HOME": copilotHome.path],
        includeSystemSources: false
    )
    let snapshot = try scanner.scan(workspaces: [Workspace(path: nestedWorkspace.path)])

    #expect(snapshot.skills.contains { $0.name == "release-notes" && $0.primaryClient == .copilot })
    #expect(snapshot.skills.filter { $0.name == "release-notes" }.count == 2)
    #expect(snapshot.skills.contains { $0.isSymlink && $0.canonicalPath == skillDirectory.appendingPathComponent("SKILL.md").path })
    #expect(snapshot.diagnostics.contains { $0.message.contains("escapes the approved source root") })
    #expect(snapshot.skills.contains { $0.name == "ancestor-skill" && $0.scope == .workspace })
    #expect(snapshot.mcps.count == 1)
    #expect(snapshot.mcps[0].endpoint == "fixture-server --token ••••••")
    #expect(snapshot.diagnostics.count == 1)
}

@Test func resolverExplainsWorkspacePrecedenceDeterministically() {
    let global = MCPItem(name: "github", client: .cursor, scope: .global, transport: .stdio, endpoint: "github", path: "/home/.cursor/mcp.json")
    let workspace = MCPItem(name: "github", client: .cursor, scope: .workspace, transport: .stdio, endpoint: "github-local", path: "/repo/.cursor/mcp.json", workspaceName: "repo")
    let otherWorkspace = MCPItem(name: "github", client: .cursor, scope: .workspace, transport: .stdio, endpoint: "github-other", path: "/other/.cursor/mcp.json", workspaceName: "other")

    let results = InventoryResolver().resolveMCP(
        [global, workspace, otherWorkspace],
        in: ResolutionContext(client: .cursor, workspaceName: "repo")
    )

    #expect(results.count == 2)
    #expect(results.first?.item.id == workspace.id)
    #expect(results.first?.state == .effective)
    #expect(results.last?.item.id == global.id)
    #expect(results.last?.state == .shadowed)
    #expect(results.last?.evidence.joined(separator: " ").contains("github") == true)
}

@Test func openCodeResolutionMergesFieldsWithLayerEvidence() {
    let global = MCPItem(
        name: "github",
        client: .opencode,
        scope: .global,
        transport: .stdio,
        endpoint: "github-server",
        path: "/home/.config/opencode/opencode.json",
        environmentKeys: ["GITHUB_TOKEN"],
        sourcePrecedence: 0
    )
    let custom = MCPItem(
        name: "github",
        client: .opencode,
        scope: .global,
        transport: .http,
        endpoint: "https://example.test/mcp?token=…",
        path: "/fixture/custom-opencode.json",
        queryKeys: ["token"],
        hasSecretRisk: true,
        sourcePrecedence: 2
    )
    let workspace = MCPItem(
        name: "github",
        client: .opencode,
        scope: .workspace,
        transport: .http,
        endpoint: "https://workspace.test/mcp",
        path: "/repo/opencode.json",
        workspaceName: "repo",
        sourcePrecedence: 100
    )

    let merged = InventoryResolver().resolveOpenCodeMCP(
        [global, custom, workspace],
        in: ResolutionContext(client: .opencode, workspaceName: "repo")
    )

    #expect(merged.count == 1)
    #expect(merged.first?.layers.map(\.path) == [global.path, custom.path, workspace.path])
    #expect(merged.first?.item.endpoint == workspace.endpoint)
    #expect(merged.first?.item.environmentKeys == ["GITHUB_TOKEN"])
    #expect(merged.first?.item.queryKeys == ["token"])
    #expect(merged.first?.fieldEvidence.contains { $0.field == "Endpoint" && $0.sourcePath == workspace.path } == true)
    #expect(merged.first?.fieldEvidence.contains { $0.field == "Query keys" && $0.sourcePath == custom.path } == true)
}

@Test func pluginAndMarketplaceParsersRetainSafeEvidence() throws {
    let parser = InventoryParser()
    let manifest = parser.parsePluginManifest(
        """
        {
          "name": "fixture-plugin",
          "description": "Review token=literal-secret safely",
          "version": "1.2.3",
          "mcpServers": ".mcp.json",
          "skills": "skills"
        }
        """,
        client: .codex,
        scope: .global,
        workspaceName: nil,
        pluginRoot: "/fixture/plugin",
        manifestPath: "/fixture/plugin/.codex-plugin/plugin.json"
    )
    #expect(manifest.issues.isEmpty)
    #expect(manifest.value?.name == "fixture-plugin")
    #expect(manifest.value?.version == "1.2.3")
    #expect(manifest.value?.capabilities == [.mcpServers, .skills])
    #expect(manifest.value?.summary.contains("literal-secret") == false)

    let marketplace = parser.parseMarketplace(
        """
        {
          "name": "fixture-marketplace",
          "owner": {"name": "Fixture Team"},
          "plugins": [
            {"name": "fixture-plugin", "source": "./plugins/fixture-plugin", "version": "1.2.3"},
            {"name": "remote-plugin", "source": {"source": "npm", "package": "@fixture/remote"}}
          ]
        }
        """,
        client: .codex,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/.agents/plugins/marketplace.json"
    )
    #expect(marketplace.value?.marketplace.name == "fixture-marketplace")
    #expect(marketplace.value?.marketplace.pluginNames == ["fixture-plugin", "remote-plugin"])
    #expect(marketplace.value?.marketplace.catalogLoaded == true)
    #expect(marketplace.value?.plugins.first?.sourceKind == .local)
    #expect(marketplace.value?.plugins.last?.sourceKind == .npm)
}

@Test func scannerIndexesLocalPluginManifestsMarketplaceCatalogsAndRemoteRefs() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-plugins-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }

    let marketplaceDirectory = root.appendingPathComponent(".agents/plugins", isDirectory: true)
    let codexPlugin = root.appendingPathComponent("plugins/codex-fixture", isDirectory: true)
    let codexCatalogPlugin = marketplaceDirectory.appendingPathComponent("plugins/catalog-codex", isDirectory: true)
    let copilotPlugin = root.appendingPathComponent(".copilot/installed-plugins/fixture-marketplace/copilot-fixture", isDirectory: true)
    let vscodePlugin = root.appendingPathComponent("vscode-plugin", isDirectory: true)
    let openCodePlugins = root.appendingPathComponent(".config/opencode/plugins", isDirectory: true)
    let vscodeSettingsDirectory = root.appendingPathComponent("Library/Application Support/Code/User", isDirectory: true)
    try fileManager.createDirectory(at: marketplaceDirectory, withIntermediateDirectories: true)
    try fileManager.createDirectory(at: codexPlugin.appendingPathComponent(".codex-plugin", isDirectory: true), withIntermediateDirectories: true)
    try fileManager.createDirectory(at: codexCatalogPlugin.appendingPathComponent(".codex-plugin", isDirectory: true), withIntermediateDirectories: true)
    try fileManager.createDirectory(at: codexPlugin.appendingPathComponent("skills", isDirectory: true), withIntermediateDirectories: true)
    try fileManager.createDirectory(at: copilotPlugin.appendingPathComponent("skills/copilot-skill", isDirectory: true), withIntermediateDirectories: true)
    try fileManager.createDirectory(at: vscodePlugin, withIntermediateDirectories: true)
    try fileManager.createDirectory(at: openCodePlugins, withIntermediateDirectories: true)
    try fileManager.createDirectory(at: vscodeSettingsDirectory, withIntermediateDirectories: true)

    try Data("""
    {"name":"fixture-marketplace","plugins":[{"name":"catalog-codex","source":"./plugins/catalog-codex","version":"1.0.0"}]}
    """.utf8).write(to: marketplaceDirectory.appendingPathComponent("marketplace.json"))
    try Data("""
    {"name":"codex-fixture","description":"Codex fixture","version":"1.0.0"}
    """.utf8).write(to: codexPlugin.appendingPathComponent(".codex-plugin/plugin.json"))
    try Data("""
    {"name":"catalog-codex","description":"Catalog-only Codex fixture","version":"1.0.0"}
    """.utf8).write(to: codexCatalogPlugin.appendingPathComponent(".codex-plugin/plugin.json"))
    try Data("""
    {"name":"copilot-fixture","description":"Copilot fixture","mcpServers":".mcp.json"}
    """.utf8).write(to: copilotPlugin.appendingPathComponent("plugin.json"))
    try Data(#"{"mcpServers":{"copilot-mcp":{"command":"copilot-mcp"}}}"#.utf8).write(to: copilotPlugin.appendingPathComponent(".mcp.json"))
    try Data("""
    ---
    name: copilot-skill
    description: Bundled fixture skill
    ---

    # Copilot fixture
    """.utf8).write(to: copilotPlugin.appendingPathComponent("skills/copilot-skill/SKILL.md"))
    try Data("""
    {"name":"vscode-fixture","description":"VS Code fixture"}
    """.utf8).write(to: vscodePlugin.appendingPathComponent("plugin.json"))
    let settingsJSON = #"{"chat.pluginLocations":{""# + vscodePlugin.path + #"":false},"chat.plugins.marketplaces":["fixture-org/fixture-marketplace"]}"#
    try Data(settingsJSON.utf8).write(to: root.appendingPathComponent("Library/Application Support/Code/User/settings.json"))
    try Data("export const fixture = async () => ({})".utf8).write(to: openCodePlugins.appendingPathComponent("fixture.ts"))
    try Data(#"{"plugin":["opencode-fixture@1.0.0"]}"#.utf8).write(to: root.appendingPathComponent(".config/opencode/opencode.json"))
    let snapshot = try InventoryScanner(homeDirectory: root, environment: [:], includeSystemSources: false).scan(workspaces: [])
    #expect(snapshot.marketplaces.contains { $0.name == "fixture-marketplace" && $0.client == .codex })
    #expect(snapshot.marketplaces.contains { $0.name == "fixture-marketplace" && $0.client == .vscode && !$0.isLocal })
    #expect(snapshot.marketplaces.contains { $0.name == "fixture-marketplace" && $0.client == .vscode && !$0.catalogLoaded })
    #expect(snapshot.plugins.contains { $0.name == "catalog-codex" && !$0.isInstalled && $0.marketplaceName == "fixture-marketplace" })
    #expect(snapshot.plugins.contains { $0.name == "copilot-fixture" && $0.supports(.vscode) })
    let installedCopilot = try #require(snapshot.plugins.first { $0.name == "copilot-fixture" && $0.isInstalled })
    #expect(installedCopilot.marketplaceName == "fixture-marketplace")
    #expect(installedCopilot.isUserInstalled)
    #expect(snapshot.plugins.contains { $0.name == "catalog-codex" && !$0.isUserInstalled })
    let bundledSkill = try #require(snapshot.skills.first { $0.name == "copilot-skill" })
    #expect(bundledSkill.origin == .plugin)
    #expect(snapshot.activePlugins(containing: bundledSkill).contains { $0.id == installedCopilot.id })
    let bundledMCP = try #require(snapshot.mcps.first { $0.name == "copilot-mcp" })
    #expect(bundledMCP.origin == .plugin)
    #expect(snapshot.activePlugins(containing: bundledMCP).contains { $0.id == installedCopilot.id })
    #expect(snapshot.bundledSkills(for: installedCopilot).contains { $0.id == bundledSkill.id })
    #expect(snapshot.bundledMCPs(for: installedCopilot).contains { $0.id == bundledMCP.id })
    #expect(snapshot.plugins.contains { $0.name == "vscode-fixture" && $0.status == .disabled })
    #expect(snapshot.plugins.contains { $0.name == "fixture" && $0.primaryClient == .opencode })
    #expect(snapshot.plugins.contains { $0.name == "opencode-fixture@1.0.0" && $0.sourceKind == .npm })
}

@Test func scannerClassifiesCodexManagedPluginCacheAndBindsBundledChildren() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-managed-cache-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }

    let pluginRoot = root.appendingPathComponent(".codex/plugins/cache/openai-bundled/computer-use/0.1.0", isDirectory: true)
    let skillRoot = pluginRoot.appendingPathComponent("skills/spreadsheets", isDirectory: true)
    try fileManager.createDirectory(at: skillRoot, withIntermediateDirectories: true)
    try Data("---\nname: computer-use\ndescription: Managed computer-use skill\n---\n".utf8)
        .write(to: skillRoot.appendingPathComponent("SKILL.md"))

    let runtimeCacheRoot = root.appendingPathComponent(".codex/plugins/cache/openai-primary-runtime/spreadsheets/26.802.11031", isDirectory: true)
    try fileManager.createDirectory(at: runtimeCacheRoot.appendingPathComponent(".codex-plugin", isDirectory: true), withIntermediateDirectories: true)
    try Data(#"{"name":"spreadsheets","version":"26.802.11031","description":"Codex primary runtime plugin"}"#.utf8)
        .write(to: runtimeCacheRoot.appendingPathComponent(".codex-plugin/plugin.json"))

    let snapshot = try InventoryScanner(
        homeDirectory: root,
        environment: ["CODEX_HOME": root.appendingPathComponent(".codex").path],
        includeSystemSources: false
    ).scan(workspaces: [])

    let plugin = try #require(snapshot.plugins.first { $0.name == "computer-use" && $0.origin == .managed })
    #expect(plugin.isInstalled)
    #expect(plugin.isClientManaged)
    #expect(!plugin.isUserInstalled)
    #expect(plugin.marketplaceName == "openai-bundled")

    let runtimeManaged = try #require(snapshot.plugins.first { $0.name == "spreadsheets" })
    #expect(runtimeManaged.origin == .managed)
    #expect(runtimeManaged.isClientManaged)
    #expect(runtimeManaged.marketplaceName == "openai-primary-runtime")
    #expect(runtimeManaged.version == "26.802.11031")

    let skill = try #require(snapshot.skills.first { $0.name == "computer-use" && $0.origin == .managed })
    #expect(snapshot.activePlugins(containing: skill).contains { $0.id == plugin.id })
    #expect(snapshot.bundledSkills(for: plugin).contains { $0.id == skill.id })
}

@Test func catalogRefreshSourcesAndGitHubAccountsRemainTokenFree() {
    #expect(MarketplaceCatalogSource("openai/plugins") == .github(host: "github.com", owner: "openai", repository: "plugins"))
    #expect(MarketplaceCatalogSource("https://github.com/openai/plugins.git") == .github(host: "github.com", owner: "openai", repository: "plugins"))
    #expect(MarketplaceCatalogService.candidatePaths(for: .codex).contains(".agents/plugins/marketplace.json"))
    #expect(MarketplaceCatalogService.candidatePaths(for: .vscode).contains(".claude-plugin/marketplace.json"))
    #expect(MarketplaceCatalogService.candidatePaths(for: .vscode).contains(".agents/plugins/marketplace.json"))
    #expect(Set(MarketplaceCatalogService.candidatePaths(for: .vscode)).count == MarketplaceCatalogService.candidatePaths(for: .vscode).count)

    let accounts = MarketplaceCatalogService.parseGitHubAccounts(data: Data(#"{"hosts":{"github.com":[{"login":"active-user","active":true,"tokenSource":"keyring"},{"login":"secondary","active":false}]}}"#.utf8))
    #expect(accounts.map(\.login) == ["active-user", "secondary"])
    #expect(accounts.first?.isActive == true)
    #expect(!accounts.contains { $0.label.contains("token") })
    #expect(MarketplaceCatalogService.accountDiscoveryMessage(for: accounts).contains("GitHub CLI connected"))
    #expect(MarketplaceCatalogService.accountDiscoveryMessage(for: []).contains("no authenticated accounts"))

    let largeOutput = try! runProcess(executablePath: "/usr/bin/head", arguments: ["-c", "131072", "/dev/zero"])
    #expect(largeOutput.count == 131072)

    let progress = MarketplaceCatalogRefreshProgress(
        completed: 1,
        total: 2,
        message: "Checking fixture repository…",
        outcomes: []
    )
    #expect(progress.fractionComplete == 0.5)
}

@Test func refreshedCatalogEvidenceMergesWithoutCreatingInstalledPlugins() throws {
    let registration = MarketplaceItem(name: "fixture-marketplace", client: .vscode, scope: .global, path: "/settings.json", source: "fixture-org/fixture-marketplace", isLocal: false, isRegistered: true)
    let fetchedMarketplace = MarketplaceItem(name: "fixture-marketplace", owner: "fixture-org", version: "1.0.0", client: .vscode, scope: .global, path: "/remote/marketplace.json", source: "fixture-org/fixture-marketplace", pluginNames: ["catalog-plugin"], catalogLoaded: true, isLocal: false, isRegistered: true)
    let fetchedPlugin = PluginItem(name: "catalog-plugin", primaryClient: .vscode, scope: .global, path: "/remote/marketplace.json", marketplaceName: "fixture-marketplace", source: "fixture-org/fixture-marketplace", sourceKind: .github, isInstalled: false)
    let snapshot = InventorySnapshot(scannedAt: .now, skills: [], mcps: [], marketplaces: [registration], diagnostics: [], scannedSources: 1)

    let refreshed = snapshot.merging(catalogs: [MarketplaceCatalogPayload(registration: registration, marketplace: fetchedMarketplace, plugins: [fetchedPlugin])])
    let marketplace = try #require(refreshed.marketplaces.first)
    let plugin = try #require(refreshed.plugins.first)
    #expect(marketplace.catalogLoaded)
    #expect(marketplace.catalogPluginCount == 1)
    #expect(plugin.name == "catalog-plugin")
    #expect(!plugin.isInstalled)
}

@Test func skillBrowserIndexPrecomputesActivePluginMembership() throws {
    let pluginRoot = "/tmp/skills-mcp-visualizer-index/plugin"
    let plugin = PluginItem(name: "fixture-plugin", primaryClient: .codex, scope: .global, path: pluginRoot)
    let bundled = SkillItem(name: "bundled", summary: "Bundled skill", primaryClient: .codex, scope: .global, path: pluginRoot + "/skills/bundled/SKILL.md", origin: .plugin)
    let standalone = SkillItem(name: "standalone", summary: "Standalone skill", primaryClient: .codex, scope: .global, path: "/tmp/skills-mcp-visualizer-index/standalone/SKILL.md")
    let snapshot = InventorySnapshot(scannedAt: .now, skills: [bundled, standalone], mcps: [], plugins: [plugin], diagnostics: [], scannedSources: 1)

    let index = SkillBrowserIndex(snapshot: snapshot)

    #expect(index.pluginIDBySkillID[bundled.id] == plugin.id)
    #expect(index.pluginIDBySkillID[standalone.id] == nil)
    #expect(index.activePluginIDs == [plugin.id])
    #expect(index.isReady(for: snapshot))
}

@Test func scannerCollapsesInstalledPluginVersionsAndRetainsVersionEvidence() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-plugin-versions-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }

    let firstRoot = root.appendingPathComponent(".codex/plugins/vercel-v1", isDirectory: true)
    let secondRoot = root.appendingPathComponent(".codex/plugins/vercel-v2", isDirectory: true)
    for pluginRoot in [firstRoot, secondRoot] {
        try fileManager.createDirectory(at: pluginRoot.appendingPathComponent(".codex-plugin", isDirectory: true), withIntermediateDirectories: true)
    }
    try Data(#"{"name":"vercel","version":"0.21.4","description":"Vercel plugin"}"#.utf8)
        .write(to: firstRoot.appendingPathComponent(".codex-plugin/plugin.json"))
    try Data(#"{"name":"vercel","version":"0.21.3","description":"Vercel plugin"}"#.utf8)
        .write(to: secondRoot.appendingPathComponent(".codex-plugin/plugin.json"))

    let snapshot = try InventoryScanner(
        homeDirectory: root,
        environment: ["CODEX_HOME": root.appendingPathComponent(".codex").path],
        includeSystemSources: false
    ).scan(workspaces: [])
    let plugin = try #require(snapshot.plugins.first { $0.name == "vercel" })

    #expect(snapshot.plugins.filter { $0.name == "vercel" }.count == 1)
    #expect(plugin.installations.count == 2)
    #expect(plugin.installedVersionLabels == ["v0.21.4", "v0.21.3"])
    #expect(plugin.installedVersionSummary == "v0.21.4 · 2 versions")

    let cacheURL = root.appendingPathComponent("inventory-cache.json")
    let repository = InventoryCacheRepository(cacheURL: cacheURL)
    try repository.save(snapshot: snapshot, lastScanDuration: nil)
    let restored = try #require(repository.load()?.inventorySnapshot.plugins.first { $0.name == "vercel" })
    #expect(restored.installations.count == 2)
    #expect(restored.installedVersionLabels == plugin.installedVersionLabels)
}

@Test func cacheRestoreCollapsesLegacyDuplicatePluginRows() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-legacy-plugin-cache-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }

    let first = PluginItem(
        name: "vercel",
        summary: "Vercel plugin",
        version: "0.21.4",
        primaryClient: .codex,
        scope: .global,
        path: root.appendingPathComponent(".codex/plugins/cache/openai-curated/vercel/0.21.4").path,
        marketplaceName: "openai-curated"
    )
    let baseSnapshot = InventorySnapshot(
        scannedAt: .now,
        skills: [],
        mcps: [],
        plugins: [first],
        marketplaces: [],
        diagnostics: [],
        scannedSources: 1
    )
    let state = InventoryCacheState(
        schemaVersion: InventoryCacheState.currentSchemaVersion,
        savedAt: .now,
        lastScanDuration: nil,
        snapshot: SanitizedInventoryExport(snapshot: baseSnapshot),
        sources: []
    )
    let encoder = JSONEncoder()
    encoder.dateEncodingStrategy = .iso8601
    var object = try #require(JSONSerialization.jsonObject(with: encoder.encode(state)) as? [String: Any])
    var snapshot = try #require(object["snapshot"] as? [String: Any])
    var plugins = try #require(snapshot["plugins"] as? [[String: Any]])
    plugins[0].removeValue(forKey: "installations")
    var duplicate = plugins[0]
    duplicate["version"] = "0.21.3"
    duplicate["path"] = root.appendingPathComponent(".codex/plugins/cache/openai-curated/vercel/0.21.3").path
    duplicate["manifestPath"] = root.appendingPathComponent(".codex/plugins/cache/openai-curated/vercel/0.21.3/.codex-plugin/plugin.json").path
    duplicate.removeValue(forKey: "marketplaceName")
    plugins.append(duplicate)
    snapshot["plugins"] = plugins
    object["snapshot"] = snapshot

    let cacheURL = root.appendingPathComponent("inventory-cache.json")
    try fileManager.createDirectory(at: root, withIntermediateDirectories: true)
    try JSONSerialization.data(withJSONObject: object).write(to: cacheURL)

    let restored = try #require(InventoryCacheRepository(cacheURL: cacheURL).load()?.inventorySnapshot)
    let plugin = try #require(restored.plugins.first)
    #expect(restored.plugins.count == 1)
    #expect(plugin.installedVersionLabels == ["v0.21.4", "v0.21.3"])
    #expect(plugin.origin == .managed)
}

@Test func fingerprintsAndExportsRemainSecretInsensitive() throws {
    let parser = InventoryParser()
    let first = parser.makeMCPItem(
        name: "remote",
        configuration: ["type": "http", "url": "https://example.test/mcp?token=first-secret", "headers": ["Authorization": "Bearer first-secret"]],
        client: .codex,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/config.toml"
    )
    let second = parser.makeMCPItem(
        name: "remote",
        configuration: ["type": "http", "url": "https://example.test/mcp?token=second-secret", "headers": ["Authorization": "Bearer second-secret"]],
        client: .codex,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/config.toml"
    )
    #expect(first.fingerprint == second.fingerprint)

    let snapshot = InventorySnapshot(scannedAt: .now, skills: [], mcps: [first], diagnostics: [], scannedSources: 1)
    let export = SanitizedInventoryExport(snapshot: snapshot)
    let json = String(data: try export.jsonData(), encoding: .utf8) ?? ""
    let markdown = export.markdown()
    #expect(!json.contains("first-secret"))
    #expect(!markdown.contains("first-secret"))
    #expect(json.contains("token=…"))
}

@Test func sanitizedCacheRoundTripsAndTracksContentFingerprints() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-cache-\(UUID().uuidString)", isDirectory: true)
    try fileManager.createDirectory(at: root, withIntermediateDirectories: true)
    defer { try? fileManager.removeItem(at: root) }

    let sourceURL = root.appendingPathComponent("mcp.json")
    try Data("source-one".utf8).write(to: sourceURL)
    let cacheURL = root.appendingPathComponent("inventory-cache.json")
    let repository = InventoryCacheRepository(cacheURL: cacheURL)
    let mcp = MCPItem(
        name: "remote",
        client: .cursor,
        scope: .global,
        transport: .http,
        endpoint: "https://example.test/mcp?token=…",
        path: sourceURL.path,
        queryKeys: ["token"],
        hasSecretRisk: true
    )
    let snapshot = InventorySnapshot(
        scannedAt: .now,
        skills: [SkillItem(name: "release-notes", summary: "Writes release notes with token=literal-secret", primaryClient: .codex, scope: .global, path: root.appendingPathComponent("SKILL.md").path)],
        mcps: [mcp],
        diagnostics: [],
        scannedSources: 1
    )

    try repository.save(snapshot: snapshot, lastScanDuration: 0.25)
    let firstState = repository.load()
    let cacheText = String(data: try Data(contentsOf: cacheURL), encoding: .utf8) ?? ""
    #expect(firstState?.inventorySnapshot.mcps.first?.endpoint == mcp.endpoint)
    #expect(firstState?.lastScanDuration == 0.25)
    #expect(firstState?.sources.count == 2)
    #expect(!cacheText.contains("literal-secret"))
    #expect(firstState?.inventorySnapshot.skills.first?.summary.contains("literal-secret") == false)

    let firstFingerprint = firstState?.sources.first(where: { $0.path == sourceURL.path })?.fingerprint
    try Data("source-two".utf8).write(to: sourceURL)
    try repository.save(snapshot: snapshot, lastScanDuration: 0.3)
    #expect(repository.load()?.sources.first(where: { $0.path == sourceURL.path })?.fingerprint != firstFingerprint)

    try repository.clear()
    #expect(repository.load() == nil)
    #expect(fileManager.fileExists(atPath: sourceURL.path))
}

@Test func cacheReuseIndexesEachEvidenceKindBySourcePath() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-cache-index-\(UUID().uuidString)", isDirectory: true)
    try fileManager.createDirectory(at: root, withIntermediateDirectories: true)
    defer { try? fileManager.removeItem(at: root) }

    let skillURL = root.appendingPathComponent("SKILL.md")
    let mcpURL = root.appendingPathComponent("mcp.json")
    let manifestURL = root.appendingPathComponent(".codex-plugin/plugin.json")
    try fileManager.createDirectory(at: manifestURL.deletingLastPathComponent(), withIntermediateDirectories: true)
    try Data("skill-source".utf8).write(to: skillURL)
    try Data("mcp-source".utf8).write(to: mcpURL)
    try Data("{\"name\":\"cached-plugin\"}".utf8).write(to: manifestURL)

    let skill = SkillItem(name: "cached-skill", summary: "Cached", primaryClient: .codex, scope: .global, path: skillURL.path)
    let mcp = MCPItem(name: "cached-mcp", client: .codex, scope: .global, transport: .stdio, endpoint: "cached", path: mcpURL.path)
    let plugin = PluginItem(name: "cached-plugin", primaryClient: .codex, scope: .global, path: manifestURL.deletingLastPathComponent().deletingLastPathComponent().path, manifestPath: manifestURL.path)
    let diagnostic = InventoryDiagnostic(severity: .warning, client: .codex, message: "cached diagnostic", path: skillURL.path)
    let snapshot = InventorySnapshot(scannedAt: .now, skills: [skill], mcps: [mcp], plugins: [plugin], diagnostics: [diagnostic], scannedSources: 3)
    let repository = InventoryCacheRepository(cacheURL: root.appendingPathComponent("inventory-cache.json"))
    try repository.save(snapshot: snapshot, lastScanDuration: nil)
    let state = try #require(repository.load())
    let reuse = InventoryCacheReuse(state: state, invalidatedPaths: [])

    #expect(reuse.skills(for: skillURL.path, fileManager: fileManager)?.map(\.name) == ["cached-skill"])
    #expect(reuse.mcps(for: mcpURL.path, fileManager: fileManager)?.map(\.name) == ["cached-mcp"])
    #expect(reuse.plugins(for: manifestURL.path, fileManager: fileManager)?.map(\.name) == ["cached-plugin"])
    #expect(reuse.diagnostics(for: skillURL.path, fileManager: fileManager).map(\.message) == ["cached diagnostic"])
}

@Test func inventoryRefreshesOnlyWhenCacheIsMissingOrAtLeastOneDayOld() {
    let now = Date(timeIntervalSince1970: 1_000_000)

    #expect(InventoryRefreshPolicy.shouldRefreshCache(savedAt: nil, now: now))
    #expect(!InventoryRefreshPolicy.shouldRefreshCache(savedAt: now.addingTimeInterval(-InventoryRefreshPolicy.cacheMaxAge + 1), now: now))
    #expect(InventoryRefreshPolicy.shouldRefreshCache(savedAt: now.addingTimeInterval(-InventoryRefreshPolicy.cacheMaxAge), now: now))
    #expect(!InventoryRefreshPolicy.shouldRefreshCache(savedAt: now.addingTimeInterval(60), now: now))
}

@Test @MainActor func watcherObservesAndStopsKnownRootChanges() async throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-watch-\(UUID().uuidString)", isDirectory: true)
    try fileManager.createDirectory(at: root, withIntermediateDirectories: true)
    defer { try? fileManager.removeItem(at: root) }

    var eventCount = 0
    let watcher = InventoryFileWatcher { eventCount += 1 }
    watcher.start(paths: [root.path])
    try Data("changed".utf8).write(to: root.appendingPathComponent("source.json"))
    try await Task.sleep(for: .milliseconds(250))
    watcher.stop()

    #expect(eventCount > 0)
}

@Test func scannerIgnoresCodexPluginCacheVersionAliases() throws {
    let fileManager = FileManager.default
    let root = fileManager.temporaryDirectory.appendingPathComponent("skills-mcp-visualizer-cache-alias-\(UUID().uuidString)", isDirectory: true)
    defer { try? fileManager.removeItem(at: root) }

    let skillDirectory = root.appendingPathComponent(".agents/skills/unslop", isDirectory: true)
    try fileManager.createDirectory(at: skillDirectory, withIntermediateDirectories: true)
    try Data("---\nname: unslop\ndescription: Removes AI writing patterns.\n---\n".utf8)
        .write(to: skillDirectory.appendingPathComponent("SKILL.md"))

    let versionDirectory = root.appendingPathComponent(".codex/plugins/cache/openai-bundled/example/1.0.0", isDirectory: true)
    try fileManager.createDirectory(at: versionDirectory, withIntermediateDirectories: true)
    let alias = versionDirectory.deletingLastPathComponent().appendingPathComponent("latest", isDirectory: true)
    try fileManager.createSymbolicLink(at: alias, withDestinationURL: versionDirectory)

    let snapshot = try InventoryScanner(homeDirectory: root, environment: [:], includeSystemSources: false)
        .scan(workspaces: [])

    #expect(snapshot.skills.filter { $0.name == "unslop" }.count == 1)
    #expect(!snapshot.diagnostics.contains { $0.path == alias.path })
}
