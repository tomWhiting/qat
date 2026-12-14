package main

import (
	"bytes"
	"errors"
	"io"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"
)

const maxCatalog = 256 * 1024
const maxText = 16 * 1024

// A role describes what an excerpt establishes. Test source, registration,
// retrospective reports and actual execution receipts are distinct.
type span struct {
	Role  string `json:"role"`
	Path  string `json:"path"`
	First int    `json:"first"`
	Last  int    `json:"last"`
	Byte  int    `json:"byte"`
	Text  string `json:"text"`
}
type account struct {
	revision string
	rows     []span
}
type catalog map[string]account

var badCatalog = errors.New("incomplete or invalid public evidence catalogue")
var cases = []string{"membership", "comment-plan", "comments"}
var roles = []string{"goal", "gap", "decision", "plan", "expected", "reported-failure", "implementation", "assertion", "registration", "compiler", "terminal", "reported-checks", "checkpoint", "warm", "table"}

// Input is a trusted export, never a path supplied by a caller. The end
// marker is written only after all the pinned objects resolve successfully.
func loadCatalog(in io.Reader) (catalog, error) {
	raw, err := io.ReadAll(io.LimitReader(in, maxCatalog+1))
	if err != nil || len(raw) > maxCatalog || !utf8.Valid(raw) {
		return nil, badCatalog
	}
	body, ok := bytes.CutPrefix(raw, []byte("ops-bench 1\n"))
	if !ok {
		return nil, badCatalog
	}
	line := func() string {
		before, after, found := bytes.Cut(body, []byte("\n"))
		if !found || len(before) > 512 {
			return ""
		}
		body = after
		return string(before)
	}
	result := catalog{}
	for _, name := range cases {
		header := strings.Split(line(), " ")
		if len(header) != 3 || header[0] != "case" || header[1] != name || !validRevision(header[2]) {
			return nil, badCatalog
		}
		a := account{revision: header[2]}
		for {
			h := line()
			if h == "end" {
				break
			}
			parts := strings.Split(h, " ")
			if len(parts) != 6 || len(a.rows) >= 64 || !knownRole(parts[0]) || !passagePath(parts[1]) {
				return nil, badCatalog
			}
			var n [4]int
			for i, s := range parts[2:] {
				value, err := strconv.ParseUint(s, 10, 31)
				if err != nil || value > 65536 {
					return nil, badCatalog
				}
				n[i] = int(value)
			}
			first, last, start, size := n[0], n[1], n[2], n[3]
			if first < 1 || last < first || size < 1 || size > maxText || start+size > 65536 || size >= len(body) || body[size] != '\n' {
				return nil, badCatalog
			}
			excerpt := body[:size]
			if !utf8.Valid(excerpt) || bytes.Count(excerpt[:size-1], []byte("\n")) != last-first {
				return nil, badCatalog
			}
			a.rows = append(a.rows, span{parts[0], parts[1], first, last, start, string(excerpt)})
			body = body[size+1:]
		}
		if len(a.rows) < 2 || a.rows[0].Role != "goal" || a.rows[1].Role != "gap" {
			return nil, badCatalog
		}
		result[name] = a
	}
	if string(body) != "complete\n" {
		return nil, badCatalog
	}
	return result, nil
}

func knownRole(s string) bool {
	for _, role := range roles {
		if s == role {
			return true
		}
	}
	return false
}

// A recorded label must also survive the viewer's single-line check.
func passagePath(s string) bool {
	return strings.TrimFunc(s, func(r rune) bool { return unicode.IsSpace(r) || r == '\uFEFF' }) != "" &&
		!strings.ContainsFunc(s, unicode.IsControl) && !strings.Contains(s, "..") && !strings.HasPrefix(s, "/")
}

func validRevision(id string) bool {
	if len(id) != 40 {
		return false
	}
	for _, b := range []byte(id) {
		if !(b >= '0' && b <= '9' || b >= 'a' && b <= 'f') {
			return false
		}
	}
	return true
}
