package main

import (
	"bytes"
	"context"
	"errors"
	"io"
	"strings"
	"testing"
	"testing/iotest"
)

const readGoal = `{"role":"goal","case":"membership","action":"read"}`

func recordingCatalog(t *testing.T) catalog {
	t.Helper()
	c, err := loadCatalog(strings.NewReader(small()))
	if err != nil {
		t.Fatal(err)
	}
	return c
}

func TestRecordPreflight(t *testing.T) {
	c := recordingCatalog(t)
	full := readGoal + strings.Repeat(" ", maxRequest-len(readGoal))
	for n, bad := range []string{
		"", "\n", readGoal, readGoal + "\n\n", readGoal + "\n" + readGoal,
		full + " \n", strings.Repeat(readGoal+"\n", 65), readGoal + "{}\n", readGoal + "\xff\n",
		`{"action":"history","basis":"saved"}` + "\n",
		`{"action":"focus","focus":"tools","basis":"saved"}` + "\n",
		`{"action":"write","case":"membership","role":"goal"}` + "\n",
		`{"action":"read","case":"unknown","role":"goal"}` + "\n",
		`{"action":"read","case":"membership","role":"unknown"}` + "\n",
		`{"action":"read","case":"membership","role":"goal","r\u006fle":"gap"}` + "\n",
		readGoal[:len(readGoal)-1] + `,"access":"private"}` + "\n",
		readGoal[:len(readGoal)-1] + `,"revision":"abc"}` + "\n",
		readGoal[:len(readGoal)-1] + `,"revision":"` + strings.Repeat("F", 40) + `"}` + "\n",
	} {
		if _, err := prepare(c, strings.NewReader(bad)); err == nil || strings.Contains(err.Error(), "private") {
			t.Fatalf("unsafe preflight at input %d", n)
		}
	}
	broken := io.MultiReader(strings.NewReader(readGoal+"\n"), iotest.ErrReader(errors.New("private")))
	if _, err := prepare(c, broken); err == nil || strings.Contains(err.Error(), "private") {
		t.Fatal("ignored or exposed read error")
	}
	i, err := prepare(c, strings.NewReader(strings.Repeat(full+"\n", 64)))
	if err != nil {
		t.Fatal(err)
	}
	calls := 0
	data, err := i.record(t.Context(), func(ctx context.Context, q []byte) ([]byte, error) {
		calls++
		return c.answer(ctx, historySource{}, q), nil
	})
	if err != nil || calls != 64 || bytes.Count(data, []byte(`"id":"step-`)) != 64 ||
		!bytes.Contains(data, []byte(`"id":"step-64"`)) || len(data) > 4<<20 {
		t.Fatal("lost a read at the limit")
	}
}

func TestRecordPublic(t *testing.T) {
	c := recordingCatalog(t)
	pin, other := strings.Repeat("f", 40), strings.Repeat("0", 40)
	normalized := `{"action":"read","case":"membership","revision":"` + pin + `","role":"goal"}`
	wrong := strings.Replace(normalized, pin, other, 1)
	i, err := prepare(c, strings.NewReader(readGoal+"\n"+wrong+"\n"+normalized+"\n"))
	if err != nil {
		t.Fatal(err)
	}
	requests := []string{normalized, wrong, normalized}
	answer := `{"result":"ok","case":"membership","revision":"` + pin + `","matches":[{"role":"goal","path":"SPEC.md","first":1,"last":2,"byte":0,"text":"π\nab"}],"more":false}`
	refusal := `{"result":"refused","reason":"revision unavailable"}`
	expected := `{"version":1,"subject":"ops.bench.evidence","steps":[` +
		`{"id":"step-1","request":` + normalized + `,"reply":` + answer + `},` +
		`{"id":"step-2","request":` + wrong + `,"reply":` + refusal + `},` +
		`{"id":"step-3","request":` + normalized + `,"reply":` + answer + `}]}` + "\n"
	calls := 0
	var reuse []byte
	var previous context.Context
	data, err := i.record(t.Context(), func(ctx context.Context, q []byte) ([]byte, error) {
		if previous != nil && previous.Err() == nil {
			t.Fatal("previous call still live")
		}
		previous = ctx
		if _, ok := ctx.Deadline(); !ok || calls >= len(requests) || string(q) != requests[calls] {
			t.Fatal("wrong request or missing deadline")
		}
		calls++
		reuse = append(reuse[:0], c.answer(ctx, historySource{}, q)...)
		return reuse, nil
	})
	if err != nil || calls != len(requests) || string(data) != expected {
		t.Fatal("wrong recorded trace")
	}
}

func TestRecordAtomic(t *testing.T) {
	c := recordingCatalog(t)
	i, err := prepare(c, strings.NewReader(strings.Repeat(readGoal+"\n", 3)))
	if err != nil {
		t.Fatal(err)
	}
	for _, mode := range []string{"cancelled", "drop", "empty", "changed", "space", "oversize", "cancel-last"} {
		ctx, cancel := context.WithCancel(t.Context())
		calls, want := 0, 2
		if mode == "cancelled" {
			cancel()
			want = 0
		}
		if mode == "cancel-last" {
			want = 3
		}
		data, err := i.record(ctx, func(child context.Context, q []byte) ([]byte, error) {
			calls++
			reply := c.answer(child, historySource{}, q)
			if calls == want {
				switch mode {
				case "drop":
					return reply, errors.New("private")
				case "empty":
					return nil, nil
				case "changed":
					return bytes.Replace(reply, []byte("SPEC.md"), []byte("private"), 1), nil
				case "space":
					return append(reply, ' '), nil
				case "oversize":
					return bytes.Repeat([]byte("x"), maxReply+1), nil
				case "cancel-last":
					cancel()
				}
			}
			return reply, nil
		})
		cancel()
		if err == nil || strings.Contains(err.Error(), "private") || data != nil || calls != want {
			t.Fatalf("%s published, leaked or continued", mode)
		}
	}
}
