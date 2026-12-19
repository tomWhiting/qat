// Facts for the report: everything the generator decided, with the evidence
// for each decision, as one JSON document. The report tool reads this and
// nothing else, so what it says can be checked against this file.

import type { Generated } from './generate.ts';
import type { Loc } from './ir.ts';
import type { R } from './rust.ts';

function where(loc: Loc | undefined): Record<string, unknown> {
  return loc ? { file: loc.file, line: loc.line, col: loc.col, endLine: loc.endLine, endCol: loc.endCol } : {};
}

function refs(r: R, out: string[]): string[] {
  if (r.k === 'item') {
    if (!out.includes(r.key)) out.push(r.key);
  } else if (r.k !== 'prim') refs(r.of, out);
  return out;
}

/** One value per line inside each top-level list, so a change shows as changed lines. */
export function ledgerText(ledger: Record<string, unknown>): string {
  const parts: string[] = [];
  for (const key of Object.keys(ledger)) {
    const value = ledger[key];
    if (Array.isArray(value) && value.length > 0) parts.push(`${JSON.stringify(key)}:[\n${value.map((v) => JSON.stringify(v)).join(',\n')}\n]`);
    else parts.push(`${JSON.stringify(key)}:${JSON.stringify(value)}`);
  }
  return `{\n${parts.join(',\n')}\n}\n`;
}

export function buildLedger(g: Generated, overlay?: string): Record<string, unknown> {
  const flag = overlay ? ` --overlay ${overlay}` : '';
  const { inventory, observations, reconciled, emitted } = g;
  const types = emitted.types;
  const specOps = new Map((reconciled?.specOps ?? []).map((op) => [op.id, op]));
  const operations = inventory.operations.map((op) => {
    const outcome = emitted.ops.find((o) => o.id === op.id)!;
    const probe = observations.ops[op.id];
    const join = reconciled?.ops[op.id];
    const spec = join?.spec ? specOps.get(join.spec) : undefined;
    const frames = (probe?.stack ?? []).filter((f) => !f.file.includes('node_modules')).slice(0, 8);
    const calls = op.calls.filter((c) => c.target).slice(0, 8);
    // With no observed request, the path text in the method body still points at the specification.
    const shape = (path: string): string => path.replace(/\$\{[^}]*\}|\{[^}]*\}/g, '{}').replace(/[`'"]/g, '').replace(/\?.*$/, '');
    const guesses = outcome.endpoint ? [] : (reconciled?.specOps ?? []).filter((candidate) => op.literals.some((l) => shape(l.text) === shape(candidate.path))).map((candidate) => ({ id: candidate.id, pointer: candidate.pointer }));
    const roots: string[] = [];
    for (const r of outcome.argTypes ?? []) refs(r, roots);
    if (outcome.output) refs(outcome.output, roots);
    return {
      id: op.id,
      symbol: `${op.owner}.${op.method}`,
      ...where(op.loc),
      overloads: op.overloads,
      ...(op.inherited ? { inherited: op.inherited } : {}),
      ...(op.deprecated !== undefined ? { deprecated: true } : {}),
      aliases: op.aliases.map((a) => a.join('.')),
      endpoint: outcome.endpoint ?? null,
      literals: op.literals.slice(0, 6).map((l) => l.text),
      rust: outcome.rust ?? null,
      request: outcome.request,
      requestWhy: outcome.requestWhy ?? null,
      response: outcome.response,
      responseWhy: outcome.responseWhy ?? null,
      inputs: outcome.inputs.map((i) => ({ name: i.name, disposition: i.disposition, why: i.why ?? null, placements: i.placements })),
      params: op.params.map((p) => ({ name: p.name, ...where(p.loc) })),
      notes: outcome.notes,
      spec: spec ? { id: spec.id, pointer: spec.pointer } : null,
      specWhy: join?.why ?? null,
      specCandidates: join?.candidates ?? [],
      specByPathText: guesses,
      references: [...frames.map((f) => `${f.file}:${f.line}${f.fn ? ` ${f.fn}` : ''}`), ...calls.map((c) => `${c.target!.file}:${c.target!.line} ${c.targetName ?? c.callee}`)].filter((v, i, all) => all.indexOf(v) === i),
      roots,
    };
  });
  const items = [...types.items.values()]
    .sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0))
    .map((item) => {
      const members: Record<string, unknown>[] = [];
      const reach: string[] = [];
      if (item.k === 'struct') {
        for (const f of item.fields) {
          members.push({ name: f.wire, kind: f.literal !== undefined ? 'literal' : f.flag !== undefined ? 'flag' : 'field', rust: f.rust, optional: f.optional, def: f.def ?? null, ...(f.loc ? { line: f.loc.line } : {}) });
          refs(f.ty, reach);
        }
      } else if (item.k === 'strings') for (const v of item.values) members.push({ name: v.value, kind: 'value', rust: v.variant });
      else {
        for (const v of item.variants) {
          members.push({ name: 'values' in v ? v.values.join('|') : v.kind, kind: 'variant', rust: v.variant });
          refs(v.ty, reach);
        }
      }
      return { key: item.key, kind: item.k, rust: `types::${[...item.module, item.name].join('::')}`, origin: item.origin, def: item.def ?? null, ...where(item.loc), members, refs: reach };
    });
  const defs = Object.values(inventory.defs)
    .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
    .map((def) => {
      let state = 'unreached';
      if (types.items.has(def.id)) state = 'item';
      else if (types.reached.has(def.id)) state = def.body.k === 'class' ? 'opaque' : 'inlined';
      else if (def.body.k === 'class') state = 'class';
      const members = def.body.k === 'object' || def.body.k === 'class' ? def.body.fields.length : def.body.k === 'enum' ? def.body.members.length : 0;
      return { id: def.id, name: def.name, kind: def.body.k, state, members, ...(def.body.k === 'class' ? { lineage: def.body.lineage, stream: def.body.stream !== undefined } : {}), ...where(def.loc) };
    });
  return {
    api: g.api,
    provenance: g.provenance,
    commands: { reproduce: `node gen/cli.ts explain ${g.api} <operation id>${flag}`, regenerate: `node gen/cli.ts check ${g.api}${flag}`, report: `cargo run --manifest-path report/Cargo.toml -- out/${g.api}` },
    client: { name: inventory.client.name, ...where(inventory.client.loc), origin: observations.api?.origin ?? null, reference: observations.api?.reference ?? null, environment: observations.api?.environmentVariables ?? [] },
    successRule: emitted.successRule,
    errorClasses: emitted.errorClasses.map(([status, cls]) => ({ status, class: cls })),
    retried: emitted.retried,
    excludedHeaders: emitted.excludedHeaders,
    config: emitted.config.map((c) => ({ name: c.name, disposition: c.disposition, why: c.why ?? null, rust: c.rust ?? null })),
    diagnostics: inventory.diagnostics,
    operations,
    items,
    typeNotes: types.notes.map((n) => ({ kind: n.kind, owner: n.owner, def: n.def ?? null, field: n.field ?? null, op: n.op ?? null, why: n.why, ...where(n.loc) })),
    defs,
    exports: inventory.exports.map((e) => ({ name: e.name, kind: e.kind, def: e.def ?? null, file: e.loc.file, line: e.loc.line })),
    properties: inventory.client.properties.map((p) => ({ path: p.path.join('.'), note: p.note ?? null, file: p.loc.file, line: p.loc.line })),
    specDocument: reconciled?.document ?? null,
    specOperations: (reconciled?.specOps ?? []).map((op) => ({ id: op.id, pointer: op.pointer, operationId: op.operationId ?? null, sdk: Object.keys(reconciled!.ops).filter((id) => reconciled!.ops[id]!.spec === op.id) })),
    specItems: (reconciled?.items ?? []).map((item) => [item.kind, item.pointer, item.matched ? 1 : 0]),
    disagreements: (reconciled?.disagreements ?? []).map((d) => ({ kind: d.kind, def: d.sdk?.def ?? null, field: d.sdk?.field ?? null, op: d.sdk?.op ?? null, spec: d.spec ?? null, detail: d.detail })),
  };
}
