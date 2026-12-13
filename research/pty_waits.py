"""R45. Wrap one PTY fixture in a fresh process. See docs/research/interactive.md."""
import os
from pathlib import Path
import resource
import runpy
import select
import sys
import time


def main():
    fixture = Path(sys.argv[1]).resolve()
    sys.argv = sys.argv[1:]
    started = time.perf_counter()
    report = os.dup(2)  # The fixture takes over the standard descriptors.
    duration = 0.0
    count = 0
    original = select.select

    def sample(read, write, exceptional, timeout=None):
        nonlocal duration, count
        before = time.perf_counter()
        result = original(read, write, exceptional, timeout)
        if timeout == 0.05 and not any(result):
            count += 1
            duration += time.perf_counter() - before
        return result

    select.select = sample
    runpy.run_path(str(fixture), run_name="__main__")
    own = resource.getrusage(resource.RUSAGE_SELF)
    child = resource.getrusage(resource.RUSAGE_CHILDREN)
    elapsed = time.perf_counter() - started
    print(fixture.stem, count, round(duration, 3), round(elapsed, 3),
          own.ru_maxrss, child.ru_maxrss, file=os.fdopen(report, "w"), flush=True)


if __name__ == "__main__":
    main()
