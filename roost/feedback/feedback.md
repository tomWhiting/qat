# Roost feedback and task list

Checked items have been verified in the context described. Open items still need work or verification. Items marked **Explore** are ideas to try before deciding on a default.

The original reports are preserved below. Terminal checks use isolated providers unless a test explicitly identifies the installed CLI.

### Current work

| Area | Verified | Next |
| --- | --- | --- |
| [Startup](#claude-startup-before-the-first-message) and [subagents](#5-subagents) | [New slots, cold browsing and private task view](../tests/background_ui.py). [Stale replies, effort reset and independent follow-ups](../tests/activity.py). | Repeat with nested agents and normal project settings after resume. |
| [Commands](#4-skills-and-slash-commands) and [permissions](#15-permission-modes-and-tool-approvals) | [Entry origins and unavailable choices](../tests/catalog_ui.py). | Check additional grant scopes with each provider. |
| [Context controls](#16-context-controls) | Both installed CLIs against local endpoints. | Verify subscription behaviour separately. |
| [Dictation](#6-voice) and [session switching](#10-session-explorer) | See cases below. | Check a real device and simultaneous live work on both providers. |
| [Tool activity](#17-tool-activity-in-the-transcript) | [Grouped calls on both providers and a plain adapter](../tests/tools.py): pairing by call ID, stale events, attribution, patches, structured results, limits, eviction, pointer and keys. [Review findings](#review-findings) addressed. | Check the installed CLIs, a real nested agent and the graphical view. |

The [external adapter fixture](../tests/adapter.py) exercises the [bridge](../providers/bridge.rs) with per-session commands, invalidation, settings and refusals. The [Claude adapter](../plugins/claude.rs) and [controls](../plugins/claude_control.rs) translate native messages. The shared client owns presentation and shortcuts. Keep generated tables and provider-specific parsing out of the views. See [architecture](../ARCHITECTURE.md).

## 1. Model selection

Selecting the Claude model isn't available until after you send the first message. trying to select the model from any of the different ways either clicking on the button at the top or typing /model gives:

`No active Claude worker for this slot`

after the first message is sent, it gives the full list but if you choose a new model (i picked haiku) it replaces the terminal contents with:

```
Provider response  ·  slot 2
  Private view · outside chat history
  {"model":"claude-haiku-5-5"}


...


 Page Up/Down scroll   ^Y copy   Esc back
```

esc returns to the previous screen without incident but it's annoying and Unnecessary.

and it doesnt show the model, only 'claude' whereas codex shows the actual model name.

Ref: Claude Code model picker (including effort) as invoked by `/model` command:
```
▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔
  Select model
  Your pick is the default for new sessions. For other models, use --model.

    1.  Default (recommended)  Opus 5.5 · For complex work and everyday tasks
    2.  Opus 5.5               For complex work and everyday tasks
  ❯ 3.  Fable 5.2 ✔            For your toughest challenges
    4.  Sonnet 5.5             Most efficient for simpler tasks
    5.  Haiku 5.5              Fastest for quick answers
    ▸   More models

  ● High effort ←/→ to adjust

  Use /fast to turn on fast mode (Fable 5.2).

  ↑/↓ to navigate · s to use this session only · enter to save · esc to cancel
```

**Tasks**

- [x] On an updated Roost host, choose a Claude model before the first message and switch it on the same worker. Verified with the installed CLI against a local test server.
- [x] Verify that a rejected model change keeps the prompt out of Claude and the worker can recover.
- [x] Return to the unsent draft after choosing a model from the header or palette. The [terminal fixture](../tests/palette.py) sends two turns with different models on the same conversation worker.
- [x] Acknowledge a typed model change inline and show pending choices separately in the header.
- [ ] Explain the active-worker requirement when attaching to an older host and check typed changes there.
- [x] Show the actual model reported by Claude in the header. Distinguish a pending choice from the confirmed model.
  - Adapter done. A `settings` event on the active run carries the confirmed `model` as listed and the `resolved` ID Claude runs. A listing gives the same before a first message. The [terminal fixture](../tests/background_ui.py) shows `claude-sonnet → haiku` and checks that the next report resolves to `claude-haiku`. The selectable alias stays usable for effort choices.
- [ ] Retest the header, palette and `/model` with the normal project configuration, including a resumed session.

### Claude startup before the first message

The [SDK startup reference](claude-agent-typescript-reference.md#startup) describes a way to initialise Claude while the user writes. Roost can send the same `initialize` request from Rust. The reply arrives before a prompt and is distinct from the later `system/init` event.

- [x] Confirm the handshake works without a prompt. One isolated Claude Code 2.1.352 run returned 44 commands, 4 agent definitions and 5 model choices with effort metadata in 81 ms. The process used about 111 MiB RSS. Project hooks and plugins were excluded.
- [x] List models before the first prompt. The [adapter](../plugins/claude.rs) uses a disposable `--no-session-persistence` worker in slot zero when there is no live session. That worker never receives a prompt.
- [x] When warming is enabled for a selected project, initialise a conversation worker asynchronously. Prove that `initialize` and the first prompt reach the same process exactly once. Keep the disposable catalogue worker separate.
  - Before the first prompt, only `prepare` starts that conversation's process. Every process now answers `initialize` and `get_settings` before its prompt, which waits without blocking other conversations. The [fixture](../tests/claude_stream.py) refuses a prompt unless its own process was initialised exactly once and compares process IDs. The [installed CLI run](../research/claude_startup.py) checks one launch serves both. The catalogue process stays private and takes no prompt. The greeting offers `prepare` only when warming is enabled. The [host](../providers/bridge/activity.rs) requests preparation for new blank conversations when the adapter advertises it.
- [ ] Test slow hooks, failed startup, cancellation, a late reply after switching projects and a resumed session. Preserve the draft, keep input responsive and never retire a worker with active work.
  - Adapter cases pass in the fixture: a refused, ended, slow and unanswered start, the startup deadline, interruption while waiting, a late reply from a replaced process and resumed sessions. A failure reports `Claude startup failed · message not sent` and leaves other conversations running. Only an unused process is ever replaced. Still open: a real slow hook, and the draft and input in the terminal.
- [x] Keep discovery separate from keeping a process alive. Scope cached choices to the project, provider configuration and identity. Refresh them when Claude reports changes.
  - The adapter, which is one project, environment and login, keeps the latest handshake and answers a conversation without a process from it. A second listing took 6 ms with no process running. A running process answers from its own reports, and a change to its commands emits `skills_changed` once on its next run.
- [x] Browse and select saved Claude sessions without launching Claude. The [session fixture](../tests/sessions.py) checks the process count before the first send.
- [x] Make warming configurable and repeat the cold browsing test with warming enabled. Listing results must never run project hooks or resume conversations.
  - `ROOST_CLAUDE_WARM` sets how many unused processes may wait, from 0 to 8. The default is 0. Saved-session browsing starts nothing with warming on or off. Claude Code 2.1.352 ran the project's session-start hook for the listing process, so that process now starts with hooks disabled. The installed CLI run checks the hook stays unrun. A warmed process is the conversation itself and does run them. A listing no longer readies a process. A readied process in which Claude reports running work is never replaced, released when idle or displaced by another conversation's prompt. The fixture checks each of those with a resumed conversation.
- [ ] Measure time to usable choices, first send and idle memory with real project settings. Test cancellation and timeout without ending active work.
  - Measured in an isolated project with a local model: see the [record](../research/README.md#claude-startup-discovery-and-settings--2026-12-18). With this repository's own settings one listing took 179 ms for 98 commands, 7 agents and 5 models. Cancellation and timeout are covered in the fixture. First send and idle memory with real settings need a paid prompt and remain unmeasured.

## 2. Claude skills, commands and agents

No skills or slash commands or sub-agents come up for Claude at all. These are normally shown in an event after the harness starts.

In the system init event message A list of a whole bunch of stuff is provided, including the skills slash commands, agents, and... MCP servers and plugins. You can see an example of that here.

[Init Event Message](init-message-claude-json-stream.json)

[Init Event Full Log (local paths, identifiers and private payloads redacted)](init-message-claude-json-stream-full.jsonl)

we should read read the project specific skills/commands/agents from where you would expect them to be: `./.claude/`, `./.agents/` and from the central config dir given by the `$CLAUDE_CONFIG_DIR` env var - that last one is important if you use a dir different to `~/.claude/` as i do.

**Tasks**

- [x] Inspect the supplied init log. All 61 skills also appear among the 97 slash commands. It also lists 8 agent definitions, 11 MCP servers and 11 plugins.
- [x] Return the models, effort choices, commands and agent definitions actually reported by `initialize`. Record which fields are unavailable until the first turn.
  - `models`, `skills` and `catalog` return one [listing](../plugins/README.md#discovery) with Claude's rows. `stage` says how much is known. Until a first turn Claude does not say which commands are skills or terminal-only, nor name MCP servers and plugins. The handshake gives no default effort per model.
- [x] Reconcile the result with `system/init` and later updates, including skills, MCP servers and plugins. Test duplicates, removals and stale updates from a different session. Keep agent definitions separate from running agents.
  - Each process keeps its own listing over the shared handshake. Its turn reports and later changes replace only its own. A [unit test](../plugins/claude_catalog.rs) covers duplicates, removal, additions, private fields left out and two processes that differ. The fixture adds a skill in one conversation, starts another, and checks the first keeps it while the second and a blank slot never gain it. Definitions are under `agents` and running work under `tasks`.
- [x] Check coverage of `./.claude/`, `./.agents/` and `$CLAUDE_CONFIG_DIR` with a non-default configuration. Identify local entries Claude hasn't loaded before offering to run them.
  - Claude Code 2.1.352 loaded `./.claude` and a non-default `$CLAUDE_CONFIG_DIR`, and ignored `./.agents` unless linked. The adapter scans all three by name. An entry Claude did not report is listed with `"enabled":false`, its location and a reason, and a send naming it is refused.
- [x] Show where each entry came from and explain any restrictions in headless mode. Keep terminal-only commands out of the runnable list.
  - Adapter done. Rows carry Claude's `source` unchanged, and `interactiveOnly` with a reason once Claude names terminal-only commands. A send naming one is refused. Before a first turn they cannot be told apart. The [palette test](../tests/catalog_ui.py) checks the origin, reason and refusal from the terminal with a draft present.

## 3. Reasoning effort

There doesn't appear to be a way to select reasoning effort for either claud code or codex. Claude code allows you to swap between reasoning efforts when selecting a model at the same time in the pop-up. and Codex will ask you for the reasoning, effort, level, in a second menu after you select the model.

Ref: Claude Code effort picker as invoked by `/effort` command:
```
▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔
  Effort

             Faster                             Smarter
             ────────────────────▲─────────────────────      Ultracode  off
             low     medium     high     xhigh      max      tab to toggle


  ←/→ to adjust · s to use this session only · enter to save · esc to cancel
```

Ref: Codex model picker (including effort second stage) as invoked by `/model` command:
```
  Select Model and Effort


› 1. GPT-6.3-Astra (current)  Our most capable and intuitive model.
  2. GPT-6.2-Astra            Previous generation model for complex coding and
                              professional work.
  3. GPT-6.2-Sol              Fast, go-to model for coding and everyday work.
  4. GPT-6.1 Terra            Efficient model that excels at visual understanding and
                              computer use.
  5. GPT-6.1-Sol              Previous generation model for coding and everyday work.
  6. GPT-6-Astra              Previous generation model for complex coding and
                              professional work.
  7. GPT-6-Sol                Legacy model for coding and everyday work.
  8. GPT-6-Luna               Fast and affordable model for easier tasks.
↓
  enter select · esc back
```
Then:
```
  Select Reasoning Level for GPT-6.3-Astra


  1. Low               Fast responses with lighter reasoning
  2. Medium (default)  Balances speed and reasoning depth for everyday tasks
› 3. High (current)    Greater reasoning depth for complex problems
  4. Extra high        Extra high reasoning depth for complex problems
  5. Persistent        Keep working on long-running tasks
  6. More reasoning…   Max and Ultra consume usage limits faster

  enter default · s session · esc back
```

**Tasks**

- [x] Offer model-specific Codex levels and reset through `/effort`. Check pending and confirmed settings in the [terminal](../tests/discovery.py) and [app server](../tests/settings.py).
- [x] Offer the live Claude choices and provider default.
  - The listing passes on each model's levels. `default` returns to the model's own level and the reply names it. Checked through `roost catalog` and `roost effort` with the fixture CLI. The picker itself was not rechecked.
- [x] Change effort independently and keep it scoped to the slot in the [adapter fixture](../tests/adapter.py).
- [ ] Verify model switches that invalidate an existing effort choice on both live providers.
  - Claude fixture only: after a switch to a model without levels the `settings` event states `"effort":null`, and a level kept for the earlier model is not pressed on the new one. Not yet checked with the installed CLI.
- [x] Verify next-turn effort and reset with the installed Codex app server and a local Responses endpoint. Check refused settings with fixtures.
- [x] Verify the effective Claude values after a change and a refusal.
  - Effort is applied, then read back with `get_settings`, because Claude drops an unsupported level without an error. With the installed CLI the next model request carried the chosen level, and a refused level sent no request.
- [x] For Claude, test [`applyFlagSettings`](claude-agent-typescript-reference.md#applyflagsettings) via `apply_flag_settings` with `effortLevel`, including reset to the model default. Verify the next turn and leave saved user settings alone.
  - Covered by the [installed CLI run](../research/claude_startup.py): a level, a reset with `null`, the level in the following request and no user settings file written. A replacement process restores the conversation's model, effort and mode as soon as it starts, so a choice made afterwards replaces the kept one instead of being overridden by it. The fixture changes each setting on a saved conversation and checks the next prompt. If Claude will not take a kept setting back, the send fails and says which.

## 4. Skills and slash commands

There are /skill and /skills commands, and they only work for codex, but not claude.

```
› /skills             Browse provider skills
  /skill NAME [TEXT]  Run a provider skill
```

For claude selecting skills returns:

`None reported by this provider`

but But this isn't the way you would expect skills to work.

normally you'd expect skills to appear in the `/` menu options and run direct like `/qat-experiment` from that menu.

**Tasks**

- [x] Find a Codex skill in the palette and run it with instructions in the [terminal fixture](../tests/palette.py).
- [x] List provider skills in both menus. Filter disabled and interactive-only entries, deduplicate names and invalidate stale choices. Local shortcuts win collisions. Use `/skill NAME` to address the provider explicitly.
- [x] Run a skill with optional instructions directly by name. Keep `/skill` and `/skills`. The [terminal fixture](../tests/discovery.py) also checks cancellation and an unknown name.
- [ ] Test both harnesses with a project skill, an unavailable command and an unsent draft.
  - Claude adapter: a project command ran by name with its arguments on the installed CLI. An unloaded or unknown name was refused before any model request. The draft case is open.

## 5. Subagents

There doesnt seem to be anything around subagents in roost, it could be cool to have an `/subagents` command to see what subagents are running and doing. Claude Code has a `--forward-subagent-text` which:

"Emits subagent text and thinking blocks in the output stream as assistant and user messages with parent_tool_use_id set, so you can reconstruct each subagent’s transcript. Without this flag, Claude Code omits the text and thinking blocks of a subagent that runs in the foreground. Requires --print and --output-format stream-json. For nested subagents, forked skills, and the version each needs, see Follow subagent messages. The CLAUDE_CODE_FORWARD_SUBAGENT_TEXT environment variable enables the same behavior."

[Follow Subagent Messages](claude-code-programmatic-docs.md#follow-subagent-messages)

I think this would be really cool to be able to actually see what's going on in there and trace them and follow them and those kinds of things. I'm not sure if anything similar exists for Codex, but that would be... Good, I think.

**Tasks**

- [x] Add `/subagents` to show running and completed work, its parent and the latest reported activity.
  - Adapter ready. `tasks` returns up to 64 children per conversation with parent, agent, status and latest text. `task` events report each change. Use the palette, `/subagents` or `roost tasks N`. The [terminal check](../tests/background_ui.py) preserves the draft.
- [ ] Route Claude child messages by `parent_tool_use_id`. Test optional text forwarding with nested agents and forked skills. Keep child output separate from the parent transcript.
  - Routing and separation done. Child output arrives as `child` events keyed by task and parent call, and never as parent items. Each prompt carries its own ID. A reply is matched by that ID, so a background completion can no longer end the prompt's run or withdraw its approval. Turns Claude begins by itself use a separate run. A permission request is shown under the run whose message made the call. A prompt still waiting never receives one from Claude's own turn, and a request no open run owns is refused. Checked with one background child on the installed CLI. `ROOST_CLAUDE_SUBAGENT_TEXT=1` requests forwarded text. Nested agents and forked skills are untested.
- [ ] Verify which Codex activity and child threads can be followed. Show when only status is available.
- [ ] Open a child from its parent and return to the same reading position and draft.

## 6. Voice

reading seems to work, but dication gives

`Helper failed · check command or provider`

changing voice mode in the command palette isnt clear which one you're already on

```
  Choose voice mode                                              1/4
 › Type to search
  local                                                   Voice mode
  voicecore                                               Voice mode
  private                                                 Voice mode
  shared                                                  Voice mode



  ↑↓  Navigate    Enter  Choose                           Esc  Close
```

after selecting voicecore it shows:

`VoiceCore read · local dictation`

and selecting local shows:

`Local helpers`

this could be clearer.

**Tasks**

- [x] A macOS speech authorization abort in Rex led to [on-device recognition](../plugins/dictate/Analyzer.swift) on macOS 26. The [local check](../plugins/dictate/check) verifies generated speech. Shared VoiceCore returned the test sentence. Private recognition failed before sending audio. Choose a route via `/voice` or search `:voicecore dictation`. Live microphone retries remain open below.
- [x] Show the active microphone and playback routes in the picker, including overrides. Mark the current selection. Verified in the Roost worktree with default and custom helpers.
- [x] Choose microphone and playback independently. Selecting shared explicitly permits shared capture. [Scripted retries](../tests/voice_routes.py) exercise silent failures and retain the unsent draft.
- [x] Finish and send on Enter, or queue on Ctrl-Q. Keep Ctrl-W d for review. Check late words, repeated Enter, cancellation, failure, edits and switching slots in the [terminal test](../tests/interactions.py).
- [x] Verify editable partials, final reconciliation and cancellation across panes with [scripted input](../tests/interactions.py).
- [ ] Retry after a real microphone or service failure on each route. Check that the draft survives exactly once and remains unsent.

## 7a. Command palette

The command palette could be a little bit nicer. I like that it has the key bindings shown there and that you can sort of search and filter. I'd like this styling to be a little bit more like it is in iridium with the rounded corners. Here it is currently:

[Roost Command Palette](roost-command-palette.png)

Iridium Command Palette looks like:
```
╭──────────────────────────────────────────────────────────────╮
│ >                                                            │
│ Add Cursor Above                                 Ctrl+Alt+Up │
│ Add Cursor Below                               Ctrl+Alt+Down │
│ Add Selection to Next Find Match                      Ctrl+D │
│ Centre Caret Line                                            │
│ Close Tab                                                    │
│ Collapse to Single Cursor                                Esc │
│ Complete Buffer Word                                  Ctrl+N │
│ Copy                                                       Y │
│ Cursor Down                                             Down │
│ Cursor Left                                             Left │
│ Cursor On Every Child Node                                 A │
│ Cursor On Every Sibling Node                               S │
╰──────────────────────────────────────────────────────────────╯
```

It could also be cool to have the ability to tab through different command categories and remember more frequently used ones to prioritize them in the search.

Here's a proposed version. It gets rid of the bar at the top and the bar at the bottom just to make it a little bit more intuitive And A few other things.

```
╭────────────────────────────────────────────────────────────────────╮
│› Type to search                         All Commands|{others} 1/81 │
│ Switch conversation                                         Ctrl-P │
│ Resume saved session                                      Ctrl-W l │
│ New conversation                                            Ctrl-N │
│ Open saved session by ID                                        ID │
│ Show conversations needing attention                    Ctrl-P Tab │
│ Queue current draft                                         Review │
│ Send current draft                                          Review │
│ New Claude session                                            Here │
│ New Codex session                                             Here │
╰────────────────────────────────────────────────────────────────────╯
```

Lastly, I think we should change the default key binding for the command palette to `crtl+:` or `opt+:` and allow a bare `:` to open it when the input prompt is empty

**Tasks**

- [x] Give the command palette a rounded border and show the current shortcut.
- [x] Fit search, category and count on one row. Keep the terminal background throughout and mark selection without a filled row. Drop the persistent navigation bars and keep refusal reasons visible. The [terminal fixture](../tests/palette.py) checks the outline, widths and inline category. Very narrow views shorten the category or omit the count.
- [ ] Share the picker layout and navigation with help, model selection, search and sessions. Test mouse and keyboard use on narrow terminals.
- [x] Switch categories with Tab and Shift-Tab.
- [x] Apply the chosen item directly with Enter or a click in slash menus and Commands. Use Tab for editable slash completion and → for optional skill arguments or model effort in Commands. Verify [slash selection](../tests/discovery.py) and [palette choices](../tests/palette.py).
- [x] Open Commands with `:` on an empty prompt or `Ctrl+:` while composing. Use `::` for a literal colon. Verify bracketed paste, editable drafts, remapping and supported [key reports](../terminal/ui/bindings.rs).
- [ ] **Explore** optional frequency ranking while keeping exact command matches predictable.

## 7b. Search

it would be really good if the search could be live to sort of search through either messages or and tabs. to search between different types of things, whether it's user messages, assistant messages, all messages, tools, that kind of stuff. And, um, So and have that search perhaps bring up a similar element to like the command palette to sort of show where you're where you're going all live navigate through but it would be great if the search be live.. I don't know if that is going to be a change in the Search Loadstone library, but we should have a real think about it.

**Tasks**

- [x] Stream previews as the query changes, cancel stale helpers and cap the list at 48 matches. See the [search fixture](../tests/live_search.py).
- [x] Filter the current conversation by user, assistant and tools. Search open tab names on the current host.
- [ ] Explore searching message content across conversations.
- [x] Preview and jump to a result. Cancel without moving the reading position or losing the draft.
- [x] Measure 32 caret moves while scanning a synthetic 60 MiB record. On macOS 26.6.2 arm64, the release on top of `2b87b90` measured 0.060 ms median and 0.097 ms maximum to PTY output. Renderer RSS went from 2,704 to 2,800 KiB at sample points. Run `python3 -IB tests/live_search.py --measure` in Roost. This excludes helper RSS and display latency.
- [ ] Repeat on a long, many-message history before changing Lodestone.

## 8. History navigation, forking and pairing

I'd really like to be able to sort of, you know, navigate through the history either by search or, you know, just, you know, navigating through with the arrow keys or the mouths and to be able to fork off something like a you know a task or a conversation at a point in time from a particular message that the lead agent could, you know, could track kind of thing um So, like the interplay, inter sort of communication kind of thing could come later, but at the very least to be able to sort of navigate get back to a point and create a fork and dispatch a task that creates a new roost session so you know forking from that point and whatnot.


I'd also love to be able to do the same kind of thing with, by sending out to a like a different agents model or even between harnesses by perhaps you know first creating a form having it write a a like a summary of what happened prior to and then for you know the message context or the context history prior to the message that you picked and then include the exact message there and see off a pair "fork" with, you know, additional instructions from that selected point.

Also `/Side`!

This is one of the first things that we talked about. The codex side function, it would be great. to have a side function to ask a question off to the side and potentially turn it into a persistent thread paired with the main agent but at the very least it's worth thinking about.

**Tasks**

- [x] Expose Codex fork through the selected turn with Ctrl-B or **f** on a search result.
- [ ] Show the precise turn boundary before branching, including turns with multiple inputs.
- [ ] Open the branch as a linked session with an optional task. Let either side navigate back to the source message.
- [ ] **Explore** a cross-harness handoff with a reviewable summary, the exact selected message and additional instructions. Show what will be shared before sending.
- [ ] **Explore** `/side` for a question at the current point. Allow keeping the result as a paired thread and make closing a view distinct from ending work.

## 9. Help

The help menu is just not very nice and not super easy to navigate. It would be good to have it styled it nicer and more consistently. and perhaps even be searchable with sort of more sort of descriptive help Notes. in addition to just the key bind and the name.

**Tasks**

- [x] Search help by action, description and current shortcut using the shared picker. `?`, `/help`, Ctrl-W h and F1 all open the larger Help window. The [terminal test](../tests/palette.py) compares its size with Commands.
- [x] Explain what each composer action does, including when a selection, provider feature or second pane is needed. The [guide](../terminal/ui/palette/guide.rs) is checked against every default binding. Search shows the effective shortcut and how to change it in the [terminal test](../tests/bindings.py).

## 10. Session explorer

I think the session explorer can be styled a lot nicer. It'd be good to be searchable, filterable, you know, tab between all projects, all directories, and include both harnesses in the One view.

**Tasks**

- [x] Find live Claude and Codex sessions across directories in Device sessions. The [device fixture](../tests/device.py) covers independent hosts with matching slot numbers, draft restoration and opening alongside.
- [x] In the [Claude browser fixture](../tests/sessions.py), filter saved sessions here or across projects, page through results, reuse a live slot and preserve its worker across background activity.
- [x] Combine live and saved sessions across Claude and Codex in the terminal with `/resume`. Ctrl-L connects the other provider on demand. See the [mixed session fixture](../tests/sessions.py).
- [x] Check timestamp availability for both built-in providers in the [session fixture](../tests/sessions.py). Saved Claude uses the transcript modification time. Codex uses `updatedAt` when supplied. Live slots expose the observed time of the last entry, which can predate later streaming updates. Missing times and empty slots return zero and display as a dash. The picker uses the newer time for a matched saved and live session.
- [x] Switch between this directory and all projects with Tab. Filter by selected project with Ctrl-T. Show the destination directory and provider.
- [x] Verify reuse of scripted workers through the [combined browser](../tests/sessions.py). Check both drafts, simultaneous work, open beside, completion and host replacement. Filter by exact ID even if a directory contains the number in a title.
- [ ] Repeat with both installed providers in the combined browser. Switch and open alongside during a running job on each provider, then check both drafts and job completion.

## 11. General UI

In terms of the UI generally, it would be good to sort of cut down on the verbosity and... And you know, give anything that needs it soft corners with the rounded edges. I think the input bar should probably have like a free space above and below, so it's a little bit less crowded and probably move pretty much anything else below that, which is where we'd throw in the status line. I think we can probably a slightly less busy sort of interface with like a standard sort of like hit `?` for help when the prompt is empty, and use the bottom to show things like the directory and status line, that kind of stuff.

I think, I also think it's really important to have visual feedback when mousing over something that is clickable like you know the model selector and session explorer.

**Tasks**

- [x] Leave one blank row on either side of the draft in panes at least ten rows tall. Move directory, provider and usage below the draft and replace the default key strip with empty-prompt hints. Keep the full strip available via `ROOST_BOTTOM=keys`. Check clicks, drag selection, split panes and short screens in the [terminal tests](../tests/smoke.py).
- [x] Press `?` on an empty draft to search help. Press it twice to type a literal question mark.
- [x] Underline clickable toolbar actions and highlight the hovered action. Verify pointer movement in the [terminal fixture](../tests/discovery.py).

## 12. Clickable links

This one's also really quite important and one of the things that the existing codex harness does really poorly, when you provide links in your messages they are opened but they're all opened in your little sidebar browser even HTML files, which you would ideally want to open in the default app which is the browser. constantly very frustrating. So for URLs and files it would be good to have them open in the app appropriate for them when it comes to HTML and svg files and urls.

We could have all files open in the default app. by default or the remaining files open in the like a reader pane over off to the side. But in any event, we should make sure that opening them in the default app and copying the path is possible.

**Tasks**

- [x] Resolve URLs and file paths in messages against the originating project.
- [x] Offer copy and system open. The [link fixture](../tests/links.py) checks literal arguments and selection with a stand-in launcher.
- [ ] **Explore** an optional reader pane for supported files while keeping the default-app action available.

## 13. Keybindings and configuration

It's really important to me to be able to customize and edit the key bindings without having to restart the whole thing. it would be good if we could have an easy way to open up and edit the key bindings file and make sure that everything is, you know, all the key bindings and everything like that that are available to customise.

Also, just on that, navigation using... like word-by-word navigation does not seem to be available. Like for instance, when you're on the input prompt and you've got multiple words in there holding the option key, normally navigates and deletes by word when holding it and that didn't seem to work.

**Tasks**

- [x] Open the active bindings via `/keys` and reload via `/reload` or the palette. Keep working bindings on failure. See the [key tests](../tests/bindings.py).
- [x] Reflect bindings in help and the palette and report conflicting custom chords.
- [x] Update composer toolbar hints on reload. Leave unbound buttons clickable. Keep the fixed dialog and detach confirmation keys documented in [Keys](../KEYS.md#rules).
- [ ] Check reachability of each fixed dialog control with alternative keyboards and a remapped composer.
- [x] Handle Option-arrow, word selection and Option-delete with Unicode and multiline drafts in terminal fixtures.
- [ ] Verify physical keyboard sequences across macOS terminals.

## 14. One Roost daemon across projects and providers

Run one Roost daemon per signed-in user on the device. Opening Roost from any directory connects to the same daemon. The launch directory is a convenient starting point for new work. It never limits which conversations you can find or changes where an existing conversation runs.

```text
Terminal ─┐                    ┌─ Codex App Server
Desktop ──┼─ Roost daemon ─────┼─ Claude adapter and workers
Web ──────┘  one session list  └─ Other providers
```

The first managed runtime starts a user daemon in the private device directory. Each project and provider retains its own runtime socket and session state. Existing hosts stay reachable. Custom providers, demos, observers, disabled discovery and very long socket paths can still use standalone processes. See [session ownership](../ARCHITECTURE.md#session-ownership).

The main benefit is simpler routing and lifecycle management. In one local snapshot the two Roost hosts used about 3–4 MiB RSS each, while Codex App Server and one Claude worker each used over 200 MiB. Starting runtimes only when needed matters more for memory than combining the hosts.

**Tasks**

- [x] Reject a stale host address after a restart and keep a second host usable when one closes. The [current test](../tests/device.py) uses separate hosts.
- [x] Race four launches across two directories and both built-in providers. Verify one daemon in a private registry with the [device fixture](../tests/device.py).
- [ ] Give each conversation a stable Roost ID. Record its provider, native session ID when available, project, working directory and execution identity. Route requests by conversation ID even when old slot numbers collide.
- [x] Start managed runtimes on demand and refuse mismatched launch identities.
- [x] Reject reuse after a launch profile change in the [managed host fixture](../tests/device.py).
- [ ] Check configuration changes on disk and simultaneous profiles in the same project. Keep [Claude startup](#claude-startup-before-the-first-message) independent of browsing.
- [ ] Scope approvals, credentials, tools and read-only access to the intended conversation and provider. Test with two identities in the same directory.
- [x] Isolate a failed provider. Verify the other runtime can answer a pending approval and accept another turn. Check a stalled client separately.
- [ ] Connect terminal, desktop and web clients to the same [session explorer](#10-session-explorer). Allow views to attach, switch and detach independently without moving drafts or stopping background work.
- [ ] Use conversation and message IDs for [forking and pairing](#8-history-navigation-forking-and-pairing) across projects and providers. Keep the source and destination explicit.
- [ ] Migrate without interrupting existing hosts. Keep active sessions reachable until their work finishes, preserve saved references and retire the old socket discovery path once safe.
- [ ] Verify mixed Claude and Codex sessions across directories and clients. Measure idle CPU, memory and switching latency, including with many saved sessions and no active workers.

## 15. Permission modes and tool approvals

A Claude request to survey Roost buried the important detail in a screen of JSON. The command changed directory before running Git, which could load configuration or hooks from the target repository. Show that reason alongside the proposed action so the user can decide without losing their place.

**Tasks**

- [x] Add `/permissions` and **Permissions** to review the selected slot, provider and reported settings. Apply a listed policy with Enter or a click. Keep unavailable modes inert.
- [ ] Review descriptions and scope against the live Claude mode list.
  - Claude reports no list. Descriptions are generated from its published schema, and the build fails if a mode lacks one. The listing separates declared `modes`, available `permissions` and `unavailable` ones with reasons. The [review test](../tests/catalog_ui.py) shows the launch requirement and blocks confirmation of an unavailable mode. A comparison with a live mode list remains unavailable.
- [x] Keep approvals attached to the requesting run. The [terminal case](../tests/background_ui.py) allows a provider follow-up, then checks that the waiting user prompt continues and a duplicate answer is refused. The [adapter fixture](../tests/claude_stream.py) also checks ambiguous requests and wrong-run replies.
- [x] Route Claude allow-once, deny and cancellation through the [adapter fixture](../tests/claude_stream.py). It also sends wrong-slot, stale and mismatched replies.
- [x] For Claude Code, report the current permission mode and the alternatives available to this session. Test `set_permission_mode` success and refusal with a pending tool request. A mode change must never answer that request on the user's behalf.
  - The mode is confirmed from Claude's own report, including an empty acknowledgement and a mode Claude left unchanged. Fixture and installed CLI: a change during a pending write left the request pending and the file unwritten until answered.
- [x] Show Codex approval policy separately from the reported sandbox and permission profile. Change only policy. The [app server test](../tests/settings.py) checks that the sandbox stays read-only.
- [x] Distinguish pending and effective choices, surface refusals and leave active approvals unanswered in the settings fixtures.
- [ ] Verify provider-specific changes that require starting a new session.
  - New Claude hosts allow switching to `bypassPermissions` by default. The [settings fixture](../tests/claude_stream.py) checks that a fresh worker starts in its usual mode, then switches from plan to bypass and back to default. Set `ROOST_CLAUDE_BYPASS=0` at launch to disable that choice. The [terminal fixture](../tests/catalog_ui.py) checks the refusal.
- [x] Review recognised approvals in a compact view. Ctrl-L toggles the original payload and Ctrl-Y copies the action or raw data. Keep the typed reply path for other requests.
- [x] Choose Allow once or Deny by key or click, then confirm. Retain `/allow ID` and `/deny ID`.
- [ ] Review any broader provider-supported grants separately.
- [x] Exercise long commands, narrow views, simultaneous requests, cancellation, second-client replies and draft preservation in the [approval fixture](../tests/approval.py).

## 16. Context controls

Keep the ordinary provider defaults. Allow a smaller starting context and explicit instructions for a particular launch. See [profiles and limits](../CONTEXT.md).

- [x] Keep the default unchanged and reject unknown profiles. Keep these options out of the terminal renderer.
- [x] For new Codex threads, request fewer automatic instructions and tools while preserving the approval policy and sandbox. Test literal overrides and unchanged resume requests in the [Codex check](../tests/context_codex.py).
- [x] For Claude workers, support minimal and bare launches, literal system text and an explicit tool list. Verify zero advertised tools and a single named tool in the [Claude check](../tests/context_claude.py).
- [x] Inspect actual outgoing payloads with both installed CLIs and local endpoints. Claude retained two system blocks. GPT-5.5 retained `apply_patch` and Astra retained developer content.
- [ ] Verify minimal Claude with subscription authentication. Keep bare mode explicit.
- [ ] Check whether the remaining Codex tools can be removed per thread without changing shared model definitions.
- [ ] Compare model quality, request cost and latency on the same tasks before recommending a profile.

## 17. Tool activity in the transcript

A user asked for four read-only calls. Three Bash calls and one Read produced
eight rows between the user message and the reply. Each row said `folded`.
The calls appeared to belong to the user. Expanding Bash exposed a JSON
object, including a useful description missing from the summary.

For the call `git diff --stat | tail -5`, Claude supplied the description
“Summarise size of uncommitted changes”. Keep that as the readable label.
An example of the same activity at three levels of detail follows. Use the
actual speaker and counts. The group is a view of the original records.

```text
▸ agent  23:58  4 tools · 3 Bash, 1 Read

▾ agent  23:58  4 tools · 3 Bash, 1 Read
  ▸ Bash  Summarise size of uncommitted changes
  …

▾ agent  23:58  4 tools · 3 Bash, 1 Read
  ▾ Bash  Summarise size of uncommitted changes
    $ git diff --stat | tail -5
    lorien/docs/design.md  | 14 ++-
    …
```

### Tasks

- [x] Show the responsible agent’s display name and time from the first tool event, even before any prose. Keep known subagent attribution distinct. Use the disclosure marker alone for fold state. Keep failures and running work visible when collapsed.
  - Done. A group's heading reads `▸ agent  23:58  4 tools · 3 Bash, 1 Read` with the conversation's agent name and the time of its first call. No prose is needed first. A child's calls sit under `↳ Critic`, named from the event's `by`, and never join the parent's row. `▸` and `▾` alone show the state. What failed, was declined, got no result or is still running comes straight after the count, as in `8 tools · 1 failed · 1 no result · 6 Shell, 1 Edit`, and a call's own row reads `▸ Shell · failed  label`. A heading too wide for the pane gives up the time, then the speaker, before any of that. The heading turns gold when something went wrong. The [terminal case](../tests/tools.py) checks the heading with a regular expression on all three providers and that `folded` never appears.
- [x] Pair calls with their results by provider identity within the correct conversation, turn and caller. Keep invocation order as parallel results arrive. Handle streaming revisions, retries, duplicate events and orphan results without guessing by proximity or tool name.
  - Done. One [record](../core/data/activity.rs) per call, keyed by the provider's call ID within its turn. The Claude adapter sends `tool` events carrying `tool_use_id`. Codex items keep their item ID. A child's calls are scoped to its task. Order is the order calls were first named, so a result arriving first changes nothing. A call named when its block starts is revised by the finished message. A repeated, empty or stale event never reopens a finished call or takes anything from it. A result for an unknown ID is kept as `Result` with `result without a recorded call` until its call is described. A result naming no ID is refused. Nothing matches by position or name. A turn that ends, a finished child or a lost provider marks what is still waiting `no result`. Covered by the [unit cases](../core/data/activity.rs), the [Codex projection cases](../providers/codex/routing.rs) and the [adapter fixture](../tests/claude_stream.py) with four results in reverse order.
- [x] Group consecutive activity from the same turn and caller into one expandable row. A single call can open directly. Expanding a group reveals one row per call. Expanding a call reveals inputs, output and status together. Preserve boundaries around messages, approvals and other speakers. Keep group and individual expansion independent through updates, resizing and slot changes.
  - Done. Consecutive described calls of one turn and caller form one row. A message, approval, other speaker, other turn or text from an adapter that describes calls in its own words ends the group. A single call opens straight to its details. An open group lists `▸ Bash  label` rows. An open call shows command, fields, patch, output and state together. Each call remembers its own state. Updates, resizing, eviction of earlier calls and a change of slot keep it. Opening a long result while following holds its first row on screen. [Unit cases](../terminal/ui/activity.rs) cover boundaries, updates, widths and a group that loses its first calls. The [terminal case](../tests/tools.py) covers pointer, keys, 44 columns and a slot change. It found and now guards two defects: a click two rows down opened the call above, and a long result opened by pointer scrolled away.
- [x] Render structured arguments and results as readable fields using available schemas and a generic fallback. Prefer descriptions, commands, paths, ranges, exit codes and useful errors. Handle unknown tools, nested data and MCP results without dumping serialized envelopes into the default transcript.
  - Done. Claude's own tools are read through a [table](../plugins/claude_tools.rs) of what each defines: Bash `description` and `command`, Read `file_path` with `offset` and `limit` as a line range, Edit, Write and NotebookEdit as a path and a patch, Task and Agent `description`. Any other tool, and every MCP tool, has its arguments listed as `name: value` lines through a bounded [flattener](../harness/wire/src/json.rs) with dotted and indexed paths. Nothing is inferred from a member's name, so an MCP tool with `path` and `content` is not shown as an edit. Codex commands show `$ command`, `cwd` and a non-zero exit code, with the label taken from Codex's own classification of the command where it gives one. Duration is listed in the details. `mcp__server__tool` and Codex MCP items read `server / tool`. A structured result from an MCP or dynamic tool reads as named values and is marked `result fields`. Other text keeps Markdown tables. What a command or a file printed is shown as it came, including JSON. A structured answer comes first and is shown once: text written the same apart from spacing is left out, and anything else sent with it follows under `[also in text]` within 8 KiB. The arguments as sent, the result as returned and whatever else the provider said stay in `raw`, `raw-result` and `raw-detail`, shown only in details and copy. The terminal case asserts no `{"`, `status ` or section marker in the default view.
- [x] Show edits as readable diffs with file paths, hunks, additions, removals and language-aware syntax highlighting when possible. Distinguish proposed edits from completed or failed ones. Preserve whitespace and line breaks. Keep ordinary output recognisable.
  - Done. A patch shows its path, `@@` hunks, removals in red and additions in teal, with the language's highlighting inside each line when the path names a known language. Claude's `structuredPatch` replaces the proposal with the applied hunks and real line numbers. Codex `fileChange` items list up to eight files, each with its path, a note for an add, delete or move, and its patch. Further files are counted. An edit awaiting its result reads `proposed`, then `completed`, `failed` or `declined`. Whitespace, tabs and line breaks pass through unchanged. Command and file output is shown as it came. Styles from tool text never reach the screen. See `edits_show_a_patch_and_content_never_styles_the_screen`.
- [x] Audit which fields survive live capture, restoration, the bridge and display clipping. Keep original data, identifiers and timestamps accessible through explicit inspection, copy, search and export where supplied. Preserve existing privacy, size and escape-sequence safeguards. Identify missing or truncated data honestly.
  - Done, with these limits stated in the display. **Kept:** call ID, name, label, status, caller and parent, exit code, duration where the provider supplies one, time of the first event, arguments and result text. **Retention:** the Claude adapter cuts a section at 8 KiB, raw arguments and the raw result at 4 KiB and a result at 33 KiB. The room allows 12 KiB of sections and 32 KiB per record. Each cut ends in `… [clipped]` or `… [item clipped]` and the record names the cut section. **Display:** an open call shows the first 40 lines or 4 KiB and the last 20 lines or 2 KiB of its output with `… N more lines · open details for all` between. **Kept for inspection:** the result as returned in `raw-result` where the output shows it as fields, and whatever else Claude's `tool_use_result` or a Codex item carried as an outline in `raw-detail`, with a value over 256 bytes stated by its size. Each is cut at 4 KiB and the sections of one record share 12 KiB. **Not kept:** images and other non-text result blocks, and the middle of an outlined value. A result has no time of its own. **Restoration:** Codex replays saved turns through the same projection with the turn's start time, and a finished turn's unanswered call reads `no result`. Claude does not replay a resumed transcript into the view, so earlier calls are found through search only. **Inspection:** Ctrl-L lists thread, turn, call ID, every fact and every section including `raw`, `raw-result` and `raw-detail`, Ctrl-Y copies the record as held, a search hit inside a closed group opens that call and brings it into view, and `roost show` prints whole records. **Originals:** `roost get N CALL_ID TURN_ID` rebuilds a Codex call from the provider's own history without the room's limit. Claude keeps originals in its session file under the same session and call ID. Roost does not read that file, so a Claude result past the limits above is not retrievable through Roost. Control characters are replaced before display and text stored outside the record path cannot pose as a record. The graphical view still shows a record's stored header line when a call is opened.
- [x] Verify Claude and Codex with isolated provider fixtures and real terminal input. Include the four-call example with reversed completion order, two calls with the same name, a failure, a missing result, streamed output, narrow panes, pointer and keyboard expansion, a large result and a code edit. Check that the default view has no redundant fold labels or raw protocol JSON and that original data remains retrievable.
  - Done with scripted providers only. The [terminal case](../tests/tools.py) runs the real host and a real terminal against the [Codex](../tests/fake_codex.py) and [Claude](../tests/claude_stream.py) doubles and a plain adapter. It covers four calls answered last first, same-name calls, a failure, a call without a result, a result without a call, output streamed before completion, a 20,000-line result, a patch proposed, revised and applied, a child's calls, 44 and 96 columns, pointer and keyboard expansion, details, copy, a search jump and a slot change. A second scenario covers a group of one call through search, folding, a second call joining and a group of two losing its first. A third covers one group of forty calls through a search hit thirty-three rows down, growth, a late answer and the loss of its first calls. It reads the records back through `roost show` before and after. Breaking the content guard, settlement, reopening or child attribution each fails a named case. No live provider was run. The installed CLIs and a real nested agent remain to be checked.

### Where it lives

The [record format](../core/data/activity.rs) belongs to core. An adapter
states what it knows in a [`tool` event](../plugins/README.md#tool-calls).
The [Claude adapter](../plugins/claude_tools.rs) and the
[Codex projection](../providers/codex/projection.rs) both produce it. The
[terminal](../terminal/ui/activity.rs) groups, formats and opens calls
without knowing a provider or tool name. Closed calls are not formatted.
[Formatting](../terminal/ui/activity/format.rs) and
[selection](../terminal/ui/activity/select.rs) are separate from grouping.
New keys are in the [README](../README.md#use). The reasoning is in
[D80](../../docs/decisions.md#2026-12-19--d80--one-record-per-tool-call-keyed-by-the-providers-call-id)
and [D81](../../docs/decisions.md#2026-12-19--d81--tool-records-keep-what-is-established-and-adapters-state-only-what-a-provider-defines).

### Review findings

A review of the first pass raised six points. Each was checked against the
code before any change.

- [x] **Settlement at the history limit.** Confirmed. With the room at 256 KiB, marking a waiting call `no result` grew its record, evicted the oldest entry and the loop read past the end. `settling_at_the_history_limit_marks_every_call_that_remains` panicked with an out-of-bounds index before the fix. Settlement now visits entries by distance from the newest and every remaining call is marked once.
- [x] **Late, repeated and partial events.** Confirmed. An empty copy of a call's first event left `Bash` with no label, command or output. One [merge](../core/data/activity.rs) now decides every event. While a call waits, a named event with sections describes it afresh and a result replaces only the sections it names. After the provider's answer, an event adds what is missing and changes nothing held. A stale proposal after an applied patch, a stale output delta and an empty repeat are each ignored, and a revision, a late call and a late result still land. Covered by `an_answered_call_keeps_what_was_established` and `revisions_late_calls_and_late_results_still_land`, and through both doubles in the terminal case. Events carry no sequence, so a stale description of a call that is still waiting is taken as a revision.
- [x] **Retention.** Confirmed for both providers. Codex `structuredContent` is now the result, with any other text before it. What else an item or Claude's `tool_use_result` carried is kept in `raw-detail`. See the second review for text sent beside a structured answer. Retention limits are unchanged and the display has its own budget. Codex originals are read back from provider history. Claude originals are referenced, not retrieved. See the audit task above and the [research note](../research/README.md#tool-result-retention--2026-12-19).
- [x] **Meaning.** Confirmed. `mcp__notes__save` with `path`, `content` and `description` read as an edit labelled by its description. Only tools Claude defines are now typed. Structured results read as named values where the provider says the tool answers with data, and `cat a.json` stays text. Covered by `claude_tools_are_read_by_their_meaning_and_others_only_by_name` and `an_mcp_result_that_is_json_is_listed_and_other_json_is_left_alone`.
- [x] **Navigation.** Confirmed in each part. State now leads the heading and the row and outlasts the time and speaker at narrow widths. A search hit deep in a group opens at that call. Option-Up and Option-Down are no longer bound by default, so they move the caret in a draft as before. Ctrl-W k and Ctrl-W j step between tool rows and both actions stay bindable. A group that grows, has a call answered late or loses its first calls keeps the chosen call, what is open and the reader's place. Breaking the search anchor or the eviction follow each fails the large-group scenario.
- [x] **Simplification.** The request arrived cut off after “including a 1,131-line”. Taken to mean the terminal module. It is now three: grouping (412 lines before its tests), formatting (290) and selection (185). Per-kind special cases in formatting are gone, the two flatteners share one walk, and one merge now decides every event in core. Anything further the cut text asked for is not addressed.

### Second review

Three further points, each confirmed from the code and reproduced before the change.

- [x] **Text beside a structured answer.** Confirmed. Any JSON text sent with Codex `structuredContent` was dropped from the output unread. `text_beside_a_structured_result_is_left_out_only_where_it_repeats_it` failed on a text that changed one member and added another. A text block that is a JSON object or list is now compared with the answer and left out only as a repeat. Anything else is listed by name under `[also in text]`. A number or prose is kept as written. The third review replaced the comparison by value with a bounded one.
- [x] **Claude detail overwritten.** Confirmed, and the Codex projection had the same fault: an item's other members were dropped whenever its result was listed. `raw-result` now holds only the result as returned and `raw-detail` only what else the provider said. Both are sent when both exist. Each is cut at 4 KiB with a marker, and the room's 12 KiB for sections applies to them together with a named cut. The unit case checks a 5,000-byte answer cut with its marker beside an intact outline. The terminal case opens details on both providers and finds each section with its own content.
- [x] **A group of one after search.** Confirmed. A search hit chose the call inside a group that draws no call rows, so nothing was marked, F5 changed a flag nothing reads and stepping started from the newest row. A group of one is now its call: choosing a call inside it chooses the group. A call opened alone is marked open, so it stays open when a second joins. A group cut to one by eviction gives up its inner choice and stays closed if that call was. The terminal scenario failed at the missing mark before the fix. Breaking any of the four parts fails it or `one_call_left_alone_is_the_group`.

**Remaining limits.** An entry is at most 32 KiB and the host evicts only past 512 entries or 256 KiB, so at least seven entries always remain. A group cut to one by eviction is therefore never the newest entry and cannot then be joined. That sequence is covered in the unit case only. Claude's `tool_use_result` for an MCP tool was not observed on the installed CLI. Text that repeats a structured answer in prose is shown beside it. No live provider was run.

### Third review

Six points against `8478656`. Each was confirmed from the code. Comparison is now simpler and gives up sooner.

- [x] **Comparison cost.** Confirmed. Each member of the text was looked up by name in the answer while the host's lock was held. Two values are now [the same](../harness/wire/src/json.rs) when their tokens match in order apart from spacing: one pass, no lookups, nothing held. A result has 64 KiB of answer and text to read for this. Past it both are kept. `telling_a_repeat_has_a_fixed_cost_and_text_beside_an_answer_a_fixed_size` asserts the cost of one comparison to the byte and that seven repeats of a 10 KiB answer are read three times.
- [x] **Intermediate work.** Confirmed. The list of covered names is gone. Everything shown beside one answer shares 8 KiB and ends with `…` where it was cut. Once that is full, later blocks are neither parsed nor compared. The flattener now holds only as much of a value or a name as it can show, checked with a 100,000-byte value held within nine bytes. Record and room limits are unchanged.
- [x] **Inspected call.** Confirmed. Details followed the group, so evicting the inspected call showed the next one as if nothing had happened. Details now hold the call's own ID. The [terminal case](../tests/tools.py) keeps details open on one call while calls above it are evicted and still reads that call, then evicts an inspected call and reads `Item evicted`. The second step fails on `8478656`.
- [x] **Metadata beside a plain result.** Confirmed. `_meta` and `isError` were dropped unless the result was structured. A result's members other than its content are now outlined in `raw-detail` as `result._meta.took: 4`. The prose stays as written in the transcript.
- [x] **Repeated member names.** Confirmed. A name given twice in the text was compared once. The token comparison treats any repeated name as different, so both copies are shown with both values. Covered by the `twice` case.
- [x] **Excerpt boundary.** Confirmed. A final line break was counted as a line, so 100 lines showed 1–40 and 82–100 with 41 left out. A final break now ends the last line. 100 lines show 1–40 and 81–100 with 40 left out, with or without the break. Sixty lines are shown whole.

**Remaining limits.** Two copies with members in another order, an escape spelled differently, or one a subset of the other are both shown. A block that looks like JSON and arrives after the 64 KiB is spent is kept as written within the 8 KiB, not listed by name. Text that arrives after the 8 KiB is full is left out behind the `…`. An item in progress that carries `result: null` shows that line in `raw-detail`.

### Fourth review

One point against `747f5d8`, in four parts: budgets held only for what was kept, not for the work of getting there. Each part was confirmed.

- [x] **Decoding.** Each text block was decoded whole before its allowance was checked. A block is now read where it lies. Nothing is decoded once the allowance is full. Otherwise only what could be shown is decoded, and the whole only when it looks like JSON and fits the 64 KiB for comparison. Cuts fall on a character and end with `…`.
- [x] **The answer first.** Prose went ahead of the structured answer without limit, so 300 KiB of it left none of the answer in the record. The answer now leads. Everything sent with it, prose included, follows under `[also in text]` within the one 8 KiB allowance.
- [x] **Raw result.** The whole result was copied to keep 4 KiB. The section is now taken from the first 4 KiB of the bytes as received. Raw arguments likewise.
- [x] **Formatting counts.** The flattener measured values only, so a value of line breaks came out three times its limit. Names, separators, indentation and line breaks now count. A name with no room for any of its value is not written. Only the final `…` line, four bytes, may pass the limit.

`nothing_sent_beside_a_structured_answer_can_crowd_it_out` runs a 500 KiB item through the page path, which has no item limit, and through the room. The answer is whole and first in both, what follows is at most 8 KiB and its mark, and the raw result is its first 4 KiB. A value of 30,000 line breaks is listed within the output limit. Both failed on `747f5d8`.

Two [projection cases](../providers/codex/routing.rs) caught gaps in `4708274`. A literal `Working\n…` hid the following `Build failed`, and 500 image placeholders grew the supplementary text to 8,536 bytes. Text, fields and placeholders now share one stopping condition. The source can contain a literal ellipsis anywhere. The display allows 8,192 bytes plus one four-byte cut marker. [Prefix decoding](../harness/wire/src/json.rs) stops at a complete character or escape. Inspection outlines still count the full decoded size when reporting it.

**Remaining limits.** A result with no structured answer is its own text, and a command's output likewise. Those are still decoded whole, because a history page returns them whole. Their size is bounded by the 16 MiB limit on one provider line.

## 18. Future ideas for discussion

**Check with the user before starting any of this work.** Agree on scope
and usage first, especially before live provider calls, parallel agents or
load tests. The session counts below are a possible experiment only.

- **Continuity.** Close a terminal mid-draft and reopen from another directory.
  Find the same conversation, agent, running work and reading position.
  Explore opt-in recovery of drafts, stashes and dictated text without
  sending anything automatically. Plan how to upgrade the
  [daemon and adapters](#14-one-roost-daemon-across-projects-and-providers)
  while work is running.
- **Finding the thread.** [Search message text](#7b-search) across projects
  and providers, jump to the source and return to the previous spot.
  Follow [forks, side conversations and subagents](#8-history-navigation-forking-and-pairing)
  in both directions. Let a side view close while its conversation stays available.
- **Provider coverage.** Check which skills, permissions, model choices,
  [context controls](#16-context-controls) and background tasks survive
  resume on each provider. Explore a handoff that lets the user review
  exactly what would cross from one provider to another.
- **Performance at scale.** Separate the cost of displaying a long history
  from the cost of running agents. Start with local replay. A possible
  follow-up is 30–60 concurrent sessions, measuring idle CPU, memory,
  switching time, typing latency and scrolling with each cost reported
  separately.
- **Shared conversations across clients.** Give conversations and messages
  stable identities so a terminal, desktop or web view can open the same
  message and address the right agent. Leave layout and navigation to each
  client.
