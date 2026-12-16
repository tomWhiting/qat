"""Drive the scratch editor with independent foreground keys and pipe input."""
import os
from pathlib import Path
import re
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pager


class Editor(pager.Screen):
    def __init__(self):
        super().__init__()
        self.resize(5)
        self.column = 0
        self.frames = 0

    def control(self, seq):
        if match := re.fullmatch(rb"\x1b\[1;(\d+)H", seq):
            self.column = int(match[1])
            self.cursor = 0
        elif seq == b"\x1b[?25h":
            self.frames += 1
        elif not re.fullmatch(rb"\x1b\[\?(1000|1006|2004)[hl]", seq):
            super().control(seq)


def exercise():
    with pager.run(pipe=True, typeahead=b"next\n") as trial:
        screen = trial.screen = Editor()

        def expect(keys, visible, col, status):
            old = screen.frames
            if keys:
                assert os.write(pager.master, keys) == len(keys)
            trial.observe(lambda: screen.frames > old and screen.column == col
                          and screen.rows[0] == visible and screen.rows[1].startswith(status))
            assert screen.active and not termios.tcgetattr(1)[3] & termios.ICANON

        expect(b"", b"", 1, b"0/0   stdin 0 ")
        expect(b"ac\x1b[Db", b"abc", 3, b"2/3 ")
        expect(b"\x1b[<0;1;1MX", b"Xabc", 2, b"1/4 ")
        expect(b"\x7f\x1b[F", b"abc", 4, b"3/3 ")
        # Ctrl-D inside a paste cannot end the editor.
        expect(b"\x1b[200~d\x04e\x1b[201~", b"abcde", 6, b"5/5 ")
        assert trial.child.stdin.write(b"!" * 3072) == 3072
        expect(b"x" * 110, b"x" * 79, 80, b"115/115   stdin 3072 ")
        trial.child.stdin.close()
        termios.tcsetwinsize(1, (5, 32))
        expect(b"", b"x" * 31, 32, b"115/115   stdin 3072 ")
        expect(b"\x1b[H", b"abcde" + b"x" * 27, 1, b"0/115 ")
        trial.finish(b"\x04next\n")
        for mode in (b"1000", b"1006", b"2004"):
            assert trial.trace.count(b"\x1b[?" + mode + b"h") == 1
            assert trial.trace.count(b"\x1b[?" + mode + b"l") == 1


if __name__ == "__main__":
    pager.suite(exercise)
