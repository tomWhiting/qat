import AppKit

/// Native, inert Mermaid subset for the reader. Consume the whole diagram
/// or leave the original fence in place, including any unsupported directives.
enum Mermaid {
    @MainActor static func render(_ source: String) -> NSImage? {
        guard source.utf8.prefix(8193).count <= 8192,
              let graph = Graph(source), let scene = Scene(graph) else { return nil }
        return NSImage(size: scene.size, flipped: true) { _ in scene.draw(); return true }
    }

    private enum Shape { case box, pill, decision, circle }
    private struct Node {
        let id: String
        var label: String?
        var shape = Shape.box
    }
    private struct Edge {
        let from, to: Int
        let text: String
        var dashed = false, arrow = true, thick = false
    }

    private struct Graph {
        var nodes = [Node]()
        var edges = [Edge]()
        let direction: String
        var sequence: Bool { direction == "sequenceDiagram" }

        init?(_ source: String) {
            let lines = source.split(whereSeparator: \.isNewline)
                .map { $0.trimmingCharacters(in: .whitespaces) }
            guard !lines.contains(where: { $0.hasPrefix("%%{") }) else { return nil }
            let parts = lines.filter { !$0.hasPrefix("%%") }
                .flatMap { $0.split(separator: ";") }.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            guard let first = parts.first, parts.count <= 65 else { return nil }
            let header = first.split(whereSeparator: \.isWhitespace)
            if first == "sequenceDiagram" { direction = first }
            else {
                guard header.count == 2, ["graph", "flowchart"].contains(header[0]),
                      ["TD", "TB", "BT", "LR", "RL"].contains(header[1]) else { return nil }
                direction = String(header[1])
            }
            for line in parts.dropFirst() {
                guard sequence ? message(line) : flow(line), nodes.count <= (sequence ? 8 : 24),
                      edges.count <= 32 else { return nil }
            }
            guard !nodes.isEmpty else { return nil }
        }

        mutating func register(_ node: Node) -> Int? {
            guard node.id.utf8.count <= 96, (node.label?.utf8.count ?? 0) <= 240 else { return nil }
            if let i = nodes.firstIndex(where: { $0.id == node.id }) {
                if let label = node.label {
                    if let previous = nodes[i].label, previous != label || node.shape != nodes[i].shape { return nil }
                    nodes[i] = node
                }
                return i
            }
            nodes.append(node)
            return nodes.count - 1
        }

        mutating func flow(_ line: String) -> Bool {
            var input = Cursor(rest: line[...])
            guard let first = input.node(), var from = register(first) else { return false }
            while !input.rest.isEmpty {
                guard let link = input.link(), let next = input.node(), let to = register(next),
                      edges.count < 32, link.text.utf8.count <= 160 else { return false }
                edges.append(Edge(from: from, to: to, text: link.text, dashed: link.kind == "-.->",
                                  arrow: link.kind != "---", thick: link.kind == "==>"))
                from = to
            }
            return true
        }

        mutating func message(_ line: String) -> Bool {
            var input = Cursor(rest: line[...])
            if input.take("participant ") {
                guard let id = input.identifier() else { return false }
                let label = input.take("as ") ? String(input.rest) : nil
                guard (label != nil || input.rest.isEmpty), label != "" else { return false }
                return register(Node(id: id, label: label)) != nil
            }
            guard let sender = input.identifier(), let arrow = ["-->>", "->>", "-->", "->"].first(where: { input.take($0) }),
                  let receiver = input.identifier(), input.take(":"), !input.rest.isEmpty, input.rest.utf8.count <= 240,
                  let from = register(Node(id: sender)), let to = register(Node(id: receiver)) else { return false }
            edges.append(Edge(from: from, to: to, text: String(input.rest), dashed: arrow.hasPrefix("--")))
            return true
        }
    }

    private struct Cursor {
        var rest: Substring
        mutating func space() { rest = rest.drop(while: \.isWhitespace) }
        mutating func take(_ token: String) -> Bool {
            guard rest.hasPrefix(token) else { return false }
            rest = rest.dropFirst(token.count)
            space()
            return true
        }
        mutating func identifier() -> String? {
            let start = rest.startIndex
            while let ch = rest.first {
                if ch == "-" {
                    guard let next = rest.dropFirst().first, next.isLetter || next.isNumber || next == "_" else { break }
                } else if !(ch.isLetter || ch.isNumber || ch == "_") { break }
                rest.removeFirst()
            }
            // The slice retains its parent's indices.
            let name = String(rest.base[start..<rest.startIndex])
            space()
            return name.isEmpty ? nil : name
        }
        mutating func label(until end: String) -> String? {
            let quoted = take("\"")
            guard let boundary = rest.range(of: quoted ? "\"" : end) else { return nil }
            let value = rest[..<boundary.lowerBound].trimmingCharacters(in: .whitespaces)
            rest = rest[boundary.upperBound...]
            space()
            guard !value.isEmpty, !quoted || take(end) else { return nil }
            return value
        }
        mutating func node() -> Node? {
            guard let id = identifier(), !["end", "subgraph", "style", "class", "classDef", "click", "linkStyle"].contains(id)
            else { return nil }
            // Do not silently flatten subroutines, cylinders, hexagons or
            // other unsupported Mermaid shapes into labelled rectangles.
            if ["[[", "[(", "[/", "[\\", "{{", "((("].contains(where: { rest.hasPrefix($0) }) { return nil }
            let forms: [(String, String, Shape)] = [
                ("([", "])", .pill), ("((", "))", .circle), ("[", "]", .box), ("(", ")", .box), ("{", "}", .decision)
            ]
            for (start, end, shape) in forms where take(start) {
                guard let title = label(until: end) else { return nil }
                return Node(id: id, label: title, shape: shape)
            }
            return Node(id: id)
        }
        mutating func link() -> (kind: String, text: String)? {
            for mark in ["-->", "-.->", "==>", "---"] where take(mark) {
                if !take("|") { return (mark, "") }
                guard let text = label(until: "|") else { return nil }
                return (mark, text)
            }
            if take("-- "), let text = label(until: "-->") { return ("-->", text) }
            return nil
        }
    }

    private struct Label {
        let text: String
        let small: Bool
        let size: CGSize
        static func style(_ small: Bool) -> [NSAttributedString.Key: Any] {
            let paragraph = NSMutableParagraphStyle()
            paragraph.alignment = .center
            return [.paragraphStyle: paragraph, .foregroundColor: NSColor.labelColor,
                    .font: NSFont.systemFont(ofSize: small ? 12 : 13, weight: small ? .regular : .medium)]
        }
        init(_ label: String, small: Bool) {
            self.small = small
            text = label.replacingOccurrences(of: "<br/>", with: "\n").replacingOccurrences(of: "<br>", with: "\n")
            let bounds = (text as NSString).boundingRect(with: .init(width: 2000, height: 200),
                options: [.usesLineFragmentOrigin, .usesFontLeading], attributes: Self.style(small))
            size = CGSize(width: ceil(bounds.width) + 2, height: ceil(bounds.height) + 2)
        }
        func draw(at point: CGPoint) {
            let rect = CGRect(x: point.x - size.width / 2, y: point.y - size.height / 2,
                              width: size.width, height: size.height)
            if small {
                NSColor.windowBackgroundColor.setFill()
                NSBezierPath(roundedRect: rect.insetBy(dx: -4, dy: -1), xRadius: 4, yRadius: 4).fill()
            }
            (text as NSString).draw(with: rect, options: [.usesLineFragmentOrigin, .usesFontLeading],
                                    attributes: Self.style(small))
        }
    }

    private struct Box {
        let title: Label
        let shape: Shape
        var rect = CGRect.zero
        init(_ node: Node) {
            title = Label(node.label ?? node.id, small: false)
            shape = node.shape
            switch shape {
            case .decision:
                rect.size = CGSize(width: title.size.width * 2 + 24, height: title.size.height * 2 + 18)
            case .circle:
                let side = ceil(hypot(title.size.width, title.size.height)) + 20
                rect.size = CGSize(width: side, height: side)
            default:
                rect.size = CGSize(width: max(56, title.size.width + 28), height: title.size.height + 16)
            }
        }
        func draw() {
            let path: NSBezierPath
            if shape == .decision {
                path = NSBezierPath()
                path.move(to: .init(x: rect.midX, y: rect.minY))
                path.line(to: .init(x: rect.maxX, y: rect.midY))
                path.line(to: .init(x: rect.midX, y: rect.maxY))
                path.line(to: .init(x: rect.minX, y: rect.midY))
                path.close()
            } else {
                let radius = (shape == .box ? 9 : rect.height / 2)
                path = NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius)
            }
            let tint: NSColor = shape == .decision ? .systemOrange : .systemTeal
            NSColor.windowBackgroundColor.setFill()
            path.fill()
            tint.withAlphaComponent(0.11).setFill()
            path.fill()
            tint.withAlphaComponent(0.78).setStroke()
            path.lineWidth = 1.25
            path.stroke()
            title.draw(at: CGPoint(x: rect.midX, y: rect.midY))
        }
    }

    private struct Wire {
        let points: [CGPoint]
        let dashed, arrow, thick: Bool
        init(_ points: [CGPoint], _ edge: Edge? = nil) {
            self.points = points
            dashed = edge?.dashed ?? true
            arrow = edge?.arrow ?? false
            thick = edge?.thick ?? false
        }
        func draw() {
            let path = NSBezierPath()
            path.lineJoinStyle = .round
            path.move(to: points[0])
            for point in points.dropFirst() { path.line(to: point) }
            if dashed { path.setLineDash([4, 4], count: 2, phase: 0) }
            path.lineWidth = thick ? 2.8 : 1.4
            // Retain contrast when an attachment is used against another
            // appearance or the frosted sheet changes its backdrop.
            let ink = NSColor(calibratedRed: 0.24, green: 0.54, blue: 0.58, alpha: 1)
            ink.setStroke()
            path.stroke()
            if arrow {
                let end = points[points.count - 1], last = points[points.count - 2]
                let angle = atan2(end.y - last.y, end.x - last.x)
                let head = NSBezierPath()
                head.move(to: end)
                for a in [angle - 0.48, angle + 0.48] {
                    head.line(to: CGPoint(x: end.x - 8 * cos(a), y: end.y - 8 * sin(a)))
                }
                head.close()
                ink.setFill()
                head.fill()
            }
        }
    }

    private struct Scene {
        var boxes: [Box]
        var wires = [Wire]()
        var captions = [(Label, CGPoint)]()
        var size = CGSize.zero

        init?(_ graph: Graph) {
            boxes = graph.nodes.map(Box.init)
            let labels = graph.edges.map { Label($0.text, small: true) }
            guard (labels + boxes.map(\.title)).allSatisfy({ $0.size.width < 360 && $0.size.height < 90 }) else { return nil }
            if graph.sequence { sequence(graph.edges, labels) }
            else { flow(graph, labels) }
            guard size.width <= 2200, size.height <= 1800, size.width * size.height <= 1_600_000 else { return nil }
        }
        func draw() {
            for wire in wires { wire.draw() }
            for box in boxes { box.draw() }
            for (label, point) in captions { label.draw(at: point) }
        }

        mutating func sequence(_ edges: [Edge], _ labels: [Label]) {
            let step = max((boxes.map { $0.rect.width }.max() ?? 0) + 20,
                           (labels.map { $0.size.width }.max() ?? 0) + 24)
            let header = (boxes.map { $0.rect.height }.max() ?? 0) + 12
            func x(_ i: Int) -> CGFloat { step * (CGFloat(i) + 0.5) + 6 }
            var y = header + 6
            let hasSelf = edges.contains { $0.from == $0.to }
            for (edge, label) in zip(edges, labels) {
                let a = x(edge.from), b = x(edge.to)
                y += label.size.height + 16
                if a == b {
                    wires.append(Wire([.init(x:a,y:y), .init(x:a+30,y:y), .init(x:a+30,y:y+20), .init(x:a,y:y+20)], edge))
                } else {
                    wires.append(Wire([.init(x:a,y:y), .init(x:b,y:y)], edge))
                }
                captions.append((label, .init(x: (a + b) / 2, y: y - 6 - label.size.height / 2)))
                y += a == b ? 30 : 10
            }
            for i in boxes.indices {
                boxes[i].rect.origin = .init(x: x(i) - boxes[i].rect.width / 2, y: 12)
                wires.insert(Wire([.init(x:x(i),y:header), .init(x:x(i),y:y+6)]), at: 0)
            }
            size = .init(width: CGFloat(boxes.count) * step + (hasSelf ? 48 : 12), height: y + 16)
        }

        // Place a node after all of its predecessors. For a cycle, break
        // the tie by declaration order and take the return path outside.
        mutating func flow(_ graph: Graph, _ labels: [Label]) {
            let sideways = graph.direction == "LR" || graph.direction == "RL"
            let backwards = graph.direction == "RL" || graph.direction == "BT"
            let sign: CGFloat = backwards ? -1 : 1
            func point(_ along: CGFloat, _ across: CGFloat) -> CGPoint {
                sideways ? .init(x: along, y: across) : .init(x: across, y: along)
            }
            func along(_ rect: CGRect) -> CGFloat { sideways ? rect.width : rect.height }
            func across(_ rect: CGRect) -> CGFloat { sideways ? rect.height : rect.width }
            var pending = Array(boxes.indices), levels = [[Int]]()
            while let first = pending.first {
                var roots = pending.filter { i in
                    !graph.edges.contains { $0.to == i && pending.contains($0.from) }
                }
                if roots.isEmpty { roots.append(first) }
                levels.append(roots)
                pending.removeAll(where: roots.contains)
            }
            let places = levels.map { layer in layer.map { along(boxes[$0].rect) }.max() ?? 0 }
            let cross = (labels.map { sideways ? $0.size.height : $0.size.width }.max() ?? 0)
            let spacing = max((boxes.map { across($0.rect) }.max() ?? 0) + 18, 2 * cross + 20)
            let breadth = spacing * CGFloat(levels.map(\.count).max() ?? 0)
            let gap = max(38, (labels.map { sideways ? $0.size.width : $0.size.height }.max() ?? 0) + 32)
            var level = Array(repeating: 0, count: boxes.count)
            for (i, layer) in levels.enumerated() { for id in layer { level[id] = i } }
            let outer = graph.edges.contains { level[$0.to] != level[$0.from] + 1 }
            let border: CGFloat = outer ? gap / 2 + 12 : 12
            let length = places.reduce(0, +) + 2 * border + gap * CGFloat(levels.count - 1)
            var distance = border
            for (i, layer) in levels.enumerated() {
                let center = distance + places[i] / 2
                for (slot, id) in layer.enumerated() {
                    let offset = (CGFloat(slot) - CGFloat(layer.count - 1) / 2) * spacing
                    let rect = boxes[id].rect
                    boxes[id].rect.origin = point((backwards ? length - center : center) - along(rect) / 2,
                                                  breadth / 2 + offset - across(rect) / 2 + 4)
                }
                distance += places[i] + gap
            }
            var rail = breadth + 4
            for (edge, label) in zip(graph.edges, labels) {
                let a = boxes[edge.from].rect, b = boxes[edge.to].rect
                let x = (sideways ? a.midX : a.midY) + sign * along(a) / 2
                let y = (sideways ? b.midX : b.midY) - sign * along(b) / 2
                let from = sideways ? a.midY : a.midX, to = sideways ? b.midY : b.midX
                let mid = (x + y) / 2
                var path = [point(x, from)]
                let position: CGPoint
                if level[edge.to] == level[edge.from] + 1 {
                    path += [point(x + sign * 10, from), point(y - sign * 10, to)]
                    position = point(mid, (from + to) / 2)
                } else {
                    let exit = x + sign * ((places[level[edge.from]] - along(a)) / 2 + 12)
                    let enter = y - sign * ((places[level[edge.to]] - along(b)) / 2 + 12)
                    rail += cross / 2 + 9
                    path += [point(exit, from), point(exit, rail), point(enter, rail), point(enter, to)]
                    position = point((exit + enter) / 2, rail)
                    rail += cross / 2 + 9
                }
                path.append(point(y, to))
                wires.append(Wire(path, edge))
                if !edge.text.isEmpty { captions.append((label, position)) }
            }
            let end = point(length, rail + 4)
            size = .init(width: end.x, height: end.y)
        }
    }
}
