# Longhand field notes

Public observations from the terminal and worker trials. These are not
settings or requirements. See the [measurements](history/research/record.md)
for what the tests established.

## 21 December 2026 · Remembering the words, not the endpoints

A reader might remember a phrase without remembering the exact selection
that was commented on. Searching for words, returning through a selection
and following a saved ID are different ways back. An automated test of
exact lookup cannot tell us how someone finds their way back after a day.

Workers could recover the words of an earlier answer but not always the
reference to the original Markdown. Several assignments with the same
label made it hard to distinguish the job, the receipt and the answer.
[Delegation trial](history/research/delegation.md).

## 22 December 2026 · Which version am I reading?

A comment can match its original, the working file or the passage it was
attached to. Seeing the same words is not proof of opening the same
revision. A useful check is to change the file outside Roost, return to
the original, then compare both with an unsaved draft.

On a laptop, the function row may control hardware rather than send keys
to the terminal. Test the visible Save action and Shift-Tab menu without
function keys. After reopening a note, try finding the actual file on disk
rather than stopping at a successful save.

## 22 December 2026 · A shortcut left text in the draft

In two runs of `roost/tests/reads.py left` within the full suite, the
2 GiB sparse file stayed at its end. The composer showed `[5;2~` once and
`~` once. Three isolated runs passed even before the fix. The text in the
composer was more informative than the timeout: both strings are suffixes
of the Shift-PageUp sequence. The terminal owner releases one byte at a
time. Roost now defers page walks and paints until a pending sequence is
resolved. Three isolated runs then passed with the original deadlines.
This is a regression to keep exercising under load, not a timing guarantee.
