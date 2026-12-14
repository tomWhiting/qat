# Review · North Star

*14 December 2026 · Direction and delivery plan* · [Capabilities](CAPABILITIES.md) · [Working room](README.md#review-five-designs) ·
[Design principles](WORKSPACE.md) · [Model](MODEL.md) · [Evidence today](README.md#current-progress)

**Can someone show what they mean while doing the work, then return to the
exact moment another person or agent wants to question?**

Use the review tool to redesign itself. Open the design full screen. Point
at a control that obscures the result. Say why, drag the control to a better
place and attach the principle “Give the work the screen”. Find two similar
controls. Keep one and reject the other. Borrow an interaction from a
different proposal. Continue writing while dictating. Set the work aside.
Come back, group the observations and send a short brief to the intended
recipient. Keep the transcript, citations and qualifications behind it.

The recipient returns two alternatives and a walkthrough asking which one
keeps the result visible. Pause on the second step, inspect the relevant
source and answer with another walkthrough. The next reviewer can see the
question, what changed, what remains uncertain and the evidence that would
settle it. That round trip is the first milestone. The table below is a
plan. The working room and its caller checks establish what actually runs.

The review tool can also be where people discuss an entirely different
subject. Keep [what is under review](MODEL.md#what-are-we-reviewing)
visible as people move between related endeavours. A comment on a
sentence and a report about the control covering it can start at the
same point on screen and belong to different conversations.

## One exchange in either direction

A walkthrough is an ordered collection of **structured steps**. The record
must survive losing every video. Give each step its own address within a
versioned walk. Start with these roles from the [small core](MODEL.md#a-small-core).

| Bind | What can be recovered |
|---|---|
| Subject | Item, exact version, component or source occurrence, and the view needed to locate it |
| Context | The basis available then, including missing inputs, environment, viewport and relevant assumptions |
| Observation | What was seen or said, by whom, with original wording, time base and uncertainty |
| Action | Focus, gesture, transition, proposed change or question. Keep actual events and suggested replacements distinct. |
| Evidence | Source span, cells, trace, sampled frames or aligned speech. A still, GIF or movie is an optional rendition. |
| Response | Answer to an exact question at an exact step, possibly the start of a return walk |
| Criteria | Versioned links to a principle, rule, requirement, metric, hypothesis or counterexample |

Offer a text route for every step. A submitter can guide attention from a
source line to a highlighted result, ask a question there and let a reviewer
answer, skip, replay, branch or return. Auto-play pauses at questions.
Stepping backwards must never replay a side effect. Seek, repeat and resume
must retire old timers and audio callbacks even on the same step. Preserve
the reader's independent place when leaving a guided path.

Keep three independent choices.

| Choice | Options | Transition to protect |
|---|---|---|
| Capture | Deliberate marks or opt-in assisted capture | Pause automatic capture, add a precise correction, then resume without filling the private interval |
| Playback | Stepped or automatic | Interrupt a transition with Back and receive a late speech event |
| Delivery | Private staging or explicit live submission | Publish the next observation without flushing an earlier held one |

Automatic capture can align a spoken phrase with a click, drag, sketched
region or series of points. Preserve event order, coordinate space, time
and target revision. Keep an inferred connection editable. Capture only
the chosen surface and interval, with visible recording state, pause,
redaction and discard. Set budgets for event rate, bytes, media and
duration. Show gaps. Keep private content out of exports and model input
unless explicitly included.

## Keep the hand in place

The launcher is a landmark. Grow destinations vertically and tools
such as Select and Walkthrough horizontally from that point. Keep
the workspace destinations on the launcher's baseline as it opens.
Keep its nearest neighbour for switching between the two. Clicking the
landmark dismisses the open surface. Tuck the current arrangement towards
its edge and bring it back by pointer or keyboard. A transition should
explain where the same object went. Preserve the diagonal path to a choice
without delaying a direct move to the next tool.

Use the available extent of the window. Let a surface float, move freely,
snap to any edge, resize in either dimension or claim space from the view.
Offer drag, keys and explicit commands for splitting and docking. Drop a
tab beside a view for comparison or combine it with the subject when that
has meaning. Designs can show their revisions inline. A separate revision
pane can stay pinned. Retain focus, unsent text, playback and the exact
selection when a pane moves, shrinks or returns.

Separate destinations from operations. Name the active destination in
the rail. Put tools beside what they affect. Keep workspace controls at
the edge. Prefer a fine baseline, modest corners and translucent material
over a stack of framed fields. Keep contrast and an opaque alternative.
Use original glyphs legible at rest. Animate the meaning of the action.
A root glyph carries a recognisable feature through complementary
actions. Keep the dial and index as the hands change to Forward. Back
alone slides out along the same line. Mirror the actions on the left
edge. Keep the full history destination in the workspace. Let a chosen
design give way to its own saves like sliding sheets. A count belongs
once at its destination, outside the layout of the drawing.

Give each mark a pin. Draw one common boundary around visible selections
and put the pen just below its lower right corner when space permits.
Open writing there with a quiet blur, a baseline and no title strip.
Keep the selection across pages. Offer Live or Staged at the point of
submission. A switch should never send a draft.

Ask for a missing name at the first live submission. Keep custom
bindings and appearance in settings. Use a separate contextual help layer
to label the controls in place. Disclose audience and delivery failures
where the user acts. A healthy connection says nothing about whether a
revision is current or a person has read a message.

## Keep the author in control

Let writing grow like a page. Share one composer between the selected
element and the panel. Insert references to exact marks at the caret or
on selected words, including marks from other proposals. Offer a distinct
route to a concept that can gather new references. Aim for a rich,
syntax-aware Markdown view with reversible source and typed links.
Compare a tagged interchange form if Markdown loses a relationship.
Never make a rendering the only copy of the text.

Let the speaker replace a selection, leave a speech insertion point in
the middle, or append while editing an earlier phrase. Show provisional
words in place. A manual correction must survive a late recognition
result. Recover original words, optional light cleanup, authored edits
and proposed rewrites separately. A speaker changing a year to 2027 must
be able to reject a rewrite to 2026 and keep that correction through
the next chunk. Make speech available where people read and write.
Tie highlights to the smallest supported phrase, with a source clock,
sample range and playback position. Distinguish queued, delivered and heard.

Try optional, independently replaceable assistants. Start with a writer
that can stream a proposed edit against an explicit version with no tools.
A separate pass may suggest related terms, criteria or prior decisions.
Supply a bounded, permitted context. Searching a wider corpus or the web
requires a separate capability. Keep suggestions quiet, inspectable and
dismissible. A reviewed suggestion can become a new authored version.
Keep source and proposal when an edit conflicts. Try a CRDT against a
simple revisioned edit log only when concurrent or offline writers need
it. Convergence alone cannot decide which words the author meant.

An acoustic observation such as a pause or pitch change can be useful.
An interpretation of tone is tentative and optional. Let the speaker
inspect, correct or remove it with a discreet, labelled glyph. Never turn
a guess about emotion into a fact about a person, a routing decision or
an outcome label.

**Two voices on one mark.** One person makes a dry aside and another
answers seriously before either clicks again. Keep the original wording
and attach intent to the relevant phrase. The [editor](ui/readings.ts)
accepts reviewer labels. A reviewer can supply tone without a name or
name a speaker without claiming to know their state of mind.

The private Voicecore decoder stream carries no speaker or affect evidence
today. Test a future opt-in path with two anonymous voices alternating,
overlapping and resuming after a pause. Preserve uncertainty when the
voices cannot be separated. Speaker separation does not establish identity.
Keep any acoustic observations separate from suggestions and corrections.
In particular, a change in pitch cannot establish sarcasm. The same words
can be a literal statement, a quotation or a joke. Reject a stale suggestion
after the reviewer changes the phrase or corrects its interpretation.

## Follow one thing across designs

Use a branching view for ancestry with labelled cross-links for influence,
borrowing, disagreement and response. Keep authors, design rationale,
questions, intended requirements, previous reviews and measurement
protocols with the relevant version. Distinguish an observed file save
from a declared parent. Identical bytes in two proposals can have different
origins and conversations. A late comment still cites the earlier version.

Follow a component through revisions independently of the containing page.
Prefer authored IDs or source-backed, syntax-aware matches. A move is a
candidate until justified. After a split, duplicate or ambiguous match,
show the alternatives and keep the old citation. Try a historical component
in a current frame only when its inputs, state and host contract fit.
Label the combination as an experiment. Never present it as a past build.

Offer opt-in source bindings from a component to repository, revision,
path, blob and range. Let a reviewer inspect a property, remove a rule
temporarily or drag to propose new bounds. Preserve the old and proposed
values, units, layout constraints and viewport. Show a patch for review.
A new source revision requires a conflict check. A source link never
grants permission to edit or run the target.

For a service, use a request, response and trace span as landmarks.
For a function, use an input, branch, assertion and output. A walk can
ask why a retry happened and return with a shorter failing input. A
replay of the account must never resubmit the request.

## Feedback into practice

Keep individual observations addressable after grouping. Show exactly
which words apply to which elements. Search for similar elements by
declared component, role, appearance or behaviour. Let the reviewer accept
or reject candidates. Review the audience for a group and its attachments
before delivery. A private observation cannot inherit a wider audience
through a link.

Let a review propose a convention at application, project or broader
scope. Look for supporting cases, existing rules, conflicts and exceptions.
A reviewer can strengthen, narrow, supersede or decline it. An adopted
version can supply a reusable skill with its examples, scope and reopening
condition. Try the same process for a service contract or function.

Treat improvement as a question about **situations and practices**.
With explicit permission, compare similar moments of work and what came
next. Start with declared links, simple text and neighbouring tasks.
Test a hyperbolic representation on unseen tasks, overlapping parents
and changing contexts against those baselines. Replay only what was
available at the decision. Hold later reflections out of the inputs.
Record the original judgement at close, another after a week and another
after several months. Ask what helped, what was worthwhile and which
question was missed. Preserve disagreement across time.

Separate authored links, guesses, displayed suggestions, explicit
confirmations, corrections and dismissals. Silence is ambiguous. Keep
unconfirmed predictions out of training labels. Respect opt-out and
revocation. Evaluate a withheld period for missed links, misleading
suggestions, coverage and correction effort before offering advice.
Avoid individual ranking and single proxy scores. No data collection
for training is enabled by this proposal.

## Delivery plan

| Work | First useful result | What would reject it |
|---|---|---|
| Glyphs | Recognise a tool and its state at rail size with motion off | A blind reading confuses listening and sending |
| Surface | Keep an editable note while switching edge, size, overlay and push | A keyboard route disappears or a mark moves to another target |
| Composer | Correct early words while speaking later ones | An interim revision replaces the correction |
| Collection | Stage, regroup and send observations across designs | Sending one item reveals a private sibling or shifts a citation |
| Lineage | Compare a component with an earlier alternative | A revert invents an ancestor or leaks later commentary |
| Inspection | Propose a width and point back to the source | The demonstration writes the source or targets a moved rule |
| Walkthrough | Return an answer to a pinned step, including a nonvisual example | Going back performs the action or displays a stale cue |
| Communication | Deliver once to an explicit recipient and recover on reconnect | Delivery implies inspection or starts a fork implicitly |
| Reuse | Embed in a second host and offer the same operation to an agent | The host must import room storage, policy or a particular transport |

Use strict TypeScript for the browser-facing primitives. Keep actions,
properties, events, accessibility and authority explicit enough to describe
a view from LuaD. Compare a bounded WebAssembly implementation for a hot
operation such as alignment or layout against the same input and output
in TypeScript. Count startup, copying, memory and idle work. Keep the
simpler path if the caller gains nothing.

Use a transport-neutral submission with an origin, immutable request ID,
pinned references, audience and requested action. Keep posting, routing,
acknowledgement and permission to start work separate. Test a Liminal
adapter first and a tool interface where it helps. Deterministic policies
can act on recorded facts. A learned suggestion remains advisory. Recheck
authority at delivery and before an action, including after reconnect.

## What changed the plan

These 14 December checks establish different things. Keep them separate
when deciding which integration to try next.

**Replaying a question.** A two-step message exchange over Lyx passed an
opaque challenge per step. The second reply echoed both challenges and
kept the original citation after learning that a later revision existed.
The earlier answer applies only to the version shown. Receipt at a
mailbox does not establish an answer. An answer alone establishes
neither identity nor authority to start work. The [browser
trial](tests/live.mjs) takes the same question into two windows. Move
back before posting, check the answer still names step two, then send a
walk back and follow both links. Navigation must add no messages.

**Reviewing a function.** The [D42 handoff](../docs/research/collaboration.md#following-d42)
stopped at a caller even though the page showed the right numbers.
Follow the branch into the loop that checks both names. Ask which
observation would distinguish two walks from one. Keep the question
on that source version when consulting the terminal test. The
[byte 9 replay](../docs/research/collaboration.md#what-happened-at-byte-9)
shows why a response containing a new test result needs both the
fixture revision and the executable it exercised.

**Voice boundary.** A source review found a speech integration where
final transcripts could leave the session independently of a review
submission. Turning off the return feed would still let that happen.
Require a nonpublishing transcription path for staged review. Keep raw
timing separately from the cleaned display. Treat gaps and estimated
timings explicitly. In the first adapter trial correct a year to 2027,
deliver stale cleanup suggesting 2026, then discard the draft. Require
the correction to survive and observe zero outbound review messages.
The [composer checks](tests/dictation.ts) use synthetic results. The
[walkthrough caller](tests/private-voice.mjs) exercises the opt-in
Voicecore route in a disposable room. A generated tone reaches a simulated
peer only after a private acknowledgement. The caller changes a selection,
switches fields under a late result and receives a question after Stop.
Reload restores both edits with zero room posts. The same caller starts
an unmarked walk, clicks twice under one stream, receives the last phrase
after Review and moves it with its mark. It groups both steps, discards a
second take during pause and stages the original despite a late final.
The [timing test](tests/capture.ts) checks estimated decoder positions
and a whole-phrase fallback when words are missing. A separate
[playback study](tests/walk-voice.ts) checks timed words against the
original step. Both studies target the Voicecore working tree based on
`fe53069f`. Neither runs a speech model. Before using sensitive material,
check the actual service build with an observer, voice line and journal
attached. Include cancellation and disconnect as well as normal finish.

**Where speech belongs.** Keep the microphone and its disclosure at the
bottom. Put provisional and settled words beside the associated element.
A status line alone loses the link when the speaker moves to another
paragraph. The design reports visible geometry, never the transcription.
The host keeps the editable source and applies each settled word group
once to its target. A late introduction can shift every step number.
Keep edits tied to the target object throughout that shift. Use the
[caller](tests/private-voice.mjs) to check where words land and the
[formatting test](tests/inline.ts) to check speaker ranges. Revisit the
placement when two adjacent annotations compete for the same margin.
Offer a continuous reading of the same captions on demand. A manual
step can repeat a mark under one uninterrupted stream. A speaker editing
step one must keep the caret when step two receives its next phrase.
Show input activity independently of provisional words and a confirmed
[room receipt](tests/live.mjs) independently of finishing a take.

**Narrating a document, 14 December 2026.** A separate local trial on
the working tree based on `f32e086` used an isolated Chrome profile and
the private Voicecore ears service with the CPU `base.en` model. A
generated 16 kHz utterance replaced microphone input. Start before
marking, click twice 1.1 seconds apart and choose Review. The eight
words split into “The blue circle” and “is above the red square.”
Moving the second step kept its five words together. No review was
posted. This tests one utterance and one click interval. It cannot
establish alignment accuracy, hardware behaviour or service privacy.
The room estimates the decoder buffer's start by subtracting inference
and audio durations from receipt time. Transport delay can shift words
across a click. Keep the editable captions alongside the timing evidence
while reviewing the take.

**Verbatim review.** The ears socket can filter hesitations and omit a
whole set of word spans when one confidence is missing. Its decoder
milliseconds and the listener's stream sample offsets have different
origins. For a local review that needs original wording, keep partials
in memory, drain the reader records alongside final hearings and ask
before saving or sending. On discard retire the capture generation before
stopping the reader. The browser room still saves completed phrases
locally. Its provider disclosure and posting controls serve a different
purpose from explicit approval to retain a recording.

For playback, bind the step revision, ID, text digest and generation
before starting the render. Use the voice's own rate. For each edge, add
`floor(milliseconds × rate / 1000)` to the chunk's first sample and the
render's base. A new render starts at zero. Invalidate the generation
before signalling stop and flushing the sink. Rendering or transmitting
the last sample says nothing about when the listener heard it.

**Local walkthrough trial, 14 December 2026.** Can a generated utterance
travel through the public Rust listener and renderer into the pinned
walkthrough without losing word provenance or advancing on delivery?
Run from the repository root with the Voicecore checkout as the argument.

```sh
python3 -IB research/voicecore/run.py /path/to/voicecore
```

The [driver](../research/voicecore/run.py) builds an isolated consumer
offline with the checkout's nightly toolchain, a temporary lock and one
build job. It requires cached dependencies, Clippy and Node 26. It checks
the host dependency graph before building. On macOS arm64 the resolved
Voicecore feature set was empty. The trial used Ops Bench at `f497609`
plus local changes, Voicecore at `fe53069f` plus the uncommitted speech
implementation, rustc nightly `4b6d04e70` and Node 26.13.1. Both working
trees matter. The base commits alone cannot reproduce this result.

The [caller](../research/voicecore/main.rs) fed 131,200 generated samples
through the listener in split blocks. The two final hearings and reader
records agreed on the intervals [331, 102710) and [118469, 131183).
The fixture supplied confidence 0.75. A synthetic voice rendered the two
edited words with punctuation into 640 samples. Only text and timed
metadata crossed the pipe. The [walkthrough check](../research/voicecore/check.ts)
checked eight sample positions, treated estimated punctuation as a whole
chunk, held at sample 639, paused at the question after 640 and ignored
the previous generation on return. The separate [44.1 kHz
case](tests/walk-voice.ts) caught a one-sample delay at a fractional
boundary. The native trial used 16 kHz.

With approval withheld, the caller returned no content on stdout. With
the fixture's explicit approval, changing only the text digest or marking
the second measured word as estimated failed the independent check.

This is an isolated contract test with generated inputs and a simulated
playhead. Browser integration, models, playback hardware, cancellation
during inference and tracing actual file and network activity remain open.

**Identity.** The [lineage example](tests/lineage.ts) distinguishes an
ancestor from an influence, retains alternatives after a split, and
refuses to swap components with incompatible inputs, state or host.
It uses authored declarations. The room's [source lookup](ui/source.ts)
can show possible lines in an archived page. It cannot infer a version
history or prove which expression created a node. Test the next binding
with two identical components from different parents and an edit that
renames only one.

**Practice.** In the [synthetic example](tests/practice.ts), three of
seven messages have usable labels. Direct links recover one and abstain
twice. Intersecting the parent areas of neighbouring tasks gets two
right, including a previously unlabelled task, and one wrong. A later
task makes an earlier choice ambiguous if history leaks into the query.
Check access again before projecting counts. Keep the close, week and
later reflections distinct. This is a counterexample to accepting a
plausible suggestion automatically. It estimates no production accuracy.
There was no training or use of real communications as examples.

The next protocol test should disconnect after delivery but before an
answer, revoke the original evidence, then reconnect. The consumer
must reconcile without showing inaccessible content or sending again.
Only a separately authorised, explicitly addressed request can start a
fork. A new run needs its own ID and a link to the evidence it used.

## Review against the original discussion · 14 December

The [capability index](CAPABILITIES.md) reconciles the requests with
the room, independent studies and remaining work. Start with
[the quick toolbar and full panel](CAPABILITIES.md#toolbar-and-panel).
The first dismissal check held the pointer still. Moving it one pixel
along the edge reopened the panel. The [browser regression](tests/live.mjs)
now checks both the nudge and an intentional return from the design.
