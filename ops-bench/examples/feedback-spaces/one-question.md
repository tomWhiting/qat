# What did I just agree to?

*Design exercise · 15 December 2026 · [Feedback plan](../../FEEDBACK.md) · [Review evidence](review-c.md)*

A reviewer pauses a walkthrough. The pointer was over Review. Without
moving, they click and lose the take. Another person asks a question in a
message.

> Should Pause keep Finish in the same place?

I type “Yes, even when the last words arrive” and select “even when” backwards.
I follow the mark into the recording controls. While I am there the author
asks a different question.

> Is the new capture strip ready to ship?

**My evidence may help answer both. My yes belongs to the first.**
The second asks about more than position. It includes whether an accidental
discard is recoverable, whether the mic needs a deliberate start and
whether my words survive. Returning to a different question with the same
Send button could repeat the original mistake.

## What space tells me

The same observation has several jobs. Try these distances in either
direction, by keyboard or an ordinary link as well as by zooming.
The names below describe this example. A different inquiry can group
the same evidence differently.

| Where I am | What I am looking at | What I can do |
|---|---|---|
| Project | A decision about readiness. One unresolved loss of work may outweigh six passing suites. | Open the exception directly. Ask which claims need another look. |
| Walkthrough | A sequence of intentional actions. The pause is where the next action changes. | Replay the change without discarding anything. Keep the surrounding steps recognisable. |
| Control | One position beside the words I was recording. It held Review, then Discard. | Compare before and after at the same point. Ask whether the change is confined to one width. |
| Input | The observed pointer location, Escape and the next activation. | Check which control actually received the click. Follow that event out to other claims it challenges. |

On the way in, keep a recognisable landmark as the station grows into its
own working surface. On the way out, let a finding change the overview.
A single lost take can change “six checks pass” into “safe interruption
still undecided”. Counting the reports is a poor substitute for explaining
the exception. A pin on a particular step and the control under discussion
can have different identities. Preserve both. If the control moves or
vanishes, keep the original observation and say what can still be found.

An address, a question, a private editing position and permission to answer
can change independently. [Disco and Groove](../../WORKSPACE.md#disco-and-groove)
makes the distinction practical. This observation belongs to both capture
and accessibility. The reader can return along the path they actually took.

## Try the smallest existing pieces first

- **Ordinary feedback.** Point, write and return in the product, even with
  the map closed and Disco disconnected. Keep the draft and its exact
  subject private. Sharing is a separate action with a named destination.
- **A shared decision.** The Liminal `withmessage` example gives each
  participant an inbox reference to one question. Reading by key yields the
  wording, answers and current actions for that caller. The Lua D service
  checks an answer when it arrives. A reply in words need not cast a vote.
  Its documented operations include no in-place question edit. Use two
  ordinary questions with different keys for this exercise. Creating the
  second does not close the first. A relationship between them is a
  proposed presentation here, not an existing revision feature.
- **A view when useful.** One reader might see a short sentence and
  choices, another might follow a link into the evidence, and an agent
  might read the same answer as data. A service may offer a view. The
  message remains useful without that view. Check availability on return.
  A place on a map or a copied reference grants no additional access.
- **An ending.** Closing the view, ending answers, forgetting a private
  draft and retiring a shared record are separate decisions. Say which
  happened. Distinguish an explicit end from a failed read. The current
  question example keeps closed questions readable. A short-lived review
  with a different retention policy is a design option, not a promise
  of automatic deletion.

## Two deliveries that should look different

Keep the same draft and vary the order of events. An authorised reader
should be able to tell the outcomes apart from the question and answer
records. No real invitations are needed for a rehearsal.

| Sequence | Required outcome |
|---|---|
| Answer the first question. Lose the receipt. The author closes it and asks the second. Retry the identical attempt on the original key. | The original answer is there once. A retry can confirm it. The second question has no approval from this reviewer. |
| Close the first question just before its first attempted answer. Ask the second. Try the old action. | No answer was accepted. Explain the refusal at the draft and keep the words available. Do not offer them as an answer to the new question without an explicit choice. |
| Both stay open. Inspect the second, return to the first and answer deliberately. | Both wordings are findable. The private draft, backward selection, place and focus return. Only the first receives the answer. |
| Keep the item in view but lose the right to answer. | A stale action cannot submit. Show only what is still permitted. Retaining private work must respect the host's access policy. |

### One check against the existing behaviour

An offline probe ran the first two orders against the pure functions in
`stack/liminal/services/withmessage/steps.luau` (SHA-256
`7067de3c043825e1ad0afb553003f7862d308ee81eb6fe31eae585e6993d592d`).
Use a fresh state per order. Call `ask` twice with the same author,
recipient and Yes/No choices, distinct request IDs and the two wordings
above. Close the first before opening the second. Read both as the recipient
after the attempted answer. Use the same answer ID, choice and words
throughout each order.

| First answer on the original key | Next attempt | Answers on first / second | Result observed |
|---|---|---|---|
| Accepted before close, receipt ignored | Retry on original key after close | 1 / 0 | Original key confirmed |
| No earlier attempt | Submit on original key after close | 0 / 0 | Closed, still readable |
| Accepted before close, receipt ignored | Deliberately substitute the second key | 1 / 1 | The check for zero on the second question failed as intended |

The first two checks exited 0. The deliberately wrong caller exited 1.
The service received a valid answer to another question in that last
case. A send identity is scoped to a question and caller. Keep the
question key with the attempt and check the receipt against that original
destination even after navigation. This exercise establishes the cost of
misaddressing. It does not show that an existing client makes that error.

## Where the pieces could meet

The [A2UI project](https://github.com/a2ui-project/a2ui) offers a useful
way to [describe a surface](https://a2ui.org/concepts/overview/) with
catalogued components, bound data and [named actions](https://a2ui.org/concepts/actions-and-functions/).
The host can draw a choice or field in its own visual language. The
important test here is whether an answer still means the same thing when
the original surface is gone. No dependency or protocol change is proposed.

Check the existing `ablative-mono/ui` catalogue, semantic tokens, combobox,
badge and dynamic toolbar before making a second set. Trial one use in a
message and one in a full editor. [Ranking](../../ui/match.ts) can operate
on either set of labels. The room's [picker](../../ui/choices.ts) also
clears input, moves focus, assumes element wording and selects the first
match on Enter. A recipient field may permit an unlisted name. Test that
difference before sharing the control.

A useful shared part from the watch study is the single interpretation
behind a mark, visible words and accessible name. An unchanged reading,
no new reading, an explicit end and a failed read convey different things.
Apply the same discipline to listening, tentative words, a deliberate
pause and an interrupted mic. A quiet waveform alone cannot tell them apart.

**Evidence boundary.** The moving target is an observed room case (C2).
The Liminal question operations and catalogue were checked in source in
the sibling checkout. The question and watch design studies used simulated
stations. No live exchange or end-to-end question revision was exercised
for this note. A useful next decision is whether a person answering from
an inbox can follow the specific exception and return without opening a
second workspace.
