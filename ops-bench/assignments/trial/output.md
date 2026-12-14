# Can a listener tell what stopped?

Review labels

Worker report · Independent acceptance pending

**Open** · S1, C1, C2

**Findings** · S1, C1, C2, L1, L2, L3

**Target** · Exhibit A, the player footer at 80 columns

## Context

**Exhibit A**

The player is running. The body highlights the current word. The footer reads ▶ 00:20 / 00:36 ━━━●──── original · follow · “stopped” · ? help. The track shortens to fit each word.

**Owner's correction**

Keep only the playback icon, time and fixed seek track. Show the current word in the text. Default to following playback.

## Stories

How can the person in this story now accomplish what they set out to do?

### S1 · Met? No

> As a listener, I can tell the player is still running while the narrator says stopped.

Not met. The ▶ icon and the time suggest playback is running. But the footer also shows the quoted word “stopped” next to them. A listener can read it as the player's state. The two cues conflict.

**Finding** · Exhibit A footer, quoted word — The narrated word “stopped” sits in the status footer and contradicts the ▶ running cue.

- *Supplied* · Exhibit A — The footer reads ▶ 00:20 / 00:36 ━━━●──── original · follow · “stopped” · ? help.
- *Supplied* · Exhibit A — The body already highlights the current word.
- *Inferred* · Exhibit A — Quote marks are the only thing separating the spoken word from a status label. That is a weak signal.

## Criteria

How did you meet this criterion? Point to the result that demonstrates it.

### C1 · Met? No

> The seek track keeps the same position and width when the word changes.

Not met. The track shortens to fit each word. Its width changes with every word, and items after it move.

**Finding** · Exhibit A seek track — Track width depends on the current word's length, so it changes when the word changes.

- *Supplied* · Exhibit A — The track shortens to fit each word.
- *Supplied* · Owner's correction — Keep a fixed seek track.

### C2 · Met? No

> The footer contains only the playback icon, time and seek track.

Not met. Besides the icon, time and track, the footer has the original and follow labels, the quoted word and the help hint.

**Finding** · Exhibit A footer — Contains four extra items: original, follow, the quoted word and ? help.

- *Supplied* · Exhibit A — The footer reads ▶ 00:20 / 00:36 ━━━●──── original · follow · “stopped” · ? help.
- *Supplied* · Owner's correction — Keep only the playback icon, time and fixed seek track.

## Labels

What does this label tell the user? Could it go without losing an essential cue or accessible name?

### L1 · Reviewed? Yes

> The quoted current word

It repeats the current word that the body already highlights. It can go with no lost cue. Removing it also removes the false “stopped” status and the cause of the track resizing.

**Finding** · Exhibit A footer — Duplicate word label misreads as playback state and resizes the track.

- *Supplied* · Exhibit A — The body highlights the current word. The track shortens to fit each word.
- *Supplied* · Owner's correction — Show the current word in the text.

### L2 · Reviewed? Yes

> The original and follow labels

They name the view and the follow mode. The owner makes following the default, so they need not show in the footer. They can go without losing an essential cue.

**Finding** · Exhibit A footer — Mode labels crowd the footer and are outside the owner's allowed set.

- *Supplied* · Exhibit A — The footer shows original · follow.
- *Supplied* · Owner's correction — Default to following playback. Keep only the icon, time and fixed track.

### L3 · Reviewed? Yes

> The help hint

It tells the user that ? opens help. The owner's footer excludes it, so it can go. The supplied material does not show where help is found instead.

**Finding** · Exhibit A footer — Help hint is outside the owner's allowed footer contents.

- *Supplied* · Exhibit A — The footer ends with ? help.
- *Supplied* · Owner's correction — Keep only the playback icon, time and fixed seek track.
