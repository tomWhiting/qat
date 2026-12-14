package main

import (
	"context"
	"encoding/json"
	"errors"
	"os/exec"
	"strings"
	"time"
)

// Only the public projection of the B3 experiment is available over Liminal.
// Neither paths, permissions nor the operation passed to the reader are
// caller-supplied. A fresh reader rechecks the private basis on every call.
type historySource struct{ reader, dir string }
type publicHistory struct {
	Result   string   `json:"result"`
	Basis    string   `json:"basis"`
	Attempts int      `json:"attempts"`
	Reviews  int      `json:"reviews"`
	Links    []string `json:"links"`
}

var unavailable = []byte(`{"result":"refused","reason":"history unavailable"}`)

type capped struct{ data []byte }

func (b *capped) Write(p []byte) (int, error) {
	if len(b.data)+len(p) > 1024 {
		return 0, errors.New("history reply exceeds budget")
	}
	b.data = append(b.data, p...)
	return len(p), nil
}

func (h historySource) read(ctx context.Context, basis string) []byte {
	action := "open"
	switch basis {
	case "saved":
	case "head":
		action = "head"
	default:
		return invalid
	}
	if h.reader == "" {
		return unavailable
	}
	timer, stop := context.WithTimeout(ctx, 3*time.Second)
	defer stop()
	cmd := exec.CommandContext(timer, h.reader, h.dir, action, "revoked")
	var out capped
	cmd.Stdout = &out
	cmd.WaitDelay = time.Second
	if err := cmd.Run(); err != nil || timer.Err() != nil {
		return unavailable
	}
	return project(basis, string(out.data))
}

// B3 has two independent bounded prefixes. Reject unexpected labels,
// including unrecognised private records, before constructing any reply.
func project(basis, raw string) []byte {
	lines := strings.Split(raw, "\n")
	if len(lines) < 6 || lines[len(lines)-1] != "" {
		return unavailable
	}
	view := publicHistory{Result: "ok", Basis: basis, Attempts: 2, Reviews: 1}
	attempts := []string{"attempt 1 failed", "attempt 8 succeeded"}
	reviews := []string{"review public tail"}
	if basis == "head" && lines[0] == "attempts 3" {
		view.Attempts++
		attempts = append(attempts, "attempt 9 succeeded retry-of 1")
	} else if lines[0] != "attempts 2" {
		return unavailable
	}
	if basis == "head" && lines[1] == "reviews 2" {
		view.Reviews++
		reviews = append(reviews, "review later public review")
	} else if lines[1] != "reviews 1" {
		return unavailable
	}
	if len(lines) != view.Attempts+view.Reviews+3 {
		return unavailable
	}
	for i, expected := range append(attempts, reviews...) {
		link, ok := strings.CutPrefix(lines[i+2], "link ")
		if !ok || link != expected {
			return unavailable
		}
		view.Links = append(view.Links, link)
	}
	encoded, err := json.Marshal(view)
	if err != nil {
		return unavailable
	}
	return encoded
}
