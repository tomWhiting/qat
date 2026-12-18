import Foundation

@main
struct CheckContinuation {
    static func main() {
        var failures = 0
        func run(_ drafts: [String], _ final: String, _ expected: String, _ ends: Bool = true,
                 live: String? = nil) {
            var words = StableWords(), typed = ""
            for draft in drafts {
                guard let next = words.advance(draft, final: false) else { failures += 1; return }
                typed += next
            }
            let beforeStop = typed
            let tail = words.advance(final, final: true)
            typed += tail ?? ""
            if typed != expected || (tail != nil) != ends || (live != nil && beforeStop != live) {
                print("FAIL", drafts[0], "live", beforeStop, "result", typed, "tail", tail as Any)
                failures += 1
            }
        }
        run(["some terminal", "some terminal input", "some command line input works",
             "some command line input works well"], "some command line input works well.",
            "some terminal input works well.", live: "some terminal input works")
        run(["we have some terminal", "we have some terminal types like", "we have some terminals, types like Claude",
             "we have some terminals, types like Claude and Codex"], "we have some terminals, types like Claude and Codex.",
            "we have some terminals, types like Claude and Codex.")
        run(["showing the the the space and", "showing the the the space and when",
             "showing the the the speech and where it is", "showing the the the speech and where it is now"],
             "showing the the the speech and where it is now.", "showing the the the space and where it is now.")
        run(["now I'm hearing some terminal", "now I'm hearing some terminal and then",
             "Now, I’m hearing some TTY and then a word", "Now, I’m hearing some TTY and then a word today"],
             "Now, I’m hearing some TTY and then a word today", "now I'm hearing some terminal and then a word today")
        run(["one two", "one two here", "a completely unrelated sentence"],
            "a completely unrelated sentence", "one two", false)
        run(["we need to finish now", "we need to finish now please"],
            "we need to finish tomorrow and to finish now please", "we need to finish now", false)
        run(["the new", "the next", "the next day"], "the next day\r\n🍊", "the next day  🍊")
        run(["some terminal", "some terminal input", "some command line input and input"],
            "some command line input and input", "some terminal", false)
        run(["let us write these lines", "let us write these lines today", "let us", "let us write these lines today twice"],
            "let us write these lines today twice", "let us write these lines today twice")
        run(["we have some terminal", "we have some terminal in this panel",
             "we have some command line in this panel and in this file",
             "we have some command line in this panel and in this file today"],
            "we have some command line in this panel and in this file today.",
            "we have some terminal in this panel and in this file today.",
            live: "we have some terminal in this panel and in this file")
        print("10 cases,", failures, "failures")
        if failures > 0 { exit(1) }
    }
}
