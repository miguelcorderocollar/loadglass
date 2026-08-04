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

struct SkillResolution: Identifiable, Hashable, Sendable {
    let item: SkillItem
    let state: InventoryResolutionState
    let evidence: [String]

    var id: UUID { item.id }
}

struct InventoryResolver: Sendable {
    func resolveMCP(_ items: [MCPItem], in context: ResolutionContext) -> [MCPResolution] {
        let candidates = items.filter { item in
            item.client == context.client && isVisible(item.scope, workspaceName: item.workspaceName, in: context)
        }
        return resolveMCPItems(candidates, name: \.name, context: context) { item in
            item.status == .disabled ? .disabled : (item.status == .invalid ? .invalid : nil)
        } evidence: { item, winner in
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

    private func isVisible(_ scope: InventoryScope, workspaceName: String?, in context: ResolutionContext) -> Bool {
        switch scope {
        case .global: true
        case .workspace: context.workspaceName != nil && workspaceName == context.workspaceName
        }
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
