package main

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
)

var errIncomplete = errors.New("incomplete request")

type invoke func(context.Context, []byte) ([]byte, error)

// Keep at most one request and one reply in flight. A missing LF never
// commits the final record. Drain an oversized line without accumulating it.
// Cancellation observed after a read or a call publishes nothing further.
func pipe(ctx context.Context, input io.Reader, out io.Writer, call invoke) error {
	lines := bufio.NewReaderSize(input, maxRequest+1)
	var compact bytes.Buffer
	overflow := false
	for {
		if err := ctx.Err(); err != nil {
			return err
		}
		line, err := lines.ReadSlice('\n')
		switch err {
		case bufio.ErrBufferFull:
			overflow = true
			continue
		case io.EOF:
			if len(line) != 0 || overflow {
				return errIncomplete
			}
			return nil
		case nil:
		default:
			return err
		}
		if err := ctx.Err(); err != nil {
			return err
		}
		raw := line[:len(line)-1]
		answer := invalid
		if !overflow && json.Valid(raw) {
			bounded, done := context.WithTimeout(ctx, timeout)
			answer, err = call(bounded, raw)
			if err == nil {
				err = bounded.Err()
			}
			done()
			if err != nil {
				return err
			}
		}
		overflow = false
		compact.Reset()
		if len(answer) > maxReply || json.Compact(&compact, answer) != nil {
			return errors.New("invalid response")
		}
		compact.WriteByte('\n')
		if err := ctx.Err(); err != nil {
			return err
		}
		if _, err := compact.WriteTo(out); err != nil {
			return err
		}
	}
}
