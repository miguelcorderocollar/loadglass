import SwiftUI

struct StatusBadge: View {
    let status: ArtifactStatus
    var emphasis: Bool = false

    var body: some View {
        Label(status.rawValue, systemImage: status.symbolName)
            .font(.caption.weight(emphasis ? .semibold : .medium))
            .foregroundStyle(statusColor)
            .padding(.horizontal, 7)
            .padding(.vertical, 3)
            .background(statusColor.opacity(0.13), in: Capsule())
            .accessibilityLabel("Status: \(status.rawValue)")
    }

    private var statusColor: Color {
        switch status {
        case .available: .green
        case .configured: .blue
        case .disabled: .orange
        case .invalid: .red
        case .inaccessible: .secondary
        }
    }
}
