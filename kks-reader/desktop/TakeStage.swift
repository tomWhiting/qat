import Foundation

// The same range can have several editing instructions but only one
// replacement. Supplements each have their own destination in the draft.
struct TakeStage {
    let steps:[TakePass]
    var outputs:[TakePass] {
        let edits = steps.filter { $0.placement == .rewrite }
        return Array(edits.prefix(1)) + steps.filter { $0.placement.added }
    }
    var multiple:Bool { outputs.count > 1 }
    var name:String { steps.map(\.rule.name).joined(separator:" + ") }
    func merged() -> TakePass {
        var first = steps[0]
        guard steps.count > 1 else { return first }
        first.rule.name = name
        var tasks:[String] = []
        var keys:[String] = []
        var guidance:[String] = []
        for (index,output) in outputs.enumerated() {
            let key = "part\(index+1)"
            let rules = output.placement == .rewrite ? steps.filter { $0.placement == .rewrite } : [output]
            let intent = output.placement == .rewrite
                ? "Apply all these instructions together to produce ONE replacement for Target."
                : "Generate ONLY this additional content about Target. Do not repeat the source."
            keys.append(key)
            let title = multiple ? key + " — " : ""
            tasks.append(title + intent + "\n" + rules.map { $0.rule.name + ": " + $0.rule.system }.joined(separator:"\n"))
            for rule in rules where !rule.rule.instruction.isEmpty {
                guidance.append(title + rule.rule.name + ": " + rule.rule.instruction)
            }
        }
        first.rule.system = tasks.joined(separator:"\n\n")
        if multiple {
            first.rule.system += "\nReturn only one JSON object with exactly these keys in any order: " + keys.joined(separator:", ") + ". Values are nonempty Markdown strings. Escape newlines and quotes. No outer fence."
        }
        first.rule.instruction = guidance.joined(separator:"\n")
        return first
    }
    // Only inspect a completed reply. A missing part must not throw away
    // another part that was explicitly addressed to a known destination.
    func parts(_ text:String) -> [String?]? {
        guard multiple else { return [text] }
        let keys = outputs.indices.map { "part\($0 + 1)" }
        guard let values = try? JSONSerialization.jsonObject(with:Data(text.utf8)) as? [String:Any],
              values.keys.allSatisfy(keys.contains) else { return nil }
        return keys.map { key in
            guard let part = values[key] as? String, part.contains(where:{ !$0.isWhitespace }) else { return nil }
            return part
        }
    }

    // A boundary belongs to the text that precedes it. Hold the last unit
    // until the next delimiter, a sustained paragraph pause, or Finish.
    static func boundary(_ text:NSString,from start:Int,through limit:Int,step:TakePass,
                         paused:Bool,finish:Bool) -> Int? {
        guard start < limit else { return nil }
        let sections = step.rule.when == .sections
        var remaining = step.groupSize
        var offset = start
        var fence: (unichar,Int)?
        var hasContent = false
        while offset < limit {
            let line = text.lineRange(for:NSRange(location:offset,length:0))
            let end = min(limit,NSMaxRange(line))
            guard end > offset else { break }
            let raw = text.substring(with:NSRange(location:offset,length:end-offset))
            let content = raw.trimmingCharacters(in:.whitespacesAndNewlines)
            let indent = raw.prefix(while:{ $0 == " " }).count
            let marker = content.utf16.first
            let run = content.utf16.prefix(while:{ $0 == marker }).count
            if let (open,count) = fence {
                if marker == open && run >= count && content.utf16.count == run && indent <= 3 { fence = nil }
            } else if indent <= 3 && (marker == 96 || marker == 126) && run >= 3 {
                fence = (marker!,run)
            } else if sections {
                if offset > start, indent <= 3, marker == 35, run <= 6,
                   content.dropFirst(run).first?.isWhitespace == true { return offset }
            } else if content.isEmpty && hasContent && (raw.last?.isNewline == true || finish) {
                remaining -= 1
                if remaining == 0 { return end }
                hasContent = false
            }
            if !content.isEmpty { hasContent = true }
            if !sections && raw.last == "\u{2029}" && hasContent && fence == nil {
                remaining -= 1
                if remaining == 0 { return end }
                hasContent = false
            }
            offset = end
        }
        if finish || (!sections && paused && remaining == 1 && hasContent && fence == nil) { return limit }
        return nil
    }
}
