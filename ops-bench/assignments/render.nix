# A Markdown view of a brief and, optionally, the native harness report.
{ task, groups, metadata }:
result:
let
  inherit (builtins) concatStringsSep concatMap filter map replaceStrings substring;
  join = concatStringsSep "\n";
  escape = s:
    let chars = [ "\\" "`" "*" "_" "[" "]" "<" ">" "|" "!" "#" "~" "&" "@" ];
    in replaceStrings (chars ++ [ "\n" "\r" "\t" "://" "www." ])
      ((map (c: "\\" + c) chars) ++ [ " " " " " " "\\://" "www\\." ]) s;
  title = s:
    let first = substring 0 1 s;
        letters = x: builtins.genList (i: substring i 1 x) 26;
    in replaceStrings (letters "abcdefghijklmnopqrstuvwxyz") (letters "ABCDEFGHIJKLMNOPQRSTUVWXYZ") first
      + replaceStrings [ "_" "-" ] [ " " " " ] (substring 1 (-1) s);
  report = result != null;
  items = g: task.${g.group} or [];
  active = filter (g: items g != []) groups;
  rows = concatMap (g: map (r: {
    inherit (r) id;
    value = result.responses.${r.id};
    done = result.responses.${r.id}.${g.flag};
  }) (items g)) active;
  select = condition: map (r: r.id) (filter condition rows);
  openItems = if report then select (r: !r.done) else [];
  issues = if report then select (r: (r.value.findings or []) != []) else [];
  summary = name: ids: if ids == [] then [] else [ "**${name}** · ${concatStringsSep ", " ids}" ];
  context = c: if c.source == "Original assignment and worker response for review"
    then "[Original brief](../work/input.md) · [Worker report](../work/output.md)"
    else "**${escape c.source}**\n\n${escape c.content}";
  row = g: r:
    let
      a = result.responses.${r.id};
      sign = if report then " · ${title g.flag}? " + (if a.${g.flag} then "Yes" else "No") else "";
      cite = e: "- *${title e.basis}* · ${escape e.reference} — ${escape e.observation}";
    in [ "### ${escape r.id}${sign}" "> ${escape r.text}" ]
      ++ (if !report then [] else [ (escape a.${g.detail}) ]
        ++ map (f: "**Finding** · ${escape f.location} — ${escape f.issue}") (a.findings or [])
        ++ (if a.evidence == [] then [] else [ (join (map cite a.evidence)) ])
        ++ map (n: "**Note** · ${escape n}") a.notes);
  group = g: [ "## ${title g.group}" g.ask ] ++ concatMap (row g) (items g);
in {
  open_items = openItems;
  findings = if report then builtins.length (concatMap (r: r.value.findings or []) rows) else 0;
  markdown = concatStringsSep "\n\n" (
    [ "# ${escape task.title}" (title task.kind) (escape task.description) ]
    ++ (if report then [ "Worker report · Independent acceptance pending" ] else [])
    ++ summary "Open" openItems ++ summary "Findings" issues
    ++ map (k: "**${title k}** · ${escape task.${k}}" ) metadata
    ++ (if task.context == [] then [] else [ "## Context" ] ++ map context task.context)
    ++ concatMap group active) + "\n";
}
