package main

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"strconv"
)

const (
	maxReads = 64
	maxTrace = 4 << 20
)

var errItinerary = errors.New("invalid public read itinerary")
var errRecording = errors.New("public recording unavailable")

type itinerary struct {
	public   catalog
	requests []json.RawMessage
}

// Validate the entire input before the caller connects. A wrong full pin
// is a legitimate question. A missing pin binds to the operator's catalogue.
func prepare(c catalog, in io.Reader) (itinerary, error) {
	lines := bufio.NewReaderSize(in, maxRequest+1)
	plan := itinerary{public: c}
	for {
		line, err := lines.ReadSlice('\n')
		if err == io.EOF && len(line) == 0 && len(plan.requests) > 0 {
			return plan, nil
		}
		if err != nil || len(plan.requests) == maxReads {
			return itinerary{}, errItinerary
		}
		q, ok := fields(line[:len(line)-1])
		if !ok || q["action"] != "read" || !knownRole(q["role"]) {
			return itinerary{}, errItinerary
		}
		a, known := c[q["case"]]
		if !known {
			return itinerary{}, errItinerary
		}
		if _, pinned := q["revision"]; !pinned {
			q["revision"] = a.revision
		}
		if len(q) != 4 || !validRevision(q["revision"]) {
			return itinerary{}, errItinerary
		}
		normalized, err := json.Marshal(q)
		if err != nil || len(normalized) > maxRequest {
			return itinerary{}, errItinerary
		}
		plan.requests = append(plan.requests, normalized)
	}
}

type recordedStep struct {
	ID      string          `json:"id"`
	Request json.RawMessage `json:"request"`
	Reply   json.RawMessage `json:"reply"`
}

// Only a complete series of exact public replies can leave the recorder.
// Transport errors, mismatches and cancellations carry no payloads.
func (i itinerary) record(ctx context.Context, call func(context.Context, []byte) ([]byte, error)) ([]byte, error) {
	if len(i.requests) == 0 || len(i.requests) > maxReads {
		return nil, errRecording
	}
	trace := struct {
		Version int            `json:"version"`
		Subject string         `json:"subject"`
		Steps   []recordedStep `json:"steps"`
	}{1, subject, make([]recordedStep, len(i.requests))}
	for n, request := range i.requests {
		if ctx.Err() != nil {
			return nil, errRecording
		}
		bounded, cancel := context.WithTimeout(ctx, timeout)
		reply, err := call(bounded, bytes.Clone(request))
		stopped := bounded.Err()
		cancel()
		if err != nil || stopped != nil || len(reply) > maxReply ||
			!bytes.Equal(reply, i.public.answer(ctx, historySource{}, request)) {
			return nil, errRecording
		}
		trace.Steps[n] = recordedStep{"step-" + strconv.Itoa(n+1), request, bytes.Clone(reply)}
	}
	data, err := json.Marshal(trace)
	if err != nil || len(data) >= maxTrace || ctx.Err() != nil {
		return nil, errRecording
	}
	return append(data, '\n'), nil
}
