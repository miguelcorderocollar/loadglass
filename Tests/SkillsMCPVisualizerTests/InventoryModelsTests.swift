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
