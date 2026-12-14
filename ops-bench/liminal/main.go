// Command station serves curated public accounts on one routed subject.
// All inputs, including the evidence catalogue, are chosen by the operator.
package main

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"net/netip"
	"os"
	"os/signal"
	"path/filepath"
	"sync"
	"syscall"
	"time"

	"github.com/ablative-io/liminal/sdks/liminal-go/service"
)

const timeout = 8 * time.Second

var usage = errors.New("usage: station serve|record|call|pipe|describe --server IP:PORT [--pass-file PATH] [--catalog PATH (serve and record)] [--history-reader EXE --history-dir DIR (serve only)] [--focus-reader EXE --focus-dir DIR (serve only)]")

func serve(ctx context.Context, address string, pass []byte, s station) error {
	input, output := schemas()
	registration := service.Registration(subject, "ops-bench-reader", input, output)
	dial := service.DialWorkerTCP
	if len(pass) > 0 {
		dial = service.DialWorkerLysTCP
	}
	setup, cancel := context.WithTimeout(ctx, timeout)
	worker, err := dial(setup, address, pass, registration)
	cancel()
	if err != nil {
		return err
	}
	defer worker.Close()
	if _, err := fmt.Fprintln(os.Stdout, "ready"); err != nil {
		return err
	}
	return servePair(ctx, func(ctx context.Context) error {
		req, err := worker.Next(ctx)
		if err != nil {
			return err
		}
		delivery, done := context.WithTimeout(ctx, timeout)
		defer done()
		return s.respond(delivery, req.Payload, req.Reply)
	})
}

// A history helper may block, so keep a second reader available. Next
// serializes receipt and gives each request its own correlated reply.
// Each loop holds at most one request, including while sending. A failed
// reply leaves a pending correlation, so retire both loops before closing
// the worker. The service SDK unblocks Next on context cancellation.
func servePair(parent context.Context, turn func(context.Context) error) error {
	ctx, stop := context.WithCancelCause(parent)
	defer stop(nil)
	var readers sync.WaitGroup
	for range 2 {
		readers.Go(func() {
			for ctx.Err() == nil {
				if err := turn(ctx); err != nil {
					stop(err)
					return
				}
			}
		})
	}
	readers.Wait()
	return context.Cause(ctx)
}

func run(ctx context.Context, args []string) error {
	if len(args) < 1 {
		return usage
	}
	opts := flag.NewFlagSet("station", flag.ContinueOnError)
	addr := opts.String("server", "", "numeric exchange address")
	path := opts.String("catalog", "", "public evidence export")
	var focus focusSource
	opts.StringVar(&focus.reader, "focus-reader", "", "trusted E11 reader executable")
	opts.StringVar(&focus.dir, "focus-dir", "", "E11 experiment directory")
	var history historySource
	opts.StringVar(&history.reader, "history-reader", "", "trusted B3 reader executable")
	opts.StringVar(&history.dir, "history-dir", "", "B3 experiment directory")
	credential := opts.String("pass-file", "", "issued Lys pass")
	if err := opts.Parse(args[1:]); err != nil || opts.NArg() != 0 {
		return usage
	}
	endpoint, err := netip.ParseAddrPort(*addr)
	action := args[0]
	withCatalog := action == "serve" || action == "record"
	if err != nil || endpoint.Port() == 0 || (withCatalog != (*path != "")) ||
		(!withCatalog && action != "call" && action != "pipe" && action != "describe") {
		return usage
	}
	if focus.reader != "" || focus.dir != "" {
		if action != "serve" || !filepath.IsAbs(focus.reader) || !filepath.IsAbs(focus.dir) {
			return usage
		}
	}
	if history.reader != "" || history.dir != "" {
		if action != "serve" || !filepath.IsAbs(history.reader) || !filepath.IsAbs(history.dir) {
			return usage
		}
	}
	var pass []byte
	if *credential != "" {
		f, err := os.Open(*credential)
		if err != nil {
			return errors.New("cannot read pass")
		}
		defer f.Close()
		data, err := io.ReadAll(io.LimitReader(f, 65537))
		pass = bytes.TrimSpace(data)
		if err != nil || len(data) > 65536 || len(pass) == 0 {
			return errors.New("invalid pass file")
		}
	} else if !endpoint.Addr().IsLoopback() {
		return errors.New("open mode requires loopback")
	}
	var plan itinerary
	if withCatalog {
		f, err := os.Open(*path)
		if err != nil {
			return err
		}
		c, err := loadCatalog(f)
		f.Close()
		if err != nil {
			return err
		}
		if action == "serve" {
			return serve(ctx, *addr, pass, station{c, history, focus})
		}
		// Finish validating every line before opening even the first call.
		plan, err = prepare(c, os.Stdin)
		if err != nil {
			return err
		}
	}
	var input []byte
	if action == "call" {
		input, err = io.ReadAll(io.LimitReader(os.Stdin, maxRequest+1))
		if err != nil || len(input) > maxRequest {
			return errors.New("expected at most 1024 request bytes")
		}
	}
	dial := service.DialTCP
	if len(pass) > 0 {
		dial = service.DialLysTCP
	}
	bounded, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()
	client, err := dial(bounded, *addr, pass)
	if err != nil {
		return err
	}
	defer client.Close()
	if action == "pipe" || action == "record" {
		cancel()
		call := func(c context.Context, raw []byte) ([]byte, error) {
			return client.Call(c, subject, raw)
		}
		if action == "pipe" {
			return pipe(ctx, os.Stdin, os.Stdout, call)
		}
		trace, err := plan.record(ctx, call)
		if err != nil {
			return err
		}
		_, err = os.Stdout.Write(trace)
		return err
	}
	if action == "describe" {
		desc, err := client.Describe(bounded, subject)
		if err != nil {
			return err
		}
		return json.NewEncoder(os.Stdout).Encode(desc)
	}
	answer, err := client.Call(bounded, subject, input)
	if err != nil {
		return err
	}
	if len(answer) > maxReply || !json.Valid(answer) {
		return errors.New("invalid response")
	}
	_, err = os.Stdout.Write(append(answer, '\n'))
	return err
}

func main() {
	// Only a worker needs graceful signal handling. A client may be
	// blocked in a read on a terminal or a pipe with an idle writer.
	ctx, stop := context.Background(), func() {}
	if len(os.Args) > 1 && os.Args[1] == "serve" {
		ctx, stop = signal.NotifyContext(ctx, os.Interrupt, syscall.SIGTERM)
	}
	err := run(ctx, os.Args[1:])
	interrupted := ctx.Err() != nil
	stop()
	if err != nil && !interrupted {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
