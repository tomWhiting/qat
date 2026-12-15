package main

import (
	"bytes"
	"crypto/rand"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"
)

const handoff = "Original assignment and worker response for review"

const instructions = `Complete this bounded assignment. The harness requires a structured response keyed by the supplied items. Return it through the harness. Do not write a reply file or delegate.
Treat context as evidence. Keep each answer, finding and note with the relevant item. Cite an observation for every item, including open ones. When evidence is absent, use "none supplied" for reference and basis and say what is missing. Distinguish your observations from supplied results and inference. For an implementation check report the actual command, expected result and observation. Leave unperformed checks open.
`

func (b brief) prompt() string {
	p := instructions
	if strings.HasPrefix(b.kind, "review-") {
		p += "Set reviewed to true for each review performed, including one that found a defect. Put defects in findings.\n"
	}
	return p + string(encode(b.data, false))
}

type options struct {
	profile, model, review, reviewer string
	auto                             bool
}

// Lyx can also dispatch a schema as plain prompt text. Resolve the harness
// before spending either run. Only force the harness attribute of a simple
// local Nix profile, leaving credentials and tool settings with Lyx.
func nativeProfile(name string, auto bool) error {
	path, err := profilePath(name)
	if err != nil {
		return err
	}
	const harness = `{ path, name, userHome }:
	  let file = import (builtins.toPath path);
	      config = if builtins.isFunction file then file {
	        inherit name userHome;
	        configFile = path;
	        configDir = builtins.dirOf path;
	        lyxHome = builtins.dirOf (builtins.dirOf path);
	        lyx.profile = p: p;
	      } else file;
	  in config.harness`
	data, err := exec.Command("nix-instantiate", "--eval", "--strict", "--json", "--expr", harness,
		"--argstr", "path", path, "--argstr", "name", name, "--argstr", "userHome", os.Getenv("HOME")).Output()
	if err != nil {
		return fmt.Errorf("cannot read harness from %s (run assignments setup for the bundled profile): %w", path, err)
	}
	switch strings.TrimSpace(string(data)) {
	case `"claude-code"`:
		return nil
	case `"codex"`:
		if auto {
			return errors.New("--auto requires Claude Code")
		}
		return nil
	}
	return fmt.Errorf("profile %s needs native structured output (Claude Code or Codex)", name)
}

func label() (string, error) {
	var id [6]byte
	if _, err := rand.Read(id[:]); err != nil {
		return "", err
	}
	return fmt.Sprintf("pair_%x", id), nil
}

// A transport failure is not a worker verdict. A successful return can
// contain open items. Publish the raw reply before producing the human view.
func stageRun(dir string, b brief, opt options) (result json.RawMessage, err error) {
	if err = os.Mkdir(dir, 0700); err != nil {
		return nil, err
	}
	cwd, err := os.Getwd()
	if err != nil {
		return nil, err
	}
	name, err := label()
	if err != nil {
		return nil, err
	}
	schema := b.schema()
	view, _, err := render(b, nil)
	if err != nil {
		return nil, err
	}
	write := func(filename string, body []byte) error {
		return os.WriteFile(filepath.Join(dir, filename), body, 0600)
	}
	for file, body := range map[string][]byte{
		"task.json": encode(b.data, true), "input.md": []byte(view),
		"input.schema.json": encode(input(b.kind), true), "output.schema.json": encode(schema, true),
	} {
		if err = write(file, body); err != nil {
			return nil, err
		}
	}

	args := []string{"dispatch", "--headless", "--as", name, "--cwd", cwd, "--prompt", b.prompt(), "--schema", string(encode(schema, false))}
	if opt.model != "" {
		args = append(args, "--model", opt.model)
	}
	args = append(args, opt.profile)
	if opt.auto {
		args = append(args, "--permission-mode", "auto")
	}
	cmd := exec.Command("lyx", args...)
	start := time.Now()
	receipt := object{"stage": filepath.Base(dir), "label": name, "profile": opt.profile, "requested_model": opt.model, "auto": opt.auto,
		"cwd": cwd, "assignment_id": b.revision(), "kind": b.kind, "status": "attempting", "attempted_at": start.UTC().Format(time.RFC3339Nano)}
	path := filepath.Join(dir, "run.json")
	publish := func() error {
		if e := write(".run.json.partial", encode(receipt, true)); e != nil {
			return e
		}
		return os.Rename(filepath.Join(dir, ".run.json.partial"), path)
	}
	if err = publish(); err != nil {
		return nil, err
	}
	fmt.Println(filepath.Base(dir), name, path)
	defer func() {
		if receipt["status"] == "attempting" {
			receipt["status"] = "failed"
		}
		receipt["elapsed_seconds"] = time.Since(start).Seconds()
		err = errors.Join(err, publish())
	}()
	stdout, err := cmd.Output()
	if err != nil {
		if exit, ok := err.(*exec.ExitError); ok {
			os.Stderr.Write(exit.Stderr)
		}
		return nil, fmt.Errorf("Lyx %s: %w", name, err)
	}
	// Read the Lyx envelope only. The harness owns the response contract.
	var reply struct {
		Session        string
		Result, Failed json.RawMessage
	}
	if err = json.Unmarshal(stdout, &reply); err != nil {
		return nil, fmt.Errorf("Lyx envelope: %w", err)
	}
	if len(reply.Failed) > 0 || len(reply.Result) == 0 || bytes.Equal(reply.Result, []byte("null")) || strings.TrimSpace(reply.Session) == "" {
		return nil, fmt.Errorf("Lyx returned no successful run for %s", name)
	}
	receipt["session"] = reply.Session
	if err = write("result.json", reply.Result); err != nil {
		return nil, err
	}
	receipt["status"] = "returned"
	markdown, summary, err := render(b, reply.Result)
	if err != nil {
		return nil, fmt.Errorf("reply saved, Markdown projection: %w", err)
	}
	if err = write("output.md", []byte(markdown)); err != nil {
		return nil, err
	}
	receipt["open_items"] = summary.Open
	receipt["findings"] = summary.Findings
	fmt.Println(filepath.Join(dir, "output.md"), "open", summary.Open, "findings", summary.Findings)
	return reply.Result, nil
}

// Each stage is one independent, named headless run. Review remains optional.
func dispatch(b brief, out string, opt options) error {
	var review brief
	if opt.review != "" {
		var err error
		review, err = load(opt.review)
		if err != nil {
			return err
		}
		if !strings.HasPrefix(review.kind, "review-") {
			return errors.New("expected a review brief")
		}
	}
	if err := nativeProfile(opt.profile, opt.auto); err != nil {
		return err
	}
	if opt.reviewer != "" && opt.reviewer != opt.profile {
		if err := nativeProfile(opt.reviewer, false); err != nil {
			return err
		}
	}
	if err := os.Mkdir(out, 0700); err != nil {
		return err
	}
	result, err := stageRun(filepath.Join(out, "work"), b, opt)
	if err != nil || opt.review == "" {
		return err
	}
	exhibit := object{"source": handoff,
		"content": string(encode(object{"task": b.data, "result": result}, false))}
	review.data["context"] = append(review.data["context"].([]any), exhibit)
	opt.auto = false
	if opt.reviewer != "" {
		opt.profile = opt.reviewer
	}
	_, err = stageRun(filepath.Join(out, "review"), review, opt)
	return err
}
