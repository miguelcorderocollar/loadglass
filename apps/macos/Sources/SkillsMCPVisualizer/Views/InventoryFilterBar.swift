import SwiftUI

struct InventoryFilterBar: View {
    @Binding var client: AgentClient?
    @Binding var scope: InventoryScope?
    @Binding var favoritesOnly: Bool
    let availableClients: [AgentClient]
    var origin: Binding<InventoryOriginFilter?>? = nil
    var riskOnly: Binding<Bool>? = nil

    var body: some View {
        HStack(spacing: 10) {
            Picker("Client", selection: $client) {
                Text("All clients").tag(AgentClient?.none)
                Divider()
                ForEach(availableClients) { client in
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

            if let origin {
                Picker("Origin", selection: origin) {
                    Text("All origins").tag(InventoryOriginFilter?.none)
                    Divider()
                    ForEach(InventoryOriginFilter.allCases) { filter in
                        Text(filter.rawValue).tag(InventoryOriginFilter?.some(filter))
                    }
                }
                .labelsHidden()
                .frame(maxWidth: 165)
            }

            Toggle(isOn: $favoritesOnly) {
                Label("Favorites only", systemImage: favoritesOnly ? "star.fill" : "star")
            }
            .toggleStyle(.button)

            if let riskOnly {
                Toggle(isOn: riskOnly) {
                    Label("Redacted values", systemImage: "eye.slash")
                }
                .toggleStyle(.button)
            }

            Spacer()
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .background(.bar)
    }
}
