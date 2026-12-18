// The only permitted destination is a disposable text view in this driver's
// own child. --cursor sends generated Unicode only to that child.
// No microphone, clipboard or permission prompt.
import AppKit
import QuartzCore

private func report(_ line: String) {
    FileHandle.standardError.write(Data((line + "\n").utf8))
}

@main @MainActor
final class AXTrial: NSObject, NSApplicationDelegate {
    private let before = "First 🪐 "
    private let after = " · after"
    private var child: NSRunningApplication?
    private var window: NSWindow?
    private let worker = Worker()
    private var observer: FieldChanges?
    private var started = 0.0
    private var first: Double?
    private var count = 0
    private var finished = false
    private var changed = false

    static func main() {
        let app = NSApplication.shared
        let owner = AXTrial()
        app.delegate = owner
        app.setActivationPolicy(CommandLine.arguments.contains("--editor") ? .regular : .accessory)
        withExtendedLifetime(owner) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        if CommandLine.arguments.contains("--editor") { editor(); return }
        guard AXIsProcessTrusted() else { end("Missing AX access"); return }
        let bundle = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
            .appendingPathComponent("KKS AX Fixture.app")
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.arguments = ["--editor"]
        configuration.createsNewApplicationInstance = true
        configuration.activates = true
        Task { @MainActor in
            do {
                child = try await NSWorkspace.shared.openApplication(at: bundle, configuration: configuration)
            } catch { end("Child launch failed \(error.localizedDescription)"); return }
            guard let child else { end("No child"); return }
            for _ in 0..<50 {
                try await Task.sleep(for: .milliseconds(50))
                if NSWorkspace.shared.frontmostApplication?.processIdentifier == child.processIdentifier,
                   let target = Target.capture(onlyIn: child.processIdentifier),
                   target.focusedSelection == NSRange(location: before.utf16.count, length: 0),
                   target.readText(NSRange(location: 0, length: (before + after).utf16.count)) == before + after {
                    run(target)
                    return
                }
            }
            let id = child.processIdentifier
            let front = NSWorkspace.shared.frontmostApplication?.processIdentifier == id
            let target = front ? Target.capture(onlyIn: id) : nil
            report("running \(!child.isTerminated), foreground \(front), field \(target != nil), selection \(String(describing: target?.focusedSelection))")
            end("Could not focus the disposable editor")
        }
        Task { @MainActor in
            try await Task.sleep(for: .seconds(20))
            end("Timed out")
        }
    }

    private func editor() {
        let area = NSRect(x: 60, y: 64, width: 430, height: 96)
        let w = NSWindow(contentRect: area, styleMask: [.titled], backing: .buffered, defer: false)
        window = w
        w.title = "Dictation check · generated text · mic off"
        let box = NSTextView(frame: NSRect(origin: .zero, size: area.size))
        box.font = .systemFont(ofSize: 15)
        box.isRichText = false
        box.string = before + after
        w.contentView = box
        w.makeKeyAndOrderFront(nil)
        w.makeFirstResponder(box)
        box.setSelectedRange(NSRange(location: before.utf16.count, length: 0))
        DispatchQueue.main.async {
            NSApp.activate()
        }
        report("Child launched, first responder \(w.firstResponder === box)")
        DispatchQueue.main.asyncAfter(deadline: .now() + 25) { NSApp.terminate(nil) }
    }

    private func run(_ field: Target) {
        if CommandLine.arguments.contains("--cursor") {
            guard let id = child?.processIdentifier, let input = CursorInput(onlyIn: id) else {
                end("Missing cursor access to fixture")
                return
            }
            Task { @MainActor in
                for (draft, final, expected) in [
                    ("Yellow bicycle at", false, ""),
                    ("Yellow bicycle near", false, "Yellow bicycle"),
                    ("Yellow bicycle near the 🪐 station.\nThanks!", true, "Yellow bicycle near the 🪐 station. Thanks!")
                ] {
                    guard input.update(draft, final: final) else { end("Input detached"); return }
                    let value = before + expected + after
                    let range = NSRange(location: 0, length: value.utf16.count)
                    for _ in 0..<50 where field.readText(range) != value {
                        try await Task.sleep(for: .milliseconds(10))
                    }
                    guard field.readText(range) == value,
                          field.focusedSelection?.location == (before + expected).utf16.count else {
                        end("Unexpected editor contents at \(expected.utf16.count)")
                        return
                    }
                    report("Cursor received \(expected.utf16.count) units")
                }
                end(nil)
            }
            return
        }
        // Exercise the same withdrawal used by Esc, and a cursor change
        // after selection capture. A late result must never follow it.
        let initial = NSRange(location: before.utf16.count, length: 0)
        let moved = NSRange(location: 0, length: 0)
        let whole = NSRange(location: 0, length: (before + after).utf16.count)
        guard let probe = field.stream(), probe.revise("orange 🍊", in: field),
              probe.revise("orange 🌙", in: field), probe.revise("", in: field),
              field.readText(whole) == before + after, field.focusedSelection == initial,
              field.select(moved, from: initial), !probe.revise("late", in: field),
              field.select(initial, from: moved), !probe.revise("later", in: field),
              field.readText(whole) == before + after else {
            end("Withdrawal or changed-caret control failed")
            return
        }
        report("Withdrawal and changed-caret controls passed")
        guard let stream = field.stream() else { end("No live range support, writable \(field.writable)"); return }
        observer = field.observe { [weak self] in
            if !stream.editing && field.tracking(geometry: true, expected: stream.caret)?.unchanged != true {
                self?.changed = true
            }
        }
        report("External field ready. Notification support \(observer != nil)")
        started = CACurrentMediaTime()
        worker.onReading = { [weak self] event in
            guard let self, event.kind == "draft" || event.kind == "final" else { return }
            let start = CACurrentMediaTime()
            guard !changed, stream.revise(event.text, in: field) else { end("Detached at revision \(count)"); return }
            let expected = before + event.text + after
            guard field.readText(NSRange(location: 0, length: expected.utf16.count)) == expected,
                  field.tracking(geometry: true, expected: stream.caret)?.unchanged == true else {
                end("Wrong field or lost position"); return
            }
            let ms = Int((CACurrentMediaTime() - start) * 1000)
            report("\(event.kind) at \(Int((start - started) * 1000)) ms, \(event.text.utf16.count) UTF-16 units, edit and readback \(ms) ms")
            if event.kind == "draft" {
                if first == nil { first = start }
                count += 1
            } else {
                finished = count >= 2 && start - (first ?? start) > 1 && event.text.contains("station")
            }
        }
        worker.onEnd = { [weak self] _ in
            guard let self else { return }
            end(finished && !changed ? nil : "Missing live drafts, final or stable caret")
        }
        worker.receive(from: .standardInput)
    }

    private func end(_ failure: String?) {
        observer?.stop()
        child?.terminate()
        report(failure ?? "External text, both neighbours and final caret match")
        exit(failure == nil ? 0 : 1)
    }
}
