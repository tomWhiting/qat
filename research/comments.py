"""R5. When can a block be skipped inside an already open nested comment?"""
import re
from functools import cache
from itertools import product

if not __debug__:
    raise SystemExit("Assertions must be enabled")

CARRIES = ("", "/", "*")
PAIR = re.compile(r"/\*|\*/")


@cache
def summary(block):
    def scan(pending):
        delta = low = 0
        for c in block:
            pair = pending + c
            if pair in ("/*", "*/"):
                delta += 1 if pair == "/*" else -1
                low = min(low, delta)
                pending = ""
            else:
                pending = c if c in "/*" else ""
        return pending, delta, low
    return {carry: scan(carry) for carry in CARRIES}


def join(a, b):
    result = {}
    for carry, (mid, x, low) in a.items():
        end, y, bottom = b[mid]
        result[carry] = end, x + y, min(low, x + bottom)
    return result


def reference(block, carry, depth):
    # Independent whole-string tokenizer. Stop at the first return to code.
    text = carry + block
    consumed = 0
    for token in PAIR.finditer(text):
        depth += 1 if token[0] == "/*" else -1
        consumed = token.end()
        if depth == 0:
            return None
    tail = text[consumed:][-1:]
    return depth, tail if tail in CARRIES else ""


def main():
    cuts = trials = lost_min = lost_carry = 0
    for n in range(9):
        for chars in product("/*x", repeat=n):
            block = "".join(chars)
            whole = summary(block)
            for i in range(n + 1):
                left, right = summary(block[:i]), summary(block[i:])
                assert join(left, right) == whole, (block, i)
                # Negative control. Forget an unmatched byte at the cut.
                _, x, low = left[""]
                _, y, bottom = right[""]
                lost_carry += (1 + min(low, x + bottom) > 0) != (1 + whole[""][2] > 0)
                cuts += 1
            for carry, (pending, delta, low) in whole.items():
                for depth in (1, 2, 3, 4, 5):
                    want = reference(block, carry, depth)
                    skip = depth + low > 0
                    assert skip == (want is not None), (block, carry, depth)
                    if skip:
                        assert (depth + delta, pending) == want
                    lost_min += (depth + delta > 0) and not skip
                    trials += 1

    # The baseline's saturation boundary and a later return followed by a new opener.
    for depth in (255, 256, 257, 65536):
        for closes in (depth - 1, depth):
            text = "*/" * closes + "/*"
            _, delta, low = summary(text)[""]
            assert depth + delta > 0
            assert (depth + low > 0) == (reference(text, "", depth) is not None)
    assert (cuts, trials, lost_min, lost_carry) == (83653, 147615, 2916, 5429)
    print(cuts, trials, lost_min, lost_carry)


if __name__ == "__main__":
    main()
