{ lyx, userHome, ... }:
lyx.profile {
  harness = "claude-code";
  cwd = userHome;
  flags.model = "opus";
}
