import AppKit

@main @MainActor
struct SidebarTrial {
    static func main() async throws {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.accessory)
        let defaults = UserDefaults.standard
        guard let path = ProcessInfo.processInfo.environment["XDG_STATE_HOME"],
              path.contains("/target/measure/kks-sidebars/state."), !defaults.bool(forKey:GlassBook.liveKey),
              ProcessInfo.processInfo.processName == "SidebarTrial"
        else { throw WorkspaceError("Use research/kks-sidebars.sh") }
        defaults.removePersistentDomain(forName: ProcessInfo.processInfo.processName)
        defer { defaults.removePersistentDomain(forName: ProcessInfo.processInfo.processName) }
        let root = URL(fileURLWithPath:path)
        var failures = 0
        func check(_ passed:Bool, _ name:String) {
            if !passed { failures += 1 }
            print(passed ? "PASS" : "FAIL", name)
        }
        // Relaunch after a checkpoint, before the debounced version was named.
        var take = Take(source:"Fixture")
        take.interrupted = false
        take.original = "Monday"
        take.text = "Monday"
        take.snapshot("Transcript")
        let parent = take.head
        take.text = "Tuesday"
        let writer = TakeStore(root:root)
        writer.save(take)
        var unchanged = Take(source:"Already saved")
        unchanged.original = "one"
        unchanged.text = "two"
        unchanged.interrupted = false
        unchanged.snapshot("Revised")
        writer.save(unchanged)
        var original = Take(source:"Original selected")
        original.interrupted = false
        original.original = "unmodified"
        original.text = "edit"
        original.snapshot("Alternative")
        original.select(nil)
        writer.save(original)
        var interrupted = Take(source:"Interrupted")
        interrupted.text = "last words"
        writer.save(interrupted)
        let saved = await withCheckedContinuation { continuation in
            writer.drain { continuation.resume(returning:$0) }
        }
        check(saved,"checkpoint saved")
        let store = TakeStore(root:root)
        store.load()
        for _ in 0..<100 where store.takes.isEmpty { try await Task.sleep(for:.milliseconds(10)) }
        let loaded = store.takes.first { $0.id == take.id }
        check(loaded?.current?.text == "Tuesday" && loaded?.current?.parent == parent && loaded?.original == "Monday",
              "history opens on checkpointed manual edit and preserves parent")
        check(store.takes.contains { $0.id == unchanged.id && $0.head == unchanged.head && $0.versions.count == 1 },
              "no extra revision for a saved edit")
        check(store.takes.contains { $0.id == original.id && $0.head == nil && $0.versions.count == 1 },
              "intentional Original stays selected")
        check(store.takes.contains { $0.id == interrupted.id && $0.current?.text == "last words" },
              "recording interrupted before a named version")
        guard NSScreen.main != nil else { throw WorkspaceError("An AppKit display is required") }
        let workspace = Workspace(contexts:Contexts(root:root.appendingPathComponent("contexts")))
        workspace.perform(.showReader)
        guard let reader = NSApp.windows.compactMap({$0 as? WorkspacePanel}).first(where:{$0.title == "Reader"})
        else { throw WorkspaceError("Reader unavailable") }
        var fresh = Take(source:"Synthetic")
        fresh.passes = []
        let editor = TakeEditor(fresh, store:store)
        let panel = TakePanel(editor)
        editor.panel = panel
        workspace.pairWithDraft(panel.window)
        var finished = false
        editor.dismiss = { finished = true }
        editor.beginSpeech()
        panel.show()
        let draft = panel.window
        editor.update("First",original:"First")
        check(reader.usesEdge && draft.usesEdge,"two default sidebars")
        draft.dockAt(6)
        func descendants(_ root:NSView) -> [NSView] { [root] + root.subviews.flatMap(descendants) }
        func button(_ w:WorkspacePanel,_ label:String) -> NSButton? {
            (descendants(w.body).compactMap { $0 as? NSButton }).first { $0.toolTip == label && !$0.isHiddenOrHasHiddenAncestor }
        }
        check(button(reader,"Hide Reader") != nil && button(draft,"Hide Dictation") != nil,"direct hide controls")
        draft.cancelOperation(nil)
        editor.update("First second",original:"First second")
        check(!finished && !panel.visible && editor.speechActive && editor.take.text == "First second","dismiss keeps receiving speech")
        panel.toggleVisibility()
        check(panel.visible && panel.insertion == "First second","reveal the same draft")
        for w in [reader,draft] {
            let grip = w.contentView?.subviews.first { $0.toolTip == "Drag to resize" }
            check((grip?.frame.width ?? 0) >= 12,"reachable width grip on \(w.title)")
            guard let grip, let area = w.screen?.visibleFrame else { continue }
            let left = w === reader
            let hit = grip.convert(NSPoint(x:grip.bounds.midX,y:grip.bounds.midY),to:nil)
            check(w.contentView?.hitTest(hit) === grip, "grip takes the click on \(w.title)")
            let initial = w.frame
            func mouse(_ type:NSEvent.EventType, _ dx:CGFloat, clicks:Int = 1) -> NSEvent {
                let screenPoint = NSPoint(x:initial.minX + hit.x + dx,y:initial.minY + hit.y)
                return NSEvent.mouseEvent(with:type,location:w.convertPoint(fromScreen:screenPoint),
                    modifierFlags:[],timestamp:ProcessInfo.processInfo.systemUptime,windowNumber:w.windowNumber,
                    context:nil,eventNumber:1,clickCount:clicks,pressure:1)!
            }
            let dx:CGFloat = left ? 64 : -64
            w.sendEvent(mouse(.leftMouseDown,0))
            w.sendEvent(mouse(.leftMouseDragged,dx/2))
            w.sendEvent(mouse(.leftMouseDragged,dx))
            w.sendEvent(mouse(.leftMouseUp,dx))
            let changed = w.frame
            check(changed.width == initial.width + 64 && changed.height == area.height &&
                  (left ? changed.minX == area.minX : changed.maxX == area.maxX),"drag keeps \(w.title) flush")
            w.dismiss()
            w.show()
            check(w.frame == changed,"width survives hiding \(w.title)")
            grip.mouseDown(with:mouse(.leftMouseDown,0,clicks:2))
            check(w.frame == initial,"reset width on \(w.title)")
        }
        draft.dockAt(5)
        check(!reader.presented && panel.visible && !draft.swapSidebar.isHidden, "shared edge")
        check(reader.frame == draft.frame, "shared sidebar keeps the Reader frame")
        draft.swapSidebar.performClick(nil)
        check(reader.presented && !panel.visible && !reader.swapSidebar.isHidden,"switch to Reader")
        editor.update("First second third",original:"First second third")
        reader.swapSidebar.performClick(nil)
        check(!reader.presented && panel.visible && panel.insertion == "First second third" && !finished,"switch back to live draft")
        button(draft,"Hide Dictation")?.performClick(nil)
        check(!panel.visible && !finished && editor.speechActive,"hide button preserves take")
        panel.toggleVisibility()
        draft.dockAt(6)
        reader.show()
        check(reader.presented && panel.visible && draft.swapSidebar.isHidden,"back to independent edges")
        button(reader,"Hide Reader")?.performClick(nil)
        check(!reader.presented && panel.visible, "hide Reader alone")
        defaults.set("right",forKey:"readerEdge")
        NotificationCenter.default.post(name:.readerEdgeChanged,object:nil)
        check(draft.presented && !draft.swapSidebar.isHidden && !reader.presented,"move hidden Reader to the draft side")
        draft.swapSidebar.performClick(nil)
        check(reader.presented && reader.frame == draft.frame && !draft.presented,"share the right edge")
        defaults.set(4,forKey:"workspace.floatingDictation.dock")
        NotificationCenter.default.post(name:.draftDockChanged,object:nil)
        panel.toggleVisibility()
        check(reader.presented && panel.visible && !draft.usesEdge && draft.styleMask.contains(.resizable),
              "corner draft regains native resizing")
        defaults.set(5,forKey:"workspace.floatingDictation.dock")
        NotificationCenter.default.post(name:.draftDockChanged,object:nil)
        let before = draft.frame
        editor.update(String(repeating:"a long sentence. ",count:850),original:"First second third")
        try await Task.sleep(for:.milliseconds(100))
        check(draft.frame == before && draft.presented && reader.presented && draft.frame.minX == draft.screen?.visibleFrame.minX,
              "long dictation stays on its chosen edge")
        let example = "Monday Tuesday"
        workspace.draft = { example }
        workspace.perform(.lastDraft)
        guard let words = descendants(reader.body).compactMap({ $0 as? CopyingTextView }).first(where: { $0.string == example })
        else { throw WorkspaceError("Reader draft not found") }
        check(workspace.actionReference()?.text == example, "whole item when no text selected")
        words.setSelectedRange(NSRange(location:0,length:6))
        check(workspace.actionReference()?.text == "Monday", "assistant receives the selected passage")
        words.setSelectedRange(NSRange(location:6,length:1))
        check(workspace.actionReference() == nil, "empty selection never expands to the entire document")
        reader.dismiss()
        editor.close()
        print("Failures:",failures)
        if failures > 0 { exit(1) }
    }
}
