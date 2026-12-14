package main

import (
	"bytes"
	"context"
	"errors"
	"os"
	"path/filepath"
	"syscall"
	"testing"
)

func TestFocusLock(t *testing.T) {
	dir := t.TempDir()
	reader := filepath.Join(dir, "reader")
	lock := filepath.Join(dir, "permission")
	if err := os.WriteFile(lock, []byte("T"), 0600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(reader, []byte(`#!/bin/sh
[ "$#" = 3 ] && [ "$2" = open ] && [ "$3" = tools ] || exit 1
echo 'focus tools'
echo 'step walk 2 save-1'
echo 'links 1'
echo 'link fixture evidence save-1'
`), 0700); err != nil {
		t.Fatal(err)
	}
	worker := station{focus: focusSource{reader: reader, dir: dir}}
	peer, err := os.OpenFile(lock, os.O_RDWR, 0)
	if err != nil {
		t.Fatal(err)
	}
	defer peer.Close()
	message := []byte(`{"action":"focus","focus":"tools","basis":"saved"}`)
	ok := []byte(`{"result":"ok","focus":"tools","basis":"saved","walk":"walk","step":2,"occurrence":"save-1","links":[{"id":"fixture","focus":"evidence","occurrence":"save-1"}]}`)
	drop := errors.New("exchange unavailable")
	var count int
	err = worker.respond(t.Context(), message, func(_ context.Context, answer []byte) error {
		count++
		if !bytes.Equal(answer, ok) {
			t.Fatalf("wrong projection %s", answer)
		}
		if err := syscall.Flock(int(peer.Fd()), syscall.LOCK_EX|syscall.LOCK_NB); !errors.Is(err, syscall.EWOULDBLOCK) {
			t.Fatalf("permission writer entered during handoff: %v", err)
		}
		return drop
	})
	if count != 1 || err != drop {
		t.Fatal("lost reply failure")
	}
	if err := syscall.Flock(int(peer.Fd()), syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		t.Fatal(err)
	}
	if err := worker.respond(t.Context(), message, func(_ context.Context, answer []byte) error {
		count++
		if !bytes.Equal(answer, focusUnavailable) {
			t.Fatal("busy permission was visible")
		}
		return nil
	}); err != nil || count != 2 {
		t.Fatal("wrong refusal")
	}
}

func TestFocusProtocol(t *testing.T) {
	for _, bad := range []string{
		"focus tools\nstep walk 2 save-1\nlinks 0\n",
		"focus tools\nstep walk 2 save-3\nlinks 0\n",
		"focus tools\nstep walk 2 save-1\nlinks 1\nlink private secret save-1\n",
		"focus tools\nstep walk 2 save-1\nlinks 2\nlink fixture evidence save-1\n",
		"focus philosophy\nstep walk 2 save-1\nlinks 0\n",
	} {
		if !bytes.Equal(projectFocus("tools", "saved", bad), focusUnavailable) {
			t.Fatal("invalid reply", bad)
		}
	}
}
