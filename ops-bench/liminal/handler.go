package main

import (
	"bytes"
	"context"
	"encoding/json"
	"io"
	"unicode/utf8"
)

const (
	subject    = "ops.bench.evidence"
	maxRequest = 1024
	maxReply   = 48 * 1024
)

type response struct {
	Result   string `json:"result"`
	Case     string `json:"case"`
	Revision string `json:"revision"`
	Matches  []span `json:"matches"`
	More     bool   `json:"more"`
}

var invalid = []byte(`{"result":"refused","reason":"invalid request"}`)

// Use exact names, including after JSON unescaping. A second value for
// one role must never silently replace the first.
func fields(raw []byte) (map[string]string, bool) {
	if len(raw) > maxRequest || !utf8.Valid(raw) {
		return nil, false
	}
	dec := json.NewDecoder(bytes.NewReader(raw))
	if t, err := dec.Token(); err != nil || t != json.Delim('{') {
		return nil, false
	}
	values := map[string]string{}
	for dec.More() {
		t, err := dec.Token()
		field, ok := t.(string)
		if err != nil || !ok {
			return nil, false
		}
		if _, found := values[field]; found {
			return nil, false
		}
		t, err = dec.Token()
		value, ok := t.(string)
		if err != nil || !ok {
			return nil, false
		}
		values[field] = value
	}
	if t, err := dec.Token(); err != nil || t != json.Delim('}') {
		return nil, false
	}
	_, err := dec.Token()
	return values, err == io.EOF
}

func (c catalog) answer(ctx context.Context, history historySource, raw []byte) []byte {
	fields, ok := fields(raw)
	if !ok {
		return invalid
	}
	return c.query(ctx, history, fields)
}

func (c catalog) query(ctx context.Context, history historySource, fields map[string]string) []byte {
	if len(fields) == 2 && fields["action"] == "history" {
		return history.read(ctx, fields["basis"])
	}
	pin, pinned := fields["revision"]
	if pinned {
		if !validRevision(pin) {
			return invalid
		}
		delete(fields, "revision")
	}
	if len(fields) != 3 || fields["action"] != "read" || !knownRole(fields["role"]) {
		return invalid
	}
	name := fields["case"]
	a, ok := c[name]
	if !ok {
		return invalid
	}
	if pinned && pin != a.revision {
		return []byte(`{"result":"refused","reason":"revision unavailable"}`)
	}
	reply := response{Result: "ok", Case: name, Revision: a.revision, Matches: []span{}}
	for _, row := range a.rows {
		if row.Role != fields["role"] {
			continue
		}
		reply.Matches = append(reply.Matches, row)
	}
	// Never cut a quoted passage in half. An oversized first record is
	// refused, and a shorter list signals the omission explicitly.
	for {
		encoded, err := json.Marshal(reply)
		if err == nil && len(encoded) <= maxReply {
			return encoded
		}
		if len(reply.Matches) <= 1 {
			return []byte(`{"result":"refused","reason":"response limit"}`)
		}
		reply.More = true
		reply.Matches = reply.Matches[:len(reply.Matches)-1]
	}
}
