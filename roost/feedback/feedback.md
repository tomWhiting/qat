# Roost feedback and task list

Checked items have been verified in the context described. Open items still need work or verification. Items marked **Explore** are ideas to try before deciding on a default.

**First pass** — [Claude startup](#claude-startup-before-the-first-message), [model selection](#1-model-selection), [effort](#3-reasoning-effort), [slash commands](#4-skills-and-slash-commands) and [dictation](#6-voice).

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
- [ ] On older hosts, explain when the picker needs an active worker. Keep the draft visible and acknowledge successful changes inline without opening the raw JSON view.
- [ ] Show the actual model reported by Claude in the header. Distinguish a pending choice from the confirmed model.
- [ ] Retest the header, palette and `/model` with the normal project configuration, including a resumed session.

### Claude startup before the first message

The [SDK startup reference](claude-agent-typescript-reference.md#startup) describes a way to initialise Claude while the user writes. Roost can send the same `initialize` request from Rust. The reply arrives before a prompt and is distinct from the later `system/init` event.

- [x] Confirm the handshake works without a prompt. One isolated Claude Code 2.1.352 run returned 44 commands, 4 agent definitions and 5 model choices with effort metadata in 81 ms. The process used about 111 MiB RSS. Project hooks and plugins were excluded.
- [ ] Initialise asynchronously for a chosen project and pass the first prompt to that same worker. Keep the editor responsive if hooks are slow or startup fails.
- [ ] Keep discovery separate from keeping a process alive. Scope cached choices to the project, provider configuration and identity. Refresh them when Claude reports changes.
- [ ] Make warming configurable. Browsing saved sessions must never launch a worker per result, run project hooks or resume conversations.
- [ ] Measure time to usable choices, first send and idle memory with real project settings. Test cancellation and timeout without ending active work.

## 2. Claude skills, commands and agents

No skills or slash commands or sub-agents come up for Claude at all. These are normally shown in an event after the harness starts.

In the system init event message A list of a whole bunch of stuff is provided, including the skills slash commands, agents, and... MCP servers and plugins. You can see an example of that here.

[Init Event Message](init-message-claude-json-stream.json)

[Init Event Full Log (local paths, identifiers and private payloads redacted)](init-message-claude-json-stream-full.jsonl)

we should read read the project specific skills/commands/agents from where you would expect them to be: `./.claude/`, `./.agents/` and from the central config dir given by the `$CLAUDE_CONFIG_DIR` env var - that last one is important if you use a dir different to `~/.claude/` as i do.

**Tasks**

- [x] Inspect the supplied init log. All 61 skills also appear among the 97 slash commands. It also lists 8 agent definitions, 11 MCP servers and 11 plugins.
- [ ] Populate discovery from the handshake, then reconcile it with the session init event and later updates. Keep available agent definitions separate from running agents.
- [ ] Check coverage of `./.claude/`, `./.agents/` and `$CLAUDE_CONFIG_DIR` with a non-default configuration. Identify local entries Claude hasn't loaded before offering to run them.
- [ ] Show where each entry came from and explain any restrictions in headless mode. Keep terminal-only commands out of the runnable list.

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

- [ ] Offer the selected model’s supported effort levels for Claude and Codex, including the provider default.
- [ ] Show the current effort and allow changing it independently of the model. Handle a model change that makes the old effort invalid.
- [ ] Verify what each provider receives on the next turn and surface rejected choices.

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

- [ ] Include available skills and commands in both the `/` menu and command palette. Deduplicate entries and disambiguate name collisions.
- [ ] Run a skill directly by name with optional arguments, such as `/qat-experiment`. Keep `/skill` and `/skills` as alternate routes.
- [ ] Test both harnesses with a project skill, an unavailable command and an unsent draft.

## 5. Subagents

There doesnt seem to be anything around subagents in roost, it could be cool to have an `/subagents` command to see what subagents are running and doing. Claude Code has a `--forward-subagent-text` which:

"Emits subagent text and thinking blocks in the output stream as assistant and user messages with parent_tool_use_id set, so you can reconstruct each subagent’s transcript. Without this flag, Claude Code omits the text and thinking blocks of a subagent that runs in the foreground. Requires --print and --output-format stream-json. For nested subagents, forked skills, and the version each needs, see Follow subagent messages. The CLAUDE_CODE_FORWARD_SUBAGENT_TEXT environment variable enables the same behavior."

[Follow Subagent Messages](claude-code-programmatic-docs.md#follow-subagent-messages)

I think this would be really cool to be able to actually see what's going on in there and trace them and follow them and those kinds of things. I'm not sure if anything similar exists for Codex, but that would be... Good, I think.

**Tasks**

- [ ] Add `/subagents` to show running and completed work, its parent and the latest reported activity.
- [ ] Route Claude child messages by `parent_tool_use_id`. Test optional text forwarding with nested agents and forked skills. Keep child output separate from the parent transcript.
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

- [ ] Reproduce the dictation failure separately for the local helper and VoiceCore. Report the failing step and a useful recovery action.
- [x] Show the active microphone and playback routes in the picker, including overrides. Mark the current selection. Verified in the Roost worktree with default and custom helpers.
- [ ] Allow independent input and output choices. Explain where audio goes before enabling a shared route.
- [ ] Verify streaming dictation, editing, cancellation and retry without losing or sending the draft.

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

- [ ] Use a compact rounded picker with search, category and count on one line. Keep shortcuts visible and remove redundant bars.
- [ ] Share the picker layout and navigation with help, model selection, search and sessions. Test mouse and keyboard use on narrow terminals.
- [ ] Add category switching with Tab. Try bare `:` on an empty prompt and test which modified colon shortcuts terminals can distinguish. Preserve literal typing and paste.
- [ ] **Explore** optional frequency ranking while keeping exact command matches predictable.

## 7b. Search

it would be really good if the search could be live to sort of search through either messages or and tabs. to search between different types of things, whether it's user messages, assistant messages, all messages, tools, that kind of stuff. And, um, So and have that search perhaps bring up a similar element to like the command palette to sort of show where you're where you're going all live navigate through but it would be great if the search be live.. I don't know if that is going to be a change in the Search Loadstone library, but we should have a real think about it.

**Tasks**

- [ ] Update results while typing. Cancel stale searches and bound previews on long conversations.
- [ ] Filter by speaker, tools and conversation scope. Search open tabs by name as well.
- [ ] Preview and jump to a result. Restore the original reading position and draft on cancellation.
- [ ] Measure input latency and memory on a large history before deciding whether Lodestone needs changes.

## 8. History navigation, forking and pairing

I'd really like to be able to sort of, you know, navigate through the history either by search or, you know, just, you know, navigating through with the arrow keys or the mouths and to be able to fork off something like a you know a task or a conversation at a point in time from a particular message that the lead agent could, you know, could track kind of thing um So, like the interplay, inter sort of communication kind of thing could come later, but at the very least to be able to sort of navigate get back to a point and create a fork and dispatch a task that creates a new roost session so you know forking from that point and whatnot.


I'd also love to be able to do the same kind of thing with, by sending out to a like a different agents model or even between harnesses by perhaps you know first creating a form having it write a a like a summary of what happened prior to and then for you know the message context or the context history prior to the message that you picked and then include the exact message there and see off a pair "fork" with, you know, additional instructions from that selected point.

Also `/Side`!

This is one of the first things that we talked about. The codex side function, it would be great. to have a side function to ask a question off to the side and potentially turn it into a persistent thread paired with the main agent but at the very least it's worth thinking about.

**Tasks**

- [ ] Make the existing Codex fork action discoverable from a selected message or search result. Show the exact turn boundary before branching.
- [ ] Open the branch as a linked session with an optional task. Let either side navigate back to the source message.
- [ ] **Explore** a cross-harness handoff with a reviewable summary, the exact selected message and additional instructions. Show what will be shared before sending.
- [ ] **Explore** `/side` for a question at the current point. Allow keeping the result as a paired thread and make closing a view distinct from ending work.

## 9. Help

The help menu is just not very nice and not super easy to navigate. It would be good to have it styled it nicer and more consistently. and perhaps even be searchable with sort of more sort of descriptive help Notes. in addition to just the key bind and the name.

**Tasks**

- [ ] Make help searchable by action, description and current shortcut using the shared picker.
- [ ] Explain what an action does, when it is available and how to change its binding.

## 10. Session explorer

I think the session explorer can be styled a lot nicer. It'd be good to be searchable, filterable, you know, tab between all projects, all directories, and include both harnesses in the One view.

**Tasks**

- [ ] Combine live and saved Claude and Codex sessions in one searchable view. Identify the provider, project, activity and last update.
- [ ] Filter across this directory, a chosen project or the whole device. Show the working directory that resume will use.
- [ ] Reuse an existing live session when possible. Verify switching and opening alongside preserve drafts and running jobs.

## 11. General UI

In terms of the UI generally, it would be good to sort of cut down on the verbosity and... And you know, give anything that needs it soft corners with the rounded edges. I think the input bar should probably have like a free space above and below, so it's a little bit less crowded and probably move pretty much anything else below that, which is where we'd throw in the status line. I think we can probably a slightly less busy sort of interface with like a standard sort of like hit `?` for help when the prompt is empty, and use the bottom to show things like the directory and status line, that kind of stuff.

I think, I also think it's really important to have visual feedback when mousing over something that is clickable like you know the model selector and session explorer.

**Tasks**

- [ ] Give the composer breathing room and move directory and status information below it. Check narrow and short terminals.
- [ ] Offer `?` for help on an empty prompt, with a way to type a literal question mark.
- [ ] Highlight interactive elements on hover and keep them identifiable for keyboard users.

## 12. Clickable links

This one's also really quite important and one of the things that the existing codex harness does really poorly, when you provide links in your messages they are opened but they're all opened in your little sidebar browser even HTML files, which you would ideally want to open in the default app which is the browser. constantly very frustrating. So for URLs and files it would be good to have them open in the app appropriate for them when it comes to HTML and svg files and urls.

We could have all files open in the default app. by default or the remaining files open in the like a reader pane over off to the side. But in any event, we should make sure that opening them in the default app and copying the path is possible.

**Tasks**

- [ ] Recognise URLs and file paths in messages. Resolve relative paths against the originating project.
- [ ] Offer open in the system default app and copy path or URL. Test HTML, SVG, spaces and punctuation.
- [ ] **Explore** an optional reader pane for supported files while keeping the default-app action available.

## 13. Keybindings and configuration

It's really important to me to be able to customize and edit the key bindings without having to restart the whole thing. it would be good if we could have an easy way to open up and edit the key bindings file and make sure that everything is, you know, all the key bindings and everything like that that are available to customise.

Also, just on that, navigation using... like word-by-word navigation does not seem to be available. Like for instance, when you're on the input prompt and you've got multiple words in there holding the option key, normally navigates and deletes by word when holding it and that didn't seem to work.

**Tasks**

- [ ] Open the active bindings file from the palette and reload changes without reattaching. Keep the last working bindings if parsing fails.
- [ ] Audit which actions and navigation keys can be rebound. Surface conflicts and reflect changes in help and the palette immediately.
- [ ] Support Option-arrow word movement and Option-delete word deletion. Verify the sequences reported by macOS terminals with multiline and Unicode drafts.

## 14. One Roost daemon across projects and providers

Run one Roost daemon per signed-in user on the device. Opening Roost from any directory connects to the same daemon. The launch directory is a convenient starting point for new work. It never limits which conversations you can find or changes where an existing conversation runs.

```text
Terminal ─┐                    ┌─ Codex App Server
Desktop ──┼─ Roost daemon ─────┼─ Claude adapter and workers
Web ──────┘  one session list  └─ Other providers
```

Today each Roost host owns one provider in one directory. The shared daemon gives every client one way to find, resume and pair conversations. Each conversation retains its provider, identity, working directory and capabilities. Provider processes can still run independently whenever their configuration or isolation requires it.

The main benefit is simpler routing and lifecycle management. In one local snapshot the two Roost hosts used about 3–4 MiB RSS each, while Codex App Server and one Claude worker each used over 200 MiB. Starting runtimes only when needed matters more for memory than combining the hosts.

**Tasks**

- [ ] Give the daemon one private, user-scoped address. Verify that simultaneous launches from different directories start exactly one daemon.
- [ ] Give each conversation a stable Roost ID. Record its provider, native session ID when available, project, working directory and execution identity. Route requests by conversation ID even when old slot numbers collide.
- [ ] Start provider runtimes on demand. Reuse them only when identity, configuration and permissions are compatible. Keep [Claude startup](#claude-startup-before-the-first-message) independent of browsing saved sessions.
- [ ] Scope approvals, credentials, tools and read-only access to the intended conversation and provider. Test with two identities in the same directory.
- [ ] Keep provider failures local. Stall or disconnect one runtime and verify the other still streams, answers approvals and accepts new work.
- [ ] Connect terminal, desktop and web clients to the same [session explorer](#10-session-explorer). Allow views to attach, switch and detach independently without moving drafts or stopping background work.
- [ ] Use conversation and message IDs for [forking and pairing](#8-history-navigation-forking-and-pairing) across projects and providers. Keep the source and destination explicit.
- [ ] Migrate without interrupting existing hosts. Keep active sessions reachable until their work finishes, preserve saved references and retire the old socket discovery path once safe.
- [ ] Verify mixed Claude and Codex sessions across directories and clients. Measure idle CPU, memory and switching latency, including with many saved sessions and no active workers.

## 15. Permission modes and tool approvals

A Claude request to survey Roost buried the important detail in a screen of JSON. The command changed directory before running Git, which could load configuration or hooks from the target repository. Show that reason alongside the proposed action so the user can decide without losing their place.

**Tasks**

- [ ] Add `/permissions` and **Permissions** in the command palette. Show the active conversation, harness and effective settings before offering changes. Explain the scope and duration of each choice.
- [ ] For Claude Code, show the current permission mode and the alternatives available to this session. Use `set_permission_mode` for supported live changes and explain any restrictions.
- [ ] For Codex, show approval policy and sandbox or permission profile separately. Explain when Codex will ask and what it can access. Offer only combinations the active app server supports.
- [ ] Show when a change takes effect and confirm it with the harness. If it requires a new session, say so before proceeding. Keep the current session running and leave pending requests unanswered.
- [ ] Replace the raw JSON prompt with a compact review showing who is asking, the tool, working directory, proposed action and reason for approval. Make the exact command, file changes or requested access readable and copyable. Keep the full provider payload available on demand.
- [ ] Offer keyboard and mouse actions for **Allow once** and **Deny**. Keep `/allow ID` and `/deny ID`. Offer broader grants only when supported and show exactly what they cover before confirmation.
- [ ] Test long commands, narrow views, simultaneous requests, cancelled prompts and replies from a second client. Verify that each decision reaches its original request once, leaves drafts intact and cannot affect another session.
