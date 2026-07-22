import SwiftUI

@main
struct SkillsMCPVisualizerApp: App {
    @State private var store = InventoryStore()

    var body: some Scene {
        WindowGroup {
            ContentView(store: store)
                .frame(minWidth: 940, minHeight: 620)
        }
        .commands {
            CommandGroup(after: .newItem) {
                Button("Add Workspace…") { store.chooseWorkspace() }
                    .keyboardShortcut("o", modifiers: [.command, .shift])
            }
            CommandGroup(after: .toolbar) {
                Button("Rescan Inventory") { store.scan() }
                    .keyboardShortcut("r", modifiers: .command)
            }
        }

        Settings {
            SettingsView(store: store)
        }
    }
}
