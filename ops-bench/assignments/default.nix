# Import with {} or supply an overlay, e.g. { extend = api: { ... }; }.
{ extend ? (_: {}), profile ? "assignments-claude", nativeHarnesses ? [ "claude-code" "codex" ] }:
let
  inherit (builtins) attrNames concatMap filter length listToAttrs map match toJSON;
  text = { type = "string"; };
  array = items: { type = "array"; inherit items; };
  object = required: properties: {
    type = "object"; inherit required properties; additionalProperties = false;
  };

  work = group: ask: {
    inherit group ask;
    flag = "met";
    detail = "how";
    meaning = "True only when fully supported. If false, explain the specific gap.";
  };
  question = group: ask: (work group ask) // { flag = "answered"; detail = "answer"; };
  review = group: ask: (work group ask) // {
    reviewing = true;
    flag = "reviewed";
    detail = "assessment";
    meaning = "True when you performed this review, even if the target failed. Record defects in findings. False when you could not complete the review.";
  };
  api = { inherit work question review text array object; };
  base = import ./catalogue.nix api;
  kinds = base // extend (api // { inherit base; });
  common = [
    (work "goals" "How did you achieve this goal?")
    (work "requirements" "How did you fulfil this requirement?")
    (work "stories" "How can the person in this story now accomplish what they set out to do?")
    (work "criteria" "How did you meet this criterion? Point to the result that demonstrates it.")
    (question "questions" "What is your answer, and what supports it?")
  ];
  definition = kind:
    let
      stage = kinds.${kind} or (throw "Unknown assignment kind ${kind}");
      reviewing = stage.reviewing or false;
      groups = filter (x: x.group != stage.group) common ++ [ stage ];
      extras = (if reviewing then { target = text; } else {}) // (stage.extra or {});
      metadata = (if reviewing then [ "target" ] else []) ++ attrNames (stage.extra or {});
      item = object [ "id" "text" ] { id = text; text = text; };
      input = object ([ "kind" "title" "description" "context" ] ++ metadata) ({
        kind = text // { enum = [ kind ]; };
        title = text;
        description = text;
        context = array (object [ "source" "content" ] { source = text; content = text; });
      } // extras // listToAttrs (map (g: { name = g.group; value = array item; }) groups));
    in { inherit stage reviewing groups input metadata; };

  evidence = (array (object [ "reference" "observation" "basis" ] {
    reference = text;
    observation = text;
    basis = text // { enum = [ "observed" "supplied" "inferred" "none supplied" ]; };
  })) // {
    minItems = 1;
    description = "Cite the evidence for this item. If absent, use basis and reference 'none supplied' and explain what is missing.";
  };
  findings = array (object [ "location" "issue" ] { location = text; issue = text; });
  answer = reviewing: g: row:
    let keys = [ g.flag g.detail "evidence" ] ++ (if reviewing then [ "findings" ] else []) ++ [ "notes" ];
    in (object keys ({
      ${g.flag} = { type = "boolean"; description = g.meaning; };
      ${g.detail} = text // { description = g.ask; };
      inherit evidence;
      notes = (array text) // { description = "Additional notes for this item only. Use [] when unnecessary."; };
    } // (if reviewing then { inherit findings; } else {}))) // { description = row.text; };

  bind = task:
    let
      inherit (definition task.kind) stage reviewing groups input metadata;
      entries = concatMap (g: map (row: { inherit g row; }) (task.${g.group} or [])) groups;
      ids = map (e: e.row.id) entries;
      fields = listToAttrs (map (e: { name = e.row.id; value = answer reviewing e.g e.row; }) entries);
      nonempty = v: builtins.isString v && match "[[:space:]]*" v == null;
      # Reject lost obligations before launch. The harness owns the returned shape.
      briefOK = builtins.all (k: builtins.hasAttr k input.properties) (attrNames task)
        && nonempty task.title && nonempty task.description
        && builtins.all (k: nonempty task.${k} &&
           builtins.elem task.${k} (input.properties.${k}.enum or [ task.${k} ])) metadata
        && builtins.all (c: nonempty c.source && nonempty c.content) task.context
        && builtins.all (e: match "[A-Za-z][A-Za-z0-9_-]*" e.row.id != null && nonempty e.row.text) entries
        && ids != [] && length ids == length (attrNames fields);
      schema = object [ "responses" ] { responses = object ids fields; };
      prompt = ''
        Complete the bounded assignment through the harness. Do not delegate or write a reply file.
        Keep each answer and observation with its item. Use reference and basis "none supplied" for missing evidence and explain the gap. Leave unperformed checks open. For tests report command, expectation and observation.
      '' + (if reviewing then "Set reviewed true for a review performed even when it found defects. Record them in findings.\n" else "")
        + (stage.instructions or "") + "\n" + toJSON task;
    in if !briefOK then throw "Check the brief fields, text and unique item IDs for ${task.kind}" else {
      inherit task input schema reviewing;
      request = { inherit prompt schema; profile = stage.profile or profile; };
      revision = builtins.hashString "sha256" (toJSON task);
      render = import ./render.nix { inherit task groups metadata; };
    };
in {
  inherit kinds bind nativeHarnesses;
  # A caller can supply a Nix brief directly or keep an existing JSON brief.
  fromFile = path: bind (if match ".*[.]nix" (toString path) != null
    then import path else builtins.fromJSON (builtins.readFile path));
  input = kind: (definition kind).input;
  example = kind:
    let s = kinds.${kind} or (throw "Unknown assignment kind");
    in s.example or (builtins.fromJSON (builtins.readFile (./pairs + "/${kind}/task.json")));
}
