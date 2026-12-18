import AppKit

/// The trusted local file supplies both the subject and the entire request.
/// No field substitution, shell commands, automatic calls or executable views.
@MainActor
final class LiminalWidget {
    let panel: WorkspacePanel
    let label: String
    private let request: Data?
    private let output = NSTextView()
    private let status = caption("Refresh to load")
    private var refresh: ActionButton!
    private var ticket = UUID()

    init(_ name: String, id: Int, request: Data?) {
        label = name
        self.request = request
        panel = WorkspacePanel("station.\(id)", name, "point.3.connected.trianglepath.dotted",
                               NSSize(width: 344, height: 300), 3)
        refresh = ActionButton("Refresh", "arrow.clockwise") { [weak self] in self?.read() }
        panel.add(textPane(output))
        panel.add(row(status, refresh))
        panel.dismissed = { [weak self] in
            self?.ticket = UUID()
            self?.output.string = ""
            self?.status.stringValue = "Refresh to load"
            self?.refresh.isEnabled = true
        }
    }

    func read() {
        let key = UUID()
        ticket = key
        refresh.isEnabled = false
        output.string = ""
        status.stringValue = "Loading…"
        let payload = request
        Task {
            do {
                let result = try await Task.detached(priority: .utility) {
                    let data = try Helper.collect("kks-widget", arguments: [payload == nil ? "directory" : "widget"],
                                                  limit: 512 * 1024, input: payload)
                    let object = try JSONSerialization.jsonObject(with: data, options: [.fragmentsAllowed])
                    let text = try JSONSerialization.data(withJSONObject: object, options: [.prettyPrinted, .sortedKeys, .fragmentsAllowed])
                    return String(decoding: text.prefix(65536), as: UTF8.self) + (text.count > 65536 ? "\n… display limit" : "")
                }.value
                guard ticket == key else { return }
                output.string = result
                output.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
                output.textColor = .labelColor
                output.scrollToBeginningOfDocument(nil)
                status.stringValue = "Snapshot · " + Date().formatted(date: .omitted, time: .standard)
            } catch {
                guard ticket == key else { return }
                status.stringValue = error.localizedDescription
                status.toolTip = status.stringValue
            }
            refresh.isEnabled = true
        }
    }

    static var config: URL {
        let env = ProcessInfo.processInfo.environment
        let root = env["XDG_CONFIG_HOME"].map { URL(fileURLWithPath: $0) }
            ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(".config")
        return root.appendingPathComponent("kks-reader/widgets.json")
    }

    static func load() throws -> [LiminalWidget] {
        var widgets = [LiminalWidget("Liminal services", id: 0, request: nil)]
        guard FileManager.default.fileExists(atPath: config.path) else { return widgets }
        let data = try Contexts.bounded(config, limit: 65536)
        guard let entries = try JSONSerialization.jsonObject(with: data) as? [[String: Any]],
              entries.count <= 12 else { throw WorkspaceError("Expected up to 12 widgets") }
        for entry in entries {
            guard let title = entry["title"] as? String, !title.isEmpty, title.count <= 64,
                  let subject = entry["subject"] as? String, !subject.isEmpty, let input = entry["input"]
            else { throw WorkspaceError("Each widget needs title, subject and input") }
            let body = try JSONSerialization.data(withJSONObject: ["subject": subject, "input": input])
            let widget = LiminalWidget(title, id: widgets.count, request: body)
            widget.status.stringValue = subject
            widget.refresh.toolTip = "Call \(subject)"
            widgets.append(widget)
        }
        return widgets
    }
}
