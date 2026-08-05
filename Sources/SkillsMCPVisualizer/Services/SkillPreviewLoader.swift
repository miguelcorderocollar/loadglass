import Foundation

struct RedactedSkillPreview: Sendable, Equatable {
    let text: String
    let wasTruncated: Bool
    let redactedValueCount: Int
}

enum SkillPreviewLoader {
    static let maximumBytes = 128_000

    static func load(path: String, maximumBytes: Int = maximumBytes) throws -> RedactedSkillPreview {
        let url = URL(fileURLWithPath: path)
        let data = try Data(contentsOf: url, options: .mappedIfSafe)
        let boundedData = data.prefix(maximumBytes)
        let source = String(data: Data(boundedData), encoding: .utf8) ?? "The skill file is not valid UTF-8."
        let redacted = redact(source)
        return RedactedSkillPreview(
            text: redacted.text,
            wasTruncated: data.count > maximumBytes,
            redactedValueCount: redacted.count
        )
    }

    static func redact(_ source: String) -> (text: String, count: Int) {
        var text = source
        var count = 0
        let patterns = [
            (#"(?i)\b(bearer\s+)[^\s,]+"#, "$1••••••"),
            (#"(?i)\b(token|secret|password|api[_-]?key|authorization|credential|cookie)\s*[:=]\s*[\"']?[^,\s\"'`]+[\"']?"#, "$1=••••••"),
            (#"(?i)\bsk-[A-Za-z0-9_-]+"#, "••••••")
        ]
        for (pattern, replacement) in patterns {
            let updated = text.replacingOccurrences(of: pattern, with: replacement, options: .regularExpression)
            if updated != text { count += 1 }
            text = updated
        }
        return (text, count)
    }
}
