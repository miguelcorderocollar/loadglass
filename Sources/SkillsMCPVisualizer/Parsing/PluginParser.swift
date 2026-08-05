import Foundation

struct ParsedMarketplace: Sendable {
    let marketplace: MarketplaceItem
    let plugins: [PluginItem]
}

extension InventoryParser {
    func parsePluginManifest(
        _ text: String,
        client: AgentClient,
        compatibleClients: [AgentClient] = [],
        scope: InventoryScope,
        workspaceName: String?,
        pluginRoot: String,
        manifestPath: String,
        marketplaceName: String? = nil,
        enabled: Bool? = nil,
        source: String? = nil,
        sourceKind: PluginSourceKind = .local,
        isInstalled: Bool = true,
        origin: InventoryOrigin = .plugin
    ) -> InventoryParserResult<PluginItem?> {
        guard let object = parseJSONObject(text) else {
            return InventoryParserResult(
                value: nil,
                issues: [InventoryParserIssue(code: "plugin.manifest.invalid", severity: .error, message: "Could not parse plugin JSON manifest.")]
            )
        }

        guard let name = object["name"] as? String, !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return InventoryParserResult(
                value: nil,
                issues: [InventoryParserIssue(code: "plugin.manifest.missing_name", severity: .warning, message: "Plugin manifest is missing a name.")]
            )
        }

        let description = safePluginText(object["description"] as? String) ?? "No plugin description"
        let version = safePluginText(object["version"] as? String)
        let manifestEnabled = object["enabled"] as? Bool
        let effectiveEnabled = enabled ?? manifestEnabled ?? true
        let capabilities = pluginCapabilities(in: object)
        let status: ArtifactStatus = effectiveEnabled ? .available : .disabled
        let item = PluginItem(
            name: name,
            summary: description,
            version: version,
            primaryClient: client,
            compatibleClients: compatibleClients,
            scope: scope,
            status: status,
            path: pluginRoot,
            manifestPath: manifestPath,
            workspaceName: workspaceName,
            marketplaceName: marketplaceName,
            source: source.map(redactPluginSource),
            sourceKind: sourceKind,
            capabilities: capabilities,
            enabled: effectiveEnabled,
            isInstalled: isInstalled,
            origin: origin
        )
        return InventoryParserResult(value: item, issues: [])
    }

    func parseMarketplace(
        _ text: String,
        client: AgentClient,
        scope: InventoryScope,
        workspaceName: String?,
        path: String,
        source: String? = nil,
        isLocal: Bool = true,
        isRegistered: Bool = true,
        origin: InventoryOrigin = .plugin
    ) -> InventoryParserResult<ParsedMarketplace?> {
        guard let object = parseJSONObject(text) else {
            return InventoryParserResult(
                value: nil,
                issues: [InventoryParserIssue(code: "marketplace.invalid", severity: .error, message: "Could not parse marketplace JSON catalog.")]
            )
        }
        guard let name = object["name"] as? String, !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            return InventoryParserResult(
                value: nil,
                issues: [InventoryParserIssue(code: "marketplace.missing_name", severity: .warning, message: "Marketplace catalog is missing a name.")]
            )
        }

        let owner = (object["owner"] as? [String: Any])?["name"] as? String
        let metadata = object["metadata"] as? [String: Any]
        let version = safePluginText((metadata?["version"] as? String) ?? (object["version"] as? String))
        let entries = object["plugins"] as? [Any] ?? []
        var plugins: [PluginItem] = []
        var issues: [InventoryParserIssue] = []

        for rawEntry in entries {
            guard let entry = rawEntry as? [String: Any], let pluginName = entry["name"] as? String, !pluginName.isEmpty else {
                issues.append(InventoryParserIssue(code: "marketplace.plugin.invalid", severity: .warning, message: "Skipped a marketplace entry without a plugin name."))
                continue
            }

            let description = safePluginText(entry["description"] as? String) ?? "No plugin description"
            let pluginVersion = safePluginText(entry["version"] as? String)
            let sourceValue = pluginSourceValue(entry["source"])
            let policy = entry["policy"] as? [String: Any]
            let installation = (policy?["installation"] as? String)?.uppercased()
            let defaultEnabled = entry["defaultEnabled"] as? Bool
            let enabled = defaultEnabled ?? (installation != "NOT_AVAILABLE")
            let item = PluginItem(
                name: pluginName,
                summary: description,
                version: pluginVersion,
                primaryClient: client,
                scope: scope,
                status: enabled ? .available : .disabled,
                path: path,
                workspaceName: workspaceName,
                marketplaceName: name,
                source: sourceValue.display,
                sourceKind: sourceValue.kind,
                capabilities: pluginCapabilities(in: entry),
                enabled: enabled,
                isInstalled: false,
                origin: origin
            )
            plugins.append(item)
        }

        let marketplace = MarketplaceItem(
            name: name,
            owner: safePluginText(owner),
            version: version,
            client: client,
            scope: scope,
            status: .available,
            path: path,
            source: source.map(redactPluginSource),
            pluginNames: plugins.map(\.name),
            catalogLoaded: isLocal,
            isLocal: isLocal,
            isRegistered: isRegistered,
            origin: origin
        )
        return InventoryParserResult(value: ParsedMarketplace(marketplace: marketplace, plugins: plugins), issues: issues)
    }

    func pluginCapabilities(in object: [String: Any]) -> [PluginCapability] {
        var result: [PluginCapability] = []
        if object["skills"] != nil { result.append(.skills) }
        if object["mcpServers"] != nil || object["mcp_servers"] != nil { result.append(.mcpServers) }
        if object["agents"] != nil { result.append(.agents) }
        if object["commands"] != nil { result.append(.commands) }
        if object["hooks"] != nil { result.append(.hooks) }
        if object["apps"] != nil { result.append(.apps) }
        if object["appTemplates"] != nil || object["app_templates"] != nil { result.append(.appTemplates) }
        return result
    }

    func pluginSourceValue(_ value: Any?) -> (display: String?, kind: PluginSourceKind) {
        if let string = value as? String {
            if string.hasPrefix("./") || string.hasPrefix("../") || string.hasPrefix("/") { return (string, .local) }
            if string.hasPrefix("@") { return (string, .npm) }
            if string.contains("/") && !string.contains("://") { return (string, .github) }
            if string.contains("://") { return (redactPluginSource(string), .git) }
            return (string, .unknown)
        }
        if let object = value as? [String: Any] {
            let source = (object["source"] as? String)?.lowercased()
            if source == "local" {
                return (object["path"] as? String, .local)
            }
            if source == "github" {
                return (object["repo"] as? String, .github)
            }
            if source == "git" || source == "url" || source == "git-subdir" {
                return (redactPluginSource((object["url"] as? String) ?? (object["repo"] as? String) ?? ""), .git)
            }
            if source == "npm" {
                return (object["package"] as? String, .npm)
            }
            if let path = object["path"] as? String { return (path, .local) }
        }
        return (nil, .unknown)
    }

    func safePluginText(_ value: String?) -> String? {
        guard let value else { return nil }
        return value
            .replacingOccurrences(of: #"(?i)(bearer\s+)[^\s,]+"#, with: "$1••••••", options: .regularExpression)
            .replacingOccurrences(of: #"(?i)\b(token|secret|password|api[_-]?key|authorization|credential|cookie)\s*[:=]\s*[^,\s]+"#, with: "$1=••••••", options: .regularExpression)
            .replacingOccurrences(of: #"(?i)\bsk-[A-Za-z0-9_-]+"#, with: "••••••", options: .regularExpression)
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func redactPluginSource(_ value: String) -> String {
        if value.contains("://"), let url = URL(string: value) {
            return redactURL(url.absoluteString)
        }
        return safePluginText(value) ?? ""
    }
}
