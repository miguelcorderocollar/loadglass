import AppKit
import SwiftUI

struct ClientLogo: View {
    let client: AgentClient
    var size: CGFloat = 20
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        if let image = BrandImage.load(named: logoName, fileExtension: client == .codex ? "png" : "svg") {
            Image(nsImage: image)
                .resizable()
                .interpolation(.high)
                .antialiased(true)
                .aspectRatio(contentMode: .fit)
                .frame(width: size, height: size)
                .accessibilityHidden(true)
        } else {
            Image(systemName: client.symbolName)
                .frame(width: size, height: size)
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
        }
    }

    private var logoName: String {
        switch client {
        case .copilot: colorScheme == .dark ? "github-copilot-dark" : "github-copilot"
        case .vscode: "vscode"
        case .claude: "claude-ai"
        case .codex: colorScheme == .dark ? "codex-dark" : "codex"
        case .cursor: colorScheme == .dark ? "cursor-dark" : "cursor"
        case .opencode: colorScheme == .dark ? "opencode-dark" : "opencode"
        case .cowork: "microsoft-copilot"
        }
    }
}

struct ProtocolLogo: View {
    var size: CGFloat = 20
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        if let image = BrandImage.load(named: "mcp", fileExtension: "png") {
            Image(nsImage: image)
                .resizable()
                .interpolation(.high)
                .antialiased(true)
                .aspectRatio(contentMode: .fit)
                .frame(width: size, height: size)
                .colorInvertIf(colorScheme == .dark)
                .accessibilityHidden(true)
        } else {
            Image(systemName: "point.3.connected.trianglepath.dotted")
                .frame(width: size, height: size)
                .accessibilityHidden(true)
        }
    }
}

private enum BrandImage {
    static func load(named name: String, fileExtension: String) -> NSImage? {
        guard let url = Bundle.module.url(forResource: name, withExtension: fileExtension) else { return nil }
        return NSImage(contentsOf: url)
    }
}

private extension View {
    @ViewBuilder func colorInvertIf(_ condition: Bool) -> some View {
        if condition { self.colorInvert() } else { self }
    }
}
