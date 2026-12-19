import Foundation

enum TransformationSettings {
    static let models = ["haiku", "sonnet", "opus"]

    // Resolve once per new turn or Reader job. Default leaves the launcher
    // environment intact, including the absence of either thinking override.
    static func apply(to env: inout [String:String], model: String? = nil, defaults: UserDefaults = .standard) {
        let preference = model ?? defaults.string(forKey:"rewriteModel") ?? ""
        let name = preference.trimmingCharacters(in:.whitespacesAndNewlines)
        if !name.isEmpty { env["KKS_REWRITE_MODEL"] = name }
        switch defaults.string(forKey:"rewriteAdaptive") {
        case "on": env["CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING"] = "0"
        case "off": env["CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING"] = "1"
        default: break
        }
        switch defaults.string(forKey:"rewriteBudget") {
        case "off": env["MAX_THINKING_TOKENS"] = "0"
        case "custom":
            let count = defaults.object(forKey:"rewriteTokens") as? Int ?? 4096
            env["MAX_THINKING_TOKENS"] = String(max(1,count))
        default: break
        }
    }
}
