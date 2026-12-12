"""Differential acceptance test for the R26 stdin validator."""
import json
import subprocess
import sys


def reject(value):
    raise ValueError(value)


def variants():
    for sample in [
        b' {"x": [true,false,null,{},[]],"x": -0.05e-12} ',
        b'{"\\u0024":"ab\\/\\b\\f\\n\\t\\r\\uD83E\\uDDEA"}',
        '"é⚙🧪"'.encode(),
        b'[0,1,20,3E+0,1e3,-9.50,123]',
    ]:
        yield sample
        for i in range(len(sample)+1):
            left, right = sample[:i], sample[i:]
            yield left
            yield left + right[1:]
            for b in range(256):
                if b != 10:
                    yield left + bytes([b]) + right
                    yield left + bytes([b]) + right[1:]


def main(validator):
    groups = {False: [], True: []}
    for case in variants():
        try:
            json.loads(case.decode("utf-8"), parse_constant=reject)
            valid = True
        except ValueError:
            valid = False
        groups[valid].append(case)
    for valid, cases in groups.items():
        # Homogeneous groups prevent compensating false positives and negatives.
        data = b"\n".join(cases) + b"\n"
        report = subprocess.check_output([validator], input=data).decode("ascii")
        stats = dict(field.split("=") for field in report.split())
        print("valid" if valid else "invalid", report.strip())
        assert int(stats["records"]) == len(cases) and int(stats["depth"]) == 0
        assert int(stats["syntax"]) == (0 if valid else len(cases))


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) != 2:
        raise SystemExit("python3 -IB research/json_oracle.py VALIDATOR")
    main(sys.argv[1])
