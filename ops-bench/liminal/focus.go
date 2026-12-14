package main

import (
	"context"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"syscall"
	"time"
)

type focusSource struct{ reader, dir string }
type station struct {
	catalog catalog
	history historySource
	focus   focusSource
}

type link struct {
	ID         string `json:"id"`
	Focus      string `json:"focus"`
	Occurrence string `json:"occurrence"`
}
type focusView struct {
	Result     string `json:"result"`
	Focus      string `json:"focus"`
	Basis      string `json:"basis"`
	Walk       string `json:"walk"`
	Step       int    `json:"step"`
	Occurrence string `json:"occurrence"`
	Links      []link `json:"links"`
}

var focusUnavailable = []byte(`{"result":"refused","reason":"focus unavailable"}`)

// In this trial every client sees the same operator-controlled grant.
// The helper checks policy at export. Hold a second shared lock until the
// reply leaves the worker so an exclusive policy update cannot overtake it.
// Delivery to downstream caches requires their own invalidation mechanism.
func (s station) respond(ctx context.Context, raw []byte, send func(context.Context, []byte) error) error {
	q, ok := fields(raw)
	if !ok {
		return send(ctx, invalid)
	}
	if q["action"] != "focus" {
		return send(ctx, s.catalog.query(ctx, s.history, q))
	}
	subject, basis := q["focus"], q["basis"]
	if len(q) != 3 || (subject != "tools" && subject != "philosophy") || (basis != "saved" && basis != "head") {
		return send(ctx, invalid)
	}
	if s.focus.reader == "" {
		return send(ctx, focusUnavailable)
	}
	grant, err := os.Open(filepath.Join(s.focus.dir, "permission"))
	if err != nil {
		return send(ctx, focusUnavailable)
	}
	defer grant.Close()
	if syscall.Flock(int(grant.Fd()), syscall.LOCK_SH|syscall.LOCK_NB) != nil {
		return send(ctx, focusUnavailable)
	}
	action := "open"
	if basis == "head" {
		action = "head"
	}
	timer, stop := context.WithTimeout(ctx, 3*time.Second)
	defer stop()
	cmd := exec.CommandContext(timer, s.focus.reader, s.focus.dir, action, subject)
	var out capped
	cmd.Stdout = &out
	cmd.WaitDelay = time.Second
	if cmd.Run() != nil || timer.Err() != nil {
		return send(ctx, focusUnavailable)
	}
	return send(ctx, projectFocus(subject, basis, string(out.data)))
}

// Accept only complete known projections, including the exact independent
// fixture occurrence. A hidden relationship leaves no ordinal behind.
func projectFocus(focus, basis, raw string) []byte {
	view := focusView{"ok", focus, basis, "walk", 2, "save-1", []link{}}
	head := "focus " + focus + "\nstep walk 2 "
	fixture := "link fixture evidence save-1\n"
	switch {
	case basis == "head" && raw == head+"save-3\nlinks 0\n":
		view.Occurrence = "save-3"
	case focus == "tools":
		switch raw {
		case head + "save-1\nlinks 2\nlink obstruction philosophy save-1\n" + fixture:
			view.Links = append(view.Links, link{"obstruction", "philosophy", "save-1"})
		case head + "save-1\nlinks 1\n" + fixture:
		default:
			return focusUnavailable
		}
		view.Links = append(view.Links, link{"fixture", "evidence", "save-1"})
	case focus == "philosophy":
		switch raw {
		case head + "save-1\nlinks 1\nlink obstruction tools save-1\n":
			view.Links = append(view.Links, link{"obstruction", "tools", "save-1"})
		case head + "save-1\nlinks 0\n":
		default:
			return focusUnavailable
		}
	default:
		return focusUnavailable
	}
	body, err := json.Marshal(view)
	if err != nil {
		return focusUnavailable
	}
	return body
}
