import AppKit
import WebKit

@main
@MainActor
final class Window: NSObject, NSApplicationDelegate, NSWindowDelegate, WKNavigationDelegate, WKScriptMessageHandler {
    private var window: NSWindow!
    private var web: WKWebView!
    private var origin: URL!
    private var closing = false

    static func main() {
        let app = NSApplication.shared
        let delegate = Window()
        app.delegate = delegate
        app.setActivationPolicy(.regular)
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ note: Notification) {
        guard let line = readLine(), let url = URL(string: line),
              url.scheme == "http", url.host == "127.0.0.1", url.port != nil else { exit(2) }
        origin = url
        let bar = NSMenu()
        let application = NSMenuItem()
        bar.addItem(application)
        application.submenu = NSMenu()
        application.submenu?.addItem(withTitle: "Close Roost", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        application.submenu?.addItem(withTitle: "Quit Roost", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "q")
        let edit = NSMenuItem()
        bar.addItem(edit)
        edit.submenu = NSMenu(title: "Edit")
        for (title,action,key) in [("Undo","undo:","z"),("Redo","redo:","Z"),("Cut","cut:","x"),
                                   ("Copy","copy:","c"),("Paste","paste:","v"),("Select All","selectAll:","a")] {
            edit.submenu?.addItem(withTitle: title, action: NSSelectorFromString(action), keyEquivalent: key)
        }
        NSApp.mainMenu = bar
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.userContentController.add(self, name: "saveLinks")
        web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        window = NSWindow(contentRect: NSRect(x:0, y:0, width:1120, height:790),
                          styleMask:[.titled,.closable,.miniaturizable,.resizable],backing:.buffered,defer:false)
        window.title = "Roost"
        window.minSize = NSSize(width:360,height:320)
        window.contentView = web
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.center()
        web.load(URLRequest(url: url))
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps:true)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        let url = action.request.url
        decisionHandler(url?.scheme == origin.scheme && url?.host == origin.host && url?.port == origin.port ? .allow : .cancel)
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        let source = message.frameInfo.securityOrigin
        guard message.name == "saveLinks", message.frameInfo.isMainFrame,
              source.protocol == origin.scheme, source.host == origin.host, source.port == origin.port,
              let json = message.body as? String else { return }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = "roost-links.json"
        panel.beginSheetModal(for: window) { result in
            guard result == .OK, let url = panel.url else { return }
            do { try Data(json.utf8).write(to: url, options: .atomic) }
            catch { NSAlert(error: error).runModal() }
        }
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        if closing { return true }
        web.evaluateJavaScript("window.roostHasEdits?.() ?? false") { [weak self] value, _ in
            guard let self else { return }
            if value as? Bool == true {
                let alert = NSAlert()
                alert.messageText = "Discard drafts and links?"
                alert.informativeText = "Closing this window leaves the Roost host running."
                alert.addButton(withTitle: "Keep open")
                alert.addButton(withTitle: "Discard and close")
                guard alert.runModal() == .alertSecondButtonReturn else { return }
            }
            self.closing = true
            self.window.close()
        }
        return false
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}
