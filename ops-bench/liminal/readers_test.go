package main

import (
	"context"
	"errors"
	"sync/atomic"
	"testing"
	"testing/synctest"
)

func TestReaders(t *testing.T) {
	for _, shutdown := range []bool{false, true} {
		synctest.Test(t, func(t *testing.T) {
			ctx, cancel := context.WithCancel(t.Context())
			defer cancel()
			var entered, left atomic.Int32
			release := make(chan error)
			result := make(chan error, 1)
			go func() {
				result <- servePair(ctx, func(ctx context.Context) error {
					entered.Add(1)
					defer left.Add(1)
					select {
					case err := <-release:
						return err
					case <-ctx.Done():
						return ctx.Err()
					}
				})
			}()
			synctest.Wait()
			if entered.Load() != 2 || left.Load() != 0 {
				cancel()
				t.Fatal("expected two blocked readers")
			}
			release <- nil
			synctest.Wait()
			if entered.Load() != 3 || left.Load() != 1 {
				cancel()
				t.Fatal("expected one slot to be reused")
			}
			want := errors.New("reply failed")
			if shutdown {
				want = context.Canceled
				cancel()
			} else {
				release <- want
			}
			if got := <-result; !errors.Is(got, want) || left.Load() != 3 || entered.Load() != 3 {
				t.Fatalf("expected both readers to leave on %v, got %v", want, got)
			}
		})
	}
}
