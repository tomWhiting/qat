# Pip

Can approximate head movement pick out a small control if the shape of the control helps? Try landing on the three colours with Snap on and off. Increase the radius until landing is easy, then try crossing to a neighbour. Watch for unwanted jumps and difficulty letting go.

[User stories and ideas](STORIES.md) · [Six frames of the gesture](target/gesture.png)

## Try it

Run `sh build.sh` in this directory and open `target/Pip.app`. The app starts in Pointer mode. It has a menu bar item and a separate, click-through overlay.

- Pause near a colour for about a second. Pip looks towards it, looks back at you, then grows past the edges with both eyes peeking over the top. Move away at any point to gather it back. Reduce Motion goes straight to the final shape. Click a different colour after Pip settles to see the rising crescent. That changes the practice selection. Pip keeps its own colour. The real pointer stays under your control.
- Cross the palette arrows, shuffle circle and Quick snap switch to compare shapes. The arrows step between practice colours. Shuffle chooses a different one. Toggle Quick snap while Pip is resting there to move its eyes with the thumb. The faster timing starts on the next approach.
- Choose Head to aim by turning, or Lean to aim by moving your face sideways and up or down. Both ask for camera access. Face the centre of the display while Pip takes ten samples. Centre repeats this after a short delay. Move the practice window to another display and centre there to change screens. Flip X or Y if motion is reversed.
- Pointer stops the camera. Closing the window keeps the current mode running. Open Pip again to bring the window back, even when the menu bar item is hidden.
- Other apps asks for Accessibility access. After granting access, click the button again. Click it once more to turn this off. Ad hoc signing may require a fresh grant after rebuilding.
- **Other apps** traces outlines automatically with Screen Recording access. If that access is missing, the practice window offers a permission button and snapping continues with Accessibility shapes. Clear **Trace outlines automatically** in the same window for geometry alone. Turning off Other apps stops both.

The camera path runs Vision locally on one face, discards late frames and holds no recordings. Several faces hide the character immediately. Missing faces or head angles have a 160 ms grace period from the last usable aim. Head motion is not eye tracking. The app never moves the system pointer, sends clicks or makes a selection. With other-app snapping on, it probes the frontmost application's nearby accessibility roles, frames and switch on/off states, without requesting their text. Some apps expose no useful controls.

## Boundaries and evidence

The Rust library uses the adjacent Lorien checkout without modifying it. Five motion slots hold the face, eyes and expanding corners. A new destination starts at the last presented pose. Swift owns inputs, time, drawing and target selection. A held rectangle gets up to 16 points of extra reach. This is a visual hint based on current geometry, never an identity for a command.

[Arrival](Appearance/Arrival.swift) uses one display clock. A candidate gets a 125 ms glance before commitment. The approach and sideways look take 320 ms, turning back takes 120 ms, and the reach takes 300 ms starting at 500 ms. Quick snap shortens the initial wait to 45 ms and plays the gesture at 1.85×. The two corners separate from the face to define the bounds of one silhouette. A held target's slight position changes (under two points per edge) don't restart the sequence.

The display link stops at rest. The camera uses a serial queue with a 38 ms minimum interval between Vision requests. A 250 ms timer runs only for the camera watchdog or other-app tracking. At most one accessibility search runs at a time, with nine sample positions and at most four levels per hit. The 55 ms deadline limits new probes. An in-progress AX request can overrun it.

Run `cargo test --locked --offline` here for interruption and geometry. After building, run `sh Tests/build.sh && ./target/trial` in a graphical session. The trial uses synthetic head coordinates, actual AppKit buttons and a display link. It saves its own view to `target/practice.png`. With existing Accessibility permission it queries a disposable second process. Without permission it reports that skip.

19 Dec 2026 · Apple silicon, Swift 6.3.2. Both Rust tests passed. The trial located Dawn directly and from 12 points below it. The accessibility frame extended one point beyond each edge of the drawn button. The first exact-frame comparison failed, so the trial now requires agreement between both hits and checks the margin independently. Live camera accuracy, tracking loss and cross-app behaviour outside the fixture remain open.

## 0.2 · One shape

19 Dec 2026 · The AppKit trial first detected residual pigment beside the button in the earlier two-part drawing. With the new renderer the centre had 22% opacity and the old face position was transparent. The trial also checks both glances, halfway coverage, redirection during the reach, a one-point target wobble, Reduce Motion and click-through window flags. The [gesture sheet](target/gesture.png) samples the real view over a generated practice window. The timing is a first try. Judge it with a live head turn and with adjacent controls before tuning it further.

## 0.3 · Keeping the eyes

[Contour](Appearance/Contour.swift) renders each practice control once onto a transparent surface at twice its size. The first covered pixels on each row supply the two outside edges. Fitting the ends separately lets a flat edge sit beside a curved one. A poor fit falls back to a rounded rectangle. This only models symmetric top and bottom corners. In 0.3 other apps only provided Accessibility bounds and role. A switch must expose its state for Pip to follow its thumb.

The practice trial caught the old loss of eye contrast. The new version keeps the eyes visible at rest and while the dot becomes a crescent. It also checks the measured left and right ends, the real Quick snap button, a seven-point quiet zone for small head movements and returning after a mid-gesture interruption. One cold cross-process search returned no controls. The next trial succeeded. A missed search now gives a previously held hint up to 280 ms from the last match before letting go on another miss. Only synthetic head positions and a second test process were exercised here.

## 0.4 · Around the control

The old drawing left 25% opacity over the centre of Dawn and nothing beyond its edges. The first hollow version looked like a border and failed the revised trial with zero opacity in the centre. The trial now compares the resting dot’s RGBA with the centre and both sides four points outside. A single flat 65% fill includes the fold carrying the eyes. Their shape, colour and size stay fixed. Changing the practice selection on a settled target triggers a lift and a 610 ms hold at full curl. Hovering cannot trigger it. A three-second interval limits repeats. Other apps give no acknowledgement of a successful action, so Pip stays quiet there.

[EdgeTrace](Input/EdgeTrace.swift) waits for a stable hint for 160 ms. ScreenCaptureKit takes one crop from a single matching front-app window, with five points of margin on each side. The sample excludes Pip and the pointer. It stays in memory and only the outline survives the computation. A changed target cancels the request. Ambiguous window ownership, missing permission, controls outside 10–480 by 10–180 points, and weak or broken edges leave the role estimate in place. The radial search works best on clear, continuous outlines. Busy backgrounds, deeply indented shapes and controls changing in place can still fool it. Leave and return to trace again.

The trial uses a generated asymmetric button with a bright spot inside. It checks the [drawn shape](target/trace.png), rejection of a blank crop and, with existing permissions, the cut corner of a second process's button via AX and ScreenCaptureKit. The first fixture had its local Y axis flipped. With the fixture axes aligned, two captures including window discovery and tracing took 78 and 83 ms on this Mac, excluding dwell. These are individual observations. No personal windows or live camera were used.

Velocity no longer stretches the silhouette. Head input takes up the seven-point quiet zone continuously. With a synthetic one-point drift per sample, no output step reached two points. Empty external probes allow up to 560 ms from the last hit. Next compare real head movement across two adjacent controls and a low-contrast control in a browser.

## 0.6 · Tracing outside Pip

Select **Other apps**, then bring the app containing the control to the front. In the practice window **Estimated only** means tracing is paused or Pip lacks Screen Recording access. **No control** means no suitable Accessibility target was found. **Looking…** covers the dwell and capture. **Traced** means a pixel contour was passed to the overlay. **Estimated** means the capture or edge fit did not produce a usable contour. The window rechecks permission every two seconds while automatic tracing in other apps is enabled. A permission granted to a test executable does not establish permission for the running app.

With two overlapping windows of one process, the old single-window check rejected even the asymmetric test button. The new check uses the control's Accessibility window frame to narrow the candidates and declines an ambiguous match. A native AppKit button also failed with a 38-point hit area surrounding a shorter painted face. The tracer now checks for a common inset along each edge before searching for the corners. The trial checks this with the native button and a clipped-corner button in a disposable second process. It requires existing permissions. The window-only trial uses simulated permission states.
