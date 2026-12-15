package main

import (
	"encoding/json"
	"fmt"
	"regexp"
	"strings"
	"unicode"
)

var numbered = regexp.MustCompile("^([0-9]+)([.)])")
var www = regexp.MustCompile("(?i)\\b(www)\\.")

func esc(s string) string {
	s = strings.Join(strings.Fields(s), " ")
	var b strings.Builder
	for i, r := range s {
		if !unicode.IsPrint(r) {
			continue
		}
		if strings.ContainsRune("\\`*_[]<>|!#~&@", r) || (i == 0 && strings.ContainsRune("-+=", r)) {
			b.WriteByte('\\')
		}
		b.WriteRune(r)
	}
	s = strings.ReplaceAll(b.String(), "://", "\\://")
	s = www.ReplaceAllString(s, "$1\\.")
	return numbered.ReplaceAllString(s, "$1\\$2")
}
func heading(s string) string {
	s = strings.NewReplacer("_", " ", "-", " ").Replace(s)
	if s == "" {
		return s
	}
	return strings.ToUpper(s[:1]) + s[1:]
}

// These are fields used for presentation. The original harness result
// remains the artifact, including any fields the view does not display.
type report struct {
	Responses map[string]struct {
		Met, Answered, Reviewed bool
		How, Answer, Assessment string
		Notes                   []string
		Findings                []struct{ Location, Issue string }
		Evidence                []struct{ Basis, Reference, Observation string }
	}
}

func (r report) answer(kind string, i item) (bool, string) {
	a := r.Responses[i.id]
	flag, _ := fields(kind, i.group)
	switch flag {
	case "reviewed":
		return a.Reviewed, a.Assessment
	case "answered":
		return a.Answered, a.Answer
	default:
		return a.Met, a.How
	}
}

type summary struct {
	Open     []string
	Findings int
}

// render receives nil for the brief alone.
func render(b brief, raw json.RawMessage) (string, summary, error) {
	var r report
	totals := summary{Open: []string{}}
	var md strings.Builder
	line := func(s string) { md.WriteString(s); md.WriteByte('\n') }
	line("# " + esc(b.data["title"].(string)))
	line("\n" + heading(b.kind))
	if raw != nil {
		if err := json.Unmarshal(raw, &r); err != nil {
			return "", totals, err
		}
		var ids []string
		for _, i := range b.items {
			if yes, _ := r.answer(b.kind, i); !yes {
				totals.Open = append(totals.Open, i.id)
			}
			if n := len(r.Responses[i.id].Findings); n > 0 {
				totals.Findings += n
				ids = append(ids, i.id)
			}
		}
		line("\nWorker report · Independent acceptance pending")
		if len(totals.Open) > 0 {
			line("\n**Open** · " + strings.Join(totals.Open, ", "))
		}
		if len(ids) > 0 {
			line("\n**Findings** · " + strings.Join(ids, ", "))
		}
	}
	for _, key := range []string{"target", "direction", "hypothesis", "perspective", "audience"} {
		if v, ok := b.data[key].(string); ok {
			line("\n**" + heading(key) + "** · " + esc(v))
		}
	}
	context := b.data["context"].([]any)
	if len(context) > 0 {
		line("\n## Context")
	}
	for _, c := range context {
		row := c.(object)
		if row["source"] == handoff {
			line("\n[Original brief](../work/input.md) · [Worker report](../work/output.md)")
			continue
		}
		line("\n**" + esc(row["source"].(string)) + "**\n\n" + esc(row["content"].(string)))
	}
	previous := ""
	for _, i := range b.items {
		if previous != i.group {
			line("\n## " + heading(i.group) + "\n\n" + ask(b.kind, i.group))
			previous = i.group
		}
		title := "### " + esc(i.id)
		yes, detail := r.answer(b.kind, i)
		if raw != nil {
			flag, _ := fields(b.kind, i.group)
			title += fmt.Sprintf(" · %s? %s", heading(flag), map[bool]string{true: "Yes", false: "No"}[yes])
		}
		line("\n" + title + "\n\n> " + esc(i.text))
		if raw == nil {
			continue
		}
		line("\n" + esc(detail))
		a := r.Responses[i.id]
		for _, f := range a.Findings {
			line("\n**Finding** · " + esc(f.Location) + " — " + esc(f.Issue))
		}
		if len(a.Evidence) > 0 {
			line("")
		}
		for _, e := range a.Evidence {
			line("- *" + esc(heading(e.Basis)) + "* · " + esc(e.Reference) + " — " + esc(e.Observation))
		}
		for _, n := range a.Notes {
			line("\n**Note** · " + esc(n))
		}
	}
	return md.String(), totals, nil
}
