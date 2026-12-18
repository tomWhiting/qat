"""Inspect restrictions and run one project skill beside an unsent draft."""
import json
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from smoke import Terminal, binary, check, cli, directory, env, root


def test():
    env.update(HOME=str(directory), CLAUDE_CONFIG_DIR=str(directory / "config"),
               ROOST_PROVIDER=str(binary.with_name("roost-claude")), ROOST_CLAUDE_BYPASS="0",
               ROOST_CLAUDE=str(root / "tests/claude_stream.py"))
    local = directory / ".agents/skills/local-only"
    local.mkdir(parents=True)
    (local / "SKILL.md").write_text("Local but absent from the provider's listing.")
    cli("start")
    try:
        cli("ask", "state")
        check(1, "State state")
        before = cli("show", "1")
        data = cli("catalog", "1")
        for row in (
            "skill\treview-work\tproject · skill · Inspect current work",
            "unavailable-skill\tcolor\tbuiltin · command · Runs only",
            "unavailable-skill\tlocal-only\tproject · .agents · skill · Found locally",
            "unavailable-permission\tbypassPermissions\tClaude was started without",
            "agent\tExplore\tFind code", "server\tdocs\tconnected", "plugin\ttools\ttools@fixture",
        ):
            assert row in data, (row, data)
        assert "/private/fixture" not in data and "person@example" not in data
        for name in ("color", "local-only", "Explore", "docs", "tools"):
            cli("skill", "1", name, ok=False)
        cli("permission", "1", "bypassPermissions", ok=False)

        t = Terminal("attach", "1")
        t.expect(b"1/1")
        t.send(b"/skills\r")
        t.expect(b"Runs only in the Claude Code terminal", plain=True)
        t.send(b"color\t\rX")
        t.expect(b"/skills colorX", plain=True)
        t.send(b"\x15keep draft")
        t.expect(b"keep draft")

        def blocked(keys, reason):
            t.send(b"\x17c" + keys)
            t.expect(reason, plain=True)
            # Neither Enter nor confirmation must launch the action. The
            # query remains editable, and Esc returns to the same draft.
            t.send(b"\r\x19\x15zzzzzz")
            t.expect(b"No matches")
            t.send(b"\x1b")
            t.expect(b"\x1b[20;14H")

        blocked(b"color", b"Runs only in the Claude Code terminal")
        blocked(b"local-only", b"Found locally but not loaded")
        blocked(b"permissions\rbypassPermissions", b"allowDangerouslySkipPermissions")
        assert cli("show", "1") == before
        assert json.loads(cli("settings", "1"))["permission"] == "default"
        t.send(b"\x17cbrowse skills\r")
        t.expect(b"Agent definition", plain=True)
        t.send(b"review-work\x1b[C")
        t.expect(b"Optional instructions")
        t.send(b"check\r")
        t.expect(b"State /review-work check", plain=True)
        t.send(b"!")
        t.expect(b"keep draft!", plain=True)
        assert "keep draft" not in cli("show", "1")
        t.send(b"\x15")
        t.detach()
        print("Project origin, disabled commands, permission restrictions and draft retention OK")
    finally:
        cli("stop", "--force")


if __name__ == "__main__":
    assert __debug__
    directory.mkdir(mode=0o700)
    try:
        test()
    finally:
        shutil.rmtree(directory)
