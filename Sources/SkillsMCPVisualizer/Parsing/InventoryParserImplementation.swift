import Foundation

extension InventoryParser {
    struct SkillMetadata: Sendable {
        let name: String
        let description: String
        let version: String?
        var isValid: Bool { !name.isEmpty && !description.isEmpty }
    }

    func parseSkillMetadataResult(_ text: String) -> InventoryParserResult<SkillMetadata> {
        let metadata = parseSkillMetadata(text)
        let issues = metadata.isValid ? [] : [InventoryParserIssue(code: "skill.frontmatter.invalid", severity: .warning, message: "Skill is missing required name or description frontmatter.")]
        return InventoryParserResult(value: metadata, issues: issues)
    }

    func parseMCPConfiguration(
        _ text: String,
        client: AgentClient,
        scope: InventoryScope,
        workspaceName: String?,
        path: String,
        origin: InventoryOrigin = .native
    ) -> InventoryParserResult<[MCPItem]> {
        if path.lowercased().hasSuffix(".toml") {
            let items = parseTOMLMCP(text, client: client, scope: scope, workspaceName: workspaceName, path: path, origin: origin)
            var issues = schemaIssues(for: items, client: client)
            if items.isEmpty && text.contains("mcp_servers") {
                issues.append(InventoryParserIssue(code: "mcp.toml.no_servers", severity: .warning, message: "No MCP server tables could be parsed."))
            } else if items.isEmpty && !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                issues.append(InventoryParserIssue(code: "mcp.\(client.schemaSlug).schema.missing_mcp_servers", severity: .warning, message: "This TOML source does not contain the expected mcp_servers tables for \(client.rawValue)."))
            }
            return InventoryParserResult(value: items, issues: issues)
        }

        guard let object = parseJSONObject(text) else {
            return InventoryParserResult(
                value: [],
                issues: [InventoryParserIssue(code: "mcp.json.invalid", severity: .error, message: "Could not parse MCP JSON/JSONC configuration.")]
            )
        }
        let items = parseJSONMCP(object, client: client, scope: scope, workspaceName: workspaceName, path: path, origin: origin)
        var issues: [InventoryParserIssue] = []
        if let expectedContainer = adapterRegistry.adapter(for: client).expectedJSONContainer {
            if object[expectedContainer] == nil, !(client == .claude && object["projects"] != nil) {
                issues.append(InventoryParserIssue(code: "mcp.\(client.schemaSlug).schema.missing_\(expectedContainer)", severity: .warning, message: "This JSON source does not contain the expected \(expectedContainer) container for \(client.rawValue)."))
            } else if object[expectedContainer] != nil && !(object[expectedContainer] is [String: Any]) {
                issues.append(InventoryParserIssue(code: "mcp.\(client.schemaSlug).schema.invalid_\(expectedContainer)", severity: .error, message: "The \(expectedContainer) container for \(client.rawValue) is not an object."))
            }
        }
        issues.append(contentsOf: schemaIssues(for: items, client: client))
        return InventoryParserResult(value: items, issues: issues)
    }

    func schemaIssues(for items: [MCPItem], client: AgentClient) -> [InventoryParserIssue] {
        let adapter = adapterRegistry.adapter(for: client)
        var issues: [InventoryParserIssue] = []
        for item in items {
            if item.transport == .unknown {
                issues.append(InventoryParserIssue(code: "mcp.\(client.schemaSlug).schema.transport_unknown", severity: .warning, message: "The MCP transport could not be classified for \(client.rawValue)."))
            } else if !adapter.supportedTransports.contains(item.transport) {
                issues.append(InventoryParserIssue(code: "mcp.\(client.schemaSlug).schema.transport_unsupported", severity: .warning, message: "The declared MCP transport is not documented for \(client.rawValue)."))
            }
            if item.endpoint == "No command or URL" {
                issues.append(InventoryParserIssue(code: "mcp.\(client.schemaSlug).schema.invalid_endpoint", severity: .error, message: "The MCP definition has no readable command or URL endpoint."))
            }
        }
        return issues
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
        path: String,
        origin: InventoryOrigin = .native
    ) -> [MCPItem] {
        var result: [MCPItem] = []
        let containers = [root["mcpServers"], root["servers"], root["mcp"]]
        for container in containers {
            guard let servers = container as? [String: Any] else { continue }
            for (name, rawConfiguration) in servers {
                guard let configuration = rawConfiguration as? [String: Any] else { continue }
                result.append(makeMCPItem(name: name, configuration: configuration, client: client, scope: scope, workspaceName: workspaceName, path: path, origin: origin))
            }
        }

        if client == .claude, let projects = root["projects"] as? [String: Any] {
            for (projectPath, rawProject) in projects {
                guard let project = rawProject as? [String: Any], let servers = project["mcpServers"] as? [String: Any] else { continue }
                for (name, rawConfiguration) in servers {
                    guard let configuration = rawConfiguration as? [String: Any] else { continue }
                    result.append(makeMCPItem(name: name, configuration: configuration, client: client, scope: .workspace, workspaceName: URL(fileURLWithPath: projectPath).lastPathComponent, path: path, origin: origin))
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
        path: String,
        origin: InventoryOrigin = .native
    ) -> MCPItem {
        let rawType = (configuration["type"] as? String)?.lowercased() ?? ""
        let hasURL = configuration["url"] as? String != nil
        let environment = configuration["env"] as? [String: Any] ?? [:]
        let headers = configuration["headers"] as? [String: Any] ?? [:]
        let environmentKeys = environment.keys.sorted()
        let headerKeys = headers.keys.sorted()
        let url = configuration["url"] as? String
        let queryKeys = url.map(queryKeys(in:)) ?? []
        let hasSecretRisk = containsSecretRisk(configuration) || queryKeys.contains(where: isSensitiveKey)
        let transport: MCPTransport
        switch rawType {
        case "": transport = hasURL ? .http : ((configuration["command"] as? String) == nil ? .unknown : .stdio)
        case "http", "streamable-http", "remote": transport = .http
        case "sse": transport = .sse
        case "ws", "websocket": transport = .webSocket
        case "stdio", "local": transport = .stdio
        default: transport = .unknown
        }
        let enabled = configuration["enabled"] as? Bool ?? true
        let endpoint: String
        if let url {
            endpoint = redactURL(url)
        } else if let command = configuration["command"] as? String {
            let args = redactArguments((configuration["args"] as? [Any] ?? []).compactMap { $0 as? String })
            endpoint = ([command] + args).joined(separator: " ")
        } else {
            endpoint = "No command or URL"
        }

        var details: [String] = []
        if !environmentKeys.isEmpty { details.append("Environment variables configured") }
        if !headerKeys.isEmpty { details.append("HTTP headers configured") }
        if !queryKeys.isEmpty { details.append("Query keys redacted") }
        if hasSecretRisk { details.append("Potential secret-bearing value redacted") }
        if let timeout = configuration["timeout"] { details.append("Timeout: \(timeout)") }
        if !enabled { details.append("Disabled in configuration") }

        return MCPItem(
            name: name,
            client: client,
            scope: scope,
            status: mcpStatus(enabled: enabled, endpoint: endpoint),
            transport: transport,
            endpoint: endpoint,
            path: path,
            workspaceName: workspaceName,
            details: details,
            environmentKeys: environmentKeys,
            headerKeys: headerKeys,
            queryKeys: queryKeys,
            hasSecretRisk: hasSecretRisk,
            origin: origin
        )
    }

    func parseTOMLMCP(_ text: String, client: AgentClient, scope: InventoryScope, workspaceName: String?, path: String, origin: InventoryOrigin = .native) -> [MCPItem] {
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
            let endpoint = url.map(redactURL) ?? redactArgument(command)
            let queryKeys = url.map(queryKeys(in:)) ?? []
            let environmentKeys = config.keys.filter { $0.lowercased().contains("env") }.sorted()
            let headerKeys = config.keys.filter { $0.lowercased().contains("header") }.sorted()
            let hasSecretRisk = config.values.contains { containsSecretMarker(unquote($0)) } || environmentKeys.contains(where: isSensitiveKey) || headerKeys.contains(where: isSensitiveKey) || queryKeys.contains(where: isSensitiveKey)
            var details: [String] = []
            if !environmentKeys.isEmpty { details.append("Environment references configured") }
            if !headerKeys.isEmpty { details.append("HTTP headers configured") }
            if !queryKeys.isEmpty { details.append("Query keys redacted") }
            if hasSecretRisk { details.append("Potential secret-bearing value redacted") }
            if !enabled { details.append("Disabled in configuration") }
            let normalizedEndpoint = endpoint.isEmpty ? "No command or URL" : endpoint
            return MCPItem(name: name, client: client, scope: scope, status: mcpStatus(enabled: enabled, endpoint: normalizedEndpoint), transport: transport, endpoint: normalizedEndpoint, path: path, workspaceName: workspaceName, details: details, environmentKeys: environmentKeys, headerKeys: headerKeys, queryKeys: queryKeys, hasSecretRisk: hasSecretRisk, origin: origin)
        }
    }

    func mcpStatus(enabled: Bool, endpoint: String) -> ArtifactStatus {
        guard enabled else { return .disabled }
        return endpoint == "No command or URL" ? .invalid : .configured
    }

    func unquote(_ value: String) -> String {
        value.trimmingCharacters(in: .whitespacesAndNewlines).trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
    }

    func redactURL(_ value: String) -> String {
        guard var components = URLComponents(string: value) else { return redactArgument(value) }
        components.user = nil
        components.password = nil
        if let queryItems = components.queryItems, !queryItems.isEmpty {
            components.queryItems = queryItems.map { URLQueryItem(name: $0.name, value: "…") }
        }
        return (components.string ?? "Remote MCP endpoint").replacingOccurrences(of: "%E2%80%A6", with: "…")
    }

    func redactArgument(_ value: String) -> String {
        let lower = value.lowercased()
        if let separator = value.firstIndex(of: "="), isSensitiveKey(String(value[..<separator])) {
            return "\(value[..<separator])=••••••"
        }
        if containsSecretMarker(value) || lower.hasPrefix("sk-") {
            return "••••••"
        }
        return value
    }

    func redactArguments(_ values: [String]) -> [String] {
        var result: [String] = []
        var redactNext = false
        for value in values {
            if redactNext {
                result.append("••••••")
                redactNext = false
            } else {
                result.append(redactArgument(value))
                redactNext = isSensitiveKey(value) && !value.contains("=")
            }
        }
        return result
    }

    func queryKeys(in value: String) -> [String] {
        guard let components = URLComponents(string: value) else { return [] }
        return Array(Set(components.queryItems?.map(\.name) ?? [])).sorted()
    }

    func isSensitiveKey(_ key: String) -> Bool {
        let normalized = key.lowercased().filter { $0.isLetter || $0.isNumber }
        return normalized.contains("token") || normalized.contains("secret") || normalized.contains("password") || normalized.contains("apikey") || normalized.contains("authorization") || normalized.contains("credential") || normalized.contains("cookie") || normalized.contains("privatekey")
    }

    func containsSecretMarker(_ value: String) -> Bool {
        let lower = value.lowercased()
        return lower.contains("bearer ") || lower.contains("token=") || lower.contains("api_key=") || lower.contains("apikey=") || lower.contains("secret=") || lower.hasPrefix("sk-")
    }

    func containsSecretRisk(_ value: Any) -> Bool {
        if let dictionary = value as? [String: Any] {
            return dictionary.contains { key, value in
                isSensitiveKey(key) || containsSecretRisk(value)
            }
        }
        if let array = value as? [Any] {
            return array.contains(where: containsSecretRisk)
        }
        if let string = value as? String {
            return containsSecretMarker(string)
        }
        return false
    }
}
