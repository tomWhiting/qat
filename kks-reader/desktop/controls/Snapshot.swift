import Foundation

// Read the installed app's shortcut preferences. No event handlers, capture,
// profile instructions or application delegate are started.
@main @MainActor struct Snapshot {
    static func main() throws {
        let data = try Data(contentsOf: URL(fileURLWithPath: "Info.plist"))
        let info = try PropertyListSerialization.propertyList(from: data, format: nil) as! [String:Any]
        let saved = UserDefaults.standard.persistentDomain(forName:"au.ablative.kks.dictate") ?? [:]
        let defaults = UserDefaults.standard
        defaults.register(defaults:saved.filter { $0.key.hasPrefix("shortcut") })
        let keys = HotKeys(defaults:defaults)
        let bindings: [[String:Any]] = Binding.allCases.map { key in
            ["id": String(describing:key), "name": key.name, "keys": keys.configured(key) ?? "",
             "contexts": key.contexts.map(\.rawValue), "origin": saved[key.preference+".off"] as? Bool == true ? "Cleared" :
                   (saved[key.preference] != nil ? "Saved" : (key.standard == nil ? "Unassigned" : "Default"))]
        }
        precondition(Set(ShortcutList.listed) == Set(Binding.allCases))
        var presets: [[String:Any]] = []
        if let data = saved["shortcut.profiles"] as? Data {
            let profiles = try PropertyListDecoder().decode([ShortcutProfile].self, from:data)
            presets = profiles.map { ["name":$0.title, "kind":$0.kind.rawValue, "reading":$0.kind.reading,
                                       "keys":$0.strokes.map(\.label).joined(separator:" › ")] }
        }
        let export: [String:Any] = ["bindings":bindings, "profiles":presets,
            "release":info["CFBundleShortVersionString"]!, "build":info["CFBundleVersion"]!,
            "date":ISO8601DateFormatter().string(from: Date()), "auto":saved["insertAtZero"] as? Bool ?? false,
            "seconds":saved["takeSeconds"] as? Int ?? 5]
        FileHandle.standardOutput.write(try JSONSerialization.data(withJSONObject:export))
    }
}
