// Run the real WebKit processes with no visible windows or audio hardware.
import AppKit
import WebKit

@main
@MainActor
struct Check {
    static func main() async throws {
        _ = NSApplication.shared
        let args = CommandLine.arguments
        let surface = try RoostSurface(document: URL(fileURLWithPath: args[1]))
        let window = NSWindow(contentRect: NSRect(x:0,y:0,width:630,height:500), styleMask:[.titled], backing:.buffered, defer:false)
        window.contentView = surface
        var events = [String]()
        var picked = [String:Any]()
        surface.onEvent = { type, data in events.append(type); picked = data }
        let web = surface.webView
        func wait(_ condition: String) async throws {
            let start = Date()
            while true {
                if let value = try? await web.evaluateJavaScript(condition) as? Bool, value { return }
                if Date().timeIntervalSince(start) > 8 {
                    let body = try? await web.evaluateJavaScript("document.body?.innerText?.slice(-250)")
                    print("Timed out",condition,body ?? "")
                    exit(1)
                }
                try await Task.sleep(for: .milliseconds(25))
            }
        }
        try await wait("!!window.roost")
        guard surface.isReady else { print("No ready callback");exit(1) }
        let doc = ["key":"note-1","source":["path":"doc"],"author":"N","text":"café 🦜\n```rust\nlet n = 24;\n```"] as [String:Any]
        try await surface.replace([doc])
        try await wait("!!window.roost.element('note-1')?.querySelector('.s1')")
        _ = try await web.evaluateJavaScript("""
            const row=window.roost.element('note-1')
            const text=row.querySelector('p').firstChild
            getSelection().setBaseAndExtent(text,3,text,7)
            row.querySelector('.link').click()
        """)
        try await wait("window.roost.selection()?.quote==='é 🦜'")
        guard picked["quote"] as? String == "é 🦜", picked["start"] as? Int == 3,
              picked["end"] as? Int == 7 else { print("Lost source selection",picked);exit(1) }
        let selection = try await surface.selection()
        let boxes = try await surface.rectangles("note-1", reference: picked)
        guard selection?["quote"] as? String == "é 🦜", boxes.contains(where: { !$0.isEmpty }) else {
            print("No geometry for selected words");exit(1)
        }
        try await surface.put(["key":"note-2","source":"b","text":"<b>text</b>"])
        try await surface.remove("note-1")
        try await wait("window.roost.size === 1 && window.roost.element('note-2').querySelector('p').textContent === '<b>text</b>'")
        guard try await surface.rectangles("note-1", reference: picked).isEmpty else { exit(1) }
        guard events == ["ready","roost-reference"] else {print("Unexpected events",events);exit(1)}
        print("AppKit offline surface, selection, source geometry, native events, lexer, update and removal OK")
        if args.count > 2, let address = readLine(), let url = URL(string: address) {
            web.load(URLRequest(url:url))
            try await wait("document.getElementById('messages')?.shadowRoot?.querySelector('pre .s1') != null")
            try await wait("document.getElementById('agent').innerText==='Astra'")
            print("WebKit standalone client and live view OK")
        }
        withExtendedLifetime(window) {}
    }
}
