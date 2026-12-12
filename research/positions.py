"""R4. Forward replay distance to every physical line start, given full coverage."""
from array import array
from bisect import bisect_left, bisect_right
from itertools import accumulate

if not __debug__:
    raise SystemExit("Assertions must be enabled")

SIZE = 1 << 20
GROUP = 16


def fixtures():
    yield "uniform", (b"a" * 63 + b"\n") * (SIZE // 64)
    yield "gap", b"\n" * 8192 + b"a" * (SIZE - 16384) + b"\n" * 8192
    yield "giant", b"a" * (SIZE - 2) + b"\nx"
    yield "blank", b"\n" * SIZE


def tables(data, lines, cap):
    # All strategies know byte length and total line count. Omit common metadata.
    slots = cap // 8
    stride = (lines + slots - 1) // slots
    samples = array("Q")
    previous = 0
    for i in range(1, lines):
        previous = data.index(b"\n", previous) + 1
        if i % stride == 0:
            samples.append(previous)

    def by_line(k):
        i = k // stride
        return (samples[i - 1] if i else 0), i * stride

    yield "line", len(samples) * samples.itemsize, by_line

    width = (len(data) + slots) // (slots + 1)
    totals = array("Q", accumulate(data.count(b"\n", a - width, a)
                                   for a in range(width, len(data), width)))

    def by_byte(k):
        i = bisect_left(totals, k)
        return i * width, totals[i - 1] if i else 0

    yield "byte", len(totals) * totals.itemsize, by_byte

    # Each group has an absolute 64-bit rank and 16 independent 16-bit counts.
    groups = cap // (8 + GROUP * 2)
    blocks = GROUP * groups
    block = (len(data) + blocks - 1) // blocks
    assert block <= 65535, "16-bit counters cannot represent an all-LF block"
    base, counts = array("Q"), array("H")
    rank = 0
    for i in range(blocks):
        if i % GROUP == 0:
            base.append(rank)
        count = data.count(b"\n", i * block, (i + 1) * block)
        counts.append(count)
        rank += count

    def grouped(k):
        if not k:
            return 0, 0
        g = bisect_left(base, k) - 1
        prior = base[g]
        for i in range(g * GROUP, (g + 1) * GROUP):
            if prior + counts[i] >= k:
                return i * block, prior
            prior += counts[i]
        raise AssertionError("target fell outside its group")

    yield "group", len(base) * base.itemsize + len(counts) * counts.itemsize, grouped


def measure(starts, anchor):
    # Target k is just after LF k. Validate the rank at each proposed restart
    # against an independent reference, then charge one byte per forward step.
    distances = array("Q")
    for k, target in enumerate(starts):
        pos, rank = anchor(k)
        assert 0 <= pos <= target
        assert bisect_right(starts, pos) == rank + 1
        if rank == k:
            assert pos == target
        distances.append(target - pos)
    ordered = sorted(distances)
    p99 = ordered[(99 * len(ordered) - 1) // 100]
    return round(sum(ordered) / len(ordered), 2), p99, ordered[-1]


def main():
    # A prefix rank can stay flat well beyond the LF we need. A restart
    # after the last equal rank advances past the true start of line two.
    try:
        measure([0, 1], lambda k: (2, 1) if k else (0, 0))
    except AssertionError:
        pass
    else:
        raise AssertionError("accepted a restart inside the target line")
    print("fixture lines cap index payload mean p99 max")
    for name, data in fixtures():
        assert len(data) == SIZE
        starts = array("Q", [0])
        starts.extend(i + 1 for i, c in enumerate(data) if c == 10 and i + 1 < len(data))
        if name == "blank":
            assert len(starts) == SIZE
        print(name, len(starts), 0, "replay", 0, *measure(starts, lambda k: (0, 0)))
        for cap in (256, 4096):
            for kind, used, anchor in tables(data, len(starts), cap):
                assert used <= cap
                print(name, len(starts), cap, kind, used, *measure(starts, anchor))


if __name__ == "__main__":
    main()
