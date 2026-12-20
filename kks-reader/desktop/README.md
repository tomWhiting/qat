# KKS Dictate code map

Start in [Dictate.swift](Dictate.swift) for what happens when you press a key or click a menu item. For a visual change, jump straight to the view below. A **take** is one dictation session, including its original transcript, edits and generated versions.

## Settings and key bindings

Open the [KKS Controls review](controls/index.html) in a browser for the
shortcut map, searchable actions and Pacific Rim assessment. The shared
page uses example keys. [Refresh the review](controls/README.md) to see
the bindings on this Mac.

| I want to change | Start here |
|---|---|
| Settings sidebar, search or page layout | [Settings.swift](Settings.swift) → `SectionID` for labels and search terms, `SettingsPage.page(_:)` for the view each entry opens |
| Defaults or a setting that won’t stick | [Settings.swift](Settings.swift) → `Preferences`. Search the stored key across the directory too. Some views read it directly through `@AppStorage` or `UserDefaults`. |
| A named dictation preset and its stages | [ProfileShortcuts.swift](ProfileShortcuts.swift) → `PresetEditor`, `PresetStages`, `PresetStep.resolve`. [HotKeys.swift](HotKeys.swift) stores profiles under `shortcut.profiles` and the default ID under `shortcut.defaultPreset`. |
| Floating draft defaults and saved arrangements | [TakePresets.swift](TakePresets.swift) → `TakePresetSettings` and `TakePresets.rules` |
| Shortcut list or recording a chord | [ProfileShortcuts.swift](ProfileShortcuts.swift) → `ProfileShortcuts` and `PresetBinding`. The actual recorder is `ShortcutPanel` in [HotKeys.swift](HotKeys.swift). |
| Which shortcut fires and when | [HotKeys.swift](HotKeys.swift) → `Binding`, `HotKeys.routes()` and `press(_:)`. Existing numeric binding IDs are saved. Preserve them when adding actions. |

**Trace a shortcut** from `press(_:)` to [Dictate.swift](Dictate.swift) → `applicationDidFinishLaunching`. Follow `keys.launch` to `useProfile` for a preset, `keys.action` for a built-in action and `keys.hint` for the next-key hint. Reader and workspace actions continue in [Workspace.swift](Workspace.swift) → `perform(_:)`.

## Panels and controls

| On screen | Where to edit |
|---|---|
| Microphone menu and cursor indicator | [Dictate.swift](Dictate.swift) → `menuNeedsUpdate(_:)` and [Chip.swift](Chip.swift) |
| Right-hand dictation sheet | [TakePanel.swift](TakePanel.swift) for sizing, text and editing, [TakeControls.swift](TakeControls.swift) for the transformation menu, [TakeAttachments.swift](TakeAttachments.swift) for context |
| Left-hand Reader sheet | [Workspace.swift](Workspace.swift) for controls, playback and `ReadingLight` highlights. [ReaderMarkdown.swift](ReaderMarkdown.swift) and [Mermaid.swift](Mermaid.swift) render the content. |
| Panel movement, docking and resizing | [WorkspacePanel.swift](WorkspacePanel.swift) owns both edges, the shared sidebar switch and width grips. [TakePanel.swift](TakePanel.swift) fits dictation text to the available height. See the [sidebar trial](../../research/kks-sidebars.swift). |
| Appearance, blur and contrast | [GlassSettings.swift](GlassSettings.swift) for controls, [Glass.swift](Glass.swift) and [LiveGlass.swift](LiveGlass.swift) for backgrounds, [OverlayInk.swift](OverlayInk.swift) for text colours |
| Recent Dictations and audio recovery | [TakeHistory.swift](TakeHistory.swift) and [TakeAudio.swift](TakeAudio.swift). The rolling voice history has its own [VoicePanel.swift](VoicePanel.swift) and [VoiceHistory.swift](VoiceHistory.swift). |
| Clipboard history and service widgets | [Contexts.swift](Contexts.swift), [LiminalWidgets.swift](LiminalWidgets.swift) and the [Go helper](liminal/) |

## Follow a dictation through the app

1. **Start.** [Dictate.swift](Dictate.swift) → `useProfile`, `begin`, `connect`. For missing stages, check [ShortcutProfile.resolvedSteps()](ProfileShortcuts.swift). An empty list explicitly disables processing. Direct-to-field uses that path.
2. **Receive speech.** [Worker.swift](Worker.swift) starts the Rust helper. [EventPipe.swift](EventPipe.swift) reads its events. Follow `receive` in [Dictate.swift](Dictate.swift) and `TakeDraft` in [Drafts.swift](Drafts.swift) for transcript revisions.
3. **Keep edits intact.** [TakeEditor.swift](TakeEditor.swift) → `update`, `edit` and `reconcile` bring incoming speech and manual edits together. [DraftChange.swift](DraftChange.swift) tracks changed ranges.
4. **Transform.** [Take.swift](Take.swift) defines stages, placement and versions. [TakeEditor.swift](TakeEditor.swift) → `pump` and `next` decide when work runs. [TakeStage.swift](TakeStage.swift) combines instructions and separates results. [TakeAgent.swift](TakeAgent.swift) runs Claude and receives streaming replies.
5. **Finish and insert.** [Dictate.swift](Dictate.swift) → `finish`, `beginClock`, `requestInsertion` and `insertReview`. For text typed live into another app, follow [FieldStream.swift](FieldStream.swift), [Target.swift](Target.swift) and [CursorInput.swift](CursorInput.swift).

**Changing a prompt?** Start with the [bundled Markdown files](Transformations/) and [Transformations.swift](Transformations.swift). The settings UI lives in `RewriteSettings` in [Settings.swift](Settings.swift). Model and thinking options live in [TransformationSettings.swift](TransformationSettings.swift). For read-aloud rewrites, follow `RewritePrompt` in [ShelfReader.swift](ShelfReader.swift).

## VoiceCore and audio

| Area | Files |
|---|---|
| Model discovery, downloads and voice settings | [VoiceSettings.swift](VoiceSettings.swift), [VoiceModels.swift](VoiceModels.swift), [ListenerTools.swift](ListenerTools.swift) |
| Microphone or Mac system audio | [audio.rs](../recent/src/audio.rs) → `Mic` for microphone capture. [MacAudio.swift](MacAudio.swift) captures system output. |
| Voice activity detection and tuning | [SpeechDetection.swift](SpeechDetection.swift) → `SpeechDetectionSettings` and `GateMonitor`. [GateOptions.swift](GateOptions.swift) migrates preferences and resolves the bundled files. Follow the test signal into [gate.rs](../recent/src/desktop/gate.rs). |
| Capture, retries, realtime connection and signals | Rust helper in [desktop.rs](../recent/src/desktop.rs), [realtime.rs](../recent/src/realtime.rs) and [signals.rs](../recent/src/signals.rs) |
| Read selection aloud | [Selection.swift](Selection.swift) → [Workspace.swift](Workspace.swift) → `beginReading` → [ShelfReader.swift](ShelfReader.swift). VoiceCore speech output uses [mouth.rs](../recent/src/mouth.rs). |

## Build and focused checks

From this directory, `sh build.sh` installs `~/Applications/KKS Dictate.app`. The [build script](build.sh) compiles every top-level Swift file and bundles the prompts and helpers. There’s no Xcode project to update.

For examples of how to exercise a change, see [shortcut and preset cases](../../research/dictation-controls.swift), [dictation sessions](../../research/dictation-session.sh), [Reader and workspace checks](../../research/context-workspace.sh) and the [test notes](../../docs/research/dictate.md).

### Offline speech files

The installed app carries its own Silero model, ONNX Runtime and notices.
No source checkout, service connection or model download is needed for local
speech detection. Only rebuilds need the original files. On a new Apple
Silicon build machine, put these inputs in
`~/Library/Application Support/KKS Dictate/Speech/` once.

- `silero_vad.onnx` and `Silero-LICENSE.txt` from the
  [pinned Silero revision](https://github.com/snakers4/silero-vad/tree/84768cefdf5a3852400e9d8237f7315d14b64a08).
  The model is in `src/silero_vad/data`. Rename the repository's `LICENSE`.
- `libonnxruntime.1.32.0.dylib` from the macOS arm64 ONNX Runtime 1.32.0
  package, plus its `LICENSE` as `ONNX-LICENSE.txt` and `ThirdPartyNotices.txt`.

The build checks both SHA-256 pins before compilation and on the staged
copies before signing. The runtime is signed in `Contents/Frameworks` and
the model is sealed in `Contents/Resources`. Each Cargo workspace reports
its own build location. Staging and publication happen on the Applications
volume so a failed upgrade leaves the last verified app available.

Run `sh research/dictation-speech.sh` from the repository root after installation.
It migrates isolated preferences, exercises per-file overrides and sends
the desktop settings through the Rust detectors using generated speech.
It does not open an input device or connect to a listener.

### Local signing

The build reads the public certificate fingerprint from
`~/Library/Application Support/KKS Dictate/signing.sha1`. It uses that
identity in the macOS keychain for each helper and the app. It verifies
the leaf certificate, the bundle identifier and the nested signatures
before replacing the previous build. If the keychain is locked or hidden
by a sandbox, build from a terminal with access to the login keychain.
Keep the existing identity when cleaning build products or changing branches.

On a new Mac, select a code-signing identity in Keychain Access. For a
local-only build, Certificate Assistant can create a self-signed Code Signing
certificate. Use `security find-identity -p codesigning` to locate its
40-digit hexadecimal fingerprint. Save just that fingerprint on one line
in the file above. Keep the private key in Keychain. A local certificate
does not provide Developer ID distribution or notarisation.

After a build, `codesign -d -r- "$HOME/Applications/KKS Dictate.app"` shows the
designated requirement. For the local signing certificate, it should bind
`au.ablative.kks.dictate` to the same certificate across releases. Changing
either can require new privacy grants. Never replace a missing key with an
ad hoc signature to get a build through.
