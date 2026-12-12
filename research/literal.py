"""R3. Check ownership of literal matches across block boundaries."""
from itertools import product

if not __debug__:
    raise SystemExit("Assertions must be enabled")


def words(n):
    for chars in product("ab", repeat=n):
        yield "".join(chars)


def scan(s, p, blocks, direction, look):
    starts = []
    for lo, hi in blocks[::direction]:
        part = s[lo:hi + look]
        i = part.find(p)
        local = []
        while 0 <= i < hi - lo:
            local.append(lo + i)
            i = part.find(p, i + 1)
        starts.extend(local[::direction])
    return starts


cases = missed = 0
for n in range(1, 8):
    for s in words(n):
        for m in range(1, 5):
            for p in words(m):
                want = [i for i in range(n) if s.startswith(p, i)]
                for mask in range(1 << (n - 1)):
                    cuts = [0] + [i for i in range(1, n) if mask >> (i - 1) & 1] + [n]
                    blocks = list(zip(cuts, cuts[1:]))
                    for d in (1, -1):
                        assert scan(s, p, blocks, d, m - 1) == want[::d]
                    missed += scan(s, p, blocks, 1, 0) != want
                    cases += 1
assert (cases, missed) == (327660, 88608)
print(cases, missed)
