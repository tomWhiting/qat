package main

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// Record the actual process arguments and receipt before the worker returns.
// Only the transport is replaced. Use the public CLI entry and real filesystem.
func transport(t *testing.T) string {
	t.Helper()
	root := t.TempDir()
	out := filepath.Join(root, "two stages")
	t.Setenv("OUT", out)
	t.Setenv("PATH", root+":"+os.Getenv("PATH"))
	t.Setenv("LYX_HOME", root)
	if err := os.WriteFile(filepath.Join(root, "nix-instantiate"), []byte("#!/bin/sh\necho '\"claude-code\"'\n"), 0700); err != nil {
		t.Fatal(err)
	}
	script := `#!/bin/sh
set -eu
test "$1" = dispatch
test "$2" = --headless
case "$3" in --as) label=$4;; *) exit 7;; esac
stage=work
kind=plan
if test -d "$OUT/review"; then stage=review; kind=review-intent; fi
dir=$OUT/$stage
cp "$dir/run.json" "$dir/before"
printf '%s\0' "$@" > "$dir/args"
echo "$stage" >> "$OUT/calls"
if test "$stage" = "$FAIL_AT"; then exit 8; fi
printf '{"session":"%s","result":' "$label"
cat "pairs/$kind/result.json"
printf '}\n'
`
	t.Setenv("FAIL_AT", "")
	if err := os.WriteFile(filepath.Join(root, "lyx"), []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	return out
}

func TestHeadlessHandoff(t *testing.T) {
	out := transport(t)
	args := []string{"dispatch", "pairs/plan/task.json", out, "--auto", "--review", "pairs/review-intent/task.json", "--reviewer", "critic"}
	if err := run(args); err != nil {
		t.Fatal(err)
	}
	seen := map[string]bool{}
	for _, stage := range []string{"work", "review"} {
		dir := filepath.Join(out, stage) + "/"
		var before, after object
		for file, dest := range map[string]*object{"before": &before, "run.json": &after} {
			if err := json.Unmarshal(read(t, dir+file), dest); err != nil {
				t.Fatal(err)
			}
		}
		label := before["label"].(string)
		if before["status"] != "attempting" || seen[label] || after["session"] != label || after["status"] != "returned" {
			t.Fatal(before, after)
		}
		seen[label] = true
		task, err := load(dir + "task.json")
		if err != nil {
			t.Fatal(err)
		}
		profile := defaultProfile
		if stage == "review" {
			profile = "critic"
			ctx := task.data["context"].([]any)
			exhibit := ctx[len(ctx)-1].(object)["content"].(string)
			expected := encode(object{"task": json.RawMessage(read(t, out+"/work/task.json")), "result": json.RawMessage(read(t, out+"/work/result.json"))}, false)
			if exhibit != string(expected) {
				t.Fatal("review lost worker material")
			}
		}
		cwd, _ := os.Getwd()
		expected := []string{"dispatch", "--headless", "--as", label, "--cwd", cwd, "--prompt", task.prompt(), "--schema", string(encode(task.schema(), false)), profile}
		if stage == "work" {
			expected = append(expected, "--permission-mode", "auto")
		}
		if string(read(t, dir+"args")) != strings.Join(expected, "\x00")+"\x00" {
			t.Fatal("dispatch arguments differ from bound task")
		}
		if !bytes.Equal(read(t, dir+"result.json"), bytes.TrimSpace(read(t, "pairs/"+task.kind+"/result.json"))) {
			t.Fatal("raw return changed")
		}
		if len(read(t, dir+"output.md")) == 0 {
			t.Fatal("missing Markdown")
		}
	}
	if run(args) == nil || string(read(t, out+"/calls")) != "work\nreview\n" {
		t.Fatal("result overwritten or repeated dispatch")
	}
}

func TestFailedCall(t *testing.T) {
	for _, stage := range []string{"work", "review"} {
		t.Run(stage, func(t *testing.T) {
			out := transport(t)
			t.Setenv("FAIL_AT", stage)
			if run([]string{"dispatch", "pairs/plan/task.json", out, "--review", "pairs/review-intent/task.json"}) == nil {
				t.Fatal("failure swallowed")
			}
			calls := "work\n"
			if stage == "review" {
				calls += "review\n"
				read(t, out+"/work/output.md")
			}
			if string(read(t, out+"/calls")) != calls {
				t.Fatal("unexpected retry or second stage")
			}
			if !bytes.Contains(read(t, out+"/"+stage+"/run.json"), []byte(`"status": "failed"`)) {
				t.Fatal("missing failure receipt")
			}
		})
	}
}

func TestRejectBeforeLaunch(t *testing.T) {
	out := transport(t)
	if run([]string{"dispatch", "pairs/plan/task.json", out, "--review", "pairs/design/task.json"}) == nil {
		t.Fatal("accepted a design as a review")
	}
	if _, err := os.Stat(out); !os.IsNotExist(err) {
		t.Fatal("launched before binding review")
	}
}

func TestPromptOnlyProfile(t *testing.T) {
	out := transport(t)
	eval := filepath.Join(os.Getenv("LYX_HOME"), "nix-instantiate")
	if err := os.WriteFile(eval, []byte("#!/bin/sh\ncase \"$*\" in *critic.nix*) echo '\"pi\"';; *) echo '\"claude-code\"';; esac\n"), 0700); err != nil {
		t.Fatal(err)
	}
	err := run([]string{"dispatch", "pairs/plan/task.json", out, "--review", "pairs/review-intent/task.json", "--reviewer", "critic"})
	if err == nil || !strings.Contains(err.Error(), "native structured output") {
		t.Fatalf("prompt-only profile accepted: %v", err)
	}
	if _, err := os.Stat(out); !os.IsNotExist(err) {
		t.Fatal("work started before choosing a suitable reviewer")
	}
}
