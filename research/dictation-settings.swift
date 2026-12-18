import AppKit

@main @MainActor
final class SettingsTrial: NSObject, NSApplicationDelegate {
    private var page: SettingsWindow?
    static func main() {
        let app = NSApplication.shared
        let delegate = SettingsTrial()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let keys = HotKeys(defaults: UserDefaults(suiteName: "au.ablative.kks.fixture")!)
        let prefs = Preferences(keys)
        let page = SettingsWindow(prefs)
        self.page = page
        let window = page.window
        window.orderFrontRegardless()
        prefs.refresh()
        Task {
            for _ in 0..<100 where prefs.busy { try await Task.sleep(for: .milliseconds(60)) }
            try await Task.sleep(for: .milliseconds(250))
            guard !prefs.busy, let models = prefs.models, models.words.contains(prefs.selected) else {
                FileHandle.standardError.write(Data((prefs.status + "\n").utf8))
                exit(1)
            }
            print("Listener", models.live, models.words.count, "choices")
            let view = window.contentView!
            let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
            view.cacheDisplay(in: view.bounds, to: bitmap)
            try bitmap.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "../target/measure/Settings.png"))
            window.close()
            exit(0)
        }
    }
}
