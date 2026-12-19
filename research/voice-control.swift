// Run via voice-native.mjs --controls. All network requests use the test-owned listener.
import Foundation

@main @MainActor struct VoiceControlTrial {
    static func main() async throws {
        let name = "au.ablative.kks.control-test." + UUID().uuidString
        let defaults = UserDefaults(suiteName:name)!
        defer { defaults.removePersistentDomain(forName:name) }
        precondition(HelperEnvironment.values["KKS_VOICE_DOWNLOAD_TOKEN"] == nil &&
                     !HelperEnvironment.values.keys.contains { $0.hasPrefix("KKS_MOUTH_PROFILES_") })
        let declarations = try MouthProfile.configured(CommandLine.arguments[1])
        precondition(declarations.count == 1 && declarations[0].id == "fixture-model")
        try await declarations[0].activate()
        print("Operator speech declaration, fixed length and live confirmation")
        let prefs = Preferences(HotKeys(defaults:defaults),defaults:defaults)
        precondition(!prefs.remote && VoiceModels.port(remote:false) == UInt16(CommandLine.arguments[1]))
        func settled() async throws {
            for _ in 0..<500 where prefs.busy { try await Task.sleep(for:.milliseconds(20)) }
            precondition(!prefs.busy)
        }
        prefs.refresh()
        try await settled()
        guard let source = prefs.models?.signals?.first else { throw WorkspaceError(prefs.status) }
        precondition(source.name == "emotion" && source.enabled)
        precondition(prefs.health == "unavailable · 0 of 1 sessions in use")
        let catalogue = try await VoiceModels.catalogue(remote:false)
        precondition(prefs.models?.readers(for:catalogue[0]).first?.id == "custom")
        let metrics = try await VoiceModels.metrics(remote:false)
        precondition(metrics.first_draft_ms?.count == 0 && metrics.readers?["custom-1"]?.work_ms?.p95 == 30)
        let transfers = ListenerDownloads()
        var refreshes = 0
        func check(_ id:String?) async throws {
            transfers.start(remote:false,install:id) { refreshes += 1 }
            for _ in 0..<200 where !transfers.canStart { try await Task.sleep(for:.milliseconds(20)) }
            precondition(transfers.canStart)
        }
        try await check(nil)
        precondition(transfers.items["tiny.en"]?.state == "present")
        try await check("tiny.en")
        precondition(refreshes == 1 && transfers.items["tiny.en"]?.state == "installed")
        try await check("tiny.en")
        precondition(refreshes == 1 && transfers.items["tiny.en"]?.error == "fixture mismatch")
        precondition(prefs.models?.live == "same")
        print("Opaque discovery, independent keys, verification at 5 GB, lost POST reconciliation and aggregate timings")
        prefs.active = true
        prefs.refresh(signal:source)
        precondition(!prefs.busy)
        prefs.active = false
        prefs.refresh(signal:source)
        try await settled()
        precondition(prefs.models?.signals?.first?.enabled == false && prefs.models?.live == "same")
        precondition(prefs.status.contains("Reader updated"))
        prefs.refresh(signal:prefs.models!.signals!.first!)
        try await settled()
        precondition(prefs.status.contains("fixture busy") && prefs.models?.signals?.first?.enabled == false)
        prefs.refresh(signal:prefs.models!.signals!.first!)
        try await settled()
        precondition(prefs.fixedService)
        let history = VoiceHistory(minutes:1,rolling:false)
        func signal(_ channel:String,_ data:Any) throws {
            let json = try JSONSerialization.data(withJSONObject:["start":0,"end":100,"data":data])
            try history.accept(Reading(kind:"signal",text:String(decoding:json,as:UTF8.self),original:channel,level:0))
        }
        try signal("emotions",["readings":[["word":["abstained":["top":"unwarranted"]]]] ])
        try signal("sounds",["output":["Sounds":[["label":"bell","start":12,"end":36],["label":"tone","start":12,"end":38]]]])
        try signal("speakers",[["coverage":"partial","start":0,"end":90,"labels":[["start":4,"end":72,"speaker":["cluster":1]]]]])
        try history.accept(Reading(kind:"segment",text:"words",original:"words",level:100))
        let marks = history.clip(0..<100)!.marks
        precondition(marks.filter{$0.channel == "sounds" && $0.start == 12}.count == 2)
        precondition(marks.contains{$0.label.contains("provisional")})
        precondition(marks.contains{$0.label.contains("Inconclusive") && !$0.label.contains("unwarranted")})
        try signal("speakers",[["coverage":"final","start":0,"end":90,"labels":[]]])
        history.dismissEmotion()
        precondition(history.clip(0..<100)!.marks.allSatisfy{$0.channel == "sounds"})
        try history.accept(Reading(kind:"signal",text:#"{"reader":"opaque","start":12,"end":35,"status":"late_failed"}"#,original:"unavailable",level:0))
        precondition(history.clip(0..<100)!.marks.contains{$0.channel == "unavailable" && $0.label == "opaque · late_failed" && $0.start == 12 && $0.end == 35})
        print("Overlapping sounds, provisional speaker withdrawal, emotion abstention and dismissal")
        let packet = try Worker.channelPacket("text",system:false)
        let mac = try Worker.channelPacket("text",system:true)
        precondition(Array(packet) == [99,4,0,116,101,120,116])
        precondition(Array(mac.prefix(6)) == [255,255,255,255,4,0])
        precondition(VoiceDelivery.selection("recognition emotions") == ["emotions","text"])
        print("503 health, active lock, asynchronous signal switch, conflict refresh, fixed service and private control frames")
    }
}
