import AppKit
import SwiftUI

struct ClientLogo: View {
    let client: AgentClient
    var size: CGFloat = 20

    var body: some View {
        if let image {
            Image(nsImage: image)
                .resizable()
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
        case .copilot: "github"
        case .vscode: "vscode"
        case .claude: "anthropic"
        case .codex: "openai"
        case .cursor: "cursor"
        case .opencode: "opencode"
        case .cowork: "microsoft-copilot"
        }
    }

    private var image: NSImage? {
        guard !logoName.isEmpty, let url = Bundle.module.url(forResource: logoName, withExtension: "svg", subdirectory: "Logos") else { return nil }
        return NSImage(contentsOf: url)
    }
}
