package main

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"strings"
	"testing"
	"testing/synctest"
)

func TestPipe(t *testing.T) {
	full := "{}" + strings.Repeat(" ", maxRequest-2)
	reqs := "\n" + full + "\n" + full + " \n" + strings.Repeat("x", 1<<20) + "\n{}\n{"
	var result bytes.Buffer
	var accepted []string
	err := pipe(t.Context(), strings.NewReader(reqs), &result, func(ctx context.Context, raw []byte) ([]byte, error) {
		if _, ok := ctx.Deadline(); !ok {
			t.Fatal("unbounded call")
		}
		accepted = append(accepted, string(raw))
		return []byte("{\n \"x\": 1}"), nil
	})
	if !errors.Is(err, errIncomplete) || len(accepted) != 2 || accepted[0] != full || accepted[1] != "{}" {
		t.Fatalf("wrong lines %q / %v", accepted, err)
	}
	refused := string(invalid) + "\n"
	valid := "{\"x\":1}\n"
	if result.String() != refused+valid+refused+refused+valid {
		t.Fatalf("wrong order %q", result.String())
	}
}

func TestPipeStops(t *testing.T) {
	death := errors.New("dropped")
	for _, tc := range []struct {
		answer string
		err    error
	}{
		{"", death}, {"{}{}", nil}, {strings.Repeat(" ", maxReply) + "{}", nil},
	} {
		var result bytes.Buffer
		calls := 0
		err := pipe(t.Context(), strings.NewReader("{}\n{}\n"), &result, func(context.Context, []byte) ([]byte, error) {
			calls++
			return []byte(tc.answer), tc.err
		})
		if err == nil || result.Len() != 0 || calls != 1 {
			t.Fatal("continued after failure", err, calls, result.Len())
		}
	}
}

func TestPipeLateSuccess(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		var output bytes.Buffer
		calls := 0
		err := pipe(t.Context(), strings.NewReader("{}\n{}\n{}\n"), &output,
			func(ctx context.Context, raw []byte) ([]byte, error) {
				calls++
				if calls == 2 {
					// The reply and deadline can both be ready when a call returns.
					<-ctx.Done()
				}
				return raw, nil
			})
		if !errors.Is(err, context.DeadlineExceeded) || calls != 2 || output.String() != "{}\n" {
			t.Fatalf("late reply: %v calls=%d output=%q", err, calls, output.String())
		}
	})
}

// Cancels on its second Read, so the context is already done when the
// second record is complete.
type cancelOnRead struct {
	chunks []string
	cancel context.CancelFunc
	reads  int
}

func (r *cancelOnRead) Read(p []byte) (int, error) {
	r.reads++
	if r.reads == 2 {
		r.cancel()
	}
	if len(r.chunks) == 0 {
		return 0, io.EOF
	}
	n := copy(p, r.chunks[0])
	r.chunks = r.chunks[1:]
	return n, nil
}

func TestPipeCancelled(t *testing.T) {
	first := "{\"a\":1}\n"
	for _, tc := range []struct {
		name   string
		second string
		atRead bool
		calls  int
	}{
		// C1: the host is cancelled while the second call is pending and the
		// call still produces valid JSON.
		{"reply", "{}\n", false, 2},
		// C2: cancellation arrives while the second record is being read.
		{"read valid", "{}\n", true, 1},
		{"read refused", "x\n", true, 1},
	} {
		t.Run(tc.name, func(t *testing.T) {
			ctx, cancel := context.WithCancel(t.Context())
			defer cancel()
			input := &cancelOnRead{chunks: []string{"{}\n", tc.second, "{}\n"}, cancel: func() {}}
			if tc.atRead {
				input.cancel = cancel
			}
			var result bytes.Buffer
			calls := 0
			err := pipe(ctx, input, &result, func(c context.Context, raw []byte) ([]byte, error) {
				calls++
				if calls == 2 && !tc.atRead {
					cancel()
					if c.Err() == nil {
						t.Fatal("call context outlived its host")
					}
				}
				return []byte(fmt.Sprintf("{\"a\": %d}", calls)), nil
			})
			if !errors.Is(err, context.Canceled) || calls != tc.calls || result.String() != first {
				t.Fatalf("published after cancellation: %v calls=%d %q", err, calls, result.String())
			}
		})
	}
}
