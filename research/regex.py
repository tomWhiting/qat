"""Compare ordered spans from the repo root, optionally with --captures."""
import hashlib
import re
import subprocess
import sys
import tempfile
from itertools import product
from pathlib import Path

# R61, Python 3.14.10. Pin both sets of spans and their exact inputs so a
# newly divergent case cannot take the place of an old one.
KNOWN = (208, "a473eb736af8600763f8417ba527839757c069640e4cfdcfd2bf4e62d3c34fe1")
NESTED = {
    b"(((?<=b)|ab)" + inner + b"|a)" + outer + tail
    for inner, outer, tail in product(
        (b"*", b"+", b"+?", b"?"), (b"+", b"+?"), (b"b", b"ab", b"a$", b"(?<!b)")
    )
}


def patterns():
    # Keep bounded multi-iteration repeats in the Rust oracle. Python's empty
    # iteration rule differs, e.g. (?:a?|b){1,3}a on baa ends at 3 instead of 2.
    yield from ("(?:|a)*(?<!b)", "(?:|b)*(?<!a)", "(?:b?|ab)*", "(?:a?|b)+", "(?:|a)+")
    arms = "a b aa ab a? a?? a* a*? a+ a+? b? a?b? a??b? ^ $ (?=a) (?!a) (?<=b) (?<!b)".split()
    repeats = ("*", "*?", "+", "+?")
    tails = ("", "a", "b$", "(?<!b)", "(?=a)")
    for left, right, count, tail in product(arms, arms, (*repeats, "{2,}"), tails):
        yield f"(?:{left}|{right}){count}{tail}"

    roots = (
        "a? a* a*? a?? |a a| a?|b a??|b a|b? a|ab? a*?|ab b|a?? "
        "a*?|b? a?|b* aa|a| (?:a?)* (?=a)|a (?<=b)|ab"
    ).split()
    counts = (*repeats, "?")
    for root, inner, outer, extra, tail in product(
        roots, counts, counts, ("", "|a", "b?"), ("", "a", "b", "a$", "ab", "(?<!b)")
    ):
        yield f"(?:(?:{root}){inner}{extra}){outer}{tail}"


def run_vm(directory, words, corpus, captures):
    rustc = ["rustc", "--edition", "2024", "-O"]
    library = directory / "liblodestone_regex.rlib"
    driver = directory / "regex"
    subprocess.run([
        *rustc, "--crate-type", "rlib", "--crate-name", "lodestone_regex",
        "lodestone/crates/lodestone-regex/src/lib.rs", "-o", library,
    ], check=True)
    subprocess.run([
        *rustc, "--extern", f"lodestone_regex={library}", "research/regex.rs", "-o", driver,
    ], check=True)
    data = b" ".join(words) + b"\n" + b"\n".join(corpus) + b"\n"
    command = [driver, "--captures"] if captures else [driver]
    return subprocess.check_output(command, input=data)


def reference(regex, word):
    # Try every start including EOF to keep overlaps and full lookbehind context.
    spans = [
        16 * start + hit.end() if (hit := regex.match(word, start)) else 255
        for start in range(len(word) + 1)
    ]
    hits = [span for span in spans if span != 255] or [255]
    return bytes([*spans, hits[0], hits[-1]])


def groups(regex, word):
    miss = bytes([255]) * (regex.groups + 1)
    slots = []
    for start in range(len(word) + 1):
        hit = regex.match(word, start)
        if hit is None:
            slots.append(miss)
        else:
            slots.append(bytes(16 * a + b if a >= 0 else 255 for a, b in hit.regs))
    winners = [row for row in slots if row != miss] or [miss]
    return b"".join([*slots, winners[0], winners[-1]])


def abandoned(pattern, word, expected, actual):
    # Only group 2 can differ. The outer repeats consumed at least one a
    # and nothing else, so ab never succeeded. The lookbehind could only
    # have matched at the start, where an empty turn would exit the loop.
    if pattern not in NESTED or len(expected) != len(actual):
        return False
    for i, (a, b) in enumerate(zip(expected, actual)):
        if a == b:
            continue
        if i % 3 != 2 or b != 255:
            return False
        start = expected[i - 2] >> 4
        end = expected[i - 1] % 16
        if a != 17 * start or not (0 < start < end <= len(word)):
            return False
        if word[start - 1:end] != b"b" + b"a" * (end - start):
            return False
    return True


def compare(corpus, words, output, captures):
    compare_spans = groups if captures else reference
    offset = failures = 0
    digest = hashlib.sha256()
    for pattern in corpus:
        regex = re.compile(pattern)
        for word in words:
            expected = compare_spans(regex, word)
            actual = output[offset:offset + len(expected)]
            offset += len(expected)
            if actual != expected:
                if failures < (1 if captures else 8):
                    print(pattern, word, "Python", expected.hex(" "), "Lodestone", actual.hex(" "))
                if captures:
                    if not abandoned(pattern, word, expected, actual):
                        raise SystemExit(f"new disagreement on {pattern!r} {word!r}")
                    digest.update(
                        b" ".join([pattern, word, expected.hex().encode(), actual.hex().encode()])
                        + b"\n"
                    )
                failures += 1
    print(len(corpus), "patterns,", len(corpus) * len(words), "pairs,", failures, "disagreements")
    if offset != len(output):
        raise SystemExit("wrong output length")
    if captures:
        if (failures, digest.hexdigest()) != KNOWN:
            raise SystemExit("capture disagreements differ from R61")
    elif failures:
        raise SystemExit(1)


def main():
    if sys.argv[1:] not in ([], ["--captures"]):
        raise SystemExit("usage: python3 -IB research/regex.py [--captures]")
    captures = bool(sys.argv[1:])
    words = [bytes(cs) for n in range(5) for cs in product(b"ab", repeat=n)]
    variants = (p.replace("(?:", "(") for p in patterns()) if captures else patterns()
    corpus = sorted({p.encode() for p in variants}, key=lambda p: (len(p), p))
    if (len(corpus), len(words)) != (17_128, 31):
        raise SystemExit("unexpected corpus size")
    with tempfile.TemporaryDirectory() as directory:
        output = run_vm(Path(directory), words, corpus, captures)
    compare(corpus, words, output, captures)


if __name__ == "__main__":
    main()
