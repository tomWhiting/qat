// No microphone or access to existing clipboard contents. The trial owns
// its defaults and its pasteboard. No events are sent to applications.
import AppKit
import Carbon
import Combine

@main @MainActor
struct Trial {
    // These events stay in this process. No CG events or physical key presses.
    private static func hotKey(_ down: Bool, id: UInt32) {
        var event: EventRef?
        let kind = UInt32(down ? kEventHotKeyPressed : kEventHotKeyReleased)
        precondition(CreateEvent(nil,UInt32(kEventClassKeyboard),kind,GetCurrentEventTime(),0,&event) == noErr)
        guard let event else { fatalError("No event") }
        var key = EventHotKeyID(signature:0x4B4B5344,id:id)
        precondition(SetEventParameter(event,EventParamName(kEventParamDirectObject),
            EventParamType(typeEventHotKeyID),MemoryLayout.size(ofValue:key),&key) == noErr)
        precondition(SendEventToEventTarget(event,GetEventDispatcherTarget()) == noErr)
    }

    static func main() async throws {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.accessory)
        precondition(ShortcutList.listed.count == Binding.allCases.count && Set(ShortcutList.listed) == Set(Binding.allCases))
        var words = StableWords()
        precondition(words.advance("the new", final: false) == "")
        precondition(words.advance("the next", final: false) == "the")
        precondition(words.advance("the next day", final: false) == " next")
        precondition(words.advance("the next day\r\n🍊", final: true) == " day  🍊")
        precondition(words.advance("different", final: true) == nil)
        var corrected = StableWords()
        let earlier = "showing the the the space and"
        let newer = "showing the the the speech and where it is"
        precondition(corrected.advance(earlier, final: false) == "")
        precondition(corrected.advance(earlier + " when", final: false) == earlier)
        precondition(corrected.advance(newer, final: false) == "")
        precondition(corrected.advance(newer + " now", final: false) == " where it is")
        precondition(corrected.advance(newer + " now.", final: true) == " now.")
        let suite = "au.ablative.kks.control." + UUID().uuidString
        let defaults = UserDefaults(suiteName: suite)!
        defer { defaults.removePersistentDomain(forName: suite) }
        for key in Binding.allCases { defaults.set(true, forKey: key.preference + ".off") }
        let keys = HotKeys(defaults: defaults)
        _ = keys.install()
        let one = Shortcut(code: UInt32(kVK_F16), modifiers: UInt32(cmdKey | controlKey), label: "⌃⌘F16")
        let two = Shortcut(code: UInt32(kVK_F17), modifiers: UInt32(cmdKey | controlKey), label: "⌃⌘F17")
        precondition(keys.bind(one, to: .copyLast))
        // With all defaults off, the first binding has registration ID 1.
        var dispatched = [Binding]()
        keys.action = { dispatched.append($0) }
        hotKey(true,id:1)
        hotKey(true,id:1)
        precondition(dispatched == [.copyLast])
        try await Task.sleep(for:.milliseconds(470))
        hotKey(true,id:1)
        hotKey(false,id:1)
        guard dispatched == [.copyLast,.copyLast] else {
            print("FAIL: a missing release swallowed the next shortcut")
            keys.close()
            exit(1)
        }
        hotKey(true,id:1)
        hotKey(false,id:1)
        precondition(dispatched.count == 3)
        print("Carbon press, suppressed repeat, missing release and next press passed")
        precondition(keys.bind(two, to: .keep))
        let leader = Shortcut(code: UInt32(kVK_F18), modifiers: UInt32(cmdKey | controlKey), label: "⌃⌘F18")
        let x = Shortcut(code: UInt32(kVK_ANSI_X), modifiers: 0, label: "X")
        let y = Shortcut(code: UInt32(kVK_ANSI_Y), modifiers: 0, label: "Y")
        precondition(keys.bind(leader, to: .reader, second: x))
        precondition(keys.bind(leader, to: .notes, second: y))
        precondition(keys.bind(leader, to: .drafts))
        precondition(!keys.bind(leader, to: .history, second: y))
        var actions = [Binding]()
        keys.action = { actions.append($0) }
        keys.press(leader)
        precondition(actions.isEmpty)
        keys.press(Binding.keep.standard!)
        keys.press(x)
        precondition(actions.isEmpty)
        keys.press(leader)
        keys.playback(true)
        keys.press(x)
        keys.press(leader)
        keys.playback(false)
        keys.press(y)
        precondition(actions == [.reader, .notes])
        keys.press(leader)
        keys.reactivate()
        keys.press(x)
        precondition(actions == [.reader, .notes])
        print("Playback transitions preserve unrelated chords, wake cancels them")
        precondition(!keys.bind(one, to: .keep) && keys.desired(.keep)?.code == two.code)
        precondition(keys.bind(leader,to:.history,tail:[x,y,x]))
        keys.press(leader)
        keys.press(x)
        keys.press(y)
        keys.press(x)
        precondition(actions.removeLast() == .history)
        let repeated = Shortcut(code:UInt32(kVK_F19),modifiers:UInt32(cmdKey | controlKey),label:"⌃⌘F19")
        precondition(keys.bind(repeated,to:.dictate,second:repeated))
        let profile = ShortcutProfile(name:"Direct",kind:.field,strokes:[repeated,x])
        precondition(keys.saveProfile(profile))
        precondition(!keys.bind(repeated,to:.copyOriginal,second:x))
        var launched:ShortcutProfile?
        var tip:String?
        keys.launch = { launched = $0 }
        keys.hint = { tip = $0 }
        keys.press(repeated)
        precondition(tip?.contains("Direct") == true)
        keys.press(x)
        precondition(launched == profile && tip == nil)
        keys.press(repeated)
        keys.press(repeated)
        precondition(actions.removeLast() == .dictate)
        keys.enter(.connecting)
        keys.enter(.speaking)
        keys.press(repeated)
        precondition(tip?.contains("Finish & insert") == true && tip?.contains("Direct") == false)
        keys.press(repeated)
        precondition(actions.removeLast() == .finishInsert)
        keys.press(repeated)
        try await Task.sleep(for:.milliseconds(650))
        precondition(actions.removeLast() == .finish)
        keys.press(repeated)
        keys.enter(.finishing)
        try await Task.sleep(for:.milliseconds(650))
        precondition(actions == [.reader,.notes])
        print("Named profile, repeated trigger, contextual single and double finish, hint and phase cancellation")
        keys.enter(.idle)
        keys.launch = { [weak keys] _ in keys?.enter(.connecting) }
        keys.press(repeated)
        keys.press(x)
        keys.enter(.speaking)
        keys.press(repeated)
        keys.press(x)
        precondition(actions.removeLast() == .finish)
        keys.enter(.finishing)
        keys.enter(.idle)
        precondition(keys.bind(two,to:.finish,second:x))
        keys.press(repeated)
        keys.press(x)
        keys.enter(.speaking)
        let beforeRepeat = actions
        keys.press(repeated)
        keys.press(x)
        guard actions == beforeRepeat else {
            print("FAIL preset launch key still stops despite separate Stop binding")
            exit(1)
        }
        keys.press(two)
        keys.press(x)
        precondition(actions.removeLast() == .finish)
        keys.enter(.finishing)
        keys.enter(.idle)
        precondition(keys.bind(nil,to:.finish))
        keys.setQuickFinish(false)
        keys.enter(.connecting)
        keys.enter(.speaking)
        keys.press(repeated)
        keys.press(repeated)
        precondition(actions.removeLast() == .dictate)
        var live = PresetStep(key:TakeRule.clean.key,timing:.chunks,placement:.rewrite)
        live.guidance = "Preserve technical terms."
        var custom = PresetStep(key:"",timing:.chunks,placement:.rewrite)
        custom.guidance = "Use a professional tone."
        var points = PresetStep(key:TakeRule.points.key,timing:.paragraphs,placement:.after)
        points.paragraphs = 3
        var extra = PresetStep(key:"",timing:.whole,placement:.separate)
        extra.guidance = "Write an email."
        let preset = ShortcutProfile(name:"Editing",steps:[live,custom,points,extra],model:"sonnet")
        precondition(keys.saveProfile(preset))
        keys.setDefault(preset.id)
        let only = Shortcut(code:UInt32(kVK_F15),modifiers:UInt32(cmdKey | controlKey),label:"⌃⌘F15")
        precondition(keys.bind(only,to:.startOnly))
        keys.press(only)
        precondition(actions == [.reader,.notes])
        keys.enter(.idle)
        keys.press(only)
        precondition(actions.removeLast() == .startOnly)
        keys.close()
        let loaded = HotKeys(defaults: defaults)
        _ = loaded.install()
        precondition(loaded.assigned(.copyLast) && loaded.assigned(.keep))
        precondition(loaded.display(.notes) == "⌃⌘F18  ›  Y")
        precondition(loaded.display(.history) == "⌃⌘F18  ›  X  ›  Y  ›  X")
        loaded.action = { actions.append($0) }
        loaded.press(leader)
        loaded.press(y)
        precondition(actions == [.reader, .notes, .notes])
        var updated = false
        let observation = loaded.objectWillChange.sink { updated = true }
        precondition(loaded.bind(nil, to: .copyLast) && loaded.desired(.copyLast) == nil)
        observation.cancel()
        guard updated else { print("FAIL clearing a working key did not notify the shortcut list"); exit(1) }
        precondition(loaded.profiles == [profile,preset] && !loaded.quickFinish && loaded.preferred == preset)
        let resolved = loaded.preferred!.resolvedSteps()!
        precondition(resolved.count == 4 && resolved[2].groupSize == 3 && resolved[2].placement == .after)
        precondition(resolved[3].placement == .separate && resolved[3].rule.system == extra.guidance)
        let merged = TakeStage(steps:Array(resolved.prefix(2))).merged()
        precondition(merged.rule.system.contains(custom.guidance) && merged.rule.instruction.contains(live.guidance))
        var altered = preset
        altered.kind = .field
        precondition(altered.resolvedSteps()?.isEmpty == true)
        altered.kind = .draft
        altered.steps?[1].guidance = ""
        precondition(altered.resolvedSteps() == nil)
        altered.steps?[1].enabled = false
        precondition(altered.resolvedSteps()?.count == 3)
        precondition(loaded.saveProfile(preset,remove:true) && loaded.preferred == nil)
        print("Independent preset, custom guidance, merged live instructions, paragraph groups, versions and default persistence")
        precondition(loaded.saveProfile(profile,remove:true))
        let double = [repeated,repeated]
        precondition(loaded.conflicts(double,for:.action(.startOnly)) == [.action(.dictate)])
        precondition(!loaded.assign(double,to:.action(.startOnly)))
        precondition(loaded.assigned(.dictate) && loaded.display(.startOnly) == only.label)
        precondition(loaded.assign(double,to:.action(.startOnly),moving:[.action(.dictate)]))
        precondition(loaded.assign(double,to:.action(.finish)))
        precondition(loaded.assign(double,to:.action(.insertOnly)))
        precondition(loaded.assign([one],to:.action(.pauseOnly)))
        precondition(loaded.assign([one],to:.action(.resumeOnly)))
        precondition(!loaded.assign([one],to:.action(.pauseTake)))
        precondition(loaded.conflicts([one],for:.action(.pauseTake)) == [.action(.pauseOnly),.action(.resumeOnly)])
        loaded.close()
        let restored = HotKeys(defaults:defaults)
        _ = restored.install()
        precondition(restored.desired(.dictate) == nil && restored.configured(.pauseOnly) == one.label)
        var routed = [Binding]()
        restored.action = { routed.append($0) }
        for context: Binding.Context in [.idle,.speaking,.paused,.finishing,.review,.held,.idle] {
            restored.enter(context)
            restored.press(repeated)
            restored.press(repeated)
            restored.press(one)
        }
        precondition(routed == [.startOnly,.finish,.pauseOnly,.finish,.resumeOnly,.insertOnly,.pauseOnly,.insertOnly,.pauseOnly,.insertOnly,.resumeOnly,.startOnly])
        restored.enter(.speaking)
        restored.press(repeated)
        restored.enter(.paused)
        restored.press(repeated)
        precondition(routed.last == .startOnly)
        restored.enter(.idle)
        let direct = ShortcutProfile(name:"Start",kind:.field,strokes:[one])
        precondition(restored.saveProfile(direct))
        precondition(restored.conflicts([one],for:.action(.startOnly)) == [.preset(direct.id)])
        precondition(restored.assign([one],to:.action(.startOnly),moving:[.preset(direct.id)]))
        precondition(restored.profiles.first?.strokes == [] && restored.assigned(.pauseOnly))
        print("Shortcut list notifications, confirmed moves, context routing and relaunch passed")
        precondition(restored.assign([only],to:.action(.gesture)))
        precondition(!restored.bind(only,to:.dictate,second:only))
        routed.removeAll()
        restored.press(only)
        precondition(routed == [.gesture])
        for state:Binding.Context in [.speaking,.paused] {
            restored.enter(state)
            routed.removeAll()
            restored.press(only)
            precondition(routed.isEmpty)
            restored.press(only)
            try await Task.sleep(for:.milliseconds(430))
            precondition(routed == [.finishInsert])
            restored.press(only)
            try await Task.sleep(for:.milliseconds(430))
            precondition(routed == [.finishInsert,.gesture])
        }
        restored.press(only)
        restored.enter(.review)
        restored.press(only)
        try await Task.sleep(for:.milliseconds(430))
        precondition(routed == [.finishInsert,.gesture,.gesture])
        restored.enter(.idle)
        let shared = Shortcut(code:UInt32(kVK_F14),modifiers:UInt32(cmdKey | controlKey),label:"⌃⌘F14")
        precondition(restored.assign([shared],to:.action(.pauseTake)))
        routed.removeAll()
        restored.press(shared)
        precondition(routed.isEmpty)
        restored.playback(true)
        restored.press(shared)
        restored.enter(.speaking)
        restored.press(shared)
        restored.enter(.idle)
        restored.playback(false)
        restored.press(shared)
        precondition(routed == [.pauseTake,.pauseTake])
        print("Single tap, double tap, cancellation on state change and shared playback pause passed")
        restored.close()
        let board = NSPasteboard.withUniqueName()
        defer { board.releaseGlobally() }
        let widget = DraftPanel()
        var values = [Draft(text: "new text", original: "new text"), Draft(text: "previous 🪐 text", original: "old text")]
        widget.drafts = { values }
        widget.copy = { text in
            board.clearContents()
            return board.setString(text, forType: .string)
        }
        widget.show()
        func children(_ v: NSView) -> [NSView] { [v] + v.subviews.flatMap(children) }
        let controls = children(widget.panel.body)
        let list = controls.compactMap { $0 as? NSPopUpButton }.first!
        list.selectItem(at: 1)
        precondition(NSApp.sendAction(list.action!, to: list.target, from: list))
        values.insert(Draft(text: "latest", original: "latest"), at: 0)
        widget.refresh()
        let buttons = controls.compactMap { $0 as? ActionButton }
        let copy = buttons.first { $0.title == "Copy" }!
        copy.performClick(nil)
        precondition(board.string(forType: .string) == "previous 🪐 text")
        let view = controls.compactMap { $0 as? CopyingTextView }.first!
        view.setSelectedRange(NSRange(location: 9, length: 2))
        copy.performClick(nil)
        precondition(board.string(forType: .string) == "🪐")
        buttons.first { $0.title == "Copy original" }!.performClick(nil)
        precondition(board.string(forType: .string) == "old text")
        values.removeAll()
        widget.refresh()
        precondition(!copy.isEnabled && view.string.isEmpty)
        widget.panel.dismiss()
        print("Draft copying, shortcuts, chord cancellation, shared prefixes, persistence, space/speech correction and divergence passed.")
    }
}
