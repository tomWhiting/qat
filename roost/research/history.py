"""Exercise giant decoded messages without writing the corpus or using a provider."""
import json
from pathlib import Path
import resource
import subprocess
import sys
import time

assert __debug__
exe = Path(__file__).resolve().parents[1] / "target/release/roost"
mb = int(sys.argv[1]) if len(sys.argv) > 1 else 60
assert 1 <= mb <= 1024
needle = "café 🎉 needle"
start = time.monotonic()
p = subprocess.Popen([exe, "search", "-", needle], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
unit = b"x" * (1 << 16)
p.stdin.write(b'{"text":"')
for _ in range(mb * 16 - 1):
    p.stdin.write(unit)
p.stdin.write(unit[:-15])
p.stdin.write(json.dumps(needle)[1:-1].encode())
p.stdin.write(b' some trailing context","turn":"t1","kind":"agent","id":"after-the-text"}\n')
p.stdin.close()
result = p.stdout.read().decode()
assert p.wait(timeout=10) == 0
assert result.startswith("t1\tafter-the-text\tagent\t") and needle in result and result.endswith("some trailing context\n"),result
print(mb, "MiB record, match across buffer boundary, ID after text, elapsed", round(time.monotonic()-start,3),
      "s, child max RSS", resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss, "bytes on macOS")
# An early match is provisional until the closing object passes validation.
bad = subprocess.run([exe, "search", "-", "needle"], input=b'{"text":"needle",!}\n', capture_output=True)
assert bad.returncode != 0 and not bad.stdout
