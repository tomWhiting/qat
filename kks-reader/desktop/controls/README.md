# KKS Controls

Open [index.html](index.html) for a standalone review with example shortcuts.
The Assessment tab includes the state preview and Pacific Rim assessment.

To refresh from the desktop sources and local preferences on macOS, run
these commands from this directory with Swift, Cargo and Node available.

```sh
sh snapshot.sh
node publish.mjs --personal
open "KKS Controls.html"
```

The local page and `shortcuts.json` contain personal bindings and preset
names. Both stay outside Git. The snapshot reads shortcut definitions
without launching the app or registering global keys.

Edit `actions.txt` for context and outcomes, or `view.html` for the interface.
After refreshing the snapshot, run `node publish.mjs` to rebuild the shared
page with example bindings. The optional `exercise.mjs` browser checks use
Playwright Core and its Chromium browser.
