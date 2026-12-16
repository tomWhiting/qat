"""A host can read one byte with no owner protocol or screen modes."""
import os
from pathlib import Path
import sys
import termios

sys.path.insert(0, str(Path(__file__).resolve().parent))
import pager


def exercise():
    for byte in (b"\x03", b"\xff"):
        with pager.run(typeahead=b"next\n", height=17) as trial:
            trial.observe(lambda: b"80x17 ready" in trial.trace)
            attrs = termios.tcgetattr(1)
            assert not attrs[3] & (termios.ICANON | termios.ISIG | termios.ECHO | termios.IEXTEN)
            assert attrs[6][termios.VMIN] == 1
            assert os.write(pager.master, byte + b"next\n") == 6
            trial.finish(None)
            assert b"received %d" % byte[0] in trial.trace, trial.trace


if __name__ == "__main__":
    pager.suite(exercise)
