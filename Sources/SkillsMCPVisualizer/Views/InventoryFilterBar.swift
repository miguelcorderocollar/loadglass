import SwiftUI

struct InventoryFilterBar: View {
    @Binding var client: AgentClient?
    @Binding var scope: InventoryScope?
    @Binding var favoritesOnly: Bool

    var body: some View {
        HStack(spacing: 10) {
            Picker("Client", selection: $client) {
                Text("All clients").tag(AgentClient?.none)
                Divider()
                ForEach(AgentClient.allCases) { client in
                    Text(client.rawValue).tag(AgentClient?.some(client))
                }
            }
            .labelsHidden()
            .frame(maxWidth: 180)

            Picker("Scope", selection: $scope) {
                Text("All scopes").tag(InventoryScope?.none)
                Divider()
                ForEach(InventoryScope.allCases, id: \.self) { scope in
                    Text(scope.rawValue).tag(InventoryScope?.some(scope))
                }
            }
            .labelsHidden()
            .frame(maxWidth: 145)

            Toggle(isOn: $favoritesOnly) {
                Label("Favorites only", systemImage: favoritesOnly ? "star.fill" : "star")
            }
            .toggleStyle(.button)

            Spacer()
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(.bar)
    }
}
