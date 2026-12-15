// Command assignments binds a brief to a headless harness response schema.
package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/json"
	"fmt"
	"os"
	"regexp"
	"strings"
)

type object = map[string]any
type stage struct{ group, question string }

var stages = map[string]stage{
	"research":           {"questions", "What did you find? Cite the sources and separate observation from inference."},
	"experiment":         {"trials", "What did the comparison with the control show, under what conditions and limits?"},
	"design":             {"design_questions", "What design do you propose here, and what trade-off led you to it?"},
	"plan":               {"milestones", "How will this be delivered? Specify order, dependencies, handoff and the check for completion."},
	"implement":          {"checks", "What did you run, what did you expect, and what actually happened?"},
	"review-standards":   {"standards", "Where does the target meet or breach this standard? Explain applicability."},
	"review-intent":      {"intentions", "How does the target satisfy the original intent and the latest corrections?"},
	"review-adversarial": {"challenges", "What would falsify this claim? Describe the smallest case and what you established."},
	"review-perspective": {"steps", "What does this person encounter here? Separate observed behaviour from role play."},
	"review-labels":      {"labels", "What does this label tell the user? Could it go without losing an essential cue or accessible name?"},
	"review-repetition":  {"occurrences", "Where else does this appear? Explain whether the repetition serves a purpose."},
	"review-explanation": {"passages", "What does the reader need at this point? What could be shorter or deferred?"},
	"review-opinions":    {"choices", "Who requested this choice? Identify unsupported assumptions and effects on user control."},
}
var questions = map[string]string{
	"goals":        "How did you achieve this goal?",
	"requirements": "How did you fulfil this requirement?",
	"stories":      "How can the person in this story now accomplish what they set out to do?",
	"criteria":     "How did you meet this criterion? Point to the result that demonstrates it.",
	"questions":    "What is your answer, and what supports it?",
}
var settings = map[string]string{
	"research":           "direction",
	"experiment":         "hypothesis",
	"review-perspective": "perspective",
	"review-explanation": "audience",
}

func groups(kind string) []string {
	g := []string{"goals", "requirements", "stories", "criteria", "questions"}
	if extra := stages[kind].group; extra != "questions" {
		g = append(g, extra)
	}
	return g
}
func ask(kind, group string) string {
	if group == stages[kind].group {
		return stages[kind].question
	}
	return questions[group]
}
func fields(kind, group string) (string, string) {
	switch {
	case group == "questions" || group == "design_questions":
		return "answered", "answer"
	case group == stages[kind].group && strings.HasPrefix(kind, "review-"):
		return "reviewed", "assessment"
	default:
		return "met", "how"
	}
}
func str(choices ...string) object {
	s := object{"type": "string"}
	if len(choices) > 0 {
		s["enum"] = choices
	}
	return s
}
func array(item object) object { return object{"type": "array", "items": item} }
func record() object {
	return object{"type": "object", "properties": object{}, "required": []string{}, "additionalProperties": false}
}
func add(o object, key string, s object) {
	o["properties"].(object)[key] = s
	o["required"] = append(o["required"].([]string), key)
}
func input(kind string) object {
	s := record()
	add(s, "kind", str(kind))
	add(s, "title", str())
	source := record()
	add(source, "source", str())
	add(source, "content", str())
	add(s, "context", array(source))
	if strings.HasPrefix(kind, "review-") {
		add(s, "target", str())
	}
	if key := settings[kind]; key != "" {
		if key == "direction" {
			add(s, key, str("internal", "external", "mixed"))
		} else {
			add(s, key, str())
		}
	}
	item := record()
	add(item, "id", str())
	add(item, "text", str())
	for _, g := range groups(kind) {
		s["properties"].(object)[g] = array(item)
	}
	return s
}

type item struct{ group, id, text string }
type brief struct {
	data  object
	kind  string
	items []item
}

func (b brief) schema() object {
	responses := record()
	for _, i := range b.items {
		ans := record()
		ans["description"] = i.text
		flag, detail := fields(b.kind, i.group)
		meaning := "True only when fully supported. If false, explain the specific gap."
		switch {
		case flag == "reviewed":
			meaning = "True when you performed this review, even if the target failed. Record defects in findings. False when you could not complete the review."
		case i.group == "milestones":
			meaning = "True when the plan covers this milestone and its completion check. This makes no claim of implementation."
		}
		add(ans, flag, object{"type": "boolean", "description": meaning})
		add(ans, detail, object{"type": "string", "description": ask(b.kind, i.group)})
		e := record()
		add(e, "reference", str())
		add(e, "observation", str())
		add(e, "basis", str("observed", "supplied", "inferred", "none supplied"))
		evidence := array(e)
		evidence["minItems"] = 1
		evidence["description"] = "Cite the evidence for this item. If absent, use basis and reference 'none supplied' and explain what is missing."
		add(ans, "evidence", evidence)
		if strings.HasPrefix(b.kind, "review-") {
			f := record()
			add(f, "location", str())
			add(f, "issue", str())
			add(ans, "findings", array(f))
		}
		notes := array(str())
		notes["description"] = "Additional notes for this item only. Use [] when unnecessary."
		add(ans, "notes", notes)
		add(responses, i.id, ans)
	}
	s := record()
	add(s, "responses", responses)
	return s
}

// Only the commissioner's input is checked locally. Reject duplicate JSON
// keys before decoding into maps, where a second list would replace the first.
func unique(d *json.Decoder) error {
	token, err := d.Token()
	if err != nil {
		return err
	}
	delim, ok := token.(json.Delim)
	if !ok {
		return nil
	}
	seen := map[string]bool{}
	for d.More() {
		if delim == '{' {
			k, err := d.Token()
			if err != nil {
				return err
			}
			key := k.(string)
			if seen[key] {
				return fmt.Errorf("duplicate JSON key %q", key)
			}
			seen[key] = true
		}
		if err := unique(d); err != nil {
			return err
		}
	}
	_, err = d.Token()
	return err
}
func checkInput(s object, value any, path string) error {
	switch s["type"] {
	case "string":
		v, ok := value.(string)
		if !ok || strings.TrimSpace(v) == "" {
			return fmt.Errorf("%s needs text", path)
		}
		if choices, ok := s["enum"].([]string); ok {
			for _, c := range choices {
				if c == v {
					return nil
				}
			}
			return fmt.Errorf("%s must be one of %v", path, choices)
		}
	case "object":
		v, ok := value.(object)
		if !ok {
			return fmt.Errorf("%s needs an object", path)
		}
		for _, key := range s["required"].([]string) {
			if _, ok := v[key]; !ok {
				return fmt.Errorf("%s missing %s", path, key)
			}
		}
		for key, child := range v {
			spec, ok := s["properties"].(object)[key].(object)
			if !ok {
				return fmt.Errorf("unexpected %s.%s", path, key)
			}
			if err := checkInput(spec, child, path+"."+key); err != nil {
				return err
			}
		}
	case "array":
		v, ok := value.([]any)
		if !ok {
			return fmt.Errorf("%s needs an array", path)
		}
		for n, child := range v {
			if err := checkInput(s["items"].(object), child, fmt.Sprintf("%s[%d]", path, n)); err != nil {
				return err
			}
		}
	}
	return nil
}

var identifier = regexp.MustCompile("^[A-Za-z][A-Za-z0-9_-]*$")

func parse(raw []byte) (brief, error) {
	var b brief
	if err := json.Unmarshal(raw, &b.data); err != nil {
		return b, err
	}
	if err := unique(json.NewDecoder(bytes.NewReader(raw))); err != nil {
		return b, err
	}
	b.kind, _ = b.data["kind"].(string)
	if _, ok := stages[b.kind]; !ok {
		return b, fmt.Errorf("unknown assignment kind %q", b.kind)
	}
	if err := checkInput(input(b.kind), b.data, "task"); err != nil {
		return b, err
	}
	seen := map[string]bool{}
	for _, group := range groups(b.kind) {
		entries, _ := b.data[group].([]any)
		for _, entry := range entries {
			row := entry.(object)
			id := row["id"].(string)
			if !identifier.MatchString(id) || seen[id] {
				return b, fmt.Errorf("invalid or repeated ID %q", id)
			}
			seen[id] = true
			b.items = append(b.items, item{group, id, row["text"].(string)})
		}
	}
	if len(b.items) == 0 {
		return b, fmt.Errorf("supply at least one assignment item")
	}
	return b, nil
}
func load(path string) (brief, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return brief{}, err
	}
	return parse(raw)
}
func encode(v any, pretty bool) []byte {
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	if pretty {
		enc.SetIndent("", "  ")
	}
	// All values originate in JSON or the finite schema and receipt types here.
	if err := enc.Encode(v); err != nil {
		panic(err)
	}
	return buf.Bytes()
}
func (b brief) revision() string {
	return fmt.Sprintf("%x", sha256.Sum256(bytes.TrimSuffix(encode(b.data, false), []byte("\n"))))
}
