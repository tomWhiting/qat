package main

import (
	"bytes"
	"context"
	"errors"
	"strings"
	"testing"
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
