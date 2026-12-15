{ path }:
let
  encoded = builtins.replaceStrings [ "$" ] [ "\\$" ] (builtins.toJSON path);
in builtins.replaceStrings [ "  cwd = userHome;" ]
  [ "  cwd = userHome;\n  env.CLAUDE_CONFIG_DIR = ${encoded};" ]
  (builtins.readFile ./profile.nix)
