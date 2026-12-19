// Compile with -whole-module-optimization alongside kks-reader/desktop/Mermaid.swift
// (case-insensitive object filenames). Optional argument is an
// existing directory under the checkout for visual inspection of synthetic PNGs.
import AppKit

@main @MainActor
struct DiagramTrial {
    static func main() throws {
        let examples = [
            "flowchart LR\nA[Listen] --> B{Ready?}\nB -->|Yes| C([Insert])\nB -->|No| D[Edit]\nD --> B",
            "graph TD; Start((α)) --> Question{What next?}; Question -->|Rewrite| A[\"One paragraph\"]; Question -->|Review| B[註釋]; A -.-> End; B ==> End",
            "sequenceDiagram\nparticipant App as KKS\nparticipant V as Voicecore\nApp->>V: Stream\nV-->>App: Draft\nApp->>App: Edit\nApp->>V: Stop\nV-->>App: Transcript",
            "graph LR;A-->B-->C",
            "graph TB;A-->B-->C",
            "graph RL; start[\"Ready\"]-->B",
            "flowchart BT\n Input([🎙️ Speech]) -- transform --> Output[Résumé]",
            "flowchart TD\n%% heading\nA[Line one<br/>Line two] --- B((End))"
        ]
        for (n, body) in examples.enumerated() {
            guard let image = Mermaid.render(body), let data = image.tiffRepresentation,
                  let bitmap = NSBitmapImageRep(data: data),
                  let png = bitmap.representation(using: .png, properties: [:])
            else { throw Failure("Could not render example \(n)") }
            guard png.count > 500 else { throw Failure("Blank diagram \(n)") }
            if n == 3 && image.size.width <= image.size.height { throw Failure("LR orientation") }
            if n == 4 && image.size.width >= image.size.height { throw Failure("TB orientation") }
            if let directory = CommandLine.arguments.dropFirst().first {
                try png.write(to: URL(fileURLWithPath: directory).appendingPathComponent("diagram-\(n).png"))
            }
            print("Rendered", n, image.size)
        }
        let invalid = ["", "graph X; A --> B", "graph TD", "graph LR;A-->", "graph TD;B[\"unterminated]",
                       "flowchart TD;A-->B;click A \"https://example.com\"", "pie;title Unsupported", "graph LR;A[(Database)]",
                       "%%{init: {}}%%\nflowchart LR\nA-->B", "flowchart TB\nA-->|note| B\nsubgraph More\nend",
                       "sequenceDiagram\nA->>B", "sequenceDiagram\nloop Repeat\nA->>B: Hi\nend",
                       "graph LR;" + String(repeating: "A-->B;", count: 33),
                       "graph TD;" + String(repeating: "x", count: 8192)]
        for (n, body) in invalid.enumerated() where Mermaid.render(body) != nil {
            throw Failure("Unexpected partial diagram \(n)")
        }
        print("Rejected", invalid.count)
    }
    struct Failure: Error { let message: String; init(_ why: String) { message = why } }
}
