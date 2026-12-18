//! Render only graphs whose edges can be drawn unambiguously. Any unrecognised
//! statement, disconnected node, cycle or crossing keeps the entire source block.
use super::table::width;
use std::fmt::Write;

const NODES: usize = 16;
#[derive(Clone, Copy, Default)]
struct Node<'a> {
    id: &'a str,
    label: &'a str,
    shape: char,
    inputs: usize,
}
impl Node<'_> {
    fn text(&self) -> &str {
        if self.label.is_empty() {
            self.id
        } else {
            self.label
        }
    }
    fn sides(&self) -> (char, char) {
        match self.shape {
            '{' => ('{', '}'),
            '(' => ('(', ')'),
            _ => ('[', ']'),
        }
    }
}

#[derive(Default)]
#[expect(
    clippy::disallowed_types,
    reason = "16 borrowed nodes, at most 24 labelled edges"
)]
struct Graph<'a> {
    nodes: Vec<Node<'a>>,
    edges: Vec<(usize, usize, &'a str)>,
}

fn literal(s: &str) -> Option<&str> {
    let s = s.trim();
    let label = if let Some(q) = s.strip_prefix('"') {
        q.strip_suffix('"')?
    } else {
        s
    };
    (!label.is_empty()
        && label.len() <= 96
        && !label.contains(['<', '>', '&', '"', '\x60', '[', ']', '{', '}', '|'])
        && !label.chars().any(char::is_control))
    .then_some(label)
}

impl<'a> Graph<'a> {
    fn node(&mut self, raw: &'a str) -> Option<usize> {
        let s = raw.trim();
        let n = s
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if n == 0 || n > 48 || &s[..n] == "end" {
            return None;
        }
        let id = &s[..n];
        let i = match self.nodes.iter().position(|n| n.id == id) {
            Some(i) => i,
            None if self.nodes.len() < NODES => {
                self.nodes.push(Node {
                    id,
                    ..Node::default()
                });
                self.nodes.len() - 1
            }
            _ => return None,
        };
        if n < s.len() {
            let shape = s[n..].chars().next()?;
            let close = match shape {
                '[' => ']',
                '{' => '}',
                '(' => ')',
                _ => return None,
            };
            let inner = s[n + 1..].strip_suffix(close)?;
            if inner.starts_with(['(', '/', '\\']) || inner.ends_with([')', '/', '\\']) {
                return None;
            }
            let label = literal(inner)?;
            let node = &mut self.nodes[i];
            if !node.label.is_empty() && (node.label != label || node.shape != shape) {
                return None;
            }
            node.label = label;
            node.shape = shape;
        }
        Some(i)
    }

    fn statement(&mut self, line: &'a str) -> Option<()> {
        let mut parts = line.split("-->");
        let first = parts.next()?;
        let (first, mut edge) = if let Some((node, label)) = first.split_once(" -- ") {
            (node, Some(literal(label)?))
        } else {
            (first, None)
        };
        let mut from = self.node(first)?;
        for part in parts {
            let (label, next) = if let Some(s) = part.trim_start().strip_prefix('|') {
                if edge.is_some() {
                    return None;
                }
                let (label, next) = s.split_once('|')?;
                (literal(label)?, next)
            } else {
                (edge.take().unwrap_or(""), part)
            };
            let to = self.node(next)?;
            if self.edges.len() >= 24 || self.edges.iter().any(|&(a, b, _)| (a, b) == (from, to)) {
                return None;
            }
            self.nodes[to].inputs += 1;
            self.edges.push((from, to, label));
            from = to;
        }
        Some(())
    }

    // A layer may split from one node, join at one node, or continue
    // straight down in the same order. Require every edge to be accounted for.
    #[expect(
        clippy::disallowed_types,
        reason = "one layer per node, 16 nodes total"
    )]
    fn layers(&self) -> Option<Vec<Vec<usize>>> {
        let roots: Vec<_> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.inputs == 0)
            .map(|(i, _)| i)
            .collect();
        if roots.len() != 1 || self.edges.is_empty() {
            return None;
        }
        let mut levels = Vec::new();
        levels.push(roots);
        let mut visited = 1;
        loop {
            let prev = levels.last()?;
            let mut next = Vec::new();
            let mut count = 0;
            for &i in prev {
                let before = count;
                for &(_, to, _) in self.edges.iter().filter(|&&(from, _, _)| from == i) {
                    count += 1;
                    if !next.contains(&to) {
                        next.push(to);
                    }
                }
                if prev.len() > 1 && count > before + 1 {
                    return None;
                }
            }
            if count == 0 {
                break;
            }
            if (prev.len() > 1
                && (count != prev.len() || (next.len() != 1 && next.len() != prev.len())))
                || next
                    .iter()
                    .any(|&i| self.nodes[i].inputs != if next.len() == 1 { prev.len() } else { 1 })
            {
                return None;
            }
            visited += next.len();
            if visited > self.nodes.len() {
                return None;
            }
            levels.push(next);
        }
        (visited == self.nodes.len()).then_some(levels)
    }

    fn edge(&self, from: usize, to: usize) -> Option<&str> {
        self.edges
            .iter()
            .find(|&&(a, b, _)| (a, b) == (from, to))
            .map(|e| e.2)
    }
}

fn cells(text: &str) -> usize {
    width(text.as_bytes(), 128)
}

#[expect(
    clippy::disallowed_types,
    reason = "16 short labels and bounded Unicode connectors in one visible block"
)]
pub(super) fn draw(source: &str, cols: usize) -> Option<String> {
    if source.len() > 4096 || source.contains('\x1b') || source.contains("%%{") {
        return None;
    }
    let mut lines = source
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("%%"))
        .flat_map(|l| l.split(';'))
        .map(str::trim)
        .filter(|l| !l.is_empty());
    let mut header = lines.next()?.split_whitespace();
    if !matches!(header.next()?, "flowchart" | "graph") {
        return None;
    }
    let direction = header.next()?;
    if !matches!(direction, "LR" | "TD" | "TB") || header.next().is_some() {
        return None;
    }
    let mut graph = Graph::default();
    for line in lines {
        graph.statement(line)?;
    }
    let levels = graph.layers()?;
    let mut out = String::new();
    let breadth = levels.iter().map(Vec::len).max()?;
    if direction == "LR" && breadth == 1 {
        for (k, level) in levels.iter().enumerate() {
            if k > 0 {
                let edge = graph.edge(levels[k - 1][0], level[0])?;
                if edge.is_empty() {
                    out.push_str(" ──▶ ");
                } else {
                    write!(out, " ─ {edge} ─▶ ").ok()?;
                }
            }
            let node = &graph.nodes[level[0]];
            let (l, r) = node.sides();
            write!(out, "{l} {} {r}", node.text()).ok()?;
        }
        if super::Line::new(out.as_bytes(), cols, super::Label::Off).count_up_to(2) == 1 {
            return Some(out);
        }
        out.clear();
    }
    let widest = graph
        .nodes
        .iter()
        .map(|n| cells(n.text()) + 4)
        .chain(graph.edges.iter().map(|e| cells(e.2)))
        .max()?;
    let stride = (widest + 3).next_multiple_of(2);
    let center = (breadth - 1) * stride / 2 + widest / 2;
    if center * 2 + widest % 2 > cols {
        return None;
    }
    let pos = |n: usize, i: usize| center + i * stride - (n - 1) * stride / 2;
    for (k, level) in levels.iter().enumerate() {
        let n = level.len();
        if k > 0 {
            let prev = &levels[k - 1];
            let m = prev.len();
            let lanes = n.max(m);
            // Incoming labels go above a join, outgoing labels below a split.
            let mut labels = String::new();
            let mut end = 0;
            for i in 0..lanes {
                let label = graph.edge(prev[i % m], level[i % n])?;
                if !label.is_empty() {
                    let pad = pos(lanes, i) - cells(label) / 2 - end;
                    write!(labels, "{:pad$}{label}", "").ok()?;
                    end += pad + cells(label);
                }
            }
            if m > n && !labels.is_empty() {
                write!(out, "\n{labels}").ok()?;
            }
            if m != n {
                let start = pos(lanes, 0);
                writeln!(out).ok()?;
                for x in 0..=pos(lanes, lanes - 1) {
                    let c = if x < start {
                        ' '
                    } else if x == start {
                        if m == 1 { '┌' } else { '└' }
                    } else if x == pos(lanes, lanes - 1) {
                        if m == 1 { '┐' } else { '┘' }
                    } else if x == center && (x - start) % stride == 0 {
                        '┼'
                    } else if x == center {
                        if m == 1 { '┴' } else { '┬' }
                    } else if (x - start) % stride == 0 {
                        if m == 1 { '┬' } else { '┴' }
                    } else {
                        '─'
                    };
                    out.push(c);
                }
            }
            if m <= n && !labels.is_empty() {
                write!(out, "\n{labels}").ok()?;
            }
            out.push('\n');
            for i in 0..n {
                let pad = if i == 0 { pos(n, 0) } else { stride - 1 };
                write!(out, "{:pad$}▼", "").ok()?;
            }
            out.push('\n');
        }
        let mut end = 0;
        for (i, &index) in level.iter().enumerate() {
            let node = &graph.nodes[index];
            let (l, r) = node.sides();
            let size = cells(node.text()) + 4;
            let pad = pos(n, i) - size / 2 - end;
            write!(out, "{:pad$}{l} {} {r}", "", node.text()).ok()?;
            end += pad + size;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chains_fit_or_reflow() {
        let src = "graph LR; A[青] -->|ok| B(End)";
        let row = "[ 青 ] ─ ok ─▶ ( End )";
        let cols = cells(row);
        assert_eq!(draw(src, cols).as_deref(), Some(row));
        assert_eq!(
            draw("graph LR; A[青] -- ok --> B(End)", cols).as_deref(),
            Some(row)
        );
        assert_eq!(draw(src, cols - 1).unwrap().lines().count(), 4);
        assert!(draw(src, 6).is_none());
    }
    #[test]
    fn branch_labels_keep_their_targets() {
        let input = "flowchart TD\n A{Pass?} -->|yes| B[Ship]\nA -->|no| C[Revise]\nB -->|fast| D\nC -->|slow| D";
        assert_eq!(
            draw(input, 80).unwrap(),
            "        { Pass? }\n     ┌──────┴──────┐\n    yes           no\n     ▼             ▼\n [ Ship ]     [ Revise ]\n   fast          slow\n     └──────┬──────┘\n            ▼\n          [ D ]"
        );
    }
    #[test]
    fn unsupported_graphs_never_drop_edges() {
        for source in [
            "sequenceDiagram\nA->>B: hello",
            "graph TD; A-->B; B-->A",
            "graph TD; A-->B; C-->D",
            "graph TD; A-->B-->C; A-->C",
            "graph TD; A-->B; A-->C; C-->D",
            "graph LR; A-->B; classDef test fill:red",
            "graph LR; A-->B; A-->B",
            "graph LR; A-->B; %%{init: {}}%%",
            "graph LR; A-->B[unsafe\x1b[2J]",
            "graph LR; A-->B-->C-->D-->E-->F-->G-->H-->I-->J-->K-->L-->M-->N-->O-->P-->Q",
        ] {
            assert!(draw(source, 120).is_none(), "{source}");
        }
    }
}
