package main

import (
	"embed"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

//go:embed pairs/*/task.json profile.nix
var catalogue embed.FS

const defaultProfile = "assignments-claude"

const usage = `assignments setup                         Install the bundled Claude Code profile once
assignments list                          Show assignment kinds
assignments example KIND                  Print an editable brief
assignments input KIND                    Print its input schema
assignments bind TASK                     Print the fitted output schema
assignments request TASK [--profile P]    Print the prompt, profile and schema for headless dispatch
assignments render TASK [RESULT]          Print Markdown
assignments dispatch TASK OUT [--auto] [--profile P] [--model M] [--review TASK [--reviewer P]]

Run from the intended working directory. OUT must be new.
Use a Lyx profile with native structured output. Default: assignments-claude.
`

func profilePath(name string) (string, error) {
	if !identifier.MatchString(name) {
		return "", fmt.Errorf("invalid profile name %q", name)
	}
	home := os.Getenv("LYX_HOME")
	if home == "" {
		root, err := os.UserHomeDir()
		if err != nil {
			return "", err
		}
		home = filepath.Join(root, ".lyx")
	}
	return filepath.Abs(filepath.Join(home, "profiles", name+".nix"))
}

// Install only on explicit request. Leave existing Lyx profiles alone.
// The path selects local Claude configuration. No credentials are copied.
func setup() error {
	path, err := profilePath(defaultProfile)
	if err != nil {
		return err
	}
	body, err := catalogue.ReadFile("profile.nix")
	if err != nil {
		return err
	}
	var extra string
	if config := os.Getenv("CLAUDE_CONFIG_DIR"); config != "" {
		if !filepath.IsAbs(config) || strings.ContainsAny(config, "\n\r\t") {
			return errors.New("use an absolute, single-line CLAUDE_CONFIG_DIR")
		}
		escaped := strings.NewReplacer("\\", "\\\\", "\"", "\\\"", "$"+"{", "\\$"+"{").Replace(config)
		extra += "  env.CLAUDE_CONFIG_DIR = \"" + escaped + "\";\n"
	}
	body = []byte(strings.TrimSuffix(string(body), "}\n") + extra + "}\n")
	if err = os.MkdirAll(filepath.Dir(path), 0700); err != nil {
		return err
	}
	file, err := os.OpenFile(path, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0600)
	if err != nil {
		return err
	}
	_, err = file.Write(body)
	if err = errors.Join(err, file.Close()); err != nil {
		return err
	}
	fmt.Println(path)
	return nil
}

func run(args []string) error {
	if len(args) == 0 || args[0] == "--help" || args[0] == "help" {
		fmt.Print(usage)
		return nil
	}
	op, args := args[0], args[1:]
	if op == "setup" && len(args) == 0 {
		return setup()
	}
	if op == "list" && len(args) == 0 {
		var names []string
		for kind := range stages {
			names = append(names, kind)
		}
		sort.Strings(names)
		for _, kind := range names {
			fmt.Println(kind)
		}
		return nil
	}
	if (op == "input" || op == "example") && len(args) == 1 {
		kind := args[0]
		if _, ok := stages[kind]; !ok {
			return fmt.Errorf("unknown kind %q", kind)
		}
		if op == "input" {
			_, err := os.Stdout.Write(encode(input(kind), true))
			return err
		}
		data, err := catalogue.ReadFile("pairs/" + kind + "/task.json")
		if err != nil {
			return err
		}
		_, err = os.Stdout.Write(data)
		return err
	}
	if len(args) == 0 {
		return errors.New(usage)
	}
	b, err := load(args[0])
	if err != nil {
		return err
	}
	args = args[1:]
	switch op {
	case "bind":
		if len(args) > 0 {
			return errors.New(usage)
		}
		_, err = os.Stdout.Write(encode(b.schema(), true))
		return err
	case "render":
		if len(args) > 1 {
			return errors.New(usage)
		}
		var raw json.RawMessage
		if len(args) == 1 {
			raw, err = os.ReadFile(args[0])
			if err != nil {
				return err
			}
		}
		view, _, err := render(b, raw)
		if err != nil {
			return err
		}
		_, err = fmt.Print(view)
		return err
	case "request", "dispatch":
		out := ""
		if op == "dispatch" {
			if len(args) == 0 || strings.HasPrefix(args[0], "--") {
				return errors.New(usage)
			}
			out = args[0]
			args = args[1:]
		}
		opt := options{profile: defaultProfile}
		for len(args) > 0 {
			if op == "dispatch" && args[0] == "--auto" {
				opt.auto = true
				args = args[1:]
				continue
			}
			if len(args) < 2 || args[1] == "" || strings.HasPrefix(args[1], "-") {
				return errors.New(usage)
			}
			switch args[0] {
			case "--profile":
				opt.profile = args[1]
			case "--model":
				opt.model = args[1]
			case "--review":
				opt.review = args[1]
			case "--reviewer":
				opt.reviewer = args[1]
			default:
				return errors.New(usage)
			}
			args = args[2:]
		}
		if op == "request" {
			if opt.review != "" || opt.reviewer != "" || opt.model != "" {
				return errors.New(usage)
			}
			_, err = os.Stdout.Write(encode(object{"profile": opt.profile, "schema": b.schema(), "prompt": b.prompt()}, true))
			return err
		}
		if opt.reviewer != "" && opt.review == "" {
			return errors.New("--reviewer needs --review")
		}
		return dispatch(b, out, opt)
	default:
		return errors.New(usage)
	}
}
func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "assignments:", err)
		os.Exit(1)
	}
}
