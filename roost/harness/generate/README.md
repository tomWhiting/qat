# Protocol generation

The two provider crates build directly from their checked-in Rust tables.
Only a refresh or a comparison with a provider snapshot needs Python 3.11+
and the retained inputs. Generation is offline. No SDK code runs.

Run from the Roost package directory.

```sh
python3 -IB harness/generate/test_generate.py
python3 -IB harness/generate/generate.py --check
```

The first command uses small fixtures and works on a clean checkout. The
second reconstructs both tables and [the manifest](manifest.json), checks
the source joins, and compares every byte without writing. Omit
`--check` to refresh all three files after reviewing updated inputs. Use
`--catalog` instead to emit the full machine-readable protocol snapshot to
stdout without changing any files.

## Inputs

The defaults use the original checkout layout. Elsewhere supply
`--map <capability-map>` and `--sdk <agent-sdk-package-root>` to point at
the same retained captures. The manifest records the versions and SHA-256
of every input. Keep both providers' captures and the SDK release together.

| Root | Required files |
|---|---|
| Map | `matrix.json`, `schemas.json`, `capture/codex-client.json` |
| Map | `cdx-check/typescript.json`, `cdx-check/version.txt` |
| SDK | `package.json`, `core.mjs`, `sdk.mjs`, `bridge.mjs` |

The checked-in [probe](claude-probe.json) records the local Claude CLI and
the SDK-distributed executable separately by digest. To verify either or both,
run the following with paths to those binaries. The probe uses a fresh home
under the checkout target, no tools, an empty MCP set and no model turn.

```sh
python3 -IB harness/generate/probe.py /path/to/claude /path/to/sdk/claude --check
```

Omit the flag to inspect a new result. Use `--write` after reviewing any change.
Both binaries must give the same classification. A version mismatch or any
difference between the unclassified controls and the probe cases stops
generation. Review new names and add meaningful isolated probes as needed.

For a new release refresh the capability map first, including the native
Codex default and experimental exports and the Rust request/reply table.
Review version changes, new methods, removals, control direction changes,
and fields gated by experimental capabilities. Repeat the comparison and
exercise the provider adapters against the new release.

## What the tables establish

- Codex direction follows the four exported method unions. The generator
  checks JSON against the map, the Rust protocol table and the two
  TypeScript exports. All 293 JSON methods are represented, including
  84 experimental methods. Five additional TypeScript-only declarations
  have `Excluded` exposure. Their presence does not establish availability.
  Nine default methods have experimental fields listed in the manifest.
- Claude control names come from `SDKControlRequestInner`. Literal send and
  receive patterns in both SDK entry points establish direction for 33 of
  41 declared controls. `mcp_message` goes both ways. The probe confirms six more, a tool-specific
  rejection for `mcp_call` and an explicit unsupported reply for `set_color`.
  The latter remains excluded with unknown direction. The evidence for
  `mcp_call` only proves recognition. No MCP tool ran during the probe.
  The manifest lists 47 additional implementation-only names separately.
  Pattern matching can miss indirect calls or change with new minification.
  Recheck source changes before accepting a refreshed manifest.
- Claude permission modes come from the `PermissionMode` schema. Each
  enumerated mode must have exactly one described definition, and a stated
  launch requirement is kept apart from the description. An undescribed
  mode, a repeated definition or text left over stops generation. The table
  says what the release declares. The running session decides what it allows.
- Claude message names come from the 41 `SDKMessage` alternatives.
  `MESSAGES` maps wire type, subtype and SDK name. Match `user` replay by
  `isReplay` and distinguish result errors by their enumerated subtypes.
  For controls the transport adds the subtype discriminator.
- `required` lists only top-level keys common to every alternative.
  `fields` combines possible keys. Neither proves a particular combination,
  nested value, runtime permission or end-to-end implementation. Claude
  response references use exact request/response type name pairs when
  declared. An empty result name means no specific reply type was linked.

The optional JSON catalogue includes the same metadata and unflattened
schemas. Resolve local references inside each bundle. Codex `v2.X` uses
`schemas["codex/rpc"].definitions.v2.X`. Other protocol types use
`definitions.X` after dropping a `v1.` prefix. Consult `codexTypescript`
for excluded types and TypeScript-specific variants. Claude names use
`schemas["claude/messages"].$defs`. No private environment or session
data is needed for generation.
