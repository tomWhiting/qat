"""Run python3 -IB research/regex.py from the repo root to compare ordered spans."""
import re
import subprocess
import tempfile
from itertools import product
from pathlib import Path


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


def run_vm(directory, words, corpus):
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
    return subprocess.check_output([driver], input=data)


def reference(regex, word):
    # Try every start including EOF to keep overlaps and full lookbehind context.
    spans = [
        16 * start + hit.end() if (hit := regex.match(word, start)) else 255
        for start in range(len(word) + 1)
    ]
    hits = [span for span in spans if span != 255] or [255]
    return bytes([*spans, hits[0], hits[-1]])


def main():
    words = [bytes(cs) for n in range(5) for cs in product(b"ab", repeat=n)]
    corpus = sorted({p.encode() for p in patterns()}, key=lambda p: (len(p), p))
    if (len(corpus), len(words)) != (17_128, 31):
        raise SystemExit("unexpected corpus size")
    with tempfile.TemporaryDirectory() as directory:
        output = run_vm(Path(directory), words, corpus)
    offset = failures = 0
    for pattern in corpus:
        regex = re.compile(pattern)
        for word in words:
            expected = reference(regex, word)
            actual = output[offset:offset + len(expected)]
            offset += len(expected)
            if actual != expected:
                if failures < 8:
                    print(pattern, word, "expected", expected.hex(" "), "got", actual.hex(" "))
                failures += 1
    print(len(corpus), "patterns,", len(corpus) * len(words), "pairs,", failures, "disagreements")
    if failures or offset != len(output):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
