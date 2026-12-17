import AppKit
import WebKit

/// A view owned by the embedding app. Supply embed.html from gui/build.
/// The native view has no network adapter or window of its own.
@MainActor
public final class RoostSurface: NSView {
    public let webView: WKWebView
    public private(set) var isReady = false
    public var onEvent: ((String, [String: Any]) -> Void)?
    private let receiver: Receiver

    @MainActor private final class Receiver: NSObject, WKScriptMessageHandler {
        weak var view: RoostSurface?
        func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
            guard message.frameInfo.isMainFrame, let view,
                  let data = message.body as? [String:Any],
                  let type = data["type"] as? String,
                  let detail = data["detail"] as? [String:Any] else { return }
            if type == "ready" { view.isReady = true }
            view.onEvent?(type, detail)
        }
    }

    public init(document: URL) throws {
        let page = try String(contentsOf: document, encoding: .utf8)
        receiver = Receiver()
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.userContentController.add(receiver, name: "roost")
        webView = WKWebView(frame: .zero, configuration: config)
        super.init(frame: .zero)
        receiver.view = self
        webView.frame = bounds
        webView.autoresizingMask = [.width, .height]
        addSubview(webView)
        webView.loadHTMLString(page, baseURL: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("Use init(document:)") }

    public enum Failure: Error { case notReady }
    /// Supply string keys, original text and a JSON-compatible source per item.
    public func replace(_ items: [[String: Any]]) async throws {
        try await call("window.roost.replace(items)", ["items":items])
    }
    public func put(_ item: [String: Any]) async throws {
        try await call("window.roost.put(item)", ["item":item])
    }
    public func remove(_ key: String) async throws {
        try await call("window.roost.remove(key)", ["key":key])
    }
    public func selection() async throws -> [String:Any]? {
        guard isReady else { throw Failure.notReady }
        return try await webView.evaluateJavaScript("window.roost.selection() ?? null") as? [String:Any]
    }

    /// Rectangles in CSS pixels from the top left of this web viewport.
    /// The host chooses how to convert, draw or navigate to them.
    public func rectangles(_ key: String, reference: [String:Any] = [:]) async throws -> [CGRect] {
        guard isReady else { throw Failure.notReady }
        let result = try await webView.callAsyncJavaScript("""
            const hit=window.roost.locate(key,ref)
            if(!hit) return []
            return Array.from((hit.range||hit.node).getClientRects(),r=>[r.x,r.y,r.width,r.height])
            """, arguments: ["key":key,"ref":reference], in: nil, contentWorld: .page)
        return (result as? [[Double]] ?? []).compactMap { r in
            guard r.count == 4 else { return nil }
            return CGRect(x:r[0], y:r[1], width:r[2], height:r[3])
        }
    }

    private func call(_ method: String, _ arguments: [String: Any]) async throws {
        guard isReady else { throw Failure.notReady }
        _ = try await webView.callAsyncJavaScript(method, arguments: arguments, in: nil, contentWorld: .page)
    }
}
