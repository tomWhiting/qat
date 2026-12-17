"""Take one process-tree sample excluding the fixture shell and its ancestors."""
import subprocess


def visible_rss(host, shell):
    table = subprocess.check_output(["ps","-axo","pid=,ppid=,rss="],text=True)
    rows = [list(map(int,line.split())) for line in table.splitlines()]
    def child(parent):
        matches=[pid for pid,ppid,_ in rows if ppid==parent]
        assert len(matches)==1,matches
        return matches[0]
    owner=child(shell)
    roles=dict(host=host, provider=child(host), owner=owner, renderer=child(owner))
    sizes={pid:size for pid,_,size in rows}
    return {role:sizes[pid] for role,pid in roles.items()}
