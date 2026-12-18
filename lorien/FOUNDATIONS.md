# Lorien in one page

A single pale blue dot can stand for everything inside it. We can come all the way back out to that dot and everything is still there. Keeping a place costs a reference. Drawing it costs only the detail we need here.

## Geometry

Each primitive can be drawn, inhabited, or both.

| Primitive | As a drawing | As a place | What we can ask today |
|---|---|---|---|
| Point | Dot, origin, marker | Anchor, destination, dock | Position, distance, a point on the way |
| Line | Stroke, curve, outline | Route, boundary, arrangement | Length, position and direction along it, nearest address, split and join |
| Region | Filled shape | Interior, container, layout | Inside a closed outline, or a two-way address and a shared division in a mapped area |

A clock rim is one closed line. Trace it to draw the face, walk it to place the hours, and use the same boundary to tell whether a finger is inside. The distinction between drawing and layout almost disappears.

The [Rust API](API.md) calls the two kinds of region `Outline` and `Area`. Containment alone gives no general coordinate system inside an arbitrary loop. [One Path](one-path/src/lib.rs) keeps the underlying curves and their appearance. The measured line is the working representation at a chosen scale.

## Composition

**Particle → atom → space** describes what something is *here*. A clock is an atom in a toolbar. Its hands are particles. Enter the clock and it becomes a space. The hands become atoms with parts of their own. The same clock keeps its identity through all three readings. A component can offer that deeper space without creating all its contents up front.

**Movement, proximity, continuity, scale, direction and possession** describe relationships. A hand belongs to the clock and follows its centre. That attachment survives a change of size or parent. It says nothing about who may set the time.

## Navigation

| Journey | What changes | In sound | On a map |
|---|---|---|---|
| Inspect | Detail of the same subject | Resolve individual samples in a waveform | Read a station's activity |
| Unfold | Which related subjects can be explored | Separate the contributing voices | Enter the station's services |

Transformation is independent of both. A microphone can become a waveform when someone starts speaking. Nobody went anywhere. Travel carries us into a subject. Return retraces the way in, restoring our place and keeping our edits. Pointer, keyboard, touch, search and code can all request the same journey.

Every mark comes from somewhere. It moves, divides, changes or reunites. At any point we can stop and reverse. Shrinking a drawing to zero, exchanging it for another and growing it again breaks that promise.

## Rendering

Build a component once in Rust. It owns its behaviour and visual relationships. Its geometry supplies the positions used for drawing, input and accessible controls. A desktop or web host supplies events, time, accessibility, native capabilities and a surface. The same component should work on both.

Today the [margin](components/src/margin.rs) shares layout and the decision to restore a draft selection between AppKit and the browser. [Duet](README.md#try-duet) is the reference for movement, inspection and unfolding. Its interaction and rendering still live in the browser. A common GPU renderer remains an option. Examine the existing text editor renderer before choosing.

## The standard for the next piece

- Build a shape through the public API in a separate caller. Draw and pick from the same geometry. Keep identity with the subject through movement, division and return.
- Give the caller control of progress. Check both endpoints, a partial reversal and a refusal. A bad input must leave the last usable state available.
- Bound the work by what is in view. State the storage budget and precision. Compare a fast path with a simple reference on identical inputs. Rest costs no frames.
- Extract from an existing composition. Keep the reference usable. Add a primitive only when a concrete composition cannot be expressed with the ones we have.

The [first two-host check](docs/research.md#one-return-in-two-hosts) follows one writing margin through reversal and a fresh edit. A broader proof would carry that same subject through inspection, unfolding and return. Keep the platform-specific code at the edges.
