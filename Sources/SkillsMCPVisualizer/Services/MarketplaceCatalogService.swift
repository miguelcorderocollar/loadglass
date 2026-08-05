import Foundation

struct GitHubAccount: Hashable, Identifiable, Sendable {
    let host: String
    let login: String
    let isActive: Bool

    var id: String { host + "|" + login }
    var label: String { login + " · " + host }
}

enum MarketplaceCatalogSource: Equatable, Sendable {
    case github(host: String, owner: String, repository: String)
    case url(URL)
    case unsupported(String)

    init(_ rawValue: String) {
        let rawValue = rawValue.trimmingCharacters(in: .whitespacesAndNewlines)
        if let url = URL(string: rawValue), let host = url.host?.lowercased() {
            let pathParts = url.path
                .split(separator: "/")
                .map(String.init)
                .filter { !$0.isEmpty }
            if host == "github.com", pathParts.count >= 2 {
                self = .github(host: host, owner: pathParts[0], repository: pathParts[1].replacingOccurrences(of: ".git", with: ""))
                return
            }
            self = .url(url)
            return
        }

        let shorthand = rawValue.hasPrefix("github:") ? String(rawValue.dropFirst("github:".count)) : rawValue
        let parts = shorthand.split(separator: "/").map(String.init)
        if parts.count == 2, !parts.contains(where: { $0.isEmpty }) {
            self = .github(host: "github.com", owner: parts[0], repository: parts[1].replacingOccurrences(of: ".git", with: ""))
        } else {
            self = .unsupported(rawValue)
        }
    }
}

struct MarketplaceCatalogPayload: Sendable {
    let registration: MarketplaceItem
    let marketplace: MarketplaceItem
    let plugins: [PluginItem]
}

struct MarketplaceCatalogRefreshReport: Sendable {
    let catalogs: [MarketplaceCatalogPayload]
    let messages: [String]
}

struct MarketplaceCatalogService: Sendable {
    private let parser = InventoryParser()

    func refresh(
        marketplaces: [MarketplaceItem],
        selectedGitHubAccount: GitHubAccount?
    ) async -> MarketplaceCatalogRefreshReport {
        var catalogs: [MarketplaceCatalogPayload] = []
        var messages: [String] = []

        for marketplace in marketplaces where !marketplace.isLocal && marketplace.source != nil {
            do {
                guard let source = marketplace.source else { continue }
                let data = try await fetch(source: source, client: marketplace.client, account: selectedGitHubAccount)
                let text = String(decoding: data, as: UTF8.self)
                let parsed = parser.parseMarketplace(
                    text,
                    client: marketplace.client,
                    scope: marketplace.scope,
                    workspaceName: nil,
                    path: marketplace.path,
                    source: marketplace.source,
                    isLocal: false,
                    isRegistered: true,
                    origin: marketplace.origin
                )
                for issue in parsed.issues {
                    messages.append(marketplace.name + ": " + issue.message)
                }
                guard let value = parsed.value else {
                    messages.append(marketplace.name + ": catalog was not valid marketplace JSON")
                    continue
                }
                catalogs.append(MarketplaceCatalogPayload(registration: marketplace, marketplace: value.marketplace, plugins: value.plugins))
            } catch {
                messages.append(marketplace.name + ": " + error.localizedDescription)
            }
        }

        if marketplaces.contains(where: { !$0.isLocal && $0.source != nil }) && catalogs.isEmpty && messages.isEmpty {
            messages.append("No registered marketplace has a fetchable source.")
        }
        return MarketplaceCatalogRefreshReport(catalogs: catalogs, messages: messages)
    }

    func discoverGitHubAccounts() async -> [GitHubAccount] {
        await Task.detached(priority: .utility) {
            guard let data = try? runGitHubCLI(arguments: ["auth", "status", "--json", "hosts"]) else { return [] }
            return Self.parseGitHubAccounts(data: data)
        }.value
    }

    static func candidatePaths(for client: AgentClient) -> [String] {
        switch client {
        case .codex:
            [".agents/plugins/marketplace.json", ".agents/plugins/api_marketplace.json", "marketplace.json"]
        case .claude:
            [".claude-plugin/marketplace.json", "marketplace.json"]
        case .copilot, .vscode:
            [".github/plugin/marketplace.json", ".github/plugins/marketplace.json", "marketplace.json"]
        case .cursor, .opencode, .cowork:
            ["marketplace.json"]
        }
    }

    static func parseGitHubAccounts(data: Data) -> [GitHubAccount] {
        guard
            let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let hosts = object["hosts"] as? [String: Any]
        else { return [] }

        return hosts.flatMap { host, value in
            (value as? [[String: Any]] ?? []).compactMap { entry in
                guard let login = (entry["login"] as? String) ?? (entry["user"] as? String), !login.isEmpty else { return nil }
                return GitHubAccount(host: (entry["host"] as? String) ?? host, login: login, isActive: entry["active"] as? Bool ?? false)
            }
        }
        .sorted { left, right in
            if left.isActive != right.isActive { return left.isActive }
            return left.label.localizedStandardCompare(right.label) == .orderedAscending
        }
    }

    private func fetch(source: String, client: AgentClient, account: GitHubAccount?) async throws -> Data {
        switch MarketplaceCatalogSource(source) {
        case let .github(host, owner, repository):
            if let account, account.host.caseInsensitiveCompare(host) == .orderedSame {
                guard account.isActive else {
                    throw MarketplaceCatalogError.inactiveAccount("The selected GitHub account is not active in gh. Switch gh to that account, then refresh again; the app never changes gh authentication state.")
                }
                for path in Self.candidatePaths(for: client) {
                    if let data = try? await fetchGitHubWithCLI(host: host, owner: owner, repository: repository, path: path) {
                        return data
                    }
                }
                throw MarketplaceCatalogError.notFound("GitHub catalog paths were not found for " + owner + "/" + repository + ".")
            }

            for path in Self.candidatePaths(for: client) {
                let url = rawGitHubURL(host: host, owner: owner, repository: repository, path: path)
                if let data = try? await fetchURL(url) { return data }
            }
            throw MarketplaceCatalogError.privateRepository("GitHub catalog access failed. Select a matching authenticated account in Settings if this repository is private.")
        case let .url(url):
            return try await fetchURL(url)
        case let .unsupported(value):
            throw MarketplaceCatalogError.unsupportedSource(value)
        }
    }

    private func fetchGitHubWithCLI(host: String, owner: String, repository: String, path: String) async throws -> Data {
        let data = try await Task.detached(priority: .utility) {
            try runGitHubCLI(arguments: ["api", "--hostname", host, "repos/" + owner + "/" + repository + "/contents/" + path])
        }.value
        guard
            let object = try JSONSerialization.jsonObject(with: data) as? [String: Any],
            let encodedContent = object["content"] as? String,
            let content = Data(base64Encoded: encodedContent, options: .ignoreUnknownCharacters)
        else {
            throw MarketplaceCatalogError.invalidGitHubResponse
        }
        return content
    }

    private func fetchURL(_ url: URL) async throws -> Data {
        var request = URLRequest(url: url)
        request.timeoutInterval = 20
        request.setValue("SkillsMCPVisualizer catalog reader", forHTTPHeaderField: "User-Agent")
        let (data, response) = try await URLSession.shared.data(for: request)
        guard let httpResponse = response as? HTTPURLResponse, (200..<300).contains(httpResponse.statusCode) else {
            throw MarketplaceCatalogError.httpFailure
        }
        return data
    }

    private func rawGitHubURL(host: String, owner: String, repository: String, path: String) -> URL {
        if host.caseInsensitiveCompare("github.com") == .orderedSame {
            return URL(string: "https://raw.githubusercontent.com/" + owner + "/" + repository + "/HEAD/" + path)!
        }
        return URL(string: "https://" + host + "/" + owner + "/" + repository + "/raw/HEAD/" + path)!
    }
}

enum MarketplaceCatalogError: LocalizedError, Sendable {
    case httpFailure
    case invalidGitHubResponse
    case inactiveAccount(String)
    case notFound(String)
    case privateRepository(String)
    case unsupportedSource(String)

    var errorDescription: String? {
        switch self {
        case .httpFailure:
            "The catalog URL returned an error response."
        case .invalidGitHubResponse:
            "GitHub returned a response without readable catalog contents."
        case let .notFound(message), let .privateRepository(message), let .inactiveAccount(message), let .unsupportedSource(message):
            message
        }
    }
}

private func runGitHubCLI(arguments: [String]) throws -> Data {
    let executableCandidates = [
        "/opt/homebrew/bin/gh",
        "/usr/local/bin/gh",
        "/usr/bin/gh"
    ]
    guard let executablePath = executableCandidates.first(where: { FileManager.default.isExecutableFile(atPath: $0) }) else {
        throw MarketplaceCatalogError.unsupportedSource("GitHub CLI (gh) is not installed. Public URL catalogs can still be refreshed.")
    }

    let process = Process()
    process.executableURL = URL(fileURLWithPath: executablePath)
    process.arguments = arguments
    let output = Pipe()
    let error = Pipe()
    process.standardOutput = output
    process.standardError = error
    try process.run()
    process.waitUntilExit()
    let data = output.fileHandleForReading.readDataToEndOfFile()
    guard process.terminationStatus == 0 else {
        throw MarketplaceCatalogError.privateRepository("GitHub CLI could not read this catalog. No credential or token was exposed to the app.")
    }
    return data
}
