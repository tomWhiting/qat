"""R1. Check composable CSV framing against a regular grammar."""
import re
from functools import cache
from itertools import product

if not __debug__:
    raise SystemExit("Assertions must be enabled")

# Rows: start of record, start of later field, bare, quoted,
# just after quote, CR awaiting LF, invalid. Columns follow alphabet.
alphabet = 'a,"\r\n'
step = ('BFQRS', 'BFQRS', 'BFXRS', 'QQEQQ', 'XFQRS', 'XXXXS', 'XXXXX')


@cache
def summary(s):
    def scan(q):
        n = 0
        for c in s:
            q = step['SFBQERX'.index(q)][alphabet.index(c)]
            n += q == 'S'
        return q, n
    return {q: scan(q) for q in 'SFBQERX'}


def join(left, right):
    return {q: (right[r][0], n + right[r][1]) for q, (r, n) in left.items()}

field = r'(?:a*|"(?:[^"]|"")*")'
record = re.compile(field + '(?:,' + field + r')*(?:\r?\n|\Z)')


def reference(s):
    i = n = 0
    while i < len(s):
        m = record.match(s, i)
        if not m:
            return None
        assert m.end() > i
        n += 1
        i = m.end()
    return n


cases = valid = cuts = 0
for length in range(7):
    for chars in product(alphabet, repeat=length):
        s = ''.join(chars)
        full = summary(s)
        q, n = full['S']
        count = None if q in 'QRX' else n + (q != 'S')
        assert count == reference(s), repr(s)
        cases += 1
        valid += count is not None
        for i in range(length + 1):
            for j in range(i, length + 1):
                a, b, c = summary(s[:i]), summary(s[i:j]), summary(s[j:])
                assert join(join(a, b), c) == full == join(a, join(b, c))
                cuts += 1
assert (cases, valid, cuts) == (19531, 3570, 513916)
print(cases, valid, cuts)
