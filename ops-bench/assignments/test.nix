# Keep the published contracts and Markdown views in sync with their definitions.
let
  lib = import ./. {};
  read = builtins.readFile;
  example = kind: _:
    let
      file = name: ./pairs + "/${kind}/${name}";
      json = name: builtins.fromJSON (read (file name));
      bound = lib.bind (lib.example kind);
    in {
      input = bound.input == json "input.schema.json";
      output = bound.schema == json "output.schema.json";
      brief = (bound.render null).markdown == read (file "input.md");
      report = (bound.render (json "result.json")).markdown == read (file "output.md");
    };
in builtins.mapAttrs example lib.kinds
