import Foundation
import Testing
@testable import SkillsMCPVisualizer

@Test func macOSAppDecodesSharedInventorySnapshotV3() throws {
    let json = """
    {
      "schemaVersion": 3,
      "producer": {"name":"skills-mcp","version":"0.1.0","os":"linux","arch":"x86_64"},
      "scan": {"status":"complete","startedAt":"2026-01-01T00:00:00Z","completedAt":"2026-01-01T00:00:01Z","cwd":"/tmp","workspaces":[],"limits":{"maxFileBytes":2000000,"maxEntriesPerSource":20000,"maxDepth":16,"timeoutMs":30000},"scannedSources":1},
      "sources": [{"id":"source-1","client":"codex","scope":"workspace","origin":"native","kind":"skill","path":"/tmp/.agents/skills","canonicalPath":"/tmp/.agents/skills","workspaceName":"demo","sourcePrecedence":0,"status":"present"}],
      "skills": [],
      "mcps": [],
      "plugins": [],
      "marketplaces": [],
      "diagnostics": []
    }
    """
    let snapshot = try JSONDecoder().decode(SharedInventorySnapshotV3.self, from: Data(json.utf8))
    #expect(snapshot.schemaVersion == 3)
    #expect(snapshot.producer.name == "skills-mcp")
    #expect(snapshot.scan.limits.maxFileBytes == 2_000_000)
    #expect(snapshot.sources.first?.kind == "skill")
    #expect(snapshot.sources.first?.sourcePrecedence == 0)
}

@Test func macOSAppAdapterPreservesRichPluginAndMarketplaceEvidence() {
    let shared = SharedInventorySnapshotV3(
        schemaVersion: 3,
        producer: SharedProducerV3(name: "skills-mcp", version: "0.1.0", os: "macos", arch: "arm64"),
        scan: SharedScanV3(
            status: "complete",
            startedAt: "2026-01-01T00:00:00Z",
            completedAt: "2026-01-01T00:00:01Z",
            cwd: "/tmp",
            workspaces: [],
            limits: SharedLimitsV3(maxFileBytes: 2_000_000, maxEntriesPerSource: 20_000, maxDepth: 16, timeoutMs: 30_000),
            scannedSources: 2
        ),
        sources: [],
        skills: [],
        mcps: [],
        plugins: [SharedPluginV3(
            id: "catalog-plugin",
            name: "fixture",
            summary: "A fixture plugin",
            version: "1.2.3",
            client: "codex",
            scope: "global",
            status: "available",
            path: "/tmp/marketplace.json",
            origin: "marketplace",
            sourcePrecedence: 100,
            fingerprint: "fingerprint",
            compatibleClients: ["codex", "cursor"],
            manifestPath: nil,
            workspaceName: nil,
            marketplaceName: "fixture-marketplace",
            source: "github:example/fixture",
            sourceKind: "github",
            capabilities: ["Skills", "MCP servers"],
            enabled: true,
            isInstalled: false,
            installations: nil
        )],
        marketplaces: [SharedMarketplaceV3(
            id: "fixture-marketplace",
            name: "fixture-marketplace",
            client: "codex",
            scope: "global",
            status: "available",
            path: "/tmp/marketplace.json",
            origin: "marketplace",
            sourcePrecedence: 100,
            fingerprint: "marketplace-fingerprint",
            owner: "example",
            version: "1.0.0",
            source: "https://example.test/catalog",
            pluginNames: ["fixture"],
            catalogLoaded: true,
            isLocal: false,
            isRegistered: true
        )],
        diagnostics: []
    )

    let snapshot = SharedInventorySnapshotAdapter.inventorySnapshot(from: shared)
    let plugin = snapshot.plugins[0]
    let marketplace = snapshot.marketplaces[0]
    #expect(plugin.isInstalled == false)
    #expect(plugin.sourceKind == .github)
    #expect(plugin.capabilities == [.mcpServers, .skills])
    #expect(plugin.compatibleClients == [.cursor])
    #expect(marketplace.owner == "example")
    #expect(marketplace.pluginNames == ["fixture"])
    #expect(marketplace.isLocal == false)
}

@Test func macOSAppAdapterPreservesSharedSkillEvidence() {
    let shared = SharedInventorySnapshotV3(
        schemaVersion: 3,
        producer: SharedProducerV3(name: "skills-mcp", version: "0.1.0", os: "linux", arch: "x86_64"),
        scan: SharedScanV3(
            status: "complete",
            startedAt: "2026-01-01T00:00:00Z",
            completedAt: "2026-01-01T00:00:01Z",
            cwd: "/tmp",
            workspaces: [],
            limits: SharedLimitsV3(maxFileBytes: 2_000_000, maxEntriesPerSource: 20_000, maxDepth: 16, timeoutMs: 30_000),
            scannedSources: 2
        ),
        sources: [],
        skills: [
            SharedSkillV3(
                id: "shared-agents",
                name: "Shared Agent Skill",
                summary: "Shared skill",
                version: nil,
                primaryClient: "shared",
                compatibleClients: ["claude", "codex", "copilot", "cursor", "opencode", "vscode"],
                scope: "global",
                status: "available",
                path: "/tmp/.agents/skills/shared/SKILL.md",
                canonicalPath: "/tmp/.agents/skills/shared/SKILL.md",
                workspaceName: nil,
                isSymlink: false,
                origin: "shared",
                sourcePrecedence: 100,
                fingerprint: "shared-agents-fingerprint",
                contentFingerprint: nil,
                identity: nil,
                sourceHint: nil,
                lockfileProvenance: nil
            ),
            SharedSkillV3(
                id: "shared-cloud",
                name: "Shared Cloud Skill",
                summary: "Shared cloud skill",
                version: nil,
                primaryClient: "shared",
                compatibleClients: ["claude", "codex", "copilot", "cursor", "opencode", "vscode"],
                scope: "global",
                status: "available",
                path: "/tmp/.cloud/skills/cloud/SKILL.md",
                canonicalPath: "/tmp/.cloud/skills/cloud/SKILL.md",
                workspaceName: nil,
                isSymlink: false,
                origin: "shared",
                sourcePrecedence: 100,
                fingerprint: "shared-cloud-fingerprint",
                contentFingerprint: nil,
                identity: nil,
                sourceHint: nil,
                lockfileProvenance: nil
            )
        ],
        mcps: [],
        plugins: [],
        marketplaces: [],
        diagnostics: []
    )

    let snapshot = SharedInventorySnapshotAdapter.inventorySnapshot(from: shared)

    #expect(snapshot.skills.map(\.name).sorted() == ["Shared Agent Skill", "Shared Cloud Skill"])
    #expect(snapshot.skills.allSatisfy { $0.primaryClient == .shared })
    #expect(snapshot.skills.allSatisfy { $0.origin == .shared })
}
