import AppKit
import Darwin

/// A snapshot, never a path the rewriter should follow. Subranges use UTF-16
/// relative to the supplied source. A repeated quote retains its occurrence.
struct TakeReference: Codable, Identifiable, Equatable, Sendable {
    let id: UUID
    let title: String
    let text: String
    let origin: String
    let offset: Int?
    var length: Int? { offset == nil ? nil : text.utf16.count }

    init(title: String, text: String, origin: String, offset: Int? = nil) {
        id = UUID()
        self.title = title
        self.text = text
        self.origin = origin
        self.offset = offset
    }

    func excerpt(_ range: NSRange) -> TakeReference? {
        guard range.location >= 0, range.length > 0, range.location <= text.utf16.count,
              range.length <= text.utf16.count - range.location,
              let slice = Range(range, in: text), NSRange(slice, in: text) == range,
              (offset ?? 0) >= 0, (offset ?? 0) <= Int.max - range.location else { return nil }
        let quote = String(text[slice])
        guard quote.utf16.elementsEqual(text.utf16.dropFirst(range.location).prefix(range.length)) else { return nil }
        // A read's title may be the start of the *unselected* document.
        let label = String(quote.prefix(64)).split(whereSeparator: \.isWhitespace).joined(separator: " ")
        return TakeReference(title: "Passage · " + label, text: quote, origin: origin,
                             offset: (offset ?? 0) + range.location)
    }

    static let limit = 128 * 1024
    static let countLimit = 12

    struct Issue: LocalizedError {
        let errorDescription: String?
        init(_ message: String) { errorDescription = message }
    }

    static func validate(_ refs: [TakeReference]) throws {
        guard refs.count <= countLimit else { throw Issue("Attach up to 12 references.") }
        var available = limit
        for ref in refs {
            guard ref.text.utf8.count <= available else { throw Issue("Context exceeds 128 KiB. Select a shorter passage.") }
            guard ref.text.contains(where: { !$0.isWhitespace }), !ref.text.utf8.contains(0) else {
                throw Issue("Choose nonempty plain text.")
            }
            available -= ref.text.utf8.count
        }
    }

    static func paths(_ value: String) throws -> [URL] {
        guard value.utf8.count <= 65536, !value.utf8.contains(0) else { throw Issue("Check the file paths.") }
        let lines = value.split(whereSeparator: \.isNewline)
        guard !lines.isEmpty, lines.count <= countLimit else { throw Issue("Enter 1–12 paths, one per line.") }
        return try lines.map { raw in
            var line = raw.trimmingCharacters(in: .whitespaces)
            if line.count >= 2, line.first == line.last, line.first == "\"" || line.first == "'" {
                line = String(line.dropFirst().dropLast())
            }
            if line.hasPrefix("file://"), let url = URL(string: line), url.isFileURL { return url }
            guard line.hasPrefix("/") || line.hasPrefix("~/") else { throw Issue("Use an absolute path or ~/… per line.") }
            return URL(fileURLWithPath: (line as NSString).expandingTildeInPath, isDirectory: false)
        }
    }

    /// Limit reads on the descriptor too. A file can grow between stat and read.
    static func files(_ urls: [URL]) throws -> [TakeReference] {
        guard !urls.isEmpty, urls.count <= countLimit else { throw Issue("Choose 1–12 files.") }
        var available = limit
        return try urls.map { url in
            try Task.checkCancellation()
            let name = url.lastPathComponent
            guard url.isFileURL, ["", "localhost"].contains(url.host ?? ""), !url.path.utf8.contains(0) else {
                throw Issue("Choose local files.")
            }
            let fd = open(url.path, O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOFOLLOW)
            guard fd >= 0 else { throw Issue("Can’t open \(name). Choose the original file.") }
            let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
            defer { try? handle.close() }
            var info = stat()
            guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG else {
                throw Issue("Choose a regular file instead of \(name).")
            }
            let large = Issue("Context exceeds 128 KiB including \(name).")
            guard info.st_size <= available else { throw large }
            var bytes = Data()
            while let chunk = try handle.read(upToCount: available - bytes.count + 1), !chunk.isEmpty {
                bytes.append(chunk)
                guard bytes.count <= available else { throw large }
            }
            guard let text = String(data: bytes, encoding: .utf8), !bytes.contains(0),
                  text.contains(where: { !$0.isWhitespace }) else { throw Issue("\(name) needs nonempty UTF-8 text.") }
            available -= bytes.count
            return TakeReference(title: name, text: text, origin: url.absoluteString)
        }
    }
}

@MainActor
private final class ClipButton: NSButton {
    var receive: ((NSPasteboard) -> Bool)?
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        sender.draggingPasteboard.types?.contains(.fileURL) == true ? .copy : []
    }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        receive?(sender.draggingPasteboard) ?? false
    }
}

// The menu bar app has no Edit menu. Handle the common path editing keys
// locally, without monitoring input outside this popover.
private final class PathEditor: NSTextView {
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if window?.firstResponder === self, event.type == .keyDown,
           event.modifierFlags.intersection([.control, .command, .option, .shift]) == .command {
            switch event.charactersIgnoringModifiers?.lowercased() {
            case "a": selectAll(nil); return true
            case "v": pasteAsPlainText(nil); return true
            case "c": copy(nil); return true
            case "x": cut(nil); return true
            default: break
            }
        }
        return super.performKeyEquivalent(with: event)
    }
}

@MainActor
final class TakeAttachments: NSObject, NSPopoverDelegate {
    private let clip = ClipButton()
    var button: NSButton { clip }
    var changed: (([TakeReference]) -> Void)?
    var interacting: (() -> Void)?
    var sources: (() -> [TakeReference])?
    private var values: [TakeReference] = []
    private var clipboardNumber = 0
    private var loading: Task<[TakeReference], Error>?
    private var generation = UUID()
    private var popover: NSPopover?
    private var picker: NSOpenPanel?
    var isLoading: Bool { loading != nil }

    override init() {
        super.init()
        clip.isBordered = false
        clip.refusesFirstResponder = true
        clip.font = .monospacedDigitSystemFont(ofSize: 11, weight: .medium)
        clip.image = NSImage(systemSymbolName: "paperclip", accessibilityDescription: "Rewrite context")
        clip.imagePosition = .imageLeading
        clip.target = self
        clip.action = #selector(menu)
        clip.registerForDraggedTypes([.fileURL])
        clip.receive = { [weak self] in self?.drop($0) ?? false }
        display([])
    }

    /// Changing or closing a take invalidates every outstanding file request.
    func display(_ references: [TakeReference]) {
        generation = UUID()
        loading?.cancel()
        loading = nil
        picker?.cancel(nil)
        picker = nil
        popover?.close()
        popover = nil
        values = references
        refresh()
    }

    private func refresh() {
        clip.title = loading != nil ? "…" : values.isEmpty ? "" : String(values.count)
        clip.toolTip = "Attach context for the rewrite agent · \(values.count) attached"
        clip.setAccessibilityLabel(clip.toolTip)
    }

    private func present(_ controller: NSViewController) {
        popover?.close()
        let p = NSPopover()
        p.contentViewController = controller
        p.delegate = self
        p.behavior = .transient
        popover = p
        p.show(relativeTo: clip.bounds, of: clip, preferredEdge: .minY)
    }

    func popoverDidClose(_ notification: Notification) {
        if let closed = notification.object as? NSPopover, closed === popover { popover = nil }
    }

    private func issue(_ message: String) {
        let label = NSTextField(wrappingLabelWithString: message)
        label.preferredMaxLayoutWidth = 310
        label.frame = NSRect(origin: NSPoint(x: 12, y: 12), size: label.fittingSize)
        let c = NSViewController()
        c.view = NSView(frame: NSRect(x: 0, y: 0, width: label.frame.width + 24, height: label.frame.height + 24))
        c.view.addSubview(label)
        present(c)
    }

    private func add(_ refs: [TakeReference]) {
        do { try TakeReference.validate(values + refs) }
        catch { issue(error.localizedDescription); return }
        values += refs
        refresh()
        changed?(values)
    }

    private func load(_ urls: [URL]) {
        guard loading == nil else { issue("Wait for the current files to finish loading."); return }
        let token = generation
        let job = Task.detached(priority: .userInitiated) { try TakeReference.files(urls) }
        loading = job
        refresh()
        Task { [weak self] in
            let result = await job.result
            guard let self, token == generation else { return }
            loading = nil
            refresh()
            switch result {
            case .success(let refs): add(refs)
            case .failure(let error): issue(error.localizedDescription)
            }
        }
    }

    private func paths(_ text: String) {
        do { load(try TakeReference.paths(text)) }
        catch { issue(error.localizedDescription) }
    }

    func drop(_ pasteboard: NSPasteboard) -> Bool {
        guard pasteboard.types?.contains(.fileURL) == true else { return false }
        interacting?()
        guard let items = pasteboard.pasteboardItems, !items.isEmpty,
              items.count <= TakeReference.countLimit else { issue("Choose 1–12 files."); return true }
        let urls = items.compactMap { $0.string(forType: .fileURL).flatMap(URL.init(string:)) }
        guard urls.count == items.count else { issue("Drop local files only."); return true }
        load(urls)
        return true
    }

    @objc private func menu() {
        interacting?()
        let menu = NSMenu()
        func entry(_ text: String, _ action: Selector) {
            menu.addItem(withTitle: text, action: action, keyEquivalent: "").target = self
        }
        if !values.isEmpty {
            menu.addItem(.sectionHeader(title: "Attached to rewrites"))
            for ref in values {
                let preview = String(ref.text.prefix(36)).split(whereSeparator:\.isWhitespace).joined(separator:" ")
                entry(ref.origin == "clipboard" ? ref.title + " · " + preview : ref.title, #selector(inspect(_:)))
                menu.items.last?.representedObject = ref.id
            }
            menu.addItem(.separator())
        }
        menu.addItem(.sectionHeader(title: "Share with rewrite agent"))
        entry("Clipboard text", #selector(clipboard))
        entry("Files from clipboard paths", #selector(pastedPaths))
        entry("Choose files…", #selector(choose))
        entry("Enter file paths…", #selector(enterPaths))
        entry("Reads and dictations…", #selector(browse))
        menu.popUp(positioning: nil, at: NSPoint(x: 0, y: clip.bounds.maxY), in: clip)
    }

    @objc private func clipboard() {
        let board = NSPasteboard.general
        guard let text = board.string(forType: .string) else { issue("Copy some plain text first."); return }
        guard text.utf8.count <= 1_048_576 else { issue("Copy a shorter passage first (up to 1 MiB)."); return }
        addClipboard(text, protected: ClipboardPolicy.protectedCopy(board))
    }

    func addClipboard(_ text:String, protected:Bool) {
        repeat { clipboardNumber += 1 }
        while values.contains(where: { $0.title == "Clipboard \(clipboardNumber)" })
        let ref = TakeReference(title: "Clipboard \(clipboardNumber)", text: text, origin: "clipboard")
        if protected || text.utf8.count > TakeReference.limit {
            select([ref])
        } else { add([ref]) }
    }

    @objc private func pastedPaths() {
        let board = NSPasteboard.general
        if ClipboardPolicy.protectedCopy(board) { issue("Enter protected paths manually."); return }
        if !drop(board) { paths(board.string(forType: .string) ?? "") }
    }

    @objc private func choose() {
        let token = generation
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.prompt = "Attach"
        panel.message = "Share UTF-8 text files with the rewrite agent"
        picker = panel
        panel.begin { [weak self] result in
            guard let self, self.generation == token else { return }
            self.picker = nil
            if result == .OK { self.load(panel.urls) }
        }
    }

    @objc private func enterPaths() {
        let c = NSViewController()
        let editor = PathEditor()
        let pane = textPane(editor)
        editor.isEditable = true
        editor.allowsUndo = true
        editor.isAutomaticQuoteSubstitutionEnabled = false
        editor.isAutomaticDashSubstitutionEnabled = false
        pane.heightAnchor.constraint(equalToConstant: 115).isActive = true
        let attach = ActionButton("Attach") { [weak self, weak editor] in
            guard let self, let editor else { return }
            self.popover?.close()
            self.paths(editor.string)
        }
        c.view = Self.stack([caption("One absolute file path per line"), pane, attach], height: 190)
        present(c)
        editor.window?.makeFirstResponder(editor)
    }

    @objc private func browse() {
        guard let refs = sources?(), !refs.isEmpty else { issue("No previous reads or dictations."); return }
        select(refs)
    }

    @objc private func inspect(_ sender: NSMenuItem) {
        guard let ref = values.first(where: { $0.id == sender.representedObject as? UUID }) else { return }
        select([ref], removing: true)
    }

    private func select(_ refs: [TakeReference], removing: Bool = false) {
        let c = ReferenceBrowser(refs, removing: removing)
        c.action = { [weak self] ref in
            guard let self else { return }
            self.popover?.close()
            if removing {
                self.values.removeAll { $0.id == ref.id }
                self.refresh()
                self.changed?(self.values)
            } else { self.add([ref]) }
        }
        present(c)
    }

    fileprivate static func stack(_ views: [NSView], height: CGFloat) -> NSStackView {
        let stack = NSStackView(views: views)
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 7
        stack.edgeInsets = NSEdgeInsets(top: 10, left: 10, bottom: 10, right: 10)
        stack.frame.size = NSSize(width: 390, height: height)
        for view in views { view.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -20).isActive = true }
        return stack
    }
}

@MainActor
private final class ReferenceBrowser: NSViewController, NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate {
    let refs: [TakeReference]
    var action: ((TakeReference) -> Void)?
    private let removing: Bool
    private let table = NSTableView()
    private let search = NSSearchField()
    private let preview = CopyingTextView()
    private let label = caption("")
    private var rows: [TakeReference]
    private var filtering: Task<[TakeReference], Never>?
    private lazy var apply = ActionButton(removing ? "Remove" : "Attach selection or whole text") { [weak self] in
        guard let self, let ref = self.current else { return }
        let range = self.preview.selectedRange()
        if self.removing || range.length == 0 { self.action?(ref) }
        else if let part = ref.excerpt(range) { self.action?(part) }
    }

    init(_ refs: [TakeReference], removing: Bool) {
        self.refs = refs
        rows = refs
        self.removing = removing
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { nil }

    override func loadView() {
        var views = [NSView]()
        if refs.count > 1 {
            search.placeholderString = "Search reads and dictations"
            search.delegate = self
            table.headerView = nil
            table.addTableColumn(NSTableColumn(identifier: .init("reference")))
            table.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
            table.delegate = self
            table.dataSource = self
            let list = NSScrollView()
            list.documentView = table
            list.hasVerticalScroller = true
            list.heightAnchor.constraint(equalToConstant: 98).isActive = true
            views = [search, list]
        }
        views += [label, textPane(preview), apply]
        view = TakeAttachments.stack(views, height: refs.count > 1 ? 435 : 290)
        refresh()
    }

    override func viewDidAppear() {
        super.viewDidAppear()
        if refs.count > 1 { view.window?.makeFirstResponder(search) }
    }

    func numberOfRows(in tableView: NSTableView) -> Int { rows.count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        caption(rows[row].title)
    }

    func tableViewSelectionDidChange(_ notification: Notification) { show() }

    private var current: TakeReference? {
        if refs.count == 1 { return refs.first }
        return rows.indices.contains(table.selectedRow) ? rows[table.selectedRow] : nil
    }

    private func show() {
        let ref = current
        label.stringValue = ref?.title ?? "No matches"
        label.toolTip = ref?.origin
        preview.string = ref?.text ?? ""
        preview.setSelectedRange(NSRange(location: 0, length: 0))
        preview.scrollToBeginningOfDocument(nil)
        apply.isEnabled = ref != nil
    }

    private func refresh() {
        if refs.count > 1 {
            table.reloadData()
            if !rows.isEmpty { table.selectRowIndexes(IndexSet(integer: 0), byExtendingSelection: false) }
        }
        show()
    }

    func controlTextDidChange(_ obj: Notification) {
        filtering?.cancel()
        let term = search.stringValue
        let job = Task.detached(priority: .userInitiated) { [refs] in
            if term.isEmpty { return refs }
            try? await Task.sleep(for: .milliseconds(90))
            return refs.filter { !Task.isCancelled && ($0.title.localizedCaseInsensitiveContains(term) ||
                $0.text.localizedCaseInsensitiveContains(term)) }
        }
        filtering = job
        apply.isEnabled = false
        Task { [weak self] in
            let matches = await job.value
            guard let self, !job.isCancelled else { return }
            self.rows = matches
            self.refresh()
        }
    }
}
