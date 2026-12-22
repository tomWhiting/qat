import AVFoundation
import Foundation

enum Source {
    case check
    case buffers([AVAudioPCMBuffer])
    case microphone
}

extension Service {
    private func open(_ link: Link) async throws -> String {
        let timer = link.deadline(10)
        defer { timer.cancel() }
        let hello = shared
            ? #"{"sample_rate":16000,"channels":1,"format":"f32le"}"#
            : #"{"sample_rate":16000,"channels":1,"format":"f32le","private":true}"#
        do {
            try await link.socket.send(.string(hello))
            let status = try link.control(try await link.socket.receive())
            guard status.type == "status", shared || status.isPrivate == true else {
                throw VoiceFailure("Missing private acknowledgement")
            }
            let model = status.model ?? "unknown"
            guard model.utf8.count <= 128,
                  !model.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
            else { throw VoiceFailure("Invalid response model") }
            return model
        } catch {
            if shared { throw VoiceFailure("Shared handshake failed · no audio sent · check ROOST_EARS") }
            throw VoiceFailure("Private handshake failed · no audio sent · /voice to choose another mic")
        }
    }

    func recognise(_ source: Source) async throws -> (model: String, text: String) {
        let link = Link(recognition)
        defer { link.close() }
        let model = try await open(link)
        let packets = Packets(link)
        let (events, pipe) = Events.makeStream(bufferingPolicy: .bufferingOldest(32))
        var mic: Microphone?
        var finishing = false
        var deadline: DispatchWorkItem?
        // Deliver words as soon as they arrive. Sending audio can suspend
        // on the network, and must never hold up a draft revision.
        let reader = Task {
            do {
                let text = try await transcript(link)
                pipe.offer(.done(text))
            } catch let error as VoiceFailure {
                pipe.finish(throwing: error)
            } catch {
                pipe.finish(throwing: VoiceFailure("VoiceCore recognition interrupted · check ROOST_EARS"))
            }
        }
        defer {
            deadline?.cancel()
            mic?.stop()
            reader.cancel()
            pipe.finish()
        }
        switch source {
        case .check: pipe.offer(.stop)
        case .buffers(let buffers):
            deadline = link.deadline(30)
            for block in buffers { try await packets.send(block) }
            pipe.offer(.stop)
        case .microphone:
            deadline = link.deadline(60)
            DispatchQueue.global().async {
                guard readLine() != nil else { note("VoiceCore mic control closed · retry dictation"); exit(1) }
                pipe.offer(.stop)
            }
            AVCaptureDevice.requestAccess(for: .audio) { allowed in pipe.offer(.access(allowed)) }
        }

        var heard = false
        for try await event in events {
            switch event {
            case .access(let allowed):
                guard !finishing else { continue }
                guard allowed else { throw VoiceFailure("Allow Microphone in Privacy & Security") }
                mic = Microphone()
                try mic?.start({ pipe.offer(.samples($0)) }, failed: { pipe.finish(throwing: $0) })
                deadline?.cancel()
                note(shared ? "@roost shared" : "@roost listening")
            case .samples(let block):
                guard !finishing else { continue }
                try await packets.send(block)
                if !heard, let channel = block.floatChannelData?[0],
                   UnsafeBufferPointer(start: channel, count: Int(block.frameLength))
                    .contains(where: { abs($0) > 0.001 }) {
                    heard = true
                    note("@roost audio")
                }
            case .stop:
                guard !finishing else { continue }
                finishing = true
                mic?.stop()
                deadline?.cancel()
                deadline = link.deadline(20)
                try await packets.send(nil)
                try await link.send(["type": "finish"])
            case .done(let text):
                guard finishing else { throw VoiceFailure("Unexpected VoiceCore recognition event") }
                return (model, text)
            }
        }
        throw VoiceFailure("No recognition completion received")
    }

    private func transcript(_ link: Link) async throws -> String {
        let stream = ProcessInfo.processInfo.environment["ROOST_STT_STREAM"] == "1"
        func preview(_ draft: String) {
            if stream && draft.utf8.count <= 128 * 1024 {
                FileHandle.standardOutput.write(Data((draft.replacingOccurrences(of: "\0", with: " ") + "\0").utf8))
            }
        }
        var text = ""
        while true {
            let message = try link.control(try await link.socket.receive())
            switch message.type {
            case "vad": break
            case "partial":
                if let words = message.text?.trimmingCharacters(in: .whitespacesAndNewlines), !words.isEmpty {
                    preview(text.isEmpty ? words : text + " " + words)
                }
            case "final":
                guard let words = message.text?.trimmingCharacters(in: .whitespacesAndNewlines)
                else { throw VoiceFailure("Missing final dictation text") }
                if !words.isEmpty {
                    if !text.isEmpty { text += " " }
                    text += words
                    preview(text)
                    guard text.utf8.count <= 128 * 1024 else { throw VoiceFailure("Dictation exceeds 128 KiB") }
                }
            case "done": return text
            default: throw VoiceFailure("Unexpected VoiceCore recognition event")
            }
        }
    }
}
