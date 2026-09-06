import SwiftUI

struct InventoryInspectorView: View {
    let snapshot: InventorySnapshot
    let isScanning: Bool
    let lastScanDuration: TimeInterval?

    var body: some View {
        Form {
            Section("Inventory") {
                InspectorRow(label: "Skills", value: "\(snapshot.uniqueSkillCount) unique · \(snapshot.skills.count) occurrences")
                InspectorRow(label: "MCP servers", value: "\(snapshot.uniqueMCPCount) unique · \(snapshot.mcps.count) occurrences")
                InspectorRow(label: "Plugins", value: "\(snapshot.plugins.filter(\.isUserInstalled).count) user-installed · \(snapshot.plugins.filter(\.isInstalled).count) local · \(snapshot.plugins.count) total evidence")
                InspectorRow(label: "Marketplaces", value: "\(snapshot.marketplaces.filter(\.catalogLoaded).count) catalogs · \(snapshot.marketplaces.count) refs")
                InspectorRow(label: "Clients", value: "\(snapshot.activeClients.count) active")
                InspectorRow(label: "Sources", value: "\(snapshot.scannedSources) read")
            }

            Section("Review signals") {
                InspectorRow(label: "Invalid", value: "\(snapshot.invalidCount)")
                InspectorRow(label: "Disabled", value: "\(snapshot.disabledCount)")
                InspectorRow(label: "Secret-risk values", value: "\(snapshot.secretRiskCount) redacted")
                InspectorRow(label: "Diagnostics", value: "\(snapshot.diagnostics.count)")
            }

            Section("Scan") {
                InspectorRow(label: "State", value: isScanning ? "Scanning…" : "Ready")
                InspectorRow(label: "Last scan", value: snapshot.scannedAt.formatted(date: .abbreviated, time: .shortened))
                if let lastScanDuration {
                    InspectorRow(label: "Duration", value: lastScanDuration.formatted(.number.precision(.fractionLength(2))) + " s")
                }
                Text("Static inventory is read-only and unverified. Plugin code is never executed. Marketplace catalogs are contacted only after the explicit opt-in in Settings.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .navigationTitle("Inspector")
        .frame(minWidth: 250)
    }
}

private struct InspectorRow: View {
    let label: String
    let value: String

    var body: some View {
        LabeledContent(label, value: value)
    }
}
