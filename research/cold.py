"""R6. Exact line starts from a cold byte source. Count logical scan bytes."""
from bisect import bisect_left
from collections import OrderedDict
from itertools import product

from positions import fixtures

if not __debug__:
    raise SystemExit("Assertions must be enabled")


class Index:
    def __init__(self, data, grid, recent):
        self.data = data
        # Fixed offsets need only a cumulative LF count. A recent line
        # needs both its ordinal and offset. Order is implicit in slot order.
        self.width = len(data) // (grid + 1) + 1
        self.ranks = []
        self.limit = recent
        self.recent = OrderedDict()
        self.evicted = 0

    def lookup(self, k):
        # Zero-based ordinal. Only exact line starts enter the recent list.
        if k in self.recent:
            self.recent.move_to_end(k)
            return self.recent[k], 0
        i = bisect_left(self.ranks, k)
        rank, pos = (self.ranks[i - 1], i * self.width) if i else (0, 0)
        for line, offset in self.recent.items():
            if line < k and offset > pos:
                rank, pos = line, offset
        start = pos
        while rank < k:
            edge = (pos // self.width + 1) * self.width
            stop = min(edge, len(self.data), pos + 4096)
            if pos == stop:
                return None, pos - start
            count = self.data.count(b"\n", pos, stop)
            if rank + count >= k:
                # Charge both the count pass and local selection.
                answer = pos
                for _ in range(k - rank):
                    answer = self.data.index(b"\n", answer, stop) + 1
                work = stop - start + answer - pos
                if answer == edge and edge == (len(self.ranks) + 1) * self.width:
                    self.ranks.append(k)
                if answer == len(self.data):
                    return None, work
                if self.limit:
                    if len(self.recent) == self.limit:
                        self.recent.popitem(last=False)
                        self.evicted += 1
                    self.recent[k] = answer
                return answer, work
            rank += count
            pos = stop
            if pos == edge and pos == (len(self.ranks) + 1) * self.width:
                self.ranks.append(rank)
        return (pos if self.data else None), 0


def run(data, queries, cap, slots):
    grid = (cap - slots * 16) // 8
    index = Index(data, grid, slots)
    work = []
    for k, expected in queries:
        got, cost = index.lookup(k)
        assert got == expected, (k, got, expected, grid, slots)
        assert 8 * len(index.ranks) + 16 * len(index.recent) <= cap
        work.append(cost)
    return work, index.evicted


def main():
    # Exhaust small inputs, including blank lines and the first missing line.
    for n in range(9):
        for chars in product(b"x\n", repeat=n):
            data = bytes(chars)
            starts = [i for i in range(n) if not i or data[i - 1] == 10]
            queries = list(enumerate(starts + [None]))
            for slots in (0, 1, 2):
                run(data, queries + queries[::-1], 32, slots)

    print("fixture trace cap recent cold total worst_after_cold target_ordinal evictions")
    for name, data in fixtures():
        # The driver knows the requested ordinals. The index gets no line count.
        lines = data.count(b"\n") + int(not data.endswith(b"\n"))
        hot = [lines - 1, lines // 2, lines - 1, lines // 2] * 8
        spread = [(i * 17 % 37) * (lines - 1) // 36 for i in range(1, 38)]
        targets = set(hot + spread)
        answers = {0: 0}
        ordinal = 0
        for pos, byte in enumerate(data):
            if byte == 10:
                ordinal += 1
                if ordinal in targets:
                    answers[ordinal] = pos + 1
        # A different request: last four LF lines with no absolute numbers.
        stop = len(data) - int(data.endswith(b"\n"))
        for _ in range(4):
            stop = data.rfind(b"\n", 0, stop)
            if stop < 0:
                break
        start = stop + 1
        assert data[:start].count(b"\n") == max(0, lines - 4)
        print(name, "tail4", len(data) - max(0, stop))
        for trace, keys in (("hot", hot), ("spread", spread)):
            queries = [(k, answers[k]) for k in keys]
            for cap, slots in ((0, 0), (256, 0), (256, 2), (256, 16)):
                work, evictions = run(data, queries, cap, slots)
                worst = max(work[1:])
                print(name, trace, cap, slots, work[0], sum(work), worst,
                      keys[work.index(worst, 1)], evictions)


if __name__ == "__main__":
    main()
