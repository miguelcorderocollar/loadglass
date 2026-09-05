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
    let outcomes: [MarketplaceCatalogRefreshOutcome]
}

private struct MarketplaceCatalogFetchResult: Sendable {
    let data: Data
    let location: String
}

private enum MarketplaceCatalogFetchOutcome {
    case loaded(MarketplaceCatalogFetchResult)
    case failed(Error)
}

private enum MarketplaceCatalogLimits {
    static let maximumResponseBytes = 10_000_000
    static let maximumProcessOutputBytes = 16_000_000
}

enum MarketplaceCatalogRefreshOutcomeState: String, Equatable, Sendable {
    case loaded
    case failed

    var symbolName: String {
        switch self {
        case .loaded: "checkmark.circle.fill"
        case .failed: "exclamationmark.triangle.fill"
        }
    }
}

struct MarketplaceCatalogRefreshOutcome: Identifiable, Equatable, Sendable {
    let marketplaceName: String
    let source: String
    let state: MarketplaceCatalogRefreshOutcomeState
    let detail: String
    let pluginCount: Int?

    var id: String { marketplaceName + "|" + source }
}

struct MarketplaceCatalogRefreshProgress: Equatable, Sendable {
    let completed: Int
    let total: Int
    let message: String
    let outcomes: [MarketplaceCatalogRefreshOutcome]

    var fractionComplete: Double {
        guard total > 0 else { return 0 }
        return min(1, max(0, Double(completed) / Double(total)))
    }
}

struct GitHubAccountDiscoveryReport: Sendable {
    let accounts: [GitHubAccount]
    let message: String
    let error: String?
}

struct MarketplaceCatalogService: Sendable {
    private let parser = InventoryParser()

    func refresh(
        marketplaces: [MarketplaceItem],
        selectedGitHubAccount: GitHubAccount?,
        progress: (@Sendable (MarketplaceCatalogRefreshProgress) -> Void)? = nil
    ) async -> MarketplaceCatalogRefreshReport {
        var catalogs: [MarketplaceCatalogPayload] = []
        var messages: [String] = []
        var outcomes: [MarketplaceCatalogRefreshOutcome] = []
        let remoteMarketplaces = marketplaces.filter { !$0.isLocal && $0.source != nil }

        progress?(MarketplaceCatalogRefreshProgress(
            completed: 0,
            total: remoteMarketplaces.count,
            message: "Preparing \(remoteMarketplaces.count) registered catalog" + (remoteMarketplaces.count == 1 ? "…" : "s…"),
            outcomes: outcomes
        ))

        var fetchedByKey: [String: MarketplaceCatalogFetchOutcome] = [:]

        for (index, marketplace) in remoteMarketplaces.enumerated() {
            guard let source = marketplace.source else { continue }
            if Task.isCancelled { break }
            progress?(MarketplaceCatalogRefreshProgress(
                completed: index,
                total: remoteMarketplaces.count,
                message: "Checking \(marketplace.name) at \(source)…",
                outcomes: outcomes
            ))
            do {
                let fetchKey = source.lowercased() + "|" + marketplace.client.rawValue + "|" + (selectedGitHubAccount?.id ?? "public")
                let fetched: MarketplaceCatalogFetchResult
                if let outcome = fetchedByKey[fetchKey] {
                    switch outcome {
                    case let .loaded(value): fetched = value
                    case let .failed(error): throw error
                    }
                } else {
                    do {
                        fetched = try await fetch(source: source, client: marketplace.client, account: selectedGitHubAccount)
                        fetchedByKey[fetchKey] = .loaded(fetched)
                    } catch {
                        fetchedByKey[fetchKey] = .failed(error)
                        throw error
                    }
                }
                progress?(MarketplaceCatalogRefreshProgress(
                    completed: index,
                    total: remoteMarketplaces.count,
                    message: "Received catalog metadata from \(marketplace.name); validating JSON…",
                    outcomes: outcomes
                ))
                let text = String(decoding: fetched.data, as: UTF8.self)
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
                    let detail = "Catalog was not valid marketplace JSON."
                    messages.append(marketplace.name + ": " + detail)
                    outcomes.append(MarketplaceCatalogRefreshOutcome(marketplaceName: marketplace.name, source: source, state: .failed, detail: detail, pluginCount: nil))
                    progress?(MarketplaceCatalogRefreshProgress(completed: index + 1, total: remoteMarketplaces.count, message: "Failed \(marketplace.name): \(detail)", outcomes: outcomes))
                    continue
                }
                catalogs.append(MarketplaceCatalogPayload(registration: marketplace, marketplace: value.marketplace, plugins: value.plugins))
                let detail = "Loaded catalog with \(value.plugins.count) plugin entr" + (value.plugins.count == 1 ? "y" : "ies") + " from \(fetched.location)."
                outcomes.append(MarketplaceCatalogRefreshOutcome(marketplaceName: marketplace.name, source: source, state: .loaded, detail: detail, pluginCount: value.plugins.count))
                progress?(MarketplaceCatalogRefreshProgress(completed: index + 1, total: remoteMarketplaces.count, message: "Loaded \(marketplace.name): \(detail)", outcomes: outcomes))
            } catch {
                if Task.isCancelled { break }
                let detail = error.localizedDescription
                messages.append(marketplace.name + ": " + detail)
                outcomes.append(MarketplaceCatalogRefreshOutcome(marketplaceName: marketplace.name, source: source, state: .failed, detail: detail, pluginCount: nil))
                progress?(MarketplaceCatalogRefreshProgress(completed: index + 1, total: remoteMarketplaces.count, message: "Failed \(marketplace.name): \(detail)", outcomes: outcomes))
            }
        }

        if !remoteMarketplaces.isEmpty && catalogs.isEmpty && messages.isEmpty {
            messages.append("No registered marketplace has a fetchable source.")
        }
        return MarketplaceCatalogRefreshReport(catalogs: catalogs, messages: messages, outcomes: outcomes)
    }

    func discoverGitHubAccounts() async -> GitHubAccountDiscoveryReport {
        do {
            let data = try await Task.detached(priority: .utility) {
                try runGitHubCLI(arguments: ["auth", "status", "--json", "hosts"])
            }.value
            let accounts = Self.parseGitHubAccounts(data: data)
            return GitHubAccountDiscoveryReport(accounts: accounts, message: Self.accountDiscoveryMessage(for: accounts), error: nil)
        } catch {
            return GitHubAccountDiscoveryReport(accounts: [], message: "GitHub CLI check failed: \(error.localizedDescription)", error: error.localizedDescription)
        }
    }

    static func accountDiscoveryMessage(for accounts: [GitHubAccount]) -> String {
        guard !accounts.isEmpty else { return "GitHub CLI responded, but no authenticated accounts were found." }
        let active = accounts.filter(\.isActive)
        if let account = active.first {
            return "GitHub CLI connected. Found \(accounts.count) account" + (accounts.count == 1 ? "" : "s") + "; active account: \(account.label)."
        }
        return "GitHub CLI connected. Found \(accounts.count) account" + (accounts.count == 1 ? "" : "s") + ", but none is active."
    }

    static func candidatePaths(for client: AgentClient) -> [String] {
        let preferred: [String]
        switch client {
        case .shared:
            preferred = []
        case .codex:
            preferred = [".agents/plugins/marketplace.json", ".agents/plugins/api_marketplace.json"]
        case .claude:
            preferred = [".claude-plugin/marketplace.json"]
        case .copilot, .vscode:
            preferred = [".github/plugin/marketplace.json", ".github/plugins/marketplace.json"]
        case .cursor, .opencode, .cowork:
            preferred = []
        }

        // A registration's client is not necessarily the catalog's authoring
        // convention. VS Code settings, for example, can register Claude or
        // Codex marketplace repositories. Try that client's convention first,
        // then the other stable catalog locations so the repository itself is
        // the source of truth for its layout.
        let allKnownPaths = [
            ".agents/plugins/marketplace.json",
            ".agents/plugins/api_marketplace.json",
            ".claude-plugin/marketplace.json",
            ".github/plugin/marketplace.json",
            ".github/plugins/marketplace.json",
            "marketplace.json"
        ]
        var seen = Set<String>()
        return (preferred + allKnownPaths).filter { seen.insert($0).inserted }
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

    private func fetch(source: String, client: AgentClient, account: GitHubAccount?) async throws -> MarketplaceCatalogFetchResult {
        try Task.checkCancellation()
        switch MarketplaceCatalogSource(source) {
        case let .github(host, owner, repository):
            if let account, account.host.caseInsensitiveCompare(host) == .orderedSame {
                guard account.isActive else {
                    throw MarketplaceCatalogError.inactiveAccount("The selected GitHub account is not active in gh. Switch gh to that account, then refresh again; the app never changes gh authentication state.")
                }
                var lastError: Error?
                for path in Self.candidatePaths(for: client) {
                    try Task.checkCancellation()
                    do {
                        return try await fetchGitHubWithCLI(host: host, owner: owner, repository: repository, path: path)
                    } catch {
                        lastError = error
                    }
                }
                if let lastError, case let MarketplaceCatalogError.unsupportedSource(message) = lastError {
                    throw MarketplaceCatalogError.unsupportedSource(message)
                }
                let diagnostic = lastError.map { " Last diagnostic: \($0.localizedDescription)" } ?? ""
                throw MarketplaceCatalogError.notFound("No readable catalog file was found in \(owner)/\(repository). Tried: \(Self.candidatePaths(for: client).joined(separator: ", ")).\(diagnostic)")
            }

            var lastError: Error?
            for path in Self.candidatePaths(for: client) {
                try Task.checkCancellation()
                let url = rawGitHubURL(host: host, owner: owner, repository: repository, path: path)
                do {
                    return try await fetchURL(url)
                } catch {
                    lastError = error
                }
            }
            if let lastError, let catalogError = lastError as? MarketplaceCatalogError, case .unsupportedSource = catalogError {
                throw catalogError
            }
            throw MarketplaceCatalogError.privateRepository("GitHub catalog access failed for \(owner)/\(repository). Select a matching authenticated account in Settings if this repository is private.")
        case let .url(url):
            return try await fetchURL(url)
        case let .unsupported(value):
            throw MarketplaceCatalogError.unsupportedSource(value)
        }
    }

    private func fetchGitHubWithCLI(host: String, owner: String, repository: String, path: String) async throws -> MarketplaceCatalogFetchResult {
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
        guard content.count <= MarketplaceCatalogLimits.maximumResponseBytes else {
            throw MarketplaceCatalogError.responseTooLarge
        }
        return MarketplaceCatalogFetchResult(data: content, location: path)
    }

    private func fetchURL(_ url: URL) async throws -> MarketplaceCatalogFetchResult {
        var request = URLRequest(url: url)
        request.timeoutInterval = 20
        request.setValue("SkillsMCPVisualizer catalog reader", forHTTPHeaderField: "User-Agent")
        let (data, response) = try await URLSession.shared.data(for: request)
        guard data.count <= MarketplaceCatalogLimits.maximumResponseBytes else {
            throw MarketplaceCatalogError.responseTooLarge
        }
        guard let httpResponse = response as? HTTPURLResponse, (200..<300).contains(httpResponse.statusCode) else {
            throw MarketplaceCatalogError.httpFailure
        }
        return MarketplaceCatalogFetchResult(data: data, location: url.absoluteString)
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
    case commandFailed(String)
    case commandTimedOut
    case inactiveAccount(String)
    case notFound(String)
    case privateRepository(String)
    case unsupportedSource(String)
    case responseTooLarge

    var errorDescription: String? {
        switch self {
        case .httpFailure:
            "The catalog URL returned an error response."
        case .invalidGitHubResponse:
            "GitHub returned a response without readable catalog contents."
        case .responseTooLarge:
            "The catalog response exceeded the 10 MB safety limit."
        case let .commandFailed(message):
            message.isEmpty
                ? "GitHub CLI returned an error while checking authentication or reading the catalog."
                : "GitHub CLI returned an error: \(message)"
        case .commandTimedOut:
            "GitHub CLI did not respond within 20 seconds."
        case let .notFound(message), let .privateRepository(message), let .inactiveAccount(message), let .unsupportedSource(message):
            message
        }
    }
}

private final class LockedData: @unchecked Sendable {
    private let lock = NSLock()
    private let maximumBytes: Int
    private var data = Data()
    private var truncated = false

    init(maximumBytes: Int = MarketplaceCatalogLimits.maximumProcessOutputBytes) {
        self.maximumBytes = maximumBytes
    }

    func append(_ value: Data) {
        guard !value.isEmpty else { return }
        lock.lock()
        let remaining = maximumBytes - data.count
        if remaining <= 0 {
            truncated = true
        } else if value.count > remaining {
            data.append(value.prefix(remaining))
            truncated = true
        } else {
            data.append(value)
        }
        lock.unlock()
    }

    var value: Data {
        lock.lock()
        defer { lock.unlock() }
        return data
    }

    var wasTruncated: Bool {
        lock.lock()
        defer { lock.unlock() }
        return truncated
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

    return try runProcess(executablePath: executablePath, arguments: arguments)
}

func runProcess(executablePath: String, arguments: [String]) throws -> Data {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: executablePath)
    process.arguments = arguments
    let output = Pipe()
    let error = Pipe()
    process.standardOutput = output
    process.standardError = error

    // Read both pipes concurrently. Waiting for the process before draining
    // stdout deadlocks when a catalog is larger than the OS pipe buffer (the
    // awesome-copilot catalog is large enough to hit that limit).
    try process.run()
    let outputData = LockedData()
    let errorData = LockedData()
    let readers = DispatchGroup()
    readers.enter()
    DispatchQueue.global(qos: .utility).async {
        defer { readers.leave() }
        outputData.append(output.fileHandleForReading.readDataToEndOfFile())
    }
    readers.enter()
    DispatchQueue.global(qos: .utility).async {
        defer { readers.leave() }
        errorData.append(error.fileHandleForReading.readDataToEndOfFile())
    }

    let deadline = Date().addingTimeInterval(20)
    while process.isRunning && Date() < deadline {
        Thread.sleep(forTimeInterval: 0.05)
    }
    guard !process.isRunning else {
        process.terminate()
        process.waitUntilExit()
        readers.wait()
        throw MarketplaceCatalogError.commandTimedOut
    }
    readers.wait()
    guard !outputData.wasTruncated && !errorData.wasTruncated else {
        throw MarketplaceCatalogError.responseTooLarge
    }
    let data = outputData.value
    guard process.terminationStatus == 0 else {
        let message = String(decoding: errorData.value, as: UTF8.self)
            .trimmingCharacters(in: .whitespacesAndNewlines)
        throw MarketplaceCatalogError.commandFailed(message)
    }
    return data
}
