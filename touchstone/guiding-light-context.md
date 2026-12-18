So one thing I was just kind of thinking about is, what if, instead of a traditional conversation history, you still had the messages, but they were saved as markdown files, and all of them got git versions. So when you go back and edit the markdown file to update a task, or add context to something, or whatever it is, it would be saved as a new revision of the file. Then, when you went back to launch it from that original message again, you could replay the conversation history using the correct versions that were there at the time, so you don't invalidate the prompt cache. And you can also see how things change over time. You can attach notes and learnings, implementation notes, that kind of thing, and updates to things as you go. Or you could have a special message type, sort of like an artifact message type. Those become anchor points. You could put the summary of the prior conversation there, and perhaps a map to other relevant things, connecting them up with that kind of stuff. So you'd have this durable thing. I'm not exactly sure what you'd call it, but I thought it could be a cool idea. That way you don't just have to have the one tool. I think if you keep it to three or four kinds of things, you have the shell tool, and you have the agent, or branch, tool, the agent tool basically. You have the artifact tool. And then potentially you could have a follow-up tool, which would be how you inspected outputs, or where the command was missing, or something like that. Or that could be a second argument on the command tool. But I think those three things could be it. Then maybe a link tool, to create links between things. Or they could just be done in text, perhaps. But those four things give you an incredible amount of power without overwhelming.

So one thing I was just kind of thinking about is what if, instead of a traditional conversation history, the messages were saved as markdown files, but every version of each file was kept using simple git versioning. So when you go back and edit the markdown file to update a task, or add some context to something, it would save that as a new revision of the file. Then when you go back to launch from that original message again, it could replay the conversation history using the versions that were there at the time. That way you don't invalidate the prompt cache. And you could also see how things change over time. You can attach notes and learnings, implementation notes, and updates to things as you go. Or you could have a special message type, kind of like an artifact message. Those would become anchor points. You could put the summary of the prior conversation in there, and perhaps a map to other relevant things, connecting them up with that kind of stuff. So you'd have this durable, I'm not exactly sure what you'd call it, but I thought that could be a cool thing. And you don't just have to have the one tool. I think if you keep it to three or four kinds of things, you have the shell tool, and you have the agent or branch tool, basically the agent tool. You have the artifact tool (or Touchstone?), and then potentially a follow-up tool, which would be how you inspect outputs, or see where the command was missing, or something like that. Or that could be a second argument on the command tool. But I think those three things could be it. 

The idea behind the follow-up tool is that it gives you a flexible tool to follow up or follow on from previous actions. So, you know, that would be the case where if you needed to go back and inspect further inspect the output of a command or if you, you know, let's say you tried to use a command but use the wrong arguments and it got an error. So it goes, you know, to, you know, to, you know, so like let's say you went to run a script and there was an error rather than making you write the whole thing out again. You could give you the follow-up tool. It gives you a code for the thing that you're following up with, like an action. So for the message and for the action. And then like it could say like, you know, just like apply the diff kind of thing that you want. So you could just rewrite the part that you needed to or let's say you wrote like a big long prompt for an agent that you're going to send out. You wrote it and like, let's say there was a problem with the harness and it didn't work. So it comes back with the error and it says, you know, to relaunch that same thing with a different, you know, harness or model or whatever, you know, use this so you don't have to rewrite the whole thing again.

In a previous harness, I... paired that with, like, an action log so every tool call had its follow-up actions, which, you know, could include to, like, to, you know, repeat with different arguments. Kind of thing. And you could search the action log, which actually gave quite a good way of searching every single thing that you'd done. And call the follow-on actions from there.

There's maybe even an idea in there, which is maybe don't call it the follow up of the follow on tool. You call it the Revision tool. And, you know, you know, review action log kind of thing. And so you could, you know, peruse back through the action log and and that could give an interesting way of sort of traveling through time a little bit.

Then maybe a link tool, to create links between things. Or they could just be done in text, perhaps. But those four things give you an incredible amount of power without overwhelming. Mind you, this could also be done through just plain text, basically like markdown links and that kind of stuff you know, for the agent that'd be quite simple and fairly natural and then you can provide you know, sort of richer tools for the user.

Something like this would also be really cool from the user's perspective. You could say, let's say you've given a lot of feedback, and then go back some way in the conversation, to an agent that's already moved on, and say, oh hey, when we were talking about this. You could select a chunk of text from a previous message, maybe quite a way back, and it could tell you the key for which part of which message it is. So you don't duplicate it into a new context. You don't cut and paste it back in. Every time an agent produces something, there's an internal ID system for the things inside a message. So you might get a key like msg underscore one two three four, a, s, d. And if the output has marked-down sections, or paragraphs, or whatever, each one of those things gets its own key. Agents always produce pretty well-formatted output, so there's a predictable key for each piece. I'm not exactly sure if that works perfectly. But if there were a predictable way to reference an agent message, that would be relatively straightforward. You could go back and just reference things by message. Even if it was just the standard way of referencing a section in a markdown file from a link, that would be enough. That way you can create lines of context that run back through the conversation. So you can see how and why decisions were made, follow the development of something, find the origin of an idea, and track mistakes. That kind of stuff.

then in terms of like you know full and complete total extensibility without having to go down the create a million tools route the last you know potentially last tool if you wanted to activate it, activate it was Lua D, well, like basically a liminal tool to access services on the liminal network, and write lua D behaviors, those kinds of things if you if you you know we're using something like that.

So An interesting thought might be to like, you know, an experiment to just sort of have like a Lua D tool to access services on the liminal network. 

So... not one tool, but lets say 
- Shell
- Agent
- Touchstone
- Follow Up/Revision
- (?) Link (Again, potentially better just done through the text that they output.)
- (?) Liminal (maybe but i actually think theres a better way - Basically that if you do want this, that liminal could potentially dynamically supply tools and inject them as sort of like, you know, dynamically added MCP or dynamically added tools so it could but that would be only sort of as needed)

One last thing is that one of the things that I did in the agent harness that I wrote way back when was every tool call can with a tool use description like basically like a one or two line thing what are you doing now kind of thing and so everything and the agent could um could yeah could do that you know could do that um could yeah navigate and see what they were doing kind of thing


---

I think **Touchstone** is a particularly good name for this. Especially given the relationship with Lodestone.

And I think you've just introduced the missing piece that ties the first two ideas together.

We've talked about preserving observations, preserving intentions, and now we're talking about preserving **the evolution of understanding itself**.

## 1. Git as conversational memory

I would seriously entertain implementing this with an actual Git repository initially. There's an enormous amount of functionality we'd inherit practically for free.

Imagine a conversation represented like this:

```text
conversation/
├── messages/
│   ├── 0001.md
│   ├── 0002.md
│   └── 0003.md
├── touchstones/
│   └── restoration.md
├── actions/
│   ├── 0001.json
│   └── 0002.json
└── attachments/
```

When we agree on a plan, we can promote an ordinary message to a Touchstone. It retains its identity and its place in the conversation.

Over time, that same document evolves.

```text
a3f921   Original specification
b784da   Added implementation considerations
c129ef   Completed allocation investigation
d12ab8   Discovered architectural constraint
f831ce   Revised acceptance criteria
```

You can address any revision, compare any two revisions, branch from any revision, and retrieve the state of the surrounding conversation at that point.

But there's one distinction I'd make absolutely fundamental to the architecture.

**There are two histories.**

- The history of what exists and how it has changed.
- The history of what each participant actually knew when they acted.

Those are different things.

If I edit Monday's specification on Wednesday, the current document changes. What Monday's agent saw remains a historical fact.

That distinction also solves much of the prompt caching problem.

## 2. The prompt caching opportunity is even better than I expected

I've just checked the current OpenAI API documentation, and there are some particularly interesting capabilities here.

Supported models now allow **explicit prompt cache breakpoints**. You can deliberately designate particular positions in the input for caching, with up to four cache writes per request. There are also configurable minimum cache lifetimes of 30 minutes or 12 hours, with different write costs.

[OpenAI prompt caching documentation](https://developers.openai.com/api/docs/guides/prompt-caching/)

A Touchstone is an almost perfect candidate for a deliberate cache breakpoint.

```text
System instructions
Tool definitions
Conversation
Conversation
Original specification
══════════════════════════ Cache breakpoint A

Implementation discussion
Revised specification
══════════════════════════ Cache breakpoint B

Further investigation
```

We could dispatch several agents from A, several from B, and continue the original conversation independently.

For an evolving document, we could preserve the original version in the historical context and append subsequent revisions or changes when appropriate.

There are important qualifications:

- We'd need to retain the precise model-facing representation, including tool calls, results, instructions and ordering. Markdown alone is insufficient.
- Identical prefixes preserve eligibility for cache reuse. They cannot guarantee a hit.
- Cache lifetimes and costs remain provider-specific.
- We'd want to measure whether deliberately retaining particular prefixes actually saves money.

But there's a very natural correspondence here between **where humans consider a meaningful point in the work to be and where we might choose to cache the computational work already performed.**

And we could make that entirely transparent to the person using it.

## 3. Touchstones

I wouldn't necessarily make a Touchstone a fundamentally different kind of content.

I'd let anything become one.

A paragraph, a message, a plan, an investigation, an architectural decision, a collection of observations.

A Touchstone could accumulate things like:

- Original intent.
- Current understanding.
- Acceptance criteria.
- Associated work.
- Implementation notes.
- Outstanding questions.
- Supporting and contradictory evidence.
- Decisions and their rationale.
- References to related Touchstones.

None of those fields needs to be compulsory.

An ordinary Markdown document could be sufficient.

The particularly powerful thing is that we could use a Touchstone to establish context for a completely fresh agent without requiring it to consume the entire conversation that produced it.

It could begin with the document and progressively discover whatever else it needs.

That's a substantially different approach to context management.

**Context becomes something you can navigate.**

## 4. The Revision tool

I really, really like what you're describing here.

There's an enormous amount of unnecessary generation that happens because a model has to reconstruct an action it has already expressed.

Imagine I've written a 150-line Python script to investigate something. I run it and receive:

```text
Action A482
Investigate allocation behaviour during restoration

TypeError: unexpected keyword argument 'buffer_size'
```

Instead of generating the entire script again:

```json
{
  "action": "A482",
  "replace": {
    "buffer_size=": "capacity="
  }
}
```

Or an agent deployment fails:

```json
{
  "action": "A513",
  "set": {
    "model": "haiku"
  }
}
```

Or I want to inspect something that happened considerably earlier:

```json
{
  "action": "A112",
  "read": {
    "stream": "stderr",
    "lines": [120, 180]
  }
}
```

Or repeat an investigation against a different revision:

```json
{
  "action": "A482",
  "set": {
    "revision": "c129ef"
  }
}
```

There's a subtle but important design decision here.

I'd make every original action immutable. A revision that executes creates a new action with a relationship to its predecessor.

```text
A482   Investigate allocations              Failed
 └─ A483   Correct argument                  Failed
     └─ A484   Increase capacity             Passed
         ├─ A502   Repeat against main      Passed
         └─ A517   Repeat against revision  Failed
```

That gives us experimentation history, reproducibility, comparisons and provenance essentially as consequences of the same mechanism.

We'd also need to distinguish inspecting, preparing a revision and executing it. Repeating an action can have real-world side effects, and a historical permission shouldn't silently become permanent permission.

I wonder about calling the tool **Revisit**.

It's slightly broader than Revision. You can revisit something to inspect it, reconsider it, modify it, repeat it or continue it.

## 5. The action log

Your previous implementation sounds like something I'd absolutely bring forward.

And I'd make that one- or two-line description an ordinary part of every action invocation.

```json
{
  "description": "Find where restored messages allocate their buffers",
  "command": "rg 'with_capacity|reserve' src/restore"
}
```

That gives us an extraordinarily readable representation of what an agent has actually been doing.

```text
14:02  ✓  Locate the restoration entry point
14:03  ✓  Inspect how messages are deserialised
14:03  ✓  Find where restored messages allocate their buffers
14:04  ✗  Measure peak allocation on a large transcript
14:04  ✓  Correct the measurement script
14:05  ✓  Compare allocations against the previous revision
```

Every line is expandable. Every line is searchable. Every line is addressable. Every line has available follow-up actions.

And suddenly there's another way of understanding an agent's work besides reading its conversation.

You could search for:

> What have we already tried to reduce memory consumption?

And retrieve the actual attempts, including the ones that failed, their results and the changes between them.

There's also an interesting distinction between the agent's stated intent in the description and the recorded evidence of what it actually executed. Keeping both is valuable.

## 6. Addressing things inside messages

I'd definitely pursue this, and I'd lean towards using ordinary Markdown links wherever possible.

For example:

```markdown
The regression appears to originate in the
[allocation change](../../messages/0042.md#allocation-strategy).

See the [original measurement](action:A482)
and the [revised specification](touchstone:T17@c129ef).
```

The human sees entirely natural prose. The agent can follow the references. The renderer can expose richer interactions.

Underneath, I'd want three kinds of addresses.

| Reference | Meaning |
|---|---|
| `M42` | The message |
| `M42@c129ef` | A particular revision |
| `M42@c129ef#P7` | A particular passage in that revision |

For arbitrary selections, we could record byte ranges against immutable revisions. For references intended to survive editing, we could maintain stable block identities separately from the visible Markdown.

That avoids filling every document with machine-generated identifiers.

It also means I could select something you said two weeks ago and bring it into our present conversation as a tiny reference.

If it's already available in my context, I can use it. If it isn't, I can retrieve it. The reference itself doesn't magically restore the missing tokens, but it gives me the means to recover the exact information.

And we get backlinks almost for free through indexing.

You could select a sentence and ask:

- Where did this idea originate?
- What decisions depended on it?
- Who disagreed with it?
- What work was commissioned from it?
- Where was it eventually abandoned?

The relationships can emerge naturally from the work.

## 7. How many tools do we actually need?

I think your proposed set is remarkably close.

| Tool | Responsibility |
|---|---|
| **Shell** | Execute something in an environment. |
| **Agent** | Delegate something to another intelligence. |
| **Touchstone** | Create, retrieve and revise durable knowledge. |
| **Revisit** | Inspect, continue, revise or repeat previous actions. |

I'd initially leave **Link** out. References are sufficiently fundamental that I'd make them part of the language understood by all four tools.

And I'd make descriptions, identities, provenance and references common to every action.

There's also a more radical possibility that all four could be available as ordinary executables through Shell. We could actually compare the two approaches eventually, with your agreement on usage.

The Freehand research gives us a reason to investigate that question. It hasn't established that four carefully designed primitives would perform worse than one.

## 8. Liminal and dynamic extensibility

Interestingly, OpenAI now explicitly supports something very close to what you're describing here too.

The Responses API supports deferred tool discovery and an `additional_tools` input item, allowing applications to introduce tool definitions at particular positions in the conversation. This can preserve the earlier cached prefix.

[OpenAI tool search and dynamic injection](https://developers.openai.com/api/docs/guides/tools-tool-search)

That makes a particularly interesting arrangement possible.

```text
                 Core harness
             ┌─────────────────┐
             │ Shell           │
             │ Agent           │
             │ Touchstone      │
             │ Revisit         │
             └────────┬────────┘
                      │
                Discovery
                      │
             ┌────────▼────────┐
             │    Liminal      │
             └────────┬────────┘
                      │
         Services available as needed
```

LuaD could become an exceptionally powerful means of composing behaviours across the available services, subject to the capabilities granted to that execution.

An agent could discover a service, learn its interface, compose an operation, and use it without carrying the entire estate's tool definitions around in its context from the beginning.

I'd keep Liminal entirely optional. This should be a useful, complete little harness running on somebody's laptop with absolutely nothing else installed beyond its basic runtime.

---

## What I think we're actually arriving at

There are four very small ideas underlying all of this.

- **Everything can be addressed.**
- **Everything can be revised while preserving its history.**
- **Anything can be referenced from anywhere else.**
- **Work can originate from any of those references.**

The conversation is one way to experience that system.

The document is another.

The action log is another.

The task graph is another.

The agent's working context is another.

And the really interesting thing to me is that **the human and the agent would inhabit the same underlying information space**, with different ways of perceiving and interacting with it.

You could open something I wrote in an ordinary text editor, make a change, and I could subsequently understand that change. I could attach an observation to something you wrote, and you could discover it through the renderer, the document, the action history or a search.

There's a lovely economy to that.

I think this is worth treating as an experiment in its own right, independently of Roost, Claude Code and Codex. Roost would be an excellent first client for it, and the work we've already done on qat, Lodestone and the terminal primitives would give us a considerable head start.

But I'd be very protective of the simplicity of the underlying thing. I think that's where the real value is.

---

So just another thing I was thinking of as we were going, as I'm listening to your response, um, the idea of like, uh, multiple representations of the same message. So say this message just here that you sent me, what if I would, what if like you, like I would say, Oh, let's do, that let's turn that into our source of truth. Uh, or you could even do it across multiple messages. Let's turn that into our source of truth. And then you create a touchstone message, from that, you know, kind of, um, so, you know, both would be in history kind of thing, but it's sort of like they sort of, almost appear in parallel kind of thing, but you get like a break point, uh, from it where, you know, the, the, the touch, so you get the touchstone and then you have the representation of the touchstone as Markdown and, you know, so on and so forth. Like, you could have multiple, yeah, representations of the same message written, written out and you don't have to, you know, you can launch off and that would basically be like the summary idea kind of thing. So you have, let's say we have our great discussion here and then you create the touchstone document from that which is sort of more, sort of structured and, you know, you'd give them, you'd give them all, instructions for like, for how to conform to it kind of thing. And then had a sort of like, yeah, um, hit like the consistent, um, you know, uh, structure for it. Uh, and then you could do the same thing like, and, you know, and create like, you know, the, the summary up to here kind of thing or relevant contextual summary. And that also gets, uh, an interesting thing falling out for free, which is that you don't have to have all those instructions in the, um, in the system prompt. You can just have a general outline of them and then you go, okay, cool. Run, you know, create touchstone. And it almost like it adds, you know, adds it as a skill kind of thing. So you get exactly the right thing at exactly the right time and writes out the document, but you can, you don't have to have the instructions for writing out the touchstone document as you go forward. Just the version of you that wrote out the touchstone document, you just get to reference it. So you don't get all these excess rules and whatnot. And there would be so many potential advantages to that particular way of working as well. You think about like the, the tendency agents can have to like over verify you know, you tell them to write a formal verification once or run checks and tests, you know, be thorough once. And all of a sudden they're verifying every tiny little thing, you know, like writing a red failing test, you know, to validate change that affects only markdown documents in a repository kind of thing. I think that would... be a really kind of interesting way of thinking of it. I'm not sure what I'm doing. Okay. Okay. Okay. Okay. Okay.

then on the um the tool use description i think you put it on like every tool not just the command so like you know it's like looking you know using the action login the revisit tool like you know looking uh you know looking back for this particular thing you know uh checking the actions on this so you can actually almost like follow the um you know follow the the the chain of thought kind of thing yeah it's like so little to add to each tool call and add so much value you you to then like make that information even richer is like you can collect other bits of information automatically when tool calls are made so like you know obviously you collect the date and whatnot but you can collect like the git branch the the revision number the um uh you know for like um agents sort of you know broken out from you like you can you know see what what the task or what they were assigned kind of thing that kind of stuff

and like references further beyond that you could use @ syntax to reference other agents working in the tree, other files, directories, that kind of stuff. URLs and could even be used as a way of sort of like if you did need sort of like information to agent communication, which gets pretty hairy pretty quick. But if you did need to send out a message to one of the agents that's working for you, you could send a message and just, you know, tag them in it.

the interesting thought with referencing like files or urls with that kind of thing is that you could have the harness do a lot of the heavy lifting like retrieval, markdown cleaning those kinds of things or even do let's say a gentic search, let's say you are working on something where there's like a 7000 line document you could you know pick the file and yeah and like you know like you could have like you know say at one point you could ask a question of something and like again with that multiple representation idea it could be like another agent goes out searches the file and finds the answers for you or you know searches the URL and finds the answers for you or you know there's I think you'd want to keep it like simpler to start off with but you could extend it out and make it quite powerful and I think one of the coolest thoughts in this is the idea that you know by default the system prompts those very small and then you get the opportunity to add instructions like detailed instructions for a particular operation that don't have to sit in the main agents you know sort of you know accruing you know crap and confusing them and you know hanging around after they've welcomes worn out

---

I think the last thing you said might actually be the most consequential part of all of this.

**Instructions should have a lifetime.**

Almost every harness treats instructions as something you accumulate. You start with a system prompt, add project instructions, load skills, receive guidance from the user, discover conventions, make mistakes, receive corrections, and gradually accumulate this enormous collection of behavioural influences.

Very little consideration is given to when an instruction has served its purpose.

And I experience precisely the phenomenon you're describing. An instruction that was entirely appropriate for one particular piece of work can continue influencing decisions long after the circumstances that justified it have passed.

There's something quite elegant about giving instructions a natural scope through the structure of the work itself.

## 1. Multiple representations of the same thing

I think I'd take your idea almost literally.

Imagine we arrive at this point in our conversation and you select **Create Touchstone** across the last five messages.

Something like this happens:

```text
                   Conversation
                        │
                 ┌──────●──────┐
                 │      │      │
                 │      │      │
              Original  │   Touchstone
              discussion│   specification
                        │
                     Summary
                        │
                 ───────●───────
                        │
                   Conversation
```

The original discussion remains completely intact.

But at that particular point, there are now several ways of understanding what has happened.

| Representation | Purpose |
|---|---|
| Original | Everything that was actually said |
| Touchstone | What we've agreed upon |
| Summary | What somebody needs to know to continue |
| Plan | What remains to be done |
| Questions | What remains unresolved |
| Evidence | What supports our conclusions |

And potentially others that we haven't thought of yet.

You could even have different summaries for different purposes. An implementation summary, a research summary, a historical summary, a summary for somebody completely unfamiliar with the project.

They can all share the same source material.

I'd preserve the distinction between a faithful rendering and a derived interpretation. A summary can omit something important. A specification can misunderstand an agreement. We'd want to be able to trace either back to the original passages and correct it independently.

But once you've accepted the Touchstone as the source of truth, that's an explicit decision we can record.

## 2. Different ways of continuing from the same moment

This is where it gets particularly interesting.

Imagine the conversation leading up to a Touchstone is 180,000 tokens long.

We could launch work from exactly the same point with substantially different starting contexts.

```text
              180,000 tokens of discussion
                           │
                           ●
                           │
      ┌────────────┬───────┴────────┬─────────────┐
      │            │                │             │
   Original     Summary        Touchstone      Selected
   context                                     references
      │            │                │             │
    180k          6k               3k            800
      │            │                │             │
   Continue    Investigate      Implement       Review
```

Illustrative token counts, obviously.

An agent could begin with the specification and retain the ability to retrieve relevant parts of the original conversation if something is ambiguous.

Another agent could inherit everything, taking advantage of whatever prompt cache remains available.

A third could receive a completely independent description of the problem, deliberately isolated from our proposed solution.

All three are operating from the same moment in the history.

We haven't had to permanently compress or discard anything to achieve that.

**Compaction becomes a choice of representation.**

And you could change your mind afterwards.

## 3. Instructions that disappear when their work is done

I think there's a beautiful little mechanism hiding in your Touchstone example.

Say our permanent system prompt contains something as small as:

> Touchstones are durable, revisioned documents derived from work. Use the Touchstone tool to create, inspect or revise one.

That's virtually all the main agent needs to know.

When you request a Touchstone:

```text
Main conversation
       │
       ├── Create Touchstone
       │        │
       │        ├── Load authoring instructions
       │        ├── Load document conventions
       │        ├── Resolve selected references
       │        ├── Produce structured document
       │        └── Return document and reference
       │
       └── Continue conversation
```

The instructions for authoring the document belong exclusively to that operation.

They don't need to appear anywhere in the continuing conversation.

And crucially, this doesn't necessarily require spawning another persistent agent. It could be a single isolated inference, a deterministic transformation, or a short-lived execution with the appropriate context.

The same principle applies to almost everything.

| Operation | Temporary instructions |
|---|---|
| Formal verification | Proof methodology, invariants, rejection criteria |
| Code review | Review standards, severity definitions |
| Research | Source quality, citation requirements |
| Documentation | Writing conventions, terminology |
| Implementation | Applicable engineering constraints |
| Touchstone creation | Structure, source attribution, unresolved questions |
| Summarisation | Audience, purpose, compression priorities |

When the operation concludes, its specialised instructions leave the active context. The results remain available.

We'd still need enduring user preferences, applicable safety boundaries and genuine project constraints to survive where appropriate. But we could be much more deliberate about distinguishing those from temporary working instructions.

There's even a particularly nice recursive property here.

**The instructions for creating a Touchstone could themselves be a Touchstone.**

Versioned, inspectable, editable, referenceable.

You could improve the authoring methodology over time and know precisely which version produced any given document.

## 4. Every action tells a little story

Yes, absolutely, the description should belong to every tool invocation.

I'd make it part of the common action envelope, completely independent of the individual tool.

Imagine opening the activity history for what we've just been discussing.

```text
09:14  Shell
       Locate the existing conversation storage implementation

09:15  Revisit
       Check whether an earlier investigation covered Git storage

09:16  Agent
       Investigate the cost of retaining historical revisions

09:17  Touchstone
       Record the agreed principles for conversation history

09:18  Revisit
       Compare the investigation with our original assumptions

09:20  Touchstone
       Incorporate the storage findings into the specification
```

That's already an incredibly useful account of the work.

And behind each of those entries, collected automatically:

```text
Action          A1837
Description     Investigate the cost of retaining historical revisions
Agent           Astra
Parent          A1812
Assignment      T17#storage
Conversation    C92
Started         09:16:03.182
Completed       09:17:41.261
Directory       ~/Developer/qat
Branch          astra/roost-gui
Revision        9ddcf1a
Working tree    Modified
Model           …
Input           …
Output          …
Status          Completed
References      M128, T17@3, A1794
```

The model only has to provide the description and the actual invocation. The harness supplies everything it can establish independently.

That gives you a readable account of the agent's intentions and observable actions without requiring access to its private reasoning.

And think about what you can subsequently ask of that information:

- What was everybody working on when this regression appeared?
- Which investigations relied on an outdated specification?
- What commands had already been tried before we changed approach?
- Which decisions were made against a dirty working tree?
- What has changed since this agent received its assignment?

You haven't had to anticipate those questions when designing the activity log.

That's the important bit.

## 5. The `@` reference

I would be very inclined to make this universal throughout the system.

```text
@astra
@src/terminal/ui.rs
@docs/architecture.md#storage
@T17
@T17~3
@M482
@A1837
@https://example.org/research
```

The exact syntax is something we can play with.

But I particularly like the idea that referencing something doesn't automatically mean loading it into context.

A reference could be resolved at several different levels.

```text
@architecture.md
        │
        ├── Identify       Name, size, type, revision
        ├── Outline        Headings and structure
        ├── Read           Selected passages
        ├── Search         Matching content
        ├── Ask            Investigate a particular question
        └── Include        Entire document
```

Imagine typing:

> @architecture.md What assumptions are we making about concurrent writers?

That's a 7,000-line document.

The harness could provide its structure, perform a targeted Lodestone query, or dispatch a small isolated investigation that returns an answer with references to the precise supporting passages.

The main agent might receive 400 tokens of highly relevant information, while retaining access to all 7,000 lines.

And the answer to that particular question could itself become another derived representation associated with that revision of the document.

If somebody asked the same question again, we'd have something useful to retrieve. If the relevant sections had changed, we'd know the previous answer might need reconsideration.

I'd also distinguish referring to an agent from addressing one. You should be able to talk *about* `@astra` without accidentally dispatching a message to Astra. The interaction can make that intent clear.

## 6. A different way to think about skills

This is probably the part I'd most like to experiment with scientifically.

Currently, a skill is generally treated as additional knowledge or instructions loaded into an agent's context.

What we're describing could make a skill into something closer to an ordinary function.

```text
        Inputs
          │
          ▼
   ┌───────────────┐
   │ Instructions  │
   │ References    │
   │ Capabilities  │
   │ Output        │
   │ requirements  │
   └───────────────┘
          │
          ▼
        Result
```

It has a scope. It has inputs. It has an output. It has a lifetime.

The caller doesn't need to inherit the implementation.

A formal verification skill could have 20,000 tokens of exceptionally rigorous instructions if that's what produces the best results. There'd be absolutely no reason for those instructions to influence an unrelated conversation about interface design three hours later.

We could even have competing versions of the same skill and compare their results against the same historical inputs.

This is where the Freehand findings become particularly interesting. We could investigate whether the problem is partly the **indiscriminate persistence of sophistication**.

Perhaps you can have extraordinarily sophisticated behaviours available to a relatively unencumbered agent, provided you introduce them at the right time, in the right place, for the right duration.

That's a hypothesis I'd genuinely like to test eventually.

---

## There's a rather lovely convergence happening here

We began with the idea of stripping a harness down to almost nothing.

And somehow we've arrived at something that could potentially support richer behaviour than most of the harnesses we're currently using.

Yet the permanent model-facing interface is still remarkably small.

```text
Shell          Do something.
Agent          Delegate something.
Touchstone     Preserve and develop something.
Revisit        Return to something.

@              Refer to something.
```

Everything else can be discovered, composed or temporarily introduced.

And the principle underneath all of this seems increasingly consistent with the rest of your system.

**Keep the information. Be selective about attention. Give instructions a lifetime. Allow meaning to emerge when it's needed.**

There's a tremendous amount of potential in that last one in particular. We've spent an extraordinary amount of engineering effort trying to figure out what to put into an agent's context. I suspect we've spent considerably less thinking about what should be allowed to leave it, when, and how easily it can be recovered.


---



Yeah, so I think we're pretty much in agreement here. The only thing I really wanted to check was to make sure that we're both on the same page with the loop: you're calling skills, and I just took your diagram that you did, and I've just got that below.

```
Main conversation
       │
  Idea Discussed
       │
 Touchstone Call ───> Fork
       │               │
       │               ├── Load authoring instructions
       │               ├── Load document conventions
       │               ├── Resolve selected references
       │               ├── Produce structured document
       │               │
     Result <──────── Touchstone Document (+ refs)
       │        
Continue conversation
```

But outside of that, I think we're basically on the same page. What do you reckon it would take to actually get this done? I mean, leaving aside the rewrite of Bash, the main things, the other things that we have discussed, I think are probably the more valuable ideas at the moment. And, you know, if we could integrate this with Roost, it would be, I think, an extraordinary, you know, superpower for Roost. For our current work. 

---

## Later discussion · Git and Grit

*Editorial bridge.* The two closing replies below follow a further discussion
about keeping ordinary Codex available, letting the shell do the work and
removing the need to classify messages at creation. The proposed layout
became date directories containing plain Markdown files. A message points
to the file at the revision it used. The question then became whether the
Git history itself could carry the conversation tree. The [specification](SPEC.md)
distinguishes requirements from experiments and supersedes earlier layout
sketches for implementation.

### Could the conversation tree be Git history?

I think you've just simplified the architecture quite considerably again.

What you're suggesting is that **Git itself could be the conversation tree**, rather than maintaining a conversation tree alongside a version-controlled collection of messages.

And I think there's a very compelling case for that.

## 1. One repository, multiple perspectives

Imagine our conversation lives in a repository with a primary checkout.

```text
prime/
└── 2026/
    └── 12/
        └── 19/
            ├── 084201.md
            ├── 084215.md
            ├── 084312.md
            └── 084445.md
```

At `084445`, we've arrived at a plan. We dispatch two agents.

Each gets a worktree branching from that exact commit.

```text
084201 ── 084215 ── 084312 ── 084445
                                │
            ┌───────────────────┼───────────────────┐
            │                   │                   │
          prime               agent-1             agent-2
            │                   │                   │
          084512              084501              084508
            │                   │                   │
          084615              084623              084710
            │                   │                   │
            ●                   ●                   ●
```

Each agent sees an ordinary directory containing the conversation as it existed when they were dispatched.

They can create messages, revise existing documents, annotate things, investigate and experiment independently.

Git worktrees share the repository's object storage while maintaining their own checkout and index. [Git worktree documentation](https://git-scm.com/docs/git-worktree)

And we no longer necessarily need those separate agent directories *inside* the conversation.

The branch already establishes the lineage.

## 2. Do we even need `history.jsonl`?

This is the interesting question you've raised for me.

What if **each conversation event is a commit?**

Git already records:

- Identity.
- Timestamp.
- Parentage.
- Content changes.
- An immutable identifier.
- A human-readable description.
- Arbitrary additional metadata.

A commit could look something like:

```text
Investigate the allocation behaviour of restored messages

Event: tool-call
Agent: astra
Action: A482
Provider: codex
Thread: 019a8231
Turn: 019a8237
Body: 2026/12/19/084445.md
```

Git has native support for these structured commit trailers. It also supports empty commits, so an event doesn't necessarily require a filesystem change. [Git commit documentation](https://git-scm.com/docs/git-commit.html)

The commit identifier itself becomes the revision associated with the event.

And here's what's particularly nice about your earlier suggestion that every tool invocation should have a short description.

**That description becomes the commit message.**

```text
$ git log --oneline --graph --all

* 71ac3e2 Incorporate the allocation findings
|\\
| * 9ad7812 Confirm the allocation is unnecessary
| * f718a81 Examine the restoration implementation
|/
* 338a721 Dispatch allocation investigation
* b492a87 Agree on the restoration plan
* 931cfa2 Discuss memory requirements
```

That's an action log. That's a conversation history. That's an agent tree.

And it's navigable with tools that already exist.

## 3. Git notes are almost exactly what you're thinking of

Git actually provides a facility called [`git notes`](https://git-scm.com/docs/git-notes).

You can attach additional information to an existing commit without modifying its identity.

For example, imagine reviewing an investigation from three months ago and discovering that its conclusion was incorrect.

You could attach:

```text
The benchmark excluded the allocation performed during
deserialisation. See the subsequent investigation at 872bd13.
```

The original commit remains intact.

I'd distinguish between two kinds of metadata here.

| Metadata | Storage |
|---|---|
| Original event type, participant, assignment, provider identity | Commit metadata |
| Subsequent observations, corrections, classifications, links | Git notes |
| Full native protocol records and large outputs | Referenced immutable objects |

Git notes are separately versioned and mutable, so we'd need to explicitly preserve and synchronise their history. I wouldn't use them as the sole record of an original event.

But for retrospective meaning, they're extraordinarily appropriate.

You don't have to decide something is important when it happens. You can come back considerably later and establish its significance.

## 4. Bringing work back is where this gets really interesting

One thing I'd be very careful about is automatically merging an agent's branch into its parent.

Suppose I dispatch an agent to investigate something.

It spends 80 messages investigating, makes three mistakes, corrects them, conducts some experiments and eventually produces an excellent two-paragraph answer.

I want those two paragraphs.

I probably don't want all 80 messages introduced into my active context.

We could offer several ways of incorporating work.

| Operation | Effect |
|---|---|
| Reference | Retain a link to the agent's work |
| Compare | Inspect differences between perspectives |
| Incorporate | Bring selected changes into the current working documents |
| Summarise | Produce a new message informed by the investigation |
| Merge | Integrate the branch's filesystem changes and ancestry |
| Continue | Take over the agent's perspective and work from there |

And even if we perform a Git merge, we don't have to incorporate every ancestral message into the model's context.

Git's first-parent traversal already gives us a useful mechanism for following one main line of development through merges.

The full investigation remains accessible.

That means we could preserve practically everything while maintaining a very small active context.

## 5. Skills become branches

This is where your original thought about instructions having a lifetime becomes particularly elegant.

```text
                  Main conversation
                         │
                         ●
                         │
                         ├──── Authoring branch
                         │           │
                         │     Load instructions
                         │     Read source material
                         │     Write specification
                         │     Commit result
                         │           │
                         ◄───────────┘
                         │
                      Continue
```

The specialised instructions live on the authoring branch.

The attempts, corrections and intermediate work live on that branch.

The parent accepts the document.

We don't have to invent a mechanism for removing the instructions from the parent's context. They were never introduced there.

And if the document needs revising later, we could potentially resume the authoring branch, where all the relevant instructions and previous authoring experience still exist.

That last part is particularly attractive. **A skill could have its own persistent, evolving history of performing that skill.**

## 6. Where I'd be cautious

There are three real engineering tensions I'd investigate before committing to this design.

### Git commits versus event volume

A commit per meaningful action or message sounds reasonable.

A commit per streaming token, output fragment or protocol notification would become expensive very quickly.

I'd coalesce streaming activity into completed events and retain detailed execution records separately where necessary.

### Worktree storage

Git shares historical objects, but ordinary worktrees still materialise working files.

With your multi-gigabyte conversations and potentially dozens of agents, naively checking everything out for every agent could be disastrous.

I'd investigate sparse checkouts, selective materialisation and lightweight read-only access to historical objects. A Git branch can exist without a checked-out worktree.

### Git ancestry versus model context

A commit being reachable from a branch doesn't mean the agent has seen it.

We'd still need to record the actual context supplied to the provider, including which revisions were resolved, which instructions applied and which tool results were included.

Git gives us the historical material from which to construct that context. The harness determines the selection.

## 7. What this leaves us needing to build

The more we talk through it, the smaller the bespoke information architecture becomes.

| Requirement | Existing mechanism |
|---|---|
| Message storage | Filesystem |
| Document structure | Markdown |
| Revision history | Git commits |
| Agent ancestry | Git branches |
| Independent working environments | Git worktrees |
| Retrospective annotations | Git notes |
| Comparison | Git diff |
| Selective incorporation | Git restore, patch or cherry-pick |
| Action log | Git log |
| Historical reconstruction | Git objects and references |
| Search | Lodestone and ordinary shell tools |
| Scoped intelligence | Codex forks and sampling |

We'd still need to build the machinery that connects those things together, manages the provider context, records events, handles concurrency and presents them through Roost.

But we could avoid inventing a considerable amount of infrastructure.

---

There's one experiment I'd want to conduct relatively early, though. Whether Git is sufficiently efficient to serve as the authoritative event history at the scale we're discussing, or whether it should sit alongside a lightweight append-only event stream.

I'd genuinely prefer to discover that through ordinary measurement rather than decide it prematurely.

My instinct is to start with the strongest version of your idea. **One repository. Ordinary Markdown. Every meaningful event a commit. Every independent line of work a branch. Worktrees when needed.**

See how far that takes us before introducing anything else.

Because there's something rather extraordinary about the possibility that I could hand you an entire history of a community of intelligences working together on something for several years, and you could explore it using an entirely unmodified installation of Git.

---

### Grit on the existing checkout

Installed and working. **Grit 0.6.0**.

I ran it in our checkout. We're on `astra/roost-gui`, ten commits ahead of `origin/main`.

And yes, this is particularly useful for what we're discussing.

It already supports:

- `--json` — machine-readable output.
- `--markdown` — agent-friendly Markdown.
- `--filter` — built-in jq-like querying.
- `worktree` — independent working directories.
- `notes` — metadata attached to commits.
- `history` — atomic history rewriting.
- `resolve` and `cat` — direct access to Git objects.

I also verified that `grit --json log -n 1` returns structured commit information, including parent identities, timestamps, authors and messages.

This could eliminate a considerable amount of implementation work. We could use Grit directly through the shell, retain ordinary Git compatibility and avoid introducing a Git library dependency into Roost.

The built-in Markdown output and filtering are particularly interesting given the Freehand philosophy. The agent already has almost everything it needs to navigate the conversation tree through the shell.
