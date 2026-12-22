"""Cost of asking about the same words in different turns, never a live history."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time


def compare(root, clients, search=False):
    def script(name, body):
        path = root / name
        path.write_text('#!/bin/sh\n' + body + '\n')
        path.chmod(0o700)
        return str(path)

    peer = script('offline', 'echo called >> calls; printf "answer to %s" "$1"')
    trace = root / 'trace'
    script('git', 'echo git >> "$TRACE"; exec /usr/bin/git "$@"')
    env = dict(PATH=f'{root}:/usr/bin:/bin', TRACE=str(trace), HOME=str(root), TOUCHSTONE_AGENT=peer)

    def packet(binary, **fields):
        trace.write_bytes(b'')
        start = time.monotonic()
        reply = subprocess.run(['/usr/bin/time', '-l', binary, '--stdio'], capture_output=True,
                               input=json.dumps(fields) + '\n', check=True, text=True,
                               timeout=15, cwd=root, env=env)
        elapsed = round(1000 * (time.monotonic() - start), 1)
        rss = int(re.search(r'(\d+)\s+maximum resident set size', reply.stderr)[1])
        rows = [json.loads(line) for line in reply.stdout.splitlines()]
        return rows, (trace.read_text().count('git'), elapsed, rss)

    thread = ''
    for run in ('one', 'two'):
        rows, _ = packet(clients[0], op='send', thread=thread, run=run, text='same')
        thread = next(row['thread'] for row in rows if row.get('thread'))

    def ref(binary, run, action):
        selection = [dict(run=run, id='answer', text='answer to same', start=10, end=14)]
        rows, metrics = packet(binary, op='reference', slot=1, thread=thread, run='lookup',
                               action=action, argument='a note' if action == 'comment' else '',
                               selection=selection)
        assert rows[-1].get('result'), rows[-1]
        return rows[-1]['result'], metrics

    if search:
        # Worst location for the only match on a full page: a word the
        # editor saved after the comment, not present in either original.
        first = ref(clients[0], 'one', 'comment')[0].splitlines()
        Path(first[-1]).write_text('revised amber lantern')
        print('client sha256 prefix, comments, Git children, wall ms, peak RSS bytes')
        for count, extra in ((1, 0), (6, 5), (32, 26)):
            for _ in range(extra):
                ref(clients[0], 'two', 'comment')
            expected = None
            for binary in clients:
                rows, metrics = packet(binary, op='reference', slot=1, thread=thread, run='lookup',
                                       action='find-comments', argument='amber lantern')
                result = rows[-1]['result']
                assert result.splitlines()[1:] == [first[0].split()[2] + '  current  revised amber lantern'], result
                if expected is not None:
                    assert result == expected
                expected = result
                print(hashlib.sha256(binary.read_bytes()).hexdigest()[:12], count, *metrics, flush=True)
        assert (root / 'calls').read_text().splitlines() == ['called', 'called']
        return

    first = ref(clients[0], 'one', 'comment')[0].split()[2]
    print('client sha256 prefix, unrelated comments, Git children, wall ms, peak RSS bytes')
    for n in (0, 5):
        for _ in range(n):
            ref(clients[0], 'two', 'comment')
        for binary in clients:
            result, metrics = ref(binary, 'one', 'comments')
            assert [row.split()[0] for row in result.splitlines()[1:]] == [first], result
            assert metrics[0] > 0
            print(hashlib.sha256(binary.read_bytes()).hexdigest()[:12], n, *metrics)
    assert (root / 'calls').read_text().splitlines() == ['called', 'called']


if __name__ == '__main__':
    assert __debug__ and sys.platform == 'darwin' and len(sys.argv) > 1
    target = Path(__file__).resolve().parents[2] / 'target'
    with tempfile.TemporaryDirectory(dir=target, prefix='comments-') as d:
        search = sys.argv[1] == '--search'
        clients = sys.argv[2:] if search else sys.argv[1:]
        assert clients
        compare(Path(d), [Path(arg).resolve(strict=True) for arg in clients], search)
