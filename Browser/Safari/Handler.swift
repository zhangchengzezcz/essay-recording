import SafariServices

// Safari passes only the small activity message from the extension. The
// extension has no permission to read or open project files.
final class SafariWebExtensionHandler: NSObject, NSExtensionRequestHandling {
    func beginRequest(with context: NSExtensionContext) {
        let output = NSExtensionItem()
        output.userInfo = [SFExtensionMessageKey: reply(context) ?? ["enabled": false, "token": ""]]
        context.completeRequest(returningItems: [output])
    }

    private func reply(_ context: NSExtensionContext) -> [String: Any]? {
        guard let item = context.inputItems.first as? NSExtensionItem,
              let value = item.userInfo?[SFExtensionMessageKey] as? [String: Any],
              let json = try? JSONSerialization.data(withJSONObject: value), json.count <= 2048,
              let dir = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier:
                "T75ZC285FP.com.zhangchengze.essayrecording.activity")?.appendingPathComponent("Browser", isDirectory: true),
              let result = essay_safari_reply(dir.path, String(decoding: json, as: UTF8.self)) else { return nil }
        defer { essay_history_free(result) }
        return try? JSONSerialization.jsonObject(with: Data(String(cString: result).utf8)) as? [String: Any]
    }
}
