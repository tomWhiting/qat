import SwiftUI

@MainActor
final class ListenerDownloads: ObservableObject {
    @Published private(set) var status = ""
    @Published private(set) var items: [String:VoiceModels.Download] = [:]
    @Published private(set) var posting = false
    @Published private(set) var canStart = false
    @Published private(set) var active: VoiceModels.Download?
    private var poll: Task<Void,Never>?

    func stop() {
        poll?.cancel()
        poll = nil
        posting = false
        canStart = false
    }

    func start(remote: Bool, install: String?, installed: @escaping @MainActor () -> Void) {
        guard !posting, install == nil || canStart else { return }
        stop()
        posting = install != nil
        status = posting ? "Starting…" : "Checking downloads…"
        poll = Task { [weak self] in
            var notice = ""
            if let install {
                // A lost reply can still have started a job. Never retry a POST automatically.
                do {
                    let item = try await VoiceModels.install(remote:remote,id:install)
                    guard !Task.isCancelled else { return }
                    self?.items[item.id] = item
                    self?.active = item.running ? item : nil
                    if item.state == "installed" { installed() }
                } catch {
                    notice = error.localizedDescription
                }
            }
            guard !Task.isCancelled else { return }
            self?.posting = false
            var failures = 0
            while !Task.isCancelled {
                do {
                    let response = try await VoiceModels.downloads(remote:remote)
                    guard let self, !Task.isCancelled else { return }
                    failures = 0
                    let entries = Dictionary(response.items.map { ($0.id,$0) },uniquingKeysWith:{ _,last in last })
                    let finished = self.items.values.filter { $0.running && entries[$0.id]?.state == "installed" }
                    self.items = entries
                    self.active = response.active.flatMap { entries[$0] } ?? response.items.first(where:\.running)
                    self.status = notice.isEmpty ? "\(entries.count) managed downloads" : notice
                    if !finished.isEmpty { installed() }
                    self.canStart = response.active == nil && self.active == nil
                    if self.canStart { return }
                } catch {
                    guard let self, !Task.isCancelled else { return }
                    failures += 1
                    self.status = [notice,error.localizedDescription].filter { !$0.isEmpty }.joined(separator:" · ")
                    self.canStart = false
                    if (self.active == nil && install == nil) || failures >= 4 { return }
                }
                do { try await Task.sleep(for:.seconds(1 << failures)) } catch { return }
            }
        }
    }
}

struct TransferProgress: View {
    let item:VoiceModels.Download
    private func size(_ n:Int64) -> String { ByteCountFormatter.string(fromByteCount:n,countStyle:.file) }
    var body:some View {
        if let total = item.total_bytes, total > 0 {
            ProgressView(value:min(1,max(0,Double(item.received_bytes)/Double(total)))) {
                Text(size(item.received_bytes) + " / " + size(total)).font(.caption).monospacedDigit()
            }
        } else {
            Text(size(item.received_bytes) + " received").font(.caption).monospacedDigit()
        }
    }
}

struct ListenerTimings: View {
    let remote, visible:Bool
    @State private var expanded = false
    @State private var metrics:VoiceModels.Metrics?
    @State private var message = ""
    @State private var revision = 0
    private func row(_ title:String,_ series:VoiceModels.Metrics.Series?) -> some View {
        GridRow {
            Text(title)
            Text(series?.count.description ?? "0")
            ForEach(0..<3,id:\.self) { i in
                let value = [series?.last,series?.p50,series?.p95][i]
                Text(value.map { String(format:"%.0f",$0) } ?? "—")
            }
        }
    }
    var body:some View {
        DisclosureGroup("Listener performance",isExpanded:$expanded) {
            VStack(alignment:.leading,spacing:8) {
                HStack {
                    Text("Shared listener timings in ms. Clocks overlap.").foregroundStyle(.secondary)
                    Spacer()
                    Button("Refresh") { revision += 1 }
                }
                if !message.isEmpty { Text(message) }
                if let m = metrics {
                    Text("\(m.items?["started"] ?? 0) started · \(m.items?["completed"] ?? 0) completed since startup")
                    Grid(alignment:.trailing,horizontalSpacing:16) {
                        GridRow { Text("Measurement").gridColumnAlignment(.leading); Text("Samples"); Text("Last"); Text("p50"); Text("p95") }
                        row("First draft",m.first_draft_ms)
                        row("Draft gap",m.draft_gap_ms)
                        row("Window delay",m.window_delay_ms)
                        row("Word inference",m.word_inference_ms)
                        row("Commit",m.commit_ms)
                        ForEach((m.readers ?? [:]).keys.sorted(),id:\.self) { key in
                            if let reader = m.readers?[key] {
                                row(key + " queue",reader.queue_ms)
                                row(key + " work",reader.work_ms)
                                if let counters = reader.outcomes {
                                    Text(counters.keys.sorted().map { "\($0) \(counters[$0] ?? 0)" }.joined(separator:" · "))
                                }
                            }
                        }
                    }.monospacedDigit()
                }
            }.font(.callout)
        }.task(id: (expanded && visible) ? revision : -1) {
            guard expanded && visible else { return }
            message = "Reading timings…"
            do {
                let value = try await VoiceModels.metrics(remote:remote)
                guard !Task.isCancelled else { return }
                metrics = value
                message = ""
            } catch {
                guard !Task.isCancelled else { return }
                metrics = nil
                message = error.localizedDescription
            }
        }
    }
}
