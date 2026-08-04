import Foundation
import Testing
@testable import SkillsMCPVisualizer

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
    #expect(snapshot.activeClients == [.claude, .codex, .cursor, .opencode])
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

@Test func coworkIsAFirstClassInventoryClient() {
    #expect(AgentClient.allCases.contains(.cowork))
    #expect(AgentClient.cowork.symbolName == "person.3")
}

@Test func parsesMultilineYAMLDescriptions() {
    let foldedMetadata = InventoryScanner().parseSkillMetadata("""
    ---
    name: svgl-logo-fetch
    description: >-
      Fetches real tech company and product brand logos as SVG from the SVGL API
      (svgl.app), including names such as Figma | Stripe | GitHub.
    cowork:
      category: custom
    ---
    """)

    let literalMetadata = InventoryScanner().parseSkillMetadata("""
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

@Test func redactsMCPSecretsAndKeepsSafeKeyEvidence() {
    let scanner = InventoryScanner()
    let item = scanner.makeMCPItem(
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
    let scanner = InventoryScanner()
    let redacted = scanner.redactArguments(["server", "--api-key", "literal-secret", "--region=eu"])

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

@Test func fingerprintsAndExportsRemainSecretInsensitive() throws {
    let scanner = InventoryScanner()
    let first = scanner.makeMCPItem(
        name: "remote",
        configuration: ["type": "http", "url": "https://example.test/mcp?token=first-secret", "headers": ["Authorization": "Bearer first-secret"]],
        client: .codex,
        scope: .global,
        workspaceName: nil,
        path: "/fixture/config.toml"
    )
    let second = scanner.makeMCPItem(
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
