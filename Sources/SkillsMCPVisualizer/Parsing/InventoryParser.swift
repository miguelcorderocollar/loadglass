import Foundation

/// Pure parsing boundary. It receives already-bounded text and never opens files,
/// launches commands, or performs network requests.
struct InventoryParser: Sendable {
    let adapterRegistry = ClientAdapterRegistry()
}

protocol InventoryTextParser: Sendable {
    func parseSkillMetadataResult(_ text: String) -> InventoryParserResult<InventoryParser.SkillMetadata>
    func parseMCPConfiguration(
        _ text: String,
        client: AgentClient,
        scope: InventoryScope,
        workspaceName: String?,
        path: String,
        origin: InventoryOrigin
    ) -> InventoryParserResult<[MCPItem]>
}

struct InventoryParserIssue: Hashable, Sendable {
    let code: String
    let severity: DiagnosticSeverity
    let message: String
}

struct InventoryParserResult<Value: Sendable>: Sendable {
    let value: Value
    let issues: [InventoryParserIssue]
}

extension InventoryParser: InventoryTextParser {}
