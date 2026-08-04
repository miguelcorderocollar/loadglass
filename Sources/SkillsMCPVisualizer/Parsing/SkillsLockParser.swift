import Foundation

struct SkillsLockParser: Sendable {
    private let jsonParser = InventoryParser()

    func parse(_ text: String, lockfilePath: String) -> InventoryParserResult<[String: SkillLockProvenance]> {
        guard let root = jsonParser.parseJSONObject(text) else {
            return InventoryParserResult(
                value: [:],
                issues: [InventoryParserIssue(code: "skills.lock.invalid", severity: .error, message: "Could not parse skills-lock.json.")]
            )
        }

        guard let rawSkills = root["skills"] as? [String: Any] else {
            return InventoryParserResult(
                value: [:],
                issues: [InventoryParserIssue(code: "skills.lock.no_entries", severity: .warning, message: "skills-lock.json does not contain a skills object.")]
            )
        }

        var result: [String: SkillLockProvenance] = [:]
        var issues: [InventoryParserIssue] = []
        for (name, rawValue) in rawSkills {
            guard let entry = rawValue as? [String: Any] else {
                issues.append(InventoryParserIssue(code: "skills.lock.entry.invalid", severity: .warning, message: "A skills-lock.json entry was not an object."))
                continue
            }
            result[name] = SkillLockProvenance(
                source: safeString(entry["source"]),
                sourceURL: safeURLString(entry["sourceUrl"] ?? entry["sourceURL"]),
                sourceType: safeString(entry["sourceType"]),
                reference: safeString(entry["ref"] ?? entry["reference"]),
                contentHash: safeString(entry["computedHash"] ?? entry["contentHash"] ?? entry["hash"]),
                skillPath: safeString(entry["skillPath"]),
                pluginName: safeString(entry["plugin"] ?? entry["pluginName"]),
                lockfilePath: lockfilePath
            )
        }
        return InventoryParserResult(value: result, issues: issues)
    }

    private func safeString(_ value: Any?) -> String? {
        guard let value = value as? String else { return nil }
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        if trimmed.lowercased().contains("token=") || trimmed.lowercased().contains("secret=") || trimmed.lowercased().contains("password=") || trimmed.lowercased().hasPrefix("bearer ") {
            return "••••••"
        }
        return String(trimmed.prefix(512))
    }

    private func safeURLString(_ value: Any?) -> String? {
        guard let value = value as? String else { return nil }
        return jsonParser.redactURL(String(value.prefix(2_000)))
    }
}
