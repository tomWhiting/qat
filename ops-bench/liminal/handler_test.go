package main

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func small() string {
	var b strings.Builder
	b.WriteString("ops-bench 1\n")
	for _, name := range cases {
		b.WriteString("case " + name + " " + strings.Repeat("f", 40) + "\n")
		b.WriteString("goal SPEC.md 1 2 0 5\nπ\nab\n")
		b.WriteString("gap docs/design.md 1 1 0 7\n# open\n\nend\n")
	}
	b.WriteString("complete\n")
	return b.String()
}

func TestCatalogue(t *testing.T) {
	src := small()
	c, err := loadCatalog(strings.NewReader(src))
	if err != nil || c["comments"].rows[0].Text != "π\nab" || c["membership"].rows[1].Text != "# open\n" {
		t.Fatalf("bad framing: %v", err)
	}
	for i := range len(src) {
		if _, err := loadCatalog(strings.NewReader(src[:i])); err == nil {
			t.Fatalf("accepted cut %d", i)
		}
	}
	for _, bad := range []string{
		strings.Repeat("x", maxCatalog+1), src + "\n", strings.Replace(src, "π", "\xff", 1),
		strings.Replace(src, "goal", "bogus", 1), strings.Replace(src, "SPEC.md", "../SPEC.md", 1),
		strings.Replace(src, "SPEC.md", "spec\rmd", 1), strings.Replace(src, "SPEC.md", "\t", 1),
		strings.Replace(src, "SPEC.md", "\ufeff", 1),
		strings.Replace(src, "gap ", "goal ", 1), strings.Replace(src, " 0 5", " 0 6", 1),
		strings.Replace(src, "1 2 0 5", "1 3 0 5", 1), strings.Replace(src, "1 2 0 5", "1 2 65536 5", 1),
		strings.Replace(src, "1 2 0 5", "1 2 -1 5", 1), strings.Replace(src, "membership", "foo", 1),
		strings.Replace(src, "ffff", "zzzz", 1),
	} {
		if _, err := loadCatalog(strings.NewReader(bad)); err == nil {
			t.Errorf("accepted %.100q", bad)
		}
	}
}

func TestQueries(t *testing.T) {
	c, err := loadCatalog(strings.NewReader(small()))
	if err != nil {
		t.Fatal(err)
	}
	ask := func(raw string) []byte { return c.answer(t.Context(), historySource{}, []byte(raw)) }
	good := `{"case":"membership","action":"read","role":"goal"}`
	var read response
	if err := json.Unmarshal(ask(good+strings.Repeat(" ", maxRequest-len(good))), &read); err != nil || len(read.Matches) != 1 || read.Matches[0].Text != "π\nab" || read.More {
		t.Fatalf("bad answer %v %v", read, err)
	}
	for _, bad := range []string{
		good + strings.Repeat(" ", maxRequest+1-len(good)), good + "{}", good + "\xff", good[:len(good)-1],
		"[{}]", "", "null", `{"action":"read","case":"membership","Role":"gap"}`,
		`{"action":"read","case":"membership","role":"goal","role":"gap"}`,
		`{"action":"read","case":"membership","role":"goal","r\u006fle":"gap"}`,
		`{"action":"read","case":"membership","role":null}`,
		`{"action":"read","case":"membership","role":["goal"]}`,
		`{"action":"read","case":"membership","role":"run"}`,
		`{"action":"history","basis":"private"}`, `{"action":"history","basis":"head","access":"granted"}`,
		`{"action":"history","basis":"head","dir":"/tmp"}`,
	} {
		if got := ask(bad); !bytes.Equal(got, invalid) {
			t.Errorf("accepted %.80q: %s", bad, got)
		}
	}
	if got := ask(`{"action":"history","basis":"head"}`); !bytes.Equal(got, unavailable) {
		t.Fatalf("unavailable: %s", got)
	}
	in, out := schemas()
	if !json.Valid([]byte(in)) || !json.Valid([]byte(out)) {
		t.Fatal("invalid advertised schema")
	}
}

func TestBudget(t *testing.T) {
	r := span{Role: "assertion", Text: strings.Repeat("x", maxText)}
	c := catalog{"comments": {revision: strings.Repeat("f", 40), rows: []span{r, r, r, r}}}
	ask := func() []byte {
		return c.answer(t.Context(), historySource{}, []byte(`{"action":"read","case":"comments","role":"assertion"}`))
	}
	var read response
	got := ask()
	if err := json.Unmarshal(got, &read); err != nil || len(got) > maxReply || !read.More || len(read.Matches) != 2 || read.Matches[1].Text != r.Text {
		t.Fatal("partial result lost its limits")
	}
	c["comments"].rows[0].Text = strings.Repeat("<", maxText)
	if string(ask()) != `{"result":"refused","reason":"response limit"}` {
		t.Fatal("oversize first citation")
	}
}

func TestHistory(t *testing.T) {
	saved := "attempts 2\nreviews 1\nlink attempt 1 failed\nlink attempt 8 succeeded\nlink review public tail\n"
	later := strings.Replace(saved, "reviews 1", "reviews 2", 1) + "link review later public review\n"
	if bytes.Equal(project("saved", saved), unavailable) || bytes.Equal(project("head", later), unavailable) {
		t.Fatal("missing valid history")
	}
	for _, line := range []string{later, saved + "secret", saved[:len(saved)-1], strings.Replace(saved, "public tail", "private", 1), strings.Replace(saved, "attempt 1", "attempt 2", 1)} {
		if !bytes.Equal(project("saved", line), unavailable) {
			t.Fatal("accepted different basis")
		}
	}
	var b capped
	if _, err := b.Write(make([]byte, 1024)); err != nil {
		t.Fatal(err)
	}
	if _, err := b.Write([]byte{1}); err == nil {
		t.Fatal("oversize")
	}
}

func TestAdmission(t *testing.T) {
	dir := t.TempDir()
	pass := filepath.Join(dir, "pass")
	if err := os.WriteFile(pass, []byte("  "), 0600); err != nil {
		t.Fatal(err)
	}
	for _, args := range [][]string{
		{}, {"unknown"}, {"call", "--server", "127.0.0.1:0"}, {"serve", "--server", "127.0.0.1:7900"},
		{"describe", "--server", "192.0.2.1:7900"}, {"call", "--server", "127.0.0.1:7900", "--pass-file", pass},
		{"call", "--server", "127.0.0.1:7900", "--history-dir", dir},
		{"record", "--server", "127.0.0.1:7900"},
		{"record", "--server", "127.0.0.1:7900", "--catalog", dir, "--history-dir", dir},
		{"record", "--server", "127.0.0.1:7900", "--catalog", dir, "--focus-dir", dir},
	} {
		err := run(context.Background(), args)
		if err == nil || (!errors.Is(err, usage) && err.Error() != "open mode requires loopback" && err.Error() != "invalid pass file") {
			t.Errorf("unexpected admission for %v: %v", args, err)
		}
	}
}

func TestPin(t *testing.T) {
	c, err := loadCatalog(strings.NewReader(small()))
	if err != nil {
		t.Fatal(err)
	}
	ask := func(revision string) string {
		return string(c.answer(t.Context(), historySource{}, []byte(`{"action":"read","case":"membership","role":"goal","revision":"`+revision+`"}`)))
	}
	if !strings.Contains(ask(strings.Repeat("f", 40)), `"result":"ok"`) {
		t.Fatal("pinned lookup failed")
	}
	if ask(strings.Repeat("1", 40)) != `{"result":"refused","reason":"revision unavailable"}` {
		t.Fatal("missing pin")
	}
	for _, pin := range []string{"", strings.Repeat("f", 39), strings.Repeat("f", 41), strings.Repeat("F", 40), strings.Repeat("g", 40)} {
		if ask(pin) != string(invalid) {
			t.Fatalf("invalid revision %q", pin)
		}
	}
}
