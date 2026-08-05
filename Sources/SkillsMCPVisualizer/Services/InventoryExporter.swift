import Foundation

struct SanitizedInventoryExport: Codable, Sendable {
    let schemaVersion: Int
    let generatedAt: Date
    let scannedAt: Date
    let scannedSources: Int
    let activeClients: [String]
    let skills: [SanitizedSkillExport]
    let mcps: [SanitizedMCPExport]
    let diagnostics: [SanitizedDiagnosticExport]

    init(snapshot: InventorySnapshot) {
        schemaVersion = 1
        generatedAt = .now
        scannedAt = snapshot.scannedAt
        scannedSources = snapshot.scannedSources
        activeClients = snapshot.activeClients.map(\.rawValue)
        skills = snapshot.skills.map(SanitizedSkillExport.init)
        mcps = snapshot.mcps.map(SanitizedMCPExport.init)
        diagnostics = snapshot.diagnostics.map(SanitizedDiagnosticExport.init)
    }

    func jsonData() throws -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        encoder.dateEncodingStrategy = .iso8601
        return try encoder.encode(self)
    }

    func markdown() -> String {
        var lines = [
            "# Skills MCP Visualizer snapshot",
            "",
            "- Schema: \(schemaVersion)",
            "- Scanned: \(scannedAt.formatted(date: .abbreviated, time: .shortened))",
            "- Sources read: \(scannedSources)",
            "- Clients with evidence: \(activeClients.joined(separator: ", "))",
            "",
            "## Skills (\(skills.count))",
            ""
        ]
        if skills.isEmpty {
            lines.append("No skills found.")
        } else {
            lines.append(contentsOf: skills.map { skill in
                "- **\(skill.name.safeMarkdown)** — \(skill.summary.safeMarkdown) (\(skill.primaryClient), \(skill.scope), \(skill.status), \(skill.origin))"
            })
        }
        lines += ["", "## MCP servers (\(mcps.count))", ""]
        if mcps.isEmpty {
            lines.append("No MCP server definitions found.")
        } else {
            lines.append(contentsOf: mcps.map { mcp in
                "- **\(mcp.name.safeMarkdown)** — `\(mcp.transport)` · \(mcp.client) · \(mcp.status) · `\(mcp.endpoint.safeMarkdown)` · \(mcp.path.safeMarkdown)"
            })
        }
        lines += ["", "## Diagnostics (\(diagnostics.count))", ""]
        if diagnostics.isEmpty {
            lines.append("No diagnostics.")
        } else {
            lines.append(contentsOf: diagnostics.map { "- [\($0.severity)] \($0.message.safeMarkdown) (`\($0.path.safeMarkdown)` )" })
        }
        lines += ["", "Static entries are configured/unverified. Secrets and secret-bearing values are not included."]
        return lines.joined(separator: "\n") + "\n"
    }
}

struct SanitizedSkillExport: Codable, Sendable {
    let name: String
    let summary: String
    let version: String?
    let primaryClient: String
    let compatibleClients: [String]
    let scope: String
    let status: String
    let path: String
    let canonicalPath: String
    let workspaceName: String?
    let origin: String
    let lockfile: String?
    let lockedSource: String?
    let lockedSourceURL: String?
    let lockSourceType: String?
    let lockReference: String?
    let lockContentHash: String?
    let lockSkillPath: String?
    let lockPluginName: String?
    let fingerprint: String

    init(skill: SkillItem) {
        name = skill.name
        summary = skill.summary.safeInventoryText
        version = skill.version
        primaryClient = skill.primaryClient.rawValue
        compatibleClients = skill.compatibleClients.map(\.rawValue)
        scope = skill.scope.rawValue
        status = skill.status.rawValue
        path = skill.path
        canonicalPath = skill.canonicalPath
        workspaceName = skill.workspaceName
        origin = skill.origin.rawValue
        lockfile = skill.lockfileProvenance?.lockfilePath
        lockedSource = skill.lockfileProvenance?.source
        lockedSourceURL = skill.lockfileProvenance?.sourceURL
        lockSourceType = skill.lockfileProvenance?.sourceType
        lockReference = skill.lockfileProvenance?.reference
        lockContentHash = skill.lockfileProvenance?.contentHash
        lockSkillPath = skill.lockfileProvenance?.skillPath
        lockPluginName = skill.lockfileProvenance?.pluginName
        fingerprint = skill.fingerprint
    }
}

struct SanitizedMCPExport: Codable, Sendable {
    let name: String
    let client: String
    let scope: String
    let status: String
    let transport: String
    let endpoint: String
    let path: String
    let workspaceName: String?
    let environmentKeys: [String]
    let headerKeys: [String]
    let queryKeys: [String]
    let hasSecretRisk: Bool
    let origin: String
    let sourcePrecedence: Int
    let fingerprint: String

    init(mcp: MCPItem) {
        name = mcp.name
        client = mcp.client.rawValue
        scope = mcp.scope.rawValue
        status = mcp.status.rawValue
        transport = mcp.transport.rawValue
        endpoint = mcp.endpoint
        path = mcp.path
        workspaceName = mcp.workspaceName
        environmentKeys = mcp.environmentKeys
        headerKeys = mcp.headerKeys
        queryKeys = mcp.queryKeys
        hasSecretRisk = mcp.hasSecretRisk
        origin = mcp.origin.rawValue
        sourcePrecedence = mcp.sourcePrecedence
        fingerprint = mcp.fingerprint
    }
}

struct SanitizedDiagnosticExport: Codable, Sendable {
    let severity: String
    let client: String?
    let message: String
    let path: String

    init(diagnostic: InventoryDiagnostic) {
        severity = diagnostic.severity.rawValue
        client = diagnostic.client?.rawValue
        message = diagnostic.message
        path = diagnostic.path
    }
}

private extension String {
    var safeInventoryText: String {
        var result = self
            .replacingOccurrences(of: #"(?i)(bearer\s+)[^\s,]+"#, with: "$1••••••", options: .regularExpression)
            .replacingOccurrences(of: #"(?i)\b(token|secret|password|api[_-]?key|authorization|credential|cookie)\s*=\s*[^,\s]+"#, with: "$1=••••••", options: .regularExpression)
            .replacingOccurrences(of: #"(?i)\bsk-[A-Za-z0-9_-]+"#, with: "••••••", options: .regularExpression)
        result = result.replacingOccurrences(of: "\n", with: " ").replacingOccurrences(of: "\r", with: " ")
        return result
    }

    var safeMarkdown: String {
        safeInventoryText
    }
}
