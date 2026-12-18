I think there's something really quite fundamental in that last part in particular.

**What if the things we draw with and the things we lay things out with are exactly the same things?**

I think that's potentially a much more consequential idea than the choice of rendering primitives itself.

We've effectively been treating geometry as the expression of something. You're suggesting that geometry could also be the environment in which other things exist.

## Point, line, area

There's a lovely mathematical simplicity to these three.

| Primitive | Dimensions | What it provides |
|---|---:|---|
| **Point** | 0 | A position |
| **Line** | 1 | A journey between positions |
| **Area** | 2 | A region in which positions exist |

And each of them can be both **something in its own right and somewhere for something else to be**.

A point can be a visible dot, an anchor, a destination or the origin of a transformation.

A line can be a visible stroke, a relationship, a timeline, a trajectory, a boundary or somewhere along which other things are arranged.

An area can be a visible shape, a viewport, a surface, a container or a region of interaction.

We don't necessarily need to distinguish those uses in the primitive itself.

## What might they have?

I'd be inclined to explore a very small set of shared properties, with additional properties that emerge from dimensionality.

| Property | Point | Line | Area |
|---|:---:|:---:|:---:|
| Identity | ✓ | ✓ | ✓ |
| Position | ✓ | ✓ | ✓ |
| Colour | ✓ | ✓ | ✓ |
| Opacity | ✓ | ✓ | ✓ |
| Transformation | ✓ | ✓ | ✓ |
| Anchors | ✓ | ✓ | ✓ |
| Direction | | ✓ | ✓ |
| Length | | ✓ | |
| Curvature | | ✓ | |
| Thickness | | ✓ | |
| Boundary | | | ✓ |
| Interior | | | ✓ |

Some of those should be derived rather than independently stored. Length, for instance, is something we can measure from a line's geometry.

And I'd separate the geometry from its appearance. A line can have a length and a curvature without having any visible thickness whatsoever. It can still be useful.

## The bit that really interests me

Imagine a line.

You can put three points along it at 20%, 50% and 80%.

Bend the line into a semicircle. The points travel with it.

Close it into a circle. They travel with it.

Put an icon at each of those points. Replace the icons with actual interactive elements. Give each of those elements an area of its own.

You've just built a radial menu, a timeline, a toolbar, a railway line or a planetary orbit using the same underlying mechanism.

And we haven't had to teach the system what any of those things are.

Now consider an area.

```text
┌──────────────────────────────┐
│                              │
│                              │
│                              │
│                              │
└──────────────────────────────┘
```

Divide it.

```text
┌─────────────────────┬────────┐
│                     │        │
│                     │        │
│                     │        │
│                     │        │
└─────────────────────┴────────┘
```

That division produces two areas and a shared line.

The line has two endpoints. It can have a handle anchored halfway along it. Move the line and the two areas change together.

Now curve the line.

Both areas should inherit that change because **they share the same boundary**.

That last property is particularly interesting. It gives us a way of expressing relationships that makes maintaining continuity considerably easier.

## Think about our feedback toolbar

I think we were already trying to do this, without quite having the language for it.

- The launcher is a point with a visual expression.
- The navigation column is a line extending from that point.
- The tools are another line extending from the same point.
- The individual controls are positioned along those lines.
- The expanded workspace is an area.
- Docking establishes a relationship between its boundary and the viewport's boundary.
- Pushing divides the available area.
- Floating allows the two areas to overlap.
- Tucking moves the area beyond its containing boundary while retaining an accessible part of it.

And that is potentially the entire layout mechanism for that component.

We currently have a fair amount of specialised implementation to achieve those things.

## Where this fits with One Path

I wouldn't throw away anything we've built.

I think One Path may already be a very good answer to the question of how we **render** these things.

A point can still be expressed as a zero-length path. A line is a path. An area can be described by its closed boundary paths, including holes.

But there's a distinction I think is worth preserving.

**A closed line and an area bounded by that line are two independently useful things.**

I might want to arrange things around the circumference of a circle, arrange things within it, or do both simultaneously. And I might want the circumference to be shared with another area.

That's something our current implementation doesn't really express yet.

## Where the vocabulary fits

I think this also sits extraordinarily comfortably alongside our earlier vocabulary.

| Vocabulary | What it describes |
|---|---|
| Movement | A change in position or geometry |
| Proximity | The spatial relationship between things |
| Continuity | What survives a change |
| Scale | The relationship between dimensions and perspective |
| Direction | Orientation and traversal |
| Possession | What belongs to what |

And then particle, atom and space describe the role something takes on at a particular perspective.

A point could represent an entire space. A line could be an atom composed of thousands of particles. An area could be a particle within something much larger.

There's no need to permanently assign any of those roles.

## The one thing I'd be very disciplined about

I'd resist putting layout behaviour into the primitives too early.

For example, I wouldn't give an area a `dockLeft` property. I'd give it the ability to share or align a boundary with another area.

I wouldn't give a line a `distributeButtons` operation. I'd give it the ability to locate things along its length.

I wouldn't give a point an `expandIntoMenu` operation. I'd give it the ability to become the origin of other geometry.

The higher-level behaviours can come from those relationships, including through Lua D.

---

I think the next experiment I'd love to do is almost embarrassingly simple.

**One area. One line. One point.**

Divide the area with the line. Put the point on the line. Move the point. Bend the line. Turn one of the resulting areas into its own independent space. Follow it in. Come back out. Gather everything together again.

Then see whether we can use precisely those same capabilities to build the feedback toolbar.

Because if we can, I think we've found something quite important.

We may be able to build a drawing system, a layout system, an animation system and a navigation system out of the same very small collection of geometric relationships.

And the really beautiful part of that is that someone using it might eventually be able to **draw an interface into existence**.
