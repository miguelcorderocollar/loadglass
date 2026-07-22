import Foundation

struct InventoryScanner {
    private let fileManager = FileManager.default
    private let maximumFileSize = 2_000_000

    func scan(workspaces: [Workspace], authorizedCoworkSkillRoots: [Workspace] = []) -> InventorySnapshot {
        var skills: [SkillItem] = []
        var mcps: [MCPItem] = []
        var diagnostics: [InventoryDiagnostic] = []
        var sourceCount = 0

        for source in globalSkillSources() {
            scanSkillDirectory(
                source.url,
                primaryClient: source.primaryClient,
                compatibleClients: source.compatibleClients,
                scope: source.scope,
                workspaceName: nil,
                sourceHint: source.hint,
                skills: &skills,
                diagnostics: &diagnostics,
                sourceCount: &sourceCount
            )
        }

        for client in AgentClient.allCases {
            for url in globalMCPConfigSources(for: client) {
                scanMCPConfig(
                    url,
                    client: client,
                    scope: .global,
                    workspaceName: nil,
                    mcps: &mcps,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            }
        }

        for root in authorizedCoworkSkillRoots {
            let selectedURL = URL(fileURLWithPath: root.path, isDirectory: true)
            let skillsURL = selectedURL.lastPathComponent == "skills" ? selectedURL : selectedURL.appendingPathComponent("skills", isDirectory: true)
            scanSkillDirectory(
                skillsURL,
                primaryClient: .cowork,
                compatibleClients: [],
                scope: .global,
                workspaceName: nil,
                sourceHint: "Authorized Cowork folder: \(root.path)",
                skills: &skills,
                diagnostics: &diagnostics,
                sourceCount: &sourceCount
            )
        }

        for workspace in workspaces {
            let root = URL(fileURLWithPath: workspace.path, isDirectory: true)
            for source in projectSkillSources(in: root) {
                scanSkillDirectory(
                    source.url,
                    primaryClient: source.primaryClient,
                    compatibleClients: source.compatibleClients,
                    scope: .workspace,
                    workspaceName: workspace.name,
                    sourceHint: "\(source.hint) in \(workspace.name)",
                    skills: &skills,
                    diagnostics: &diagnostics,
                    sourceCount: &sourceCount
                )
            }

            for client in AgentClient.allCases {
                for relativePath in projectMCPConfigPaths(for: client) {
                    scanMCPConfig(
                        root.appendingPathComponent(relativePath),
                        client: client,
                        scope: .workspace,
                        workspaceName: workspace.name,
                        mcps: &mcps,
                        diagnostics: &diagnostics,
                        sourceCount: &sourceCount
                    )
                }
            }
        }

        var seenSkillSources = Set<String>()
        let uniqueSkills = skills.filter { skill in
            seenSkillSources.insert(skill.path).inserted
        }

        return InventorySnapshot(
            scannedAt: .now,
            skills: uniqueSkills.sorted { ($0.name, $0.primaryClient.rawValue, $0.path) < ($1.name, $1.primaryClient.rawValue, $1.path) },
            mcps: mcps.sorted { ($0.name, $0.client.rawValue, $0.path) < ($1.name, $1.client.rawValue, $1.path) },
            diagnostics: diagnostics.sorted { ($0.severity.rawValue, $0.message) < ($1.severity.rawValue, $1.message) },
            scannedSources: sourceCount
        )
    }

    private struct SkillSource: Sendable {
        let url: URL
        let scope: InventoryScope
        let primaryClient: AgentClient
        let compatibleClients: [AgentClient]
        let hint: String
    }

    private func globalSkillSources() -> [SkillSource] {
        let home = fileManager.homeDirectoryForCurrentUser
        let configHome = ProcessInfo.processInfo.environment["XDG_CONFIG_HOME"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".config", isDirectory: true)
        let cloudRoots = (try? fileManager.contentsOfDirectory(at: home.appendingPathComponent("Library/CloudStorage", isDirectory: true), includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])) ?? []

        return [
            SkillSource(url: home.appendingPathComponent(".copilot/skills", isDirectory: true), scope: .global, primaryClient: .copilot, compatibleClients: [.vscode], hint: "Copilot personal skills"),
            SkillSource(url: home.appendingPathComponent(".claude/skills", isDirectory: true), scope: .global, primaryClient: .claude, compatibleClients: [.vscode, .opencode], hint: "Claude personal skills"),
            SkillSource(url: home.appendingPathComponent(".agents/skills", isDirectory: true), scope: .global, primaryClient: .codex, compatibleClients: [.copilot, .vscode, .cursor, .opencode], hint: "Shared Agent Skills"),
            SkillSource(url: home.appendingPathComponent(".codex/skills", isDirectory: true), scope: .global, primaryClient: .codex, compatibleClients: [], hint: "Codex installer skills"),
            SkillSource(url: URL(fileURLWithPath: "/etc/codex/skills", isDirectory: true), scope: .global, primaryClient: .codex, compatibleClients: [], hint: "Codex admin skills"),
            SkillSource(url: home.appendingPathComponent(".cursor/skills", isDirectory: true), scope: .global, primaryClient: .cursor, compatibleClients: [], hint: "Cursor personal skills"),
            SkillSource(url: configHome.appendingPathComponent("opencode/skills", isDirectory: true), scope: .global, primaryClient: .opencode, compatibleClients: [], hint: "OpenCode global skills"),
            SkillSource(url: home.appendingPathComponent("Documents/Cowork/skills", isDirectory: true), scope: .global, primaryClient: .cowork, compatibleClients: [], hint: "Cowork personal skills")
        ] + cloudRoots.map {
            SkillSource(url: $0.appendingPathComponent("Documents/Cowork/skills", isDirectory: true), scope: .global, primaryClient: .cowork, compatibleClients: [], hint: "Cowork cloud skills")
        }
    }

    private func projectSkillSources(in root: URL) -> [SkillSource] {
        [
            SkillSource(url: root.appendingPathComponent(".github/skills", isDirectory: true), scope: .workspace, primaryClient: .copilot, compatibleClients: [.vscode], hint: "GitHub project skills"),
            SkillSource(url: root.appendingPathComponent(".claude/skills", isDirectory: true), scope: .workspace, primaryClient: .claude, compatibleClients: [.copilot, .vscode, .opencode], hint: "Claude project skills"),
            SkillSource(url: root.appendingPathComponent(".agents/skills", isDirectory: true), scope: .workspace, primaryClient: .codex, compatibleClients: [.copilot, .vscode, .cursor, .opencode], hint: "Shared project Agent Skills"),
            SkillSource(url: root.appendingPathComponent(".cursor/skills", isDirectory: true), scope: .workspace, primaryClient: .cursor, compatibleClients: [], hint: "Cursor project skills"),
            SkillSource(url: root.appendingPathComponent(".opencode/skills", isDirectory: true), scope: .workspace, primaryClient: .opencode, compatibleClients: [], hint: "OpenCode project skills"),
            SkillSource(url: root.appendingPathComponent("Cowork/skills", isDirectory: true), scope: .workspace, primaryClient: .cowork, compatibleClients: [], hint: "Cowork workspace skills")
        ]
    }

    private func globalMCPConfigSources(for client: AgentClient) -> [URL] {
        let home = fileManager.homeDirectoryForCurrentUser
        let configHome = ProcessInfo.processInfo.environment["XDG_CONFIG_HOME"].map(URL.init(fileURLWithPath:))
            ?? home.appendingPathComponent(".config", isDirectory: true)
        return switch client {
        case .codex:
            [home.appendingPathComponent(".codex/config.toml")]
        case .claude:
            [home.appendingPathComponent(".claude.json")]
        case .cursor:
            [home.appendingPathComponent(".cursor/mcp.json")]
        case .vscode:
            [home.appendingPathComponent("Library/Application Support/Code/User/mcp.json")]
        case .copilot:
            [home.appendingPathComponent(".copilot/mcp-config.json")]
        case .opencode:
            [
                configHome.appendingPathComponent("opencode/opencode.json"),
                configHome.appendingPathComponent("opencode/opencode.jsonc")
            ]
        case .cowork:
            []
        }
    }

    private func projectMCPConfigPaths(for client: AgentClient) -> [String] {
        switch client {
        case .codex: [".codex/config.toml"]
        case .claude: [".mcp.json"]
        case .cursor: [".cursor/mcp.json"]
        case .vscode: [".vscode/mcp.json"]
        case .copilot: [".mcp.json", ".github/mcp.json"]
        case .opencode: ["opencode.json", "opencode.jsonc"]
        case .cowork: []
        }
    }

    private func scanSkillDirectory(
        _ directory: URL,
        primaryClient: AgentClient,
        compatibleClients: [AgentClient],
        scope: InventoryScope,
        workspaceName: String?,
        sourceHint: String,
        skills: inout [SkillItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) {
        guard directoryExists(directory) else { return }
        sourceCount += 1

        do {
            let entries = try fileManager.contentsOfDirectory(at: directory, includingPropertiesForKeys: [.isDirectoryKey, .isSymbolicLinkKey], options: [.skipsHiddenFiles])
            for entry in entries {
                let skillFile = entry.appendingPathComponent("SKILL.md")
                guard fileManager.fileExists(atPath: skillFile.path) else { continue }
                guard let text = boundedText(at: skillFile, client: primaryClient, diagnostics: &diagnostics) else { continue }
                let metadata = parseSkillMetadata(text)
                let resourceValues = try? entry.resourceValues(forKeys: [.isSymbolicLinkKey])
                let displayName = metadata.name.isEmpty ? entry.lastPathComponent : metadata.name
                let status: ArtifactStatus = metadata.isValid ? .available : .invalid
                if !metadata.isValid {
                    diagnostics.append(InventoryDiagnostic(
                        severity: .warning,
                        client: primaryClient,
                        message: "Skill is missing required name or description frontmatter.",
                        path: skillFile.path
                    ))
                }
                skills.append(SkillItem(
                    name: displayName,
                    summary: metadata.description.isEmpty ? "No skill description" : metadata.description,
                    version: metadata.version,
                    primaryClient: primaryClient,
                    compatibleClients: compatibleClients,
                    scope: scope,
                    status: status,
                    path: skillFile.path,
                    workspaceName: workspaceName,
                    isSymlink: resourceValues?.isSymbolicLink ?? false,
                    sourceHint: sourceHint
                ))
            }
        } catch {
            diagnostics.append(InventoryDiagnostic(severity: .warning, client: primaryClient, message: "Could not read skills directory: \(error.localizedDescription)", path: directory.path))
        }
    }

    private func scanMCPConfig(
        _ file: URL,
        client: AgentClient,
        scope: InventoryScope,
        workspaceName: String?,
        mcps: inout [MCPItem],
        diagnostics: inout [InventoryDiagnostic],
        sourceCount: inout Int
    ) {
        guard fileManager.fileExists(atPath: file.path) else { return }
        sourceCount += 1
        guard let text = boundedText(at: file, client: client, diagnostics: &diagnostics) else { return }

        if file.pathExtension.lowercased() == "toml" {
            let items = parseTOMLMCP(text, client: client, scope: scope, workspaceName: workspaceName, path: file.path)
            if items.isEmpty && text.contains("mcp_servers") {
                diagnostics.append(InventoryDiagnostic(severity: .warning, client: client, message: "No Codex MCP server tables could be parsed.", path: file.path))
            }
            mcps.append(contentsOf: items)
            return
        }

        guard let object = parseJSONObject(text) else {
            diagnostics.append(InventoryDiagnostic(severity: .error, client: client, message: "Could not parse MCP JSON/JSONC configuration.", path: file.path))
            return
        }
        mcps.append(contentsOf: parseJSONMCP(object, client: client, scope: scope, workspaceName: workspaceName, path: file.path))
    }

    private func directoryExists(_ url: URL) -> Bool {
        var isDirectory: ObjCBool = false
        return fileManager.fileExists(atPath: url.path, isDirectory: &isDirectory) && isDirectory.boolValue
    }

    private func boundedText(at url: URL, client: AgentClient, diagnostics: inout [InventoryDiagnostic]) -> String? {
        let size = (try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
        guard size <= maximumFileSize else {
            diagnostics.append(InventoryDiagnostic(severity: .warning, client: client, message: "Skipped file larger than 2 MB.", path: url.path))
            return nil
        }
        do {
            return try String(contentsOf: url, encoding: .utf8)
        } catch {
            diagnostics.append(InventoryDiagnostic(severity: .warning, client: client, message: "Could not read source: \(error.localizedDescription)", path: url.path))
            return nil
        }
    }
}

extension InventoryScanner {
    struct SkillMetadata {
        let name: String
        let description: String
        let version: String?
        var isValid: Bool { !name.isEmpty && !description.isEmpty }
    }

    func parseSkillMetadata(_ text: String) -> SkillMetadata {
        guard text.hasPrefix("---") else { return SkillMetadata(name: "", description: "", version: nil) }
        let lines = text.components(separatedBy: .newlines)
        guard let closingIndex = lines.dropFirst().firstIndex(of: "---") else { return SkillMetadata(name: "", description: "", version: nil) }
        let frontmatter = lines[1..<closingIndex]
        var name = ""
        var description = ""
        var version: String?
        var index = frontmatter.startIndex

        while index < frontmatter.endIndex {
            let rawLine = frontmatter[index]
            guard !rawLine.hasPrefix(" "), !rawLine.hasPrefix("\t") else {
                index = frontmatter.index(after: index)
                continue
            }

            let line = rawLine.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("name:") {
                name = scalarValue(String(line.dropFirst("name:".count)))
            } else if line.hasPrefix("description:") {
                let rawValue = String(line.dropFirst("description:".count)).trimmingCharacters(in: .whitespaces)
                if isBlockScalar(rawValue) {
                    let block = multilineValue(in: frontmatter, after: index)
                    description = normalizedDescription(block.value)
                    index = block.nextIndex
                    continue
                }
                description = scalarValue(rawValue)
            } else if line.hasPrefix("version:") {
                version = scalarValue(String(line.dropFirst("version:".count)))
            }
            index = frontmatter.index(after: index)
        }
        return SkillMetadata(name: name, description: description, version: version)
    }

    func isBlockScalar(_ value: String) -> Bool {
        let indicator = value.prefix(1)
        guard indicator == ">" || indicator == "|" else { return false }
        return value.dropFirst().allSatisfy { $0 == "+" || $0 == "-" || $0.isNumber }
    }

    func multilineValue(in lines: ArraySlice<String>, after headerIndex: ArraySlice<String>.Index) -> (value: String, nextIndex: ArraySlice<String>.Index) {
        var index = lines.index(after: headerIndex)
        var values: [String] = []

        while index < lines.endIndex {
            let line = lines[index]
            if !line.isEmpty && !line.hasPrefix(" ") && !line.hasPrefix("\t") { break }
            values.append(line.trimmingCharacters(in: .whitespaces))
            index = lines.index(after: index)
        }

        return (values.joined(separator: "\n"), index)
    }

    func normalizedDescription(_ value: String) -> String {
        value
            .split(whereSeparator: \.isWhitespace)
            .joined(separator: " ")
    }

    func scalarValue(_ value: String) -> String {
        value.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
    }

    func parseJSONObject(_ text: String) -> [String: Any]? {
        let stripped = stripJSONC(text)
        guard let data = stripped.data(using: .utf8) else { return nil }
        return try? JSONSerialization.jsonObject(with: data) as? [String: Any]
    }

    func stripJSONC(_ text: String) -> String {
        let characters = Array(text)
        var output = ""
        var index = 0
        var inString = false
        var escaped = false

        while index < characters.count {
            let character = characters[index]
            if inString {
                output.append(character)
                if escaped {
                    escaped = false
                } else if character == "\\" {
                    escaped = true
                } else if character == "\"" {
                    inString = false
                }
                index += 1
                continue
            }

            if character == "\"" {
                inString = true
                output.append(character)
                index += 1
            } else if character == "/", index + 1 < characters.count, characters[index + 1] == "/" {
                index += 2
                while index < characters.count, characters[index] != "\n" { index += 1 }
            } else if character == "/", index + 1 < characters.count, characters[index + 1] == "*" {
                index += 2
                while index + 1 < characters.count, !(characters[index] == "*" && characters[index + 1] == "/") { index += 1 }
                index = min(index + 2, characters.count)
            } else {
                output.append(character)
                index += 1
            }
        }
        return output.replacingOccurrences(of: #",\s*([}\]])"#, with: "$1", options: .regularExpression)
    }

    func parseJSONMCP(
        _ root: [String: Any],
        client: AgentClient,
        scope: InventoryScope,
        workspaceName: String?,
        path: String
    ) -> [MCPItem] {
        var result: [MCPItem] = []
        let containers = [root["mcpServers"], root["servers"], root["mcp"]]
        for container in containers {
            guard let servers = container as? [String: Any] else { continue }
            for (name, rawConfiguration) in servers {
                guard let configuration = rawConfiguration as? [String: Any] else { continue }
                result.append(makeMCPItem(name: name, configuration: configuration, client: client, scope: scope, workspaceName: workspaceName, path: path))
            }
        }

        if client == .claude, let projects = root["projects"] as? [String: Any] {
            for (projectPath, rawProject) in projects {
                guard let project = rawProject as? [String: Any], let servers = project["mcpServers"] as? [String: Any] else { continue }
                for (name, rawConfiguration) in servers {
                    guard let configuration = rawConfiguration as? [String: Any] else { continue }
                    result.append(makeMCPItem(name: name, configuration: configuration, client: client, scope: .workspace, workspaceName: URL(fileURLWithPath: projectPath).lastPathComponent, path: path))
                }
            }
        }
        return result
    }

    func makeMCPItem(
        name: String,
        configuration: [String: Any],
        client: AgentClient,
        scope: InventoryScope,
        workspaceName: String?,
        path: String
    ) -> MCPItem {
        let rawType = (configuration["type"] as? String)?.lowercased() ?? ""
        let hasURL = configuration["url"] as? String != nil
        let transport: MCPTransport
        switch rawType {
        case "http", "streamable-http", "remote": transport = .http
        case "sse": transport = .sse
        case "ws", "websocket": transport = .webSocket
        case "stdio", "local": transport = .stdio
        default: transport = hasURL ? .http : ((configuration["command"] as? String) == nil ? .unknown : .stdio)
        }
        let enabled = configuration["enabled"] as? Bool ?? true
        let endpoint: String
        if let url = configuration["url"] as? String {
            endpoint = redactURL(url)
        } else if let command = configuration["command"] as? String {
            let args = (configuration["args"] as? [Any] ?? []).compactMap { $0 as? String }.map(redactArgument)
            endpoint = ([command] + args).joined(separator: " ")
        } else {
            endpoint = "No command or URL"
        }

        var details: [String] = []
        if configuration["env"] is [String: Any] { details.append("Environment variables configured") }
        if configuration["headers"] is [String: Any] { details.append("HTTP headers configured") }
        if let timeout = configuration["timeout"] { details.append("Timeout: \(timeout)") }
        if !enabled { details.append("Disabled in configuration") }

        return MCPItem(
            name: name,
            client: client,
            scope: scope,
            status: enabled ? .configured : .disabled,
            transport: transport,
            endpoint: endpoint,
            path: path,
            workspaceName: workspaceName,
            details: details
        )
    }

    func parseTOMLMCP(_ text: String, client: AgentClient, scope: InventoryScope, workspaceName: String?, path: String) -> [MCPItem] {
        var configurations: [String: [String: String]] = [:]
        var currentName: String?
        for rawLine in text.components(separatedBy: .newlines) {
            let line = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            if line.hasPrefix("[mcp_servers."), line.hasSuffix("]") {
                let start = "[mcp_servers.".count
                currentName = String(line.dropFirst(start).dropLast()).trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
                if let currentName { configurations[currentName] = [:] }
            } else if let currentName, let equals = line.firstIndex(of: "=") {
                let key = line[..<equals].trimmingCharacters(in: .whitespaces)
                let value = line[line.index(after: equals)...].trimmingCharacters(in: .whitespaces)
                configurations[currentName]?[String(key)] = String(value)
            }
        }

        return configurations.map { name, config in
            let command = config["command"].map(unquote) ?? ""
            let url = config["url"].map(unquote)
            let enabled = config["enabled"]?.lowercased() != "false"
            let transport: MCPTransport = url == nil ? .stdio : .http
            let endpoint = url.map(redactURL) ?? command
            var details: [String] = []
            if config["env"] != nil || config["env_vars"] != nil { details.append("Environment references configured") }
            if config["http_headers"] != nil || config["env_http_headers"] != nil { details.append("HTTP headers configured") }
            if !enabled { details.append("Disabled in configuration") }
            return MCPItem(name: name, client: client, scope: scope, status: enabled ? .configured : .disabled, transport: transport, endpoint: endpoint.isEmpty ? "No command or URL" : endpoint, path: path, workspaceName: workspaceName, details: details)
        }
    }

    func unquote(_ value: String) -> String {
        value.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
    }

    func redactURL(_ value: String) -> String {
        guard var components = URLComponents(string: value) else { return redactArgument(value) }
        components.user = nil
        components.password = nil
        if components.query != nil { components.query = "…" }
        return components.string ?? "Remote MCP endpoint"
    }

    func redactArgument(_ value: String) -> String {
        let lower = value.lowercased()
        if lower.contains("authorization") || lower.contains("bearer ") || lower.contains("token=") || lower.contains("api_key") || lower.contains("secret") || lower.hasPrefix("sk-") {
            return "••••••"
        }
        return value
    }
}
