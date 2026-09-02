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
