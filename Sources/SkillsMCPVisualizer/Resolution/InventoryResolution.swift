import Foundation

enum InventoryResolutionState: String, Codable, Hashable, Sendable {
    case effective = "Likely effective"
    case shadowed = "Shadowed"
    case disabled = "Disabled"
    case invalid = "Invalid"
    case unknown = "Unknown"

    var symbolName: String {
        switch self {
        case .effective: "checkmark.circle.fill"
        case .shadowed: "arrow.down.right.circle"
        case .disabled: "pause.circle.fill"
        case .invalid: "xmark.octagon.fill"
        case .unknown: "questionmark.circle"
        }
    }
}

struct ResolutionContext: Hashable, Sendable {
    let client: AgentClient
    let workspaceName: String?
    let profileName: String?
    let clientVersion: String?
    let environmentFingerprint: String?

    init(
        client: AgentClient,
        workspaceName: String? = nil,
        profileName: String? = nil,
        clientVersion: String? = nil,
        environmentFingerprint: String? = nil
    ) {
        self.client = client
        self.workspaceName = workspaceName
        self.profileName = profileName
        self.clientVersion = clientVersion
        self.environmentFingerprint = environmentFingerprint
    }
}

struct MCPResolution: Identifiable, Hashable, Sendable {
    let item: MCPItem
    let state: InventoryResolutionState
    let evidence: [String]

    var id: UUID { item.id }
}

struct MCPFieldEvidence: Identifiable, Hashable, Sendable {
    let field: String
    let value: String
    let sourcePath: String

    var id: String { "\(field)|\(sourcePath)" }
}

struct MCPMergeResolution: Identifiable, Hashable, Sendable {
    let item: MCPItem
    let layers: [MCPItem]
    let fieldEvidence: [MCPFieldEvidence]
    let evidence: [String]

    var id: UUID { item.id }
}

struct SkillResolution: Identifiable, Hashable, Sendable {
    let item: SkillItem
    let state: InventoryResolutionState
    let evidence: [String]

    var id: UUID { item.id }
}

struct InventoryResolver: Sendable {
    private let adapterRegistry = ClientAdapterRegistry()

    func resolveMCP(_ items: [MCPItem], in context: ResolutionContext) -> [MCPResolution] {
        let candidates = items.filter { item in
            item.client == context.client && isVisible(item.scope, workspaceName: item.workspaceName, in: context)
        }
        return resolveMCPItems(candidates, name: \.name, context: context) { item in
            mcpLoadabilityState(for: item)
        } evidence: { item, winner in
            if let state = mcpLoadabilityState(for: item) {
                switch state {
                case .disabled: return ["Disabled in the discovered configuration."]
                case .invalid: return ["Invalid MCP definition: no command or URL endpoint was found."]
                case .unknown: return ["The client adapter cannot confirm that this transport is loadable.", "Runtime trust, approval, and connection state were not observed."]
                default: break
                }
            }
            if item.id == winner.id {
                return ["Highest readable static precedence for \(context.client.rawValue).", "Runtime trust, approval, and connection state were not observed."]
            }
            return ["Shadowed by \(winner.name) at \(winner.path).", "This is a static name-based explanation; client-specific plugin and managed rules may add constraints."]
        }
    }

    func resolveSkills(_ items: [SkillItem], in context: ResolutionContext) -> [SkillResolution] {
        let candidates = items.filter { item in
            item.supports(context.client) && isVisible(item.scope, workspaceName: item.workspaceName, in: context)
        }
        return resolveSkillItems(candidates, name: \.name, context: context) { item in
            item.status == .invalid ? .invalid : nil
        } evidence: { item, winner in
            if item.id == winner.id {
                return ["Highest readable static precedence for \(context.client.rawValue)."]
            }
            return ["A higher-precedence occurrence named \(winner.name) was found at \(winner.path)."]
        }
    }

    func resolveOpenCodeMCP(_ items: [MCPItem], in context: ResolutionContext) -> [MCPMergeResolution] {
        guard context.client == .opencode else { return [] }
        let candidates = items.filter { item in
            item.client == .opencode && isVisible(item.scope, workspaceName: item.workspaceName, in: context)
        }
        return Dictionary(grouping: candidates, by: { $0.name.lowercased() })
            .compactMap { _, group in mergeOpenCodeGroup(orderedOpenCode(group)) }
            .sorted { ($0.item.name, $0.item.path) < ($1.item.name, $1.item.path) }
    }

    private func isVisible(_ scope: InventoryScope, workspaceName: String?, in context: ResolutionContext) -> Bool {
        switch scope {
        case .global: true
        case .workspace: context.workspaceName != nil && workspaceName == context.workspaceName
        }
    }

    private func mcpLoadabilityState(for item: MCPItem) -> InventoryResolutionState? {
        if item.status == .disabled { return .disabled }
        if item.status == .invalid { return .invalid }
        let adapter = adapterRegistry.adapter(for: item.client)
        if item.transport == .unknown || !adapter.supportedTransports.contains(item.transport) {
            return .unknown
        }
        return nil
    }

    private func orderedOpenCode(_ items: [MCPItem]) -> [MCPItem] {
        items.sorted {
            let leftScope = $0.scope == .workspace ? 1 : 0
            let rightScope = $1.scope == .workspace ? 1 : 0
            return (leftScope, $0.sourcePrecedence, $0.path) < (rightScope, $1.sourcePrecedence, $1.path)
        }
    }

    private func mergeOpenCodeGroup(_ layers: [MCPItem]) -> MCPMergeResolution? {
        guard let first = layers.first else { return nil }
        var transport = first.transport
        var endpoint = first.endpoint
        var status = first.status
        var scope = first.scope
        var workspaceName = first.workspaceName
        var origin = first.origin
        var sourcePrecedence = first.sourcePrecedence
        var environmentKeys = first.environmentKeys
        var headerKeys = first.headerKeys
        var queryKeys = first.queryKeys
        var hasSecretRisk = first.hasSecretRisk
        var details = first.details
        var fieldEvidence: [MCPFieldEvidence] = []

        func record(_ field: String, _ value: String, from layer: MCPItem) {
            fieldEvidence.removeAll { $0.field == field }
            fieldEvidence.append(MCPFieldEvidence(field: field, value: value, sourcePath: layer.path))
        }

        record("Transport", transport.rawValue, from: first)
        if endpoint != "No command or URL" { record("Endpoint", endpoint, from: first) }
        if !environmentKeys.isEmpty { record("Environment keys", environmentKeys.joined(separator: ", "), from: first) }
        if !headerKeys.isEmpty { record("Header keys", headerKeys.joined(separator: ", "), from: first) }
        if !queryKeys.isEmpty { record("Query keys", queryKeys.joined(separator: ", "), from: first) }
        record("Status", status.rawValue, from: first)

        for layer in layers.dropFirst() {
            if layer.transport != .unknown {
                transport = layer.transport
                record("Transport", transport.rawValue, from: layer)
            }
            if layer.endpoint != "No command or URL" {
                endpoint = layer.endpoint
                record("Endpoint", endpoint, from: layer)
            }
            if !layer.environmentKeys.isEmpty {
                environmentKeys = layer.environmentKeys
                record("Environment keys", environmentKeys.joined(separator: ", "), from: layer)
            }
            if !layer.headerKeys.isEmpty {
                headerKeys = layer.headerKeys
                record("Header keys", headerKeys.joined(separator: ", "), from: layer)
            }
            if !layer.queryKeys.isEmpty {
                queryKeys = layer.queryKeys
                record("Query keys", queryKeys.joined(separator: ", "), from: layer)
            }
            status = layer.status
            scope = layer.scope
            workspaceName = layer.workspaceName
            origin = layer.origin
            sourcePrecedence = layer.sourcePrecedence
            hasSecretRisk = hasSecretRisk || layer.hasSecretRisk
            details.append(contentsOf: layer.details)
            record("Status", status.rawValue, from: layer)
        }

        details = Array(Set(details + ["Merged from \(layers.count) OpenCode configuration layer\(layers.count == 1 ? "" : "s")."])).sorted()
        let merged = MCPItem(
            name: first.name,
            client: .opencode,
            scope: scope,
            status: status,
            transport: transport,
            endpoint: endpoint,
            path: layers.last?.path ?? first.path,
            workspaceName: workspaceName,
            details: details,
            environmentKeys: environmentKeys,
            headerKeys: headerKeys,
            queryKeys: queryKeys,
            hasSecretRisk: hasSecretRisk,
            origin: origin,
            sourcePrecedence: sourcePrecedence
        )
        return MCPMergeResolution(
            item: merged,
            layers: layers,
            fieldEvidence: fieldEvidence.sorted { ($0.field, $0.sourcePath) < ($1.field, $1.sourcePath) },
            evidence: [
                "OpenCode layers are merged field by field from lower to higher precedence.",
                "The original \(layers.count) occurrences remain available as source evidence.",
                "Runtime permissions, managed policy, and connection state were not observed."
            ]
        )
    }

    private func resolveMCPItems(
        _ candidates: [MCPItem],
        name: KeyPath<MCPItem, String>,
        context: ResolutionContext,
        blockedState: (MCPItem) -> InventoryResolutionState?,
        evidence: (MCPItem, MCPItem) -> [String]
    ) -> [MCPResolution] {
        Dictionary(grouping: candidates, by: { $0[keyPath: name].lowercased() })
            .flatMap { group in resolveGroup(group.value, context: context, blockedState: blockedState, evidence: evidence) }
            .sorted { (stateRank($0.state), $0.item.name, $0.item.path) < (stateRank($1.state), $1.item.name, $1.item.path) }
    }

    private func resolveSkillItems(
        _ candidates: [SkillItem],
        name: KeyPath<SkillItem, String>,
        context: ResolutionContext,
        blockedState: (SkillItem) -> InventoryResolutionState?,
        evidence: (SkillItem, SkillItem) -> [String]
    ) -> [SkillResolution] {
        Dictionary(grouping: candidates, by: { $0[keyPath: name].lowercased() })
            .flatMap { group in resolveGroup(group.value, context: context, blockedState: blockedState, evidence: evidence) }
            .sorted { (stateRank($0.state), $0.item.name, $0.item.path) < (stateRank($1.state), $1.item.name, $1.item.path) }
    }

    private func resolveGroup(
        _ group: [MCPItem],
        context: ResolutionContext,
        blockedState: (MCPItem) -> InventoryResolutionState?,
        evidence: (MCPItem, MCPItem) -> [String]
    ) -> [MCPResolution] {
        guard let winner = ordered(group, context: context).first else { return [] }
        return ordered(group, context: context).map { item in
            MCPResolution(item: item, state: blockedState(item) ?? (item.id == winner.id ? .effective : .shadowed), evidence: evidence(item, winner))
        }
    }

    private func resolveGroup(
        _ group: [SkillItem],
        context: ResolutionContext,
        blockedState: (SkillItem) -> InventoryResolutionState?,
        evidence: (SkillItem, SkillItem) -> [String]
    ) -> [SkillResolution] {
        guard let winner = ordered(group, context: context).first else { return [] }
        return ordered(group, context: context).map { item in
            SkillResolution(item: item, state: blockedState(item) ?? (item.id == winner.id ? .effective : .shadowed), evidence: evidence(item, winner))
        }
    }

    private func ordered(_ items: [MCPItem], context: ResolutionContext) -> [MCPItem] {
        items.sorted { precedence($0, context: context) < precedence($1, context: context) }
    }

    private func ordered(_ items: [SkillItem], context: ResolutionContext) -> [SkillItem] {
        items.sorted { precedence($0, context: context) < precedence($1, context: context) }
    }

    private func precedence(_ item: MCPItem, context: ResolutionContext) -> (Int, Int, String) {
        (item.status == .configured ? 0 : 1, item.scope == .workspace ? 0 : 1, item.path)
    }

    private func precedence(_ item: SkillItem, context: ResolutionContext) -> (Int, Int, String) {
        (item.status == .available ? 0 : 1, item.scope == .workspace ? 0 : 1, item.path)
    }

    private func stateRank(_ state: InventoryResolutionState) -> Int {
        switch state {
        case .effective: 0
        case .shadowed: 1
        case .disabled: 2
        case .invalid: 3
        case .unknown: 4
        }
    }
}
