{ op, name ? "", path ? "", result ? "", config ? "", parent ? "", override ? "" }:
let
  library = import ./default.nix (if config == "" then {} else import (builtins.toPath config));
  read = file: builtins.fromJSON (builtins.readFile file);
  original = library.fromFile (builtins.toPath path);
  source = original.task;
  task = if parent == "" then source else source // {
    context = source.context ++ [{
      source = "Original assignment and worker response for review";
      content = builtins.toJSON {
        task = read (parent + "/task.json");
        result = read (parent + "/result.json");
      };
    }];
  };
  bound = if parent == "" then original else library.bind task;
  # Only inspect the selected harness. Lyx still owns the profile and its flags.
  selected = if override == "" then bound.request.profile else override;
  userHome = builtins.getEnv "HOME";
  home = builtins.getEnv "LYX_HOME";
  lyxHome = if home == "" then userHome + "/.lyx" else home;
  configDir = lyxHome + "/profiles";
  configFile = configDir + "/${selected}.nix";
  file = import (builtins.toPath configFile);
  definition = if builtins.isFunction file then file {
    inherit userHome lyxHome configDir configFile;
    name = selected;
    lyx.profile = p: p;
  } else file;
  worker = if builtins.match "[A-Za-z0-9_][A-Za-z0-9_-]*" selected == null
    then throw "Invalid Lyx profile name"
    else if !builtins.elem definition.harness library.nativeHarnesses
    then throw "Select a Lyx profile with native structured output"
    else builtins.seq bound { profile = selected; };
  view = bound.render (if result == "" then null else read result);
in {
  list = builtins.attrNames library.kinds;
  example = library.example name;
  input = library.input name;
  bind = bound.schema;
  request = bound.request;
  render = view;
  inherit worker;
  review = if bound.reviewing then worker else throw "Expected a review kind";
  run = {
    inherit task;
    inherit (bound) input request revision;
    inherit (view) markdown;
  };
}.${op}
