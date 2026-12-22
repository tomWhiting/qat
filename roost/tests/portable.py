"""Exercise the actual zip on macOS or the actual tarball on Linux as a new user."""
from pathlib import Path
import platform
import subprocess
import sys
import tarfile
import tempfile
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import smoke
from tools import View


def extract(archive, root):
    if sys.platform == 'linux':
        files = ['try-roost', 'README.txt', 'bin/offline', 'bin/copy', 'bin/trial.sh']
        files += [f'bin/{arch}/{name}' for arch in ['aarch64', 'x86_64']
                  for name in ['roost', 'roost-longhand']]
        with tarfile.open(archive) as tar:
            assert sorted(tar.getnames()) == sorted('Roost-Linux/' + name for name in files)
            for member in tar:
                assert member.isfile() and not member.uname and not member.gname
                assert member.mode == (0o644 if member.name.endswith(('.txt', '.sh')) else 0o755)
        subprocess.run(['tar', '-xzf', archive, '-C', root], check=True)
        return root / 'Roost-Linux' / 'try-roost'
    with zipfile.ZipFile(archive) as z:
        assert sorted(z.namelist()) == sorted('Roost/' + name for name in [
            'bin/roost', 'bin/roost-longhand', 'bin/offline', 'bin/trial.sh', 'Try Roost.command', 'Read me.txt'])
        assert z.testzip() is None
    subprocess.run(['ditto', '-x', '-k', archive, root], check=True)
    return root / 'Roost' / 'Try Roost.command'


def info(flag):
    return subprocess.check_output([smoke.binary, flag], env=smoke.env, cwd=smoke.directory,
                                   text=True, timeout=10)


def clipboard(folder, root):
    # Exercise the packaged clipboard adapter without touching a real display.
    helper = folder / 'bin/copy'
    env = dict(PATH=str(root))
    for name in ('wl-copy', 'xclip', 'xsel'):
        stub = root / name
        stub.write_text('#!/bin/sh\nprintf "%s\\n" "${0##*/} $*"\n/bin/cat\n')
        stub.chmod(0o700)
    payload = b'example\nsecond line\n'
    def copy(**display):
        return subprocess.check_output([helper], env={**env, **display}, input=payload, timeout=5)
    assert copy(WAYLAND_DISPLAY='test', DISPLAY='test') == b'wl-copy \n' + payload
    assert copy(DISPLAY='test') == b'xclip -selection clipboard\n' + payload
    (root / 'xclip').unlink()
    assert copy(DISPLAY='test') == b'xsel --clipboard --input\n' + payload
    assert subprocess.run([helper], env=env, input=payload, timeout=5).returncode != 0


def test(archive, root):
    home = root / 'New account'
    home.mkdir()
    smoke.directory = root
    smoke.env = dict(HOME=str(home), TERM='xterm-256color', PATH='/usr/bin:/bin:/usr/sbin:/sbin',
                     TOUCHSTONE_HISTORY='/missing', ROOST_TOUCHSTONE='/missing',
                     TOUCHSTONE_AGENT='/missing', TOUCHSTONE_HOME='/missing')
    smoke.binary = extract(archive, root)
    folder = smoke.binary.parent
    if sys.platform == 'linux':
        clipboard(folder, root)
        demo = home / '.local/share/roost-tryout'
        assert str(demo) in info('--paths')
        smoke.env['XDG_DATA_HOME'] = 'relative'
        assert str(demo) in info('--paths')
        smoke.env['XDG_DATA_HOME'] = str(home / 'Local data')
        demo = home / 'Local data/roost-tryout'
        assert f'/bin/{platform.machine()}/roost-longhand' in info('--paths')
    else:
        demo = home / 'Library/Application Support/Roost Tryout'
    assert str(demo) in info('--paths')
    assert 'Ready for offline notes' in info('--check')
    # Docker Desktop's x86 translator creates .cache/rosetta even for /bin/sh.
    assert not demo.exists() and all(p.name == '.cache' for p in home.iterdir())
    original = 'Two moons over Tharsis 🌋'
    v = View()
    v.until('Welcome to Roost')
    v.send(b'/longhand path\r')
    # Paths wrap at terminal cell boundaries, including in the middle of a name.
    path_view = v.until('Private view').splitlines()
    displayed = ''.join(row[2:] for row in path_view[2:-1])
    v.press(b'\x1b')
    v.until('Welcome to Roost')
    v.send(b'/note\r')
    v.until('New note')
    v.send(original.encode())
    v.until('Two moons')
    v.click('[Save]')
    v.until('Saved ')
    v.press(b'\x1b')
    v.until('Welcome to Roost')
    v.detach()
    assert not list((demo / '.roost').glob('*.sock'))
    ident = (demo / 'welcome.id').read_text().strip()
    repo = demo / '.touchstone/sessions' / ident / 'prime'
    assert displayed == str(repo), (displayed, repo)
    assert str(repo) in info('--paths')
    notes = [p for p in repo.glob('*/*/*/*.md') if p.read_text() == original]
    assert len(notes) == 1
    target = root / 'Moved copy — Roost'
    folder.rename(target)
    smoke.binary = target / smoke.binary.name
    assert str(target) in info('--paths') and str(repo) in info('--paths')
    v = View()
    v.until('Welcome to Roost')
    v.send(b' n')
    v.until('pinned · Note')
    v.press(b'note ', b'\r')
    v.until('Two moons')
    v.send(b'e')
    v.until('[Save]')
    v.send(b'!\x1b[Zs')
    v.until('Saved ')
    v.press(b'\x1b')
    v.until('Welcome to Roost')
    v.detach()
    assert not list((demo / '.roost').glob('*.sock'))
    assert notes[0].read_text() == original + '!'
    assert (demo / 'welcome.id').read_text().strip() == ident
    assert not (home / '.touchstone').exists() and not (home / '.roost').exists()
    assert not list(target.rglob('.roost')) and not list(target.rglob('*.md'))
    print('Extract, setup, isolated launch, save, quit, relocate, find and revise OK')
    # Simulate missing Git in a private copy; never change installed tools.
    launcher = smoke.binary.read_text().replace('git --version >/dev/null 2>&1', 'return 1')
    smoke.binary = target / 'Simulate no Git.command'
    smoke.binary.write_text(launcher)
    smoke.binary.chmod(0o700)
    smoke.env.pop('XDG_DATA_HOME', None)
    smoke.env['HOME'] = str(root / 'Without Git')
    t = smoke.Terminal()
    t.expect(b'No Git found')
    t.send(b'\r')
    t.expect(b'\x1b[?1049h')
    t.detach()
    assert not list((root / 'Without Git').rglob('*.sock'))
    assert not list((root / 'Without Git').rglob('.touchstone'))
    print('Simulated no-Git fallback OK')


if __name__ == '__main__':
    assert __debug__
    with tempfile.TemporaryDirectory(dir='/tmp', prefix='roost-try-') as tmp:
        test(Path(sys.argv[1]).resolve(strict=True), Path(tmp).resolve())
