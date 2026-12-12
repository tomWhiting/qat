"""R9. Model first publication only, using ASCII cells and a fixed width."""
from itertools import product

if not __debug__:
    raise SystemExit("Assertions must be enabled")

WIDTH = 3
CAP = 8


def rows(data):
    return sum(max(1, (len(line.removesuffix(b"\n")) + WIDTH - 1) // WIDTH)
               for line in data.splitlines(keepends=True))


def trial(policy, chunks, prefix, height):
    normal, alternate = bytearray(), bytearray()
    used = column = 0
    active = policy == "immediate"
    room = 4
    received = 0
    for chunk in chunks:
        for byte in chunk:
            if not active and policy == "promote":
                # A newline after a full row consumes no extra content row.
                if column == 0 or (column == WIDTH and byte != 10):
                    used += 1
                    column = 0
                active = used > room or len(normal) == CAP
                column = 0 if byte == 10 else column + 1
            (alternate if active else normal).append(byte)
        received += len(chunk)
        if received == len(prefix):
            # Producer will send nothing more until the prefix is visible.
            assert normal + alternate == prefix
            room = height - 1
    return bytes(normal), bytes(alternate), active


def main():
    traces = failed_restart = 0
    for data in (b"q\n", b"\n\n\n\n\n", b"abcd\nq", b"abc\n\nq\n",
                 b"a\nb\nc\nd\ne\n", b"abcdefghij", b"abc\nabc\nq"):
        for split, height in product(range(1, len(data)), (2, 5, 7)):
            # Independent oracle. First byte beyond either limit goes to the pager.
            cut = next((i for i in range(len(data))
                        if i >= CAP or rows(data[:i + 1]) > (4 if i < split else height - 1)),
                       len(data))
            for a in range(split):
                for b in range(split + 1, len(data) + 1):
                    chunks = [c for c in (data[:a], data[a:split], data[split:b], data[b:]) if c]
                    assert trial("stream", chunks, data[:split], height) == (data, b"", False)
                    assert trial("immediate", chunks, data[:split], height) == (b"", data, True)
                    normal, alt, active = trial("promote", chunks, data[:split], height)
                    assert normal == data[:cut] and alt == data[cut:] and active == bool(alt)
                    # A failed setup must continue at cut. Deliberately restart
                    # at zero to check that the oracle detects duplicate output.
                    if active:
                        failed_restart += normal + data != data
                    traces += 1
    assert (traces, failed_restart) == (1686, 1481)
    print("traces per policy", traces, "duplicate prefixes detected", failed_restart)


if __name__ == "__main__":
    main()
