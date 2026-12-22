"""Only Claude is simulated. Use real CLI, Bash, MCP, Git and assignment workers."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def claude():
    def option(key):
        return sys.argv[sys.argv.index(key) + 1]

    message = json.loads(input())["message"]["content"]
    tools = option("--allowedTools").split(",")
    server = json.loads(option("--mcp-config"))["mcpServers"]["touchstone"]
    def request(method, **params):
        line = json.dumps(dict(id=1, jsonrpc="2.0", method=method, params=params)) + "\n"
        data = subprocess.check_output([server["command"], *server["args"]], input=line,
            text=True, timeout=10, env=dict(HOME=os.getcwd(), PATH="/usr/bin:/bin", **server["env"]))
        return json.loads(data)["result"]
    declarations = request("tools/list")["tools"]
    names = [t["name"] for t in declarations]
    assert tools == ["mcp__touchstone__" + name for name in names]
    if isinstance(message, list) and message[-1]['text'].endswith('review chosen answer'):
        # Back on the root branch: selected Markdown, not the grandchild's
        # full history, private profile or tool restrictions.
        context, prompt = message
        data = context['text']
        assert 'private scope' not in data and 'touch bad' not in data, data
        row = json.loads(data.removeprefix('Context\n').removesuffix('\n\nCurrent request\n'))
        assert row['ref'] == Path('chosen').read_text() and row['text'] == 'child completed', row
        read = dict(description='Read the selected revision', ref=row['ref'])
        if prompt['text'] == 'review chosen answer':
            assert names == ['shell', 'agent', 'bind', 'follow']
            assert 'answer:JOB' in declarations[-1]['description']
            result = request('tools/call', name='follow', arguments=read)
            answer = 'received via follow'
        else:
            assert names == ['shell'] and '"$LONGHAND"' in prompt['text']
            assert request('tools/call', name='follow', arguments=read)['isError']
            result = request('tools/call', name='shell', arguments=dict(
                description=read['description'], command='"$LONGHAND" text ' + row['ref']))
            answer = 'received via shell'
        item, = json.loads(result['content'][0]['text'])['items']
        assert item['text'] == row['text'], item
    elif message == "ordinary":
        assert names == ["shell", "agent", "bind", "follow"]
        answer = "normal"
    else:
        assert names == ["shell"] and 'pipe' not in declarations[0]['inputSchema']['properties']
        assert request("tools/call", name="agent", arguments={})["isError"]
        assert request("tools/call", name="shell", arguments=dict(description="bad", command="touch bad",
                       pipe=dict(tool="follow",description="next")))["isError"]
        assert not Path("bad").exists()
        if isinstance(message, list):
            context, prompt = (p['text'] for p in message)
            assert 'private scope' not in context and 'local direction' not in context
        else:
            prompt = message
        if prompt == "second":
            answer = "child completed"
        else:
            assert prompt == ("private scope\n\n---\n\n" + Path('direction').read_bytes().decode()
                              + "\n\n---\n\n" + Path('expected').read_bytes().decode()), repr(prompt)
            # No Agent tool. Launch through the sole advertised tool, then return its ID.
            shell = request('tools/call', name='shell', arguments=dict(description='delegate',
                command='printf second | "$LONGHAND" agent -', brief=True))
            item = json.loads(shell['content'][0]['text'])['items'][0]
            assert item['status'] == 'done', item
            answer = item['text'].strip()
    print(json.dumps(dict(type='system', subtype='init', tools=tools)))
    print(json.dumps(dict(type='result', subtype='success', is_error=False, result=answer)))


def check(cli, legacy, root):
    peer = root/'peer'
    peer.write_text(f'#!{sys.executable} -IB\n' + Path(__file__).read_text())
    peer.chmod(0o700)
    env = dict(HOME=str(root), PATH='/usr/bin:/bin', TOUCHSTONE_CLAUDE=str(peer),
               TOUCHSTONE_PROVIDER='claude', TOUCHSTONE_CODEX='/bin/false')
    def run(*args, data=b'', ok=True, exe=cli):
        result = subprocess.run([exe, *args], env=env, cwd=root, input=data, capture_output=True, timeout=20)
        assert (result.returncode == 0) == ok, (args, result)
        return result.stdout
    assert b'Longhand' in run('--help')
    history = Path(run('init', exe=legacy).decode().strip())
    env['TOUCHSTONE_HISTORY'] = str(history)
    profiles = root/'.touchstone/profiles'
    profiles.mkdir(parents=True, exist_ok=True)
    (profiles/'trial.md').write_text('---\ntools: [shell]\n---\nprivate scope')
    text = 'Résumé `$(touch bad)`\r\n```bash\ntouch bad\n```\n\n'.encode()
    (root/'expected').write_bytes(text)
    ref = run('text', '-', data=text).decode().strip()
    assert run('text', ref) == text and not (root/'bad').exists()
    next(history.glob('*/*/*/*.md')).write_text('edited afterwards')
    assert run('text', ref, exe=legacy) == text
    assert not json.loads(run('ps'))['items']
    # Pin a subrange of an earlier note, never the changed file. Re-slicing is
    # relative to the selected bytes and cannot escape them into the parent.
    part = run('passage', ref, '1..8').decode().strip()
    assert run('text', part) == 'ésumé'.encode()
    assert run('text', run('passage', part, '2..5').decode().strip()) == b'sum'
    for span in ['0..1', '0..8', '0..0', '2..1', '0..18446744073709551615', 'x', '+1..3']:
        assert not run('passage', part, span, ok=False)
    assert not run('passage', ref, '1..8', 'extra', ok=False)
    direction = b'---\ntools: []\n---\nlocal direction\r\n  '
    (root/'direction').write_bytes(direction)
    note = run('text', '-', data=b'X' + direction + b'Y').decode().strip()
    rules = run('passage', note, f'1..{len(direction)+1}').decode().strip()
    group = run('bind', ref, rules).decode().strip()
    for bad in [group, 'HEAD', ref[:10]]:
        assert not run('agent', '--instructions', bad, '--from', ref, ok=False)
    for data in [b'', b'\xff', b'\x00', b'x' * 1048577]:
        run('text', '-', data=data, ok=False)
        run('agent', '-', data=data, ok=False)
    for args in [['--from', 'HEAD'], ['--', '   '], ['--from', ref, '-'],
                 ['--profile', 'bad/name', '--', 'do not send']]:
        run('agent', *args, ok=False)
    # A malformed invocation must not drain the prompt before rejecting it.
    for flag, value in [('--anchor', ref), ('--profile', 'trial'), ('--provider', 'claude'),
                        ('--model', 'test'), ('--description', 'test'), ('--instructions', rules)]:
        with (root/'expected').open('rb') as prompt:
            result = subprocess.run([cli, 'agent', flag, value, flag, value, '-'],
                env=env, cwd=root, stdin=prompt, capture_output=True, timeout=20)
            assert result.returncode != 0 and not result.stdout, (flag, result)
            assert prompt.tell() == 0, (flag, prompt.tell())
    assert not json.loads(run('ps'))['items']
    def wait(job):
        deadline = time.monotonic() + 15
        while True:
            row, = json.loads(run('show', job))['items']
            if row.get('status') != 'unknown':
                assert row['status'] == 'done', row
                return row['text']
            assert time.monotonic() < deadline, row
            time.sleep(.05)
    job = run('agent', '--profile', 'trial', '--instructions', rules, '--from', ref).decode().strip()
    child = wait(job)
    links = json.loads(run('show', job))['items'][0]['links']
    assert dict(relation='instructions', ref=rules) in links and dict(relation='source', ref=ref) in links
    # A nested action's mutable status belongs to its submitting branch.
    env['TOUCHSTONE_HISTORY'] = str(history.parent / ('job-' + job))
    assert wait(child) == 'child completed'
    result = json.loads(run('show', child))['items'][0]['result']
    chosen = run('answer', child).decode().strip()
    assert chosen != result
    env['TOUCHSTONE_HISTORY'] = str(history)
    assert not run('answer', child, ok=False), 'nested state escaped the submitting branch'
    assert run('text', chosen, exe=legacy) == b'child completed'
    (root/'chosen').write_text(chosen)
    for flags, route in [([], 'follow'), (['--profile', 'shell-only'], 'shell')]:
        review = run('agent', *flags, '--anchor', chosen, '--', 'review chosen answer')
        assert wait(review.decode().strip()) == 'received via ' + route
    assert json.loads(run('show', result))['items'][0]['text'] == 'child completed'
    assert wait(run('agent', '--', 'ordinary').decode().strip()) == 'normal'
    assert not (root/'bad').exists()
    assert ref in run('show', job).decode()
    print('Pinned text, stale worktree, shell-only child, CLI grandchild, ordinary sibling: OK')


if '--print' in sys.argv:
    claude()
else:
    with tempfile.TemporaryDirectory(dir=Path('../target').resolve()) as directory:
        check(*(str(Path(p).resolve()) for p in sys.argv[1:]), Path(directory))
