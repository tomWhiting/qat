package main

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"reflect"
	"testing"
)

func read(t *testing.T, path string) []byte {
	t.Helper()
	v, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return v
}

func TestCatalogue(t *testing.T) {
	entries, err := catalogue.ReadDir("pairs")
	if err != nil || len(entries) != 13 || len(entries) != len(stages) {
		t.Fatalf("embedded examples: %d, %v", len(entries), err)
	}
	for _, entry := range entries {
		k := entry.Name()
		t.Run(k, func(t *testing.T) {
			p := "pairs/" + k + "/"
			example, err := catalogue.ReadFile(p + "task.json")
			if err != nil {
				t.Fatal(err)
			}
			b, err := parse(example)
			if err != nil || b.kind != k {
				t.Fatalf("example %s: %v", k, err)
			}
			for name, s := range map[string]object{"input": input(k), "output": b.schema()} {
				var want, got any
				if err = json.Unmarshal(read(t, p+name+".schema.json"), &want); err != nil {
					t.Fatal(err)
				}
				raw := encode(s, false)
				if err = json.Unmarshal(raw, &got); err != nil || !reflect.DeepEqual(want, got) {
					t.Fatalf("%s schema drift", name)
				}
				if bytes.Contains(raw, []byte("\"$ref\"")) || bytes.Contains(raw, []byte("\"$schema\"")) {
					t.Fatal("schema must be self-contained")
				}
				var result json.RawMessage
				if name == "output" {
					result = read(t, p+"result.json")
				}
				text, _, err := render(b, result)
				if err != nil || text != string(read(t, p+name+".md")) {
					t.Fatalf("%s Markdown drift: %v", name, err)
				}
			}
		})
	}
}

func TestFittedSchema(t *testing.T) {
	b, err := parse([]byte(`{"title":"Fix","kind":"implement","context":[],"stories":[{"id":"Reader","text":"Read."}],"criteria":[{"id":"C-7","text":"Hear."}]}`))
	if err != nil {
		t.Fatal(err)
	}
	s := b.schema()
	if !reflect.DeepEqual(s["required"], []string{"responses"}) {
		t.Fatal("worker asked for known metadata")
	}
	rows := s["properties"].(object)["responses"].(object)
	if !reflect.DeepEqual(rows["required"], []string{"Reader", "C-7"}) {
		t.Fatal("wrong IDs")
	}
	for _, id := range []string{"Reader", "C-7"} {
		answer := rows["properties"].(object)[id].(object)
		if !reflect.DeepEqual(answer["required"], []string{"met", "how", "evidence", "notes"}) {
			t.Fatalf("wrong fields for %s", id)
		}
		e := answer["properties"].(object)["evidence"].(object)
		if e["minItems"] != 1 || !bytes.Contains(encode(e, false), []byte("none supplied")) {
			t.Fatal("missing evidence contract")
		}
	}
}

func TestBadBrief(t *testing.T) {
	for _, tail := range []string{
		`"criteria":[]`,
		`"criteria":[{"id":"C","text":" "}]`,
		`"criteria":[{"id":"X","text":"x"}],"stories":[{"id":"X","text":"y"}]`,
		`"criteria":[],"criteria":[{"id":"C","text":"ok"}]`,
		`"trials":[{"id":"T1","text":"wrong stage"}]`,
	} {
		if _, err := parse([]byte(`{"title":"Test","kind":"implement","context":[],` + tail + `}`)); err == nil {
			t.Fatal(tail)
		}
	}
}

func TestSetup(t *testing.T) {
	home := t.TempDir()
	t.Setenv("LYX_HOME", home)
	t.Setenv("CLAUDE_CONFIG_DIR", filepath.Join(home, "config folder"))
	if err := setup(); err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(home, "profiles", defaultProfile+".nix")
	first := read(t, path)
	if !bytes.Contains(first, []byte(os.Getenv("CLAUDE_CONFIG_DIR"))) || !bytes.Contains(first, []byte(`harness = "claude-code"`)) {
		t.Fatal("missing local configuration")
	}
	t.Setenv("CLAUDE_CONFIG_DIR", "")
	if setup() == nil || !bytes.Equal(first, read(t, path)) {
		t.Fatal("replaced a local profile")
	}
}
