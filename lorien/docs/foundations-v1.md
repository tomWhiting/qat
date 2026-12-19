# Lorien · A conceptual model

*Working paper for discussion with the Liminal team · 18 December 2026*

A single pale blue dot can stand for an entire system. Follow it in and the dot divides into places. A station opens into an agent’s work. A line of activity becomes a running terminal. Follow a message to the change it describes, then come all the way back out.

It’s still one dot. All of it is still there.

**The things we draw with can also be the places we inhabit.** In Lorien we’re exploring how far that one idea can take us. We want to give people the tools to discover what matters, and the freedom to change their minds as they go.

## One change, two ways in

Two agents work on different machines. On a device map they’re far apart. Enter one agent’s work and the other comes into view alongside them. A shared task explains why they’re close. Neither agent has moved machines.

A message says a change fixed a problem. Follow it to a list of files. Drag version history onto the list and each file could open into its revisions. Reverse the gesture, dragging files onto history, and each revision could open into the files it changed.

| Starting point | Route through the same records |
|---|---|
| When did this behaviour change? | File A → revision 17 → the change to File A |
| What else might that fix affect? | Revision 17 → files A and B → the change to File B |

Revision 17 is the same event on both journeys. Someone who came in through File A can leave through File B, or retrace the route to the exact words they were writing when the message arrived.

## Navigation

**Disco** describes what relates to what and why. A revision changed a file. Two agents contributed to a task. Each relationship suggests useful ways to combine views. Someone could also keep the views side by side.

A **Groove** is a route through Disco for a particular purpose. At each depth, a different lens can bring other relationships within reach. A reviewer might go straight from a claim to its evidence. The intermediate connections remain available to inspect.

A person and a program could follow the same relationships. An agent could return the route it took from a message through revision 17 to File B. A person could open that route on a map, in a table or through search. Sharing a route grants no new access.

A microphone becoming a waveform is a **transformation**. Nobody went anywhere. **Inspection** reveals finer detail of the same recording. **Unfolding** lets us enter the recording and explore the voices that made it.

## Geometry

We’ve agreed on three geometric primitives. Each can express a visible element, a location for other elements, or both. Adding another requires prior discussion and explicit agreement between the project owner and design lead.

| Primitive | As an element | As a place |
|---|---|---|
| Point | A station dot | An anchor for a label or a destination |
| Line | A transit line | A route along which stations sit |
| Region | A coloured district | An interior where people can arrange and use things |

A clock needs no visible rim to arrange its hours along a circle. If we draw the rim, the same line does both jobs. Divide a region with a line and both sides share the boundary. Bend it and both interiors follow.

## Composition

We’re exploring three roles for a coherent piece of an interface. A **particle** consists only of primitives. An **atom** can combine primitives and particles. A **space** can combine primitives, particles and atoms.

In a toolbar the clock is an atom and its hands are particles. Enter the clock and it becomes a space. A hand can now be an atom with parts of its own. The clock keeps its identity. The role depends on perspective.

Six words help describe what happens between things.

| Relationship | In the drawing |
|---|---|
| Movement | A station carries its label as it moves. |
| Proximity | A common task brings collaborators together. |
| Continuity | The same revision remains selected when the view changes. |
| Scale | A trace of activity resolves into individual messages as room permits. |
| Direction | A route can be followed from an effect back to its cause. |
| Possession | A hand belongs to its clock. That relationship says nothing about who may set the time. |

When a line bends, a label may follow its position, a train may also turn with it, and a band of colour may deform along its length. All three belong to the line. How a composition expresses those different attachments is still open.

## What survives the journey

**Conservation of mass.** Every mark comes from somewhere. Things move, divide, transform and reunite. We can stop and reverse halfway. Shrinking one picture to a point and growing an unrelated picture out of it breaks that continuity.

**Conservation of identity.** An agent can appear on a device map, in a task and in a pinned terminal. Pinning keeps a reference. Reassigning work changes something real. Looking, keeping and acting remain distinct.

The subject, its state at a particular time, its representation, my private place and my current permissions can all change independently. If revision 18 arrives while I’m reviewing 17, my comment still belongs to 17. If I can no longer open 17, the route can acknowledge the gap without silently taking me to 18.

## Rendering

A region can give a live terminal, editor or web element a home. The host supplies the working surface. Zooming through a trace of terminal activity should eventually put the cursor in that same session, with the session still running when we pull back.

The aim is one Rust composition across web, mobile and desktop. WebGPU is the target for web and mobile. Each host supplies events, time, accessibility and drawing.

One dot may represent a million messages. At that distance the view might need only an activity count. Closer in, it may need a distribution over time, then a few conversations and finally the words. Retrieval and rendering share the same constraint. **The cost of a view should follow the detail it can express.** Returning to the dot can release the detail while keeping a way back.

## Where the work stands

Lorien already uses shared geometry for drawing, placement and input. In Weave, moving a boundary carries an earlier edit inside a nested region. Duet demonstrates inspection and unfolding through sound. A writing margin shares its layout and selection restoration between a browser and a native desktop window.

The Liminal journey is a proposal. Shared routes, combined views, live terminals and networks larger than memory remain open. Revision 17 gives us a small test of the idea. Two people arrive by different routes, understand why they’re looking at the same change, and return to their own work.
