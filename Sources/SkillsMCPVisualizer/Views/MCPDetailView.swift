import SwiftUI

struct MCPDetailView: View {
    @Bindable var store: InventoryStore
    let item: MCPItem

    private var occurrences: [MCPItem] {
        store.snapshot.mcps.filter {
            $0.client == item.client && $0.name.caseInsensitiveCompare(item.name) == .orderedSame
        }
    }

    private var relatedDiagnostics: [InventoryDiagnostic] {
        store.snapshot.diagnostics.filter { $0.path == item.path }
    }

    private var resolution: MCPResolution? {
        InventoryResolver()
            .resolveMCP(store.snapshot.mcps, in: ResolutionContext(client: item.client, workspaceName: item.workspaceName))
            .first { $0.item.id == item.id }
    }

    private var resolutionOccurrences: [MCPResolution] {
        InventoryResolver()
            .resolveMCP(store.snapshot.mcps, in: ResolutionContext(client: item.client, workspaceName: item.workspaceName))
            .filter { $0.item.name.caseInsensitiveCompare(item.name) == .orderedSame }
    }

    private var effectiveOccurrence: MCPResolution? {
        resolutionOccurrences.first { $0.state == .effective }
    }

    private var openCodeMerge: MCPMergeResolution? {
        guard item.client == .opencode else { return nil }
        return InventoryResolver()
            .resolveOpenCodeMCP(occurrences, in: ResolutionContext(client: .opencode, workspaceName: item.workspaceName))
            .first
    }

    private var relatedPlugins: [PluginItem] {
        store.snapshot.activePlugins(containing: item)
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                HStack(alignment: .top, spacing: 14) {
                    ClientLogo(client: item.client, size: 38)
                    VStack(alignment: .leading, spacing: 5) {
                        Text(item.name).font(.largeTitle.bold())
                        Text("Static configuration · runtime unverified")
                            .font(.title3)
                            .foregroundStyle(.secondary)
                        HStack(spacing: 8) {
                            ClientBadge(client: item.client)
                            ScopeBadge(scope: item.scope)
                            StatusBadge(status: item.status, emphasis: true)
                        }
                    }
                    Spacer()
                    Button { store.toggleFavorite(item) } label: {
                        Label(store.isFavorite(item) ? "Unfavorite" : "Favorite", systemImage: store.isFavorite(item) ? "star.fill" : "star")
                    }
                    .buttonStyle(.bordered)
                }

                GroupBox("Normalized configuration") {
                    Grid(alignment: .leading, horizontalSpacing: 22, verticalSpacing: 9) {
                        MCPMetadataRow(label: "Transport", value: item.transport.rawValue)
                        MCPMetadataRow(label: "Status", value: item.status.rawValue)
                        MCPMetadataRow(label: "Client", value: item.client.rawValue)
                        MCPMetadataRow(label: "Scope", value: item.scope.rawValue)
                        MCPMetadataRow(label: "Origin", value: item.origin.displayName)
                        MCPMetadataRow(label: "Fingerprint", value: item.fingerprint)
                        if let workspaceName = item.workspaceName { MCPMetadataRow(label: "Workspace", value: workspaceName) }
                        MCPMetadataRow(label: "Occurrences", value: "\(occurrences.count)")
                    }
                    .padding(4)
                }

                GroupBox("Related active plugins") {
                    if relatedPlugins.isEmpty {
                        Text("This MCP server is not currently linked to an active installed plugin.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else {
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(relatedPlugins) { plugin in
                                InventoryRelationshipRow(name: plugin.name, detail: plugin.path, symbol: "puzzlepiece.extension")
                            }
                        }
                        .padding(4)
                    }
                }

                if let effectiveOccurrence {
                    GroupBox("Effective configuration summary") {
                        VStack(alignment: .leading, spacing: 8) {
                            Label("Likely effective static definition", systemImage: "checkmark.circle.fill")
                                .font(.headline)
                            MCPMetadataRow(label: "Endpoint", value: effectiveOccurrence.item.endpoint)
                            MCPMetadataRow(label: "Transport", value: effectiveOccurrence.item.transport.rawValue)
                            MCPMetadataRow(label: "Source", value: effectiveOccurrence.item.path)
                            Text("This is a deterministic, read-only explanation based on the selected client and workspace. Runtime trust, approval, managed policy, and connection state are not observed.")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        .padding(4)
                    }
                }

                if resolutionOccurrences.count > 1 {
                    GroupBox("Occurrence precedence") {
                        VStack(alignment: .leading, spacing: 10) {
                            ForEach(resolutionOccurrences) { occurrence in
                                VStack(alignment: .leading, spacing: 4) {
                                    HStack {
                                        Label(occurrence.state.rawValue, systemImage: occurrence.state.symbolName)
                                            .font(.headline)
                                        Spacer()
                                        ScopeBadge(scope: occurrence.item.scope)
                                    }
                                    Text(occurrence.item.path)
                                        .font(.caption.monospaced())
                                        .textSelection(.enabled)
                                    ForEach(occurrence.evidence, id: \.self) { evidence in
                                        Text(evidence)
                                            .font(.caption)
                                            .foregroundStyle(.secondary)
                                    }
                                }
                                .padding(.vertical, 4)
                                if occurrence.id != resolutionOccurrences.last?.id { Divider() }
                            }
                        }
                        .padding(4)
                    }
                }

                if let resolution {
                    GroupBox("Static resolution evidence") {
                        VStack(alignment: .leading, spacing: 8) {
                            Label(resolution.state.rawValue, systemImage: resolution.state.symbolName)
                                .font(.headline)
                            ForEach(resolution.evidence, id: \.self) { evidence in
                                Label(evidence, systemImage: "text.quote")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                        }
                        .padding(4)
                    }
                }

                if let openCodeMerge {
                    GroupBox("OpenCode merge evidence") {
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(openCodeMerge.evidence, id: \.self) { evidence in
                                Label(evidence, systemImage: "arrow.triangle.merge")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                            ForEach(openCodeMerge.fieldEvidence) { field in
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(field.field).font(.caption.weight(.semibold))
                                    Text(field.value).font(.caption.monospaced()).textSelection(.enabled)
                                    Text(field.sourcePath).font(.caption2.monospaced()).foregroundStyle(.secondary).textSelection(.enabled)
                                }
                            }
                        }
                        .padding(4)
                    }
                }

                GroupBox("Redacted endpoint") {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(item.endpoint)
                            .font(.callout.monospaced())
                            .textSelection(.enabled)
                        if !item.queryKeys.isEmpty {
                            SafeKeyRow(title: "Query keys", keys: item.queryKeys)
                        }
                        if item.hasSecretRisk {
                            Label("Potential secret-bearing values were replaced before display.", systemImage: "lock.shield")
                                .font(.caption)
                                .foregroundStyle(.orange)
                        }
                        HStack {
                            Button { store.copyToPasteboard(item.endpoint) } label: { Label("Copy Redacted Endpoint", systemImage: "doc.on.doc") }
                            Button { store.copyToPasteboard(item.path) } label: { Label("Copy Config Path", systemImage: "doc.on.doc") }
                        }
                        .buttonStyle(.bordered)
                    }
                    .padding(4)
                }

                if !item.environmentKeys.isEmpty || !item.headerKeys.isEmpty {
                    GroupBox("Safe key evidence") {
                        VStack(alignment: .leading, spacing: 8) {
                            if !item.environmentKeys.isEmpty { SafeKeyRow(title: "Environment keys", keys: item.environmentKeys) }
                            if !item.headerKeys.isEmpty { SafeKeyRow(title: "Header keys", keys: item.headerKeys) }
                            Text("Values are never shown or persisted.")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        .padding(4)
                    }
                }

                if !item.details.isEmpty {
                    GroupBox("Evidence") {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach(item.details, id: \.self) { detail in
                                Label(detail, systemImage: "checkmark.circle")
                                    .font(.caption)
                            }
                        }
                        .padding(4)
                    }
                }

                GroupBox("Source") {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(item.path).font(.callout.monospaced()).textSelection(.enabled)
                        Button { store.revealInFinder(path: item.path) } label: { Label("Reveal Configuration in Finder", systemImage: "folder") }
                            .buttonStyle(.bordered)
                    }
                    .padding(4)
                }

                if occurrences.count > 1 {
                    GroupBox("Other occurrences") {
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(occurrences) { occurrence in
                                HStack {
                                    ClientLogo(client: occurrence.client, size: 18)
                                    Text(occurrence.path).font(.caption.monospaced()).textSelection(.enabled)
                                    Spacer()
                                    StatusBadge(status: occurrence.status)
                                }
                            }
                        }
                        .padding(4)
                    }
                }

                if !relatedDiagnostics.isEmpty {
                    GroupBox("Diagnostics") {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach(relatedDiagnostics) { diagnostic in
                                Label(diagnostic.message, systemImage: diagnostic.severity == .error ? "xmark.octagon" : "exclamationmark.triangle")
                                    .font(.caption)
                            }
                        }
                        .padding(4)
                    }
                }
            }
            .padding(28)
        }
        .navigationTitle(item.name)
    }
}

private struct SafeKeyRow: View {
    let title: String
    let keys: [String]

    var body: some View {
        LabeledContent(title) {
            Text(keys.joined(separator: ", "))
                .font(.caption.monospaced())
                .textSelection(.enabled)
                .multilineTextAlignment(.trailing)
        }
    }
}

private struct MCPMetadataRow: View {
    let label: String
    let value: String

    var body: some View {
        GridRow {
            Text(label).foregroundStyle(.secondary)
            Text(value).textSelection(.enabled)
        }
    }
}
