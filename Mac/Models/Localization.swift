import Foundation

/// Interface strings follow the language selected for this app in System Settings.
/// Exported documents and the student's own text use their own language.
nonisolated enum L10n {
    static func text(_ key: String, _ values: Any...) -> String {
        let value = Bundle.main.localizedString(forKey: key, value: key, table: "Localizable")
        return substitute(value, values)
    }

    private static func substitute(_ value: String, _ values: [Any]) -> String {
        guard !values.isEmpty else { return value }
        // Only substitute catalog placeholders. A file name or excerpt may itself
        // contain "%" or "%@" and must never be evaluated as a format string.
        let pieces = value.components(separatedBy: "%@")
        guard pieces.count == values.count + 1 else { return value }
        var result = pieces[0]
        for (index, argument) in values.enumerated() {
            result += String(describing: argument) + pieces[index + 1]
        }
        return result
    }
}

extension L10n {
    /// Only use with built-in status strings from the history engine. Text
    /// excerpts, file names, annotations and user-authored notes are verbatim.
    static func history(_ raw: String) -> String {
        guard !raw.isEmpty else { return raw }
        func lookup(_ message: String) -> String? {
            let key = "History." + message
            let localized = Bundle.main.localizedString(forKey: key, value: key, table: "Localizable")
            return localized == key ? nil : localized
        }
        if let direct = lookup(raw) { return direct }
        if raw.hasPrefix("原件快照 · "), let size = raw.split(separator: " ").dropFirst(2).first,
           let hash = raw.components(separatedBy: "SHA-256  ").last?.prefix(64), hash.count == 64,
           let format = lookup("原件快照 · %@ 字节\nSHA-256  %@\n无法可靠比较正文，可恢复为副本。") {
            return substitute(format, [size, hash])
        }
        for prefix in ["AI 活动写入失败，请暂停并检查项目空间。", "无法备份历史库，项目未升级。", "自动校验未完成，历史保持不变。", "截图校验失败 · ", "归档校验失败 · "] where raw.hasPrefix(prefix) {
            if let format = lookup(prefix + "%@") {
                let suffix = String(raw.dropFirst(prefix.count))
                return substitute(format, [prefix.hasSuffix("。") ? history(suffix) : suffix])
            }
        }
        for separator in ["。已", " · "] where raw.contains(separator) {
            if separator == "。已", let i = raw.range(of: separator)?.lowerBound, i != raw.startIndex {
                return history(String(raw[..<i])) + history(String(raw[i...]))
            }
            if separator == " · " { return raw.components(separatedBy: separator).map(history).joined(separator: separator) }
        }
        let values = raw.matches(of: #/[0-9]+/#).map { String($0.output) }
        if !values.isEmpty, let format = lookup(raw.replacing(#/[0-9]+/#, with: "%@")) {
            return substitute(format, values)
        }
        return raw
    }
}
