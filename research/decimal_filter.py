"""Check exact jq literal comparisons via the public filter example.

Use arbitrary precision integer coefficients and powers. Never convert a
JSON number to binary floating point or allocate a power of the exponent.
"""
import argparse
from pathlib import Path
import random
import subprocess


def parts(s):
    mantissa, _, exponent = s.lower().partition("e")
    integer, _, fraction = mantissa.partition(".")
    return int(integer + fraction), int(exponent or "0") - len(fraction)


def equal(a, b):
    left, lp = parts(a)
    right, rp = parts(b)
    if not left or not right:
        return left == right
    # If more than the full width of a coefficient separates the two
    # scales, no shift can make these nonzero values equal.
    if abs(lp - rp) > max(len(a), len(b)):
        return False
    common = min(lp, rp)
    return left * 10 ** (lp - common) == right * 10 ** (rp - common)


def matrix():
    basic = ["0", "-0.00", "1", "1.00", "0.1", "10E-2", "1e-400",
             "-0.003", "3E-003", "9007199254740992", "9007199254740993"]
    for literal in basic:
        yield literal, basic
    for width in (1, 17, 18, 19, 36, 120, 1000):
        for sign in (1, -1):
            k = sign * 10 ** width
            for n in (k - 1, k, k + 1):
                rhs = [f"{v}e{n + d}" for v in
                       ("1", "10", "0.1", "100.00", "0.01", "11", "-1", "-0.0")
                       for d in range(-2, 3)]
                yield f"1e{n}", rhs
                yield f"-0.0e{n}", rhs
    rng = random.Random(52)
    for _ in range(40):
        power = rng.randrange(-500, 500)
        digits = rng.randrange(-10**60, 10**60) or 1
        variants = [f"{digits * 10 ** count + delta}e{power - count + shift}"
                    for count in (0, 1, 7, 20, 57, 256)
                    for delta in (0, -1, 1) for shift in (0, -1, 1)]
        yield f"{digits}e{power}", variants


def check(binary):
    tests = rows = 0
    for literal, variants in matrix():
        data = "[" + ",".join('{"v":%s,"id":%d}' % (v, i)
                               for i, v in enumerate(variants)) + "]"
        for op in ("==", "!="):
            query = f".[] | select(.v {op} {literal}) | .id"
            expected = b"".join(f"{i}\n".encode() for i, v in enumerate(variants)
                                if equal(literal, v) == (op == "=="))
            run = subprocess.run([binary, query, data], capture_output=True, timeout=5,
                                 stdin=subprocess.DEVNULL)
            if run.returncode or run.stderr or run.stdout != expected:
                raise RuntimeError((query, run.returncode, run.stderr, run.stdout, expected))
            tests += 1
            rows += len(variants)
    print(f"{tests} successful filter invocations, {rows} comparisons")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    check(parser.parse_args().binary.resolve(strict=True))
