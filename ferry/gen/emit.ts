// Emit a Rust crate from the inventory, the observed behaviour and the
// reconciled specification. Each operation becomes a request builder and a
// response interpreter with no I/O between them. What cannot be generated
// faithfully is left out and recorded, never approximated.

import type { Reconciled } from './contract.ts';
import type { Json } from './exemplar.ts';
import type { Inventory, Operation, TypeRef } from './ir.ts';
import type { ApiFacts, Observations } from './observe.ts';
import type { Binding, Encoding, Placement, RequestModel, Transfer } from './probe.ts';
import type { Leaf, ResultModel } from './result.ts';
import { type Item, type Literal, type Mutation, type R, RustTypes, type Widen, literalJson, moduleOf, moduleTree, pascal, rs, snake } from './rust.ts';
import { variantsOf } from './shape.ts';

export interface EmitSettings {
  internal?: string;
  /** Header name patterns left out of generated requests, with the reason. */
  excludeHeaders?: { pattern: string; why: string }[];
}

export interface InputOutcome {
  /** Argument index then member, as the probe names it. */
  source: string[];
  /** Parameter name then member, as a caller names it. */
  name: string;
  disposition: 'generated' | 'no-effect' | 'refused' | 'excluded';
  why?: string;
  placements: string[];
}

export interface OpOutcome {
  id: string;
  /** Rust module path under the crate, when anything was generated. */
  rust?: string;
  endpoint?: string;
  request: 'generated' | 'gap';
  requestWhy?: string;
  response: 'generated' | 'stream' | 'raw' | 'gap' | 'none';
  responseWhy?: string;
  inputs: InputOutcome[];
  notes: string[];
  /** Keys of the Rust items the operation reaches. */
  items: string[];
  /** Lowered argument types, in order. */
  argTypes?: R[];
  /** Lowered result or stream item type. */
  output?: R;
  /** How the generated result relates to what the SDK method returns. */
  project?: { k: 'whole' } | { k: 'member'; name: string } | { k: 'fields'; names: string[]; ignore: string[] };
}

export interface ConfigOutcome {
  source: string[];
  name: string;
  disposition: 'generated' | 'no-effect' | 'gap';
  why?: string;
  rust?: string;
}

export interface Emitted {
  files: Map<string, string>;
  ops: OpOutcome[];
  types: RustTypes;
  config: ConfigOutcome[];
  excludedHeaders: { name: string; why: string }[];
  errorClasses: [number, string][];
  retried: number[];
  successRule: string;
}

const SPECIALS = " !\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
const COMPONENT: Encoding = { safe: "-_.!~*'()", rejected: '', spaceAsPlus: false };

function modName(text: string): string {
  const name = snake(text);
  return name.startsWith('r#') ? `${name.slice(2)}_` : name;
}

function placementText(p: Placement): string {
  switch (p.at) {
    case 'body':
      return `body member ${p.key}`;
    case 'body-root':
      return 'whole body';
    case 'path':
      return 'path';
    case 'query':
      return `query ${p.name} (${p.style})`;
    case 'header':
      return `header ${p.name}`;
    case 'query-entries':
      return 'query entries';
    case 'header-entries':
      return 'header entries';
    case 'origin':
      return 'origin';
  }
}

/**
 * A reason without the probe values it was observed with. Those values number
 * themselves by position among all operations, so leaving them in would change
 * unrelated output whenever an operation is added.
 */
function calm(text: string): string {
  return text.replace(/zq[a-z]*\d+(qz)?/g, '<probe>').replace(/\b7\d{6,}\b/g, '<probe>').replace(/2001-\d\d-\d\dT\d\d:\d\d:\d\d\.000Z/g, '<probe>');
}

function transferRust(t: Transfer): string | undefined {
  if (t.k === 'same') return '&Transfer::Same';
  if (t.k === 'array') {
    const of = transferRust(t.of);
    return of && `&Transfer::Array(${of})`;
  }
  if (t.k === 'object') {
    const members: string[] = [];
    for (const m of t.members) {
      const via = transferRust(m.via);
      if (!via) return undefined;
      members.push(`(${rs(m.from)}, ${rs(m.wire)}, ${via})`);
    }
    if (t.constants.length) return undefined;
    return `&Transfer::Object { members: &[${members.join(', ')}], dropped: &[${t.dropped.map(rs).join(', ')}], rest: ${t.rest} }`;
  }
  return undefined;
}

function encodeName(name: string, encoding: Encoding): string {
  let out = '';
  for (const byte of Buffer.from(name, 'utf8')) {
    const ch = String.fromCharCode(byte);
    if (/[A-Za-z0-9]/.test(ch) || (byte < 0x80 && encoding.safe.includes(ch))) out += ch;
    else if (ch === ' ' && encoding.spaceAsPlus) out += '+';
    else out += `%${byte.toString(16).toUpperCase().padStart(2, '0')}`;
  }
  return out;
}

export function emitRust(input: {
  api: string;
  inventory: Inventory;
  observations: Observations;
  reconciled: Reconciled | undefined;
  settings: EmitSettings;
  runtime: Map<string, string>;
  /** Source of the conformance runner, written into the crate as a binary. */
  conform: string;
  provenance: string[];
  mutation: Mutation;
}): Emitted {
  const { api, inventory, observations, reconciled, settings } = input;
  const facts = observations.api;
  const files = new Map<string, string>();

  const widen = new Map<string, Widen>();
  for (const d of reconciled?.disagreements ?? []) {
    if (!d.sdk?.def || !d.sdk.field) continue;
    const key = `${d.sdk.def}#${d.sdk.field}`;
    const held = widen.get(key) ?? {};
    if (d.kind === 'optionality') held.optional = true;
    else if (d.kind === 'nullability') held.nullable = true;
    else if (d.kind === 'type') held.opaque = true;
    else continue;
    widen.set(key, held);
  }
  const types = new RustTypes(inventory.defs, reconciled?.joins ?? {}, widen, settings.internal ? new RegExp(settings.internal) : undefined, input.mutation);

  // ---- client-wide facts ---------------------------------------------------
  const excludedHeaders: { name: string; why: string }[] = [];
  const excludeRules = (settings.excludeHeaders ?? []).map((rule) => ({ test: new RegExp(rule.pattern), why: rule.why }));
  const excluded = (name: string): string | undefined => {
    if (facts?.environmentHeaders.includes(name)) return 'its value describes the host platform';
    if (facts?.attemptHeaders.includes(name)) return 'its value changes between attempts at one request';
    return excludeRules.find((rule) => rule.test.test(name))?.why;
  };
  const noteExcluded = (name: string, why: string): void => {
    if (!excludedHeaders.some((h) => h.name === name)) excludedHeaders.push({ name, why });
  };

  interface ConfigField {
    rust: string;
    required: boolean;
    placement: Placement;
  }
  const configFields: ConfigField[] = [];
  const config: ConfigOutcome[] = [];
  for (const binding of facts?.config ?? []) {
    const param = inventory.client.constructorParams[Number(binding.source[0])];
    const name = binding.source[1] ?? param?.name ?? `arg${binding.source[0]}`;
    const out: ConfigOutcome = { source: binding.source, name, disposition: 'gap' };
    config.push(out);
    if (settings.internal && new RegExp(settings.internal).test(name)) {
      out.why = 'internal by the naming rule in the settings';
      continue;
    }
    if (binding.status === 'none') {
      out.disposition = 'no-effect';
      out.why = 'no effect on the request was observed';
      continue;
    }
    const placement = binding.placements[0];
    if (binding.status !== 'bound' || binding.effects.length > 0 || binding.placements.length !== 1 || !placement || (placement.at !== 'header' && placement.at !== 'origin')) {
      out.why = binding.why ?? (binding.effects.length ? `changes ${binding.effects.map((e) => e.slot).join(', ')} in a way that was not generalised` : `status ${binding.status}`);
      continue;
    }
    const baseline = facts?.baseline.find((b) => b.source.join('/') === binding.source.join('/'));
    if (baseline && typeof baseline.value !== 'string') {
      out.why = 'the settings give a value that is not text';
      continue;
    }
    let rust = snake(name === 'baseURL' ? 'base_url' : name);
    for (let n = 2; configFields.some((f) => f.rust === rust) || rust === 'max_response_bytes'; n += 1) rust = `${snake(name)}_${n}`;
    configFields.push({ rust, required: baseline !== undefined, placement });
    out.disposition = 'generated';
    out.rust = `client::Config.${rust}`;
  }
  const originField = configFields.find((f) => f.placement.at === 'origin');
  const configHeader = (name: string): ConfigField | undefined => configFields.find((f) => f.placement.at === 'header' && f.placement.name === name);

  // ---- status rules ----------------------------------------------------------
  const successSeen = new Map<number, boolean>();
  const classSeen = new Map<number, Map<string, number>>();
  const retried = new Set<number>();
  const isEnvelopeOk = (leaf: Leaf): boolean => leaf.src === 'object' && leaf.fields.some(([, l]) => l.src === 'body' && l.pointer === '');
  for (const op of inventory.operations) {
    const result = observations.results[op.id];
    if (!result || result.kind === 'unknown') continue;
    const ok = result.rows[0];
    for (const row of result.rows) {
      if (row.status === 0 || row.case === 'error-text') continue;
      let success = row.outcome === 'value';
      if (success && row !== ok && ok && result.kind === 'shaped' && JSON.stringify(row.shape) !== JSON.stringify(ok.shape)) success = false;
      if (row === ok) success = row.outcome === 'value';
      if (!successSeen.has(row.status)) successSeen.set(row.status, success);
      else if (successSeen.get(row.status) !== success) successSeen.set(row.status, false);
      if (row.outcome === 'throw' && row.lineage?.[0]) {
        const held = classSeen.get(row.status) ?? new Map<string, number>();
        held.set(row.lineage[0], (held.get(row.lineage[0]) ?? 0) + 1);
        classSeen.set(row.status, held);
      }
      if (row.requests > 1) retried.add(row.status);
    }
  }
  const reference = facts ? observations.results[facts.reference] : undefined;
  const referenceOk = reference?.rows[0];
  for (const seen of facts?.statuses ?? []) {
    let success = seen.outcome === 'value';
    if (success && referenceOk && isEnvelopeOk(referenceOk.shape) && referenceOk.shape.src === 'object') {
      const member = referenceOk.shape.fields.find(([, l]) => l.src === 'body' && l.pointer === '')![0];
      success = !(seen.nulls ?? []).includes(member);
    }
    if (!successSeen.has(seen.status)) successSeen.set(seen.status, success);
    if (seen.outcome === 'throw' && seen.lineage?.[0] && !classSeen.has(seen.status)) classSeen.set(seen.status, new Map([[seen.lineage[0], 1]]));
    if (seen.requests > 1) retried.add(seen.status);
  }
  const statuses = [...successSeen.keys()].sort((a, b) => a - b);
  const successes = statuses.filter((s) => successSeen.get(s));
  const rangeRule = statuses.length > 0 && statuses.every((s) => (s >= 200 && s < 300) === successSeen.get(s));
  const successRule = rangeRule ? 'every status from 200 to 299' : `only the statuses ${successes.join(', ')}`;
  const errorClasses: [number, string][] = [...classSeen.entries()]
    .sort((a, b) => a[0] - b[0])
    .map(([status, held]) => [status, [...held.entries()].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))[0]![0]]);

  // ---- operations ------------------------------------------------------------
  const outcomes: OpOutcome[] = [];
  const opEntries: { module: string[]; name: string; text: string }[] = [];
  const dispatchRequest: string[] = [];
  const dispatchResponse: string[] = [];
  const dispatchStream: string[] = [];
  const meta: string[] = [];
  const usedOpNames = new Map<string, Set<string>>();

  for (const op of inventory.operations) {
    const probe = observations.ops[op.id];
    const result = observations.results[op.id];
    const outcome: OpOutcome = { id: op.id, request: 'gap', response: 'none', inputs: [], notes: [], items: [] };
    outcomes.push(outcome);
    // Argument types are lowered even when no request can be generated, so a gap can name the types it blocks.
    const opModule = op.path.slice(0, -1).map(modName);
    const typeModule = moduleOf(op.loc.file);
    const itemsBefore = new Set(types.items.keys());
    const opHint = pascal(op.path.join(' ')) + (op.overloads > 1 ? `${op.overload}` : '');
    const argNames: string[] = [];
    const argTypes: R[] = [];
    op.params.forEach((param, i) => {
      let name = snake(param.name);
      for (let n = 2; argNames.includes(name); n += 1) name = `${snake(param.name)}_${n}`;
      argNames.push(name);
      argTypes.push(types.lower(param.type, { module: typeModule, hint: `${opHint}${pascal(param.name)}`, owner: `${op.id} parameter ${param.name}`, op: op.id, loc: param.loc }));
      void i;
    });

    outcome.argTypes = argTypes;
    if (!probe || probe.status !== 'wire' || !probe.request) {
      outcome.requestWhy = probe ? `${probe.status}: ${probe.why ?? 'no request was observed'}` : 'the operation was not probed';
      continue;
    }
    const model: RequestModel = probe.request;
    const template = model.path.map((part) => ('lit' in part ? part.lit : '{}')).join('');
    outcome.endpoint = `${model.method} ${template}`;
    outcome.notes.push(...model.notes);
    const fail = (why: string): void => {
      outcome.requestWhy = why;
    };
    if (model.bodyKind !== 'none' && model.bodyKind !== 'json') {
      fail(`the request body is ${model.bodyKind === 'form' ? 'multipart form data' : model.bodyKind}, which is not generated`);
      continue;
    }
    if (op.params.some((p) => p.rest)) {
      fail('the method takes a variable number of arguments');
      continue;
    }

    // Accessors: an expression of type Option<&T> for each input.
    interface Access {
      kind: 'value' | 'const';
      /** Option<&T> for a value; a boolean condition for a constant. */
      expr: string;
      literal?: Literal;
    }
    const unwrap = (expr: string, r: R): { expr: string; r: R } => {
      if (r.k === 'nullable') return unwrap(`${expr}.and_then(|v| v.as_ref().into_option())`, r.of);
      if (r.k === 'box') return unwrap(`${expr}.map(|v| v.as_ref())`, r.of);
      return { expr, r };
    };
    const base = (i: number): string => (op.params[i]!.optional ? `args.${argNames[i]}.as_ref()` : `Some(&args.${argNames[i]})`);
    const access = (source: string[]): Access | string => {
      const i = Number(source[0]);
      if (!op.params[i]) return 'no such parameter';
      if (source.length === 1) return { kind: 'value', expr: base(i) };
      if (source.length > 2) return 'nested deeper than one member';
      const inner = unwrap(base(i), argTypes[i]!);
      const item = types.structOf(inner.r);
      if (!item) return 'the parameter has no generated struct';
      const field = item.fields.find((f) => f.wire === source[1]);
      if (!field) return 'the member is not part of the generated type';
      if (field.literal !== undefined) return { kind: 'const', expr: `${inner.expr}.is_some()`, literal: field.literal };
      if (field.flag !== undefined) return { kind: 'const', expr: `${inner.expr}.is_some_and(|p| p.${field.rust})`, literal: field.flag };
      return { kind: 'value', expr: field.optional ? `${inner.expr}.and_then(|p| p.${field.rust}.as_ref())` : `${inner.expr}.map(|p| &p.${field.rust})` };
    };
    const inputName = (source: string[]): string => [op.params[Number(source[0])]?.name ?? source[0]!, ...source.slice(1)].join('.');
    const open = (a: Access): string => (a.kind === 'value' ? `if let Some(v) = ${a.expr} { let j = v.encode();` : `if ${a.expr} { let j = ${literalJson(a.literal!)};`);

    const lines: string[] = [];
    const pathValues = new Map<string, string>();
    const queryParts: { name: string; code: string }[] = [];
    const headerParts: string[] = [];
    const bodyParts: { key: string; code: string }[] = [];
    let bodyRoot: string | undefined;
    const refusals: string[] = [];
    let blocked: string | undefined;
    const queryEncoding = model.queryEncoding ?? COMPONENT;

    for (const binding of model.bindings) {
      const name = inputName(binding.source);
      const out: InputOutcome = { source: binding.source, name, disposition: 'refused', placements: binding.placements.map(placementText) };
      outcome.inputs.push(out);
      const a = access(binding.source);
      const internal = settings.internal !== undefined && binding.source.length > 1 && new RegExp(settings.internal).test(binding.source[1]!);
      if (internal) {
        out.disposition = 'excluded';
        out.why = 'internal by the naming rule in the settings';
        continue;
      }
      if (binding.status === 'none') {
        out.disposition = 'no-effect';
        out.why = 'setting it changed nothing in the request';
        continue;
      }
      let why: string | undefined;
      if (binding.status !== 'bound') why = binding.why ?? `status ${binding.status}`;
      else if (binding.effects.length > 0) why = `it changes ${binding.effects.map((e) => e.slot).join(', ')} in a way that was not generalised`;
      else if (binding.placements.length === 0) why = 'no placement was derived';
      else if (binding.optional && binding.placements.some((p) => p.at === 'query-entries' || p.at === 'header-entries' || p.at === 'body-root' || p.at === 'origin')) why = `it replaces the ${binding.placements.map(placementText).join(' and ')} rather than adding to it`;
      else if (binding.placements.some((p) => p.at === 'query-entries' || p.at === 'header-entries' || p.at === 'origin')) why = `placement ${binding.placements.map(placementText).join(', ')} is not generated`;
      else if (binding.nullSent === 'other') why = 'a null value is rewritten by the SDK';
      if (typeof a === 'string') {
        if (!binding.optional) blocked ??= `required input ${name}: ${a}`;
        out.disposition = 'excluded';
        out.why = why ? `${why}; ${a}` : a;
        continue;
      }
      const pieces: string[] = [];
      if (!why) {
        for (const p of binding.placements) {
          if (p.at === 'path') {
            if (a.kind !== 'value') why = 'a constant cannot fill a path position';
            else pathValues.set(binding.source.join('/'), a.expr);
          } else if (p.at === 'query') {
            const raw = p.style === 'brackets' ? (model.queryNames[`${p.name}[]`] ?? `${encodeName(p.name, queryEncoding)}[]`) : (model.queryNames[p.name] ?? encodeName(p.name, queryEncoding));
            const call = p.style === 'scalar' ? `api::query_scalar(&mut query, ${rs(raw)}, &j, ${rs(name)})?;` : `api::query_list(&mut query, ${rs(raw)}, &j, ListStyle::${pascal(p.style)}, ${rs(name)})?;`;
            queryParts.push({ name: p.style === 'brackets' ? `${p.name}[]` : p.name, code: `${open(a)} ${call} }` });
          } else if (p.at === 'header') {
            const text = `api::header_text(&j, ${p.join === undefined ? 'None' : `Some(${rs(p.join)})`}, ${rs(name)})?`;
            const value = p.prefix || p.suffix ? `format!("{}{}{}", ${rs(p.prefix)}, ${text}, ${rs(p.suffix)})` : text;
            headerParts.push(`${open(a)} api::set_header(&mut headers, ${rs(p.name)}, ${value}); }`);
          } else if (p.at === 'body' || p.at === 'body-root') {
            const via = transferRust(p.via);
            if (!via) {
              why = 'the SDK rewrites the value in a way that was not derived';
              break;
            }
            const value = p.via.k === 'same' ? 'j' : `api::transfer(&j, ${via}, ${rs(name)})?`;
            if (p.at === 'body-root') bodyRoot = `${open(a)} root = Some(${value}); }`;
            else if (binding.nullSent === 'absent') bodyParts.push({ key: p.key, code: `${open(a)} if !j.is_null() { body.push((${rs(p.key)}.to_owned(), ${value})); } }` });
            else bodyParts.push({ key: p.key, code: `${open(a)} body.push((${rs(p.key)}.to_owned(), ${value})); }` });
          }
        }
      }
      if (why) {
        // The input exists in the generated types but its effect is not generated: refuse it when set.
        out.why = why;
        if (!binding.optional) {
          blocked ??= `required input ${name}: ${why}`;
          continue;
        }
        refusals.push(a.kind === 'value' ? `if ${a.expr}.is_some() { return Err(BuildError::Unsupported { input: ${rs(name)}, reason: ${rs(calm(why))} }); }` : `if ${a.expr} { return Err(BuildError::Unsupported { input: ${rs(name)}, reason: ${rs(calm(why))} }); }`);
        continue;
      }
      void pieces;
      out.disposition = 'generated';
    }

    // Path.
    const urlLines: string[] = [];
    if (facts && model.origin === facts.origin && originField) urlLines.push('let mut url = config.origin().to_owned();');
    else {
      urlLines.push(`let mut url = ${rs(model.origin)}.to_owned();`);
      if (facts && model.origin !== facts.origin) outcome.notes.push(`requests go to ${model.origin}, not the client's origin`);
    }
    for (const part of model.path) {
      if ('lit' in part) {
        urlLines.push(`url.push_str(${rs(part.lit)});`);
        continue;
      }
      const expr = pathValues.get(part.source.join('/'));
      const name = inputName(part.source);
      if (!expr) {
        blocked ??= `path input ${name} has no generated accessor`;
        continue;
      }
      const e = part.encoding;
      if (e.unknown) {
        blocked ??= `path encoding of ${name} was not derived: ${e.unknown}`;
        continue;
      }
      urlLines.push(`{ let Some(v) = ${expr} else { return Err(BuildError::Missing { input: ${rs(name)} }); };`);
      urlLines.push(`  let Some(text) = api::scalar_text(&v.encode()) else { return Err(BuildError::Unsupported { input: ${rs(name)}, reason: "the value has no textual form in a path" }); };`);
      if (e.rejected) urlLines.push(`  api::check_rejected(${rs(name)}, &text, ${rs(e.rejected)})?;`);
      const allSafe = [...SPECIALS].every((ch) => e.safe.includes(ch) || e.rejected.includes(ch));
      if (e.raw && allSafe) urlLines.push('  url.push_str(&text); }');
      else if (e.raw) {
        blocked ??= `path encoding of ${name} leaves text beyond ASCII as given but encodes some ASCII, which is not generated`;
        urlLines.push('}');
      } else urlLines.push(`  percent_encode(&text, ${rs(e.safe)}, ${e.spaceAsPlus}, &mut url); }`);
    }
    if (blocked) {
      fail(blocked);
      for (const key of types.items.keys()) if (!itemsBefore.has(key)) outcome.items.push(key);
      continue;
    }

    // Members no declaration names: sent where the SDK sends them, refused elsewhere.
    const restCode: { to: 'body' | 'query'; code: string }[] = [];
    op.params.forEach((param, i) => {
      const inner = unwrap(base(i), argTypes[i]!);
      if (!types.structOf(inner.r)) return;
      const rest = model.rest.find((r) => r.arg === i);
      if (!rest) refusals.push(`if ${inner.expr}.is_some_and(|p| !p.extra.is_empty()) { return Err(BuildError::Unsupported { input: ${rs(param.name)}, reason: "members the SDK does not name are not sent" }); }`);
      else if (rest.to === 'body') restCode.push({ to: 'body', code: `if let Some(p) = ${inner.expr} { for (key, value) in &p.extra { body.push((key.clone(), value.clone())); } }` });
      else restCode.push({ to: 'query', code: `if let Some(p) = ${inner.expr} { for (key, value) in &p.extra { let mut name = String::new(); percent_encode(key, ${rs(queryEncoding.safe)}, ${queryEncoding.spaceAsPlus}, &mut name); api::query_scalar(&mut query, &name, value, ${rs(param.name)})?; } }` });
    });
    const restTo = (to: 'body' | 'query'): string[] => restCode.filter((r) => r.to === to).map((r) => r.code);

    lines.push(...refusals, ...urlLines);
    // Query, in the order the SDK wrote it.
    const queryOrder = Object.keys(model.queryNames);
    const rank = (name: string, order: string[]): number => (order.indexOf(name) < 0 ? order.length : order.indexOf(name));
    const queryAll = [
      ...model.constQuery.map(([name, value]) => ({ name, code: `query.push((${rs(model.queryNames[name] ?? encodeName(name, queryEncoding))}.to_owned(), ${rs(value)}.to_owned()));` })),
      ...queryParts,
    ];
    const queryRest = restTo('query');
    if (queryAll.length || queryRest.length) {
      lines.push('let mut query: Vec<(String, String)> = Vec::new();');
      for (const part of queryAll.map((p, n) => ({ ...p, n })).sort((a, b) => rank(a.name, queryOrder) - rank(b.name, queryOrder) || a.n - b.n)) lines.push(part.code);
      lines.push(...queryRest);
      lines.push(`api::append_query(&mut url, &query, ${rs(queryEncoding.safe)}, ${queryEncoding.spaceAsPlus});`);
      if (!model.queryEncoding && queryParts.length) outcome.notes.push('no text input reached the query, so its values are encoded as URI components by assumption');
    }
    // Headers.
    lines.push('let mut headers: Headers = Vec::new();');
    for (const [name, value] of model.constHeaders) {
      const field = configHeader(name);
      if (field && field.placement.at === 'header') {
        const p = field.placement;
        const set = (v: string): string => `api::set_header(&mut headers, ${rs(name)}, format!("{}{}{}", ${rs(p.prefix)}, ${v}, ${rs(p.suffix)}));`;
        if (field.required) lines.push(set(`config.${field.rust}`));
        else {
          const why = excluded(name);
          if (why) noteExcluded(name, why);
          lines.push(`if let Some(v) = &config.${field.rust} { ${set('v')} }${why ? '' : ` else { api::set_header(&mut headers, ${rs(name)}, ${rs(value)}.to_owned()); }`}`);
        }
        continue;
      }
      const why = excluded(name);
      if (why) {
        noteExcluded(name, why);
        continue;
      }
      lines.push(`api::set_header(&mut headers, ${rs(name)}, ${rs(value)}.to_owned());`);
    }
    for (const field of configFields) {
      if (field.placement.at !== 'header' || model.constHeaders.some(([n]) => n === (field.placement as { name: string }).name)) continue;
      const p = field.placement;
      lines.push(`${field.required ? `{ let v = &config.${field.rust};` : `if let Some(v) = &config.${field.rust} {`} api::set_header(&mut headers, ${rs(p.name)}, format!("{}{}{}", ${rs(p.prefix)}, v, ${rs(p.suffix)})); }`);
    }
    lines.push(...headerParts, 'headers.sort();');
    // Body.
    if (model.bodyKind === 'json') {
      if (bodyRoot) {
        lines.push('let mut root: Option<Json> = None;', bodyRoot);
        lines.push(`let Some(root) = root else { return Err(BuildError::Missing { input: ${rs(op.params[0]?.name ?? 'body')} }); };`, 'let body = Some(root.to_bytes());');
      } else {
        const bodyAll = [...model.constBody.map(([key, value]) => ({ key, code: `body.push((${rs(key)}.to_owned(), api::constant(${rs(JSON.stringify(value))})));` })), ...bodyParts];
        lines.push('let mut body: Map<Json> = Vec::new();');
        for (const part of bodyAll.map((p, n) => ({ ...p, n })).sort((a, b) => rank(a.key, model.bodyOrder) - rank(b.key, model.bodyOrder) || a.n - b.n)) lines.push(part.code);
        lines.push(...restTo('body'), 'let body = Some(Json::Object(body).to_bytes());');
      }
    } else {
      lines.push('let body = None;');
      if (bodyParts.length || bodyRoot) outcome.notes.push('an input is placed in the body although the baseline request has none');
    }
    lines.push(`Ok(Request { method: ${rs(model.method)}.to_owned(), url, headers, body })`);

    // The Rust module for the operation.
    const usedNames = usedOpNames.get(opModule.join('/')) ?? new Set<string>();
    usedOpNames.set(opModule.join('/'), usedNames);
    let fnName = modName(op.method) + (op.overloads > 1 ? `_${op.overload}` : '');
    for (let n = 2; usedNames.has(fnName); n += 1) fnName = `${modName(op.method)}_${op.overload}_${n}`;
    usedNames.add(fnName);
    const rustPath = `crate::ops::${[...opModule, fnName].join('::')}`;
    outcome.rust = rustPath.replace(/^crate::/, '');
    outcome.request = 'generated';
    outcome.argTypes = argTypes;

    const text: string[] = [];
    text.push(`/// \`${op.id}\` (\`${op.loc.file}:${op.loc.line}\`): ${model.method} ${template}`);
    text.push(`pub mod ${fnName} {`, '    #[allow(unused_imports)]', '    use crate::client::{Client, Config};', '    #[allow(unused_imports)]', '    use crate::rt::*;', '');
    text.push(`    pub const ID: &str = ${rs(op.id)};`, '');
    text.push('    #[derive(Debug, Clone, PartialEq)]', '    pub struct Args {');
    op.params.forEach((param, i) => text.push(`        pub ${argNames[i]}: ${param.optional ? `Option<${types.path(argTypes[i]!)}>` : types.path(argTypes[i]!)},`));
    text.push('    }', '');
    text.push('    /// Positional arguments as JSON, in the order the SDK method takes them.', '    #[allow(unused_variables)]', '    pub fn args_from_json(args: &[Json], cx: &mut Cx) -> Result<Args, DecodeError> {');
    text.push(`        Ok(Args { ${op.params.map((param, i) => `${argNames[i]}: api::${param.optional ? 'opt_arg' : 'arg'}(cx, args, ${i})?`).join(', ')} })`, '    }', '');
    text.push('    /// The request the SDK sends for these arguments. Nothing is sent.', '    #[allow(unused_variables, unused_mut)]', '    pub fn request(config: &Config, args: &Args) -> Result<Request, BuildError> {');
    for (const line of lines) text.push(`        ${line}`);
    text.push('    }');

    // Response.
    const responseFail = (why: string): void => {
      outcome.response = 'gap';
      outcome.responseWhy = why;
    };
    const ok = result?.rows[0];
    const lowerOut = (t: TypeRef, hint: string): R => types.lower(t, { module: typeModule, hint: `${opHint}${hint}`, owner: `${op.id} result`, op: op.id, classes: true, loc: op.loc });
    const decodeHalf = (out: R): void => {
      outcome.output = out;
      outcome.project ??= { k: 'whole' };
      text.push('', `    pub type Output = ${types.path(out)};`, '');
      text.push('    /// Interprets a complete response as the SDK does.', '    pub fn response(status: u16, headers: &[(String, String)], body: &[u8]) -> Result<Reply<Output>, Error> {');
      text.push('        if !crate::meta::is_success(status) {', '            return Err(Error::Api(ApiError::new(status, headers, body, crate::meta::error_class(status))));', '        }', '        api::decode_reply(status, headers, body)', '    }', '');
      text.push('    pub fn call<T: Transport>(client: &mut Client<T>, args: &Args) -> Result<Reply<Output>, Error> {');
      text.push('        let request = request(&client.config, args)?;', '        let (status, headers, body) = client.transport.send(request)?.read_all(client.config.max_response_bytes)?;', '        response(status, &headers, &body)', '    }');
      dispatchResponse.push(`        ${rs(op.id)} => ${rustPath}::response(status, headers, body).map(|reply| (reply.value.encode(), reply.notes)),`);
      outcome.response = 'generated';
    };
    if (!result || !ok) responseFail('no response was interpreted');
    else if (result.kind === 'unknown' || result.kind === 'void') responseFail(result.why ?? `the result is ${result.kind}`);
    else if (result.kind === 'raw') {
      text.push('', '    /// The SDK hands the response to the caller unread; so does this.', '    pub fn call<T: Transport>(client: &mut Client<T>, args: &Args) -> Result<Response, Error> {');
      text.push('        let request = request(&client.config, args)?;', '        Ok(client.transport.send(request)?)', '    }');
      outcome.response = 'raw';
    } else if (result.kind === 'stream') {
      const stream = result.stream;
      const itemType = streamItem(result.wire, inventory);
      const rules = stream?.rules ?? [];
      const jsonRules = rules.filter((r) => r.data === 'json');
      const unclear = rules.find((r) => r.outcome === 'unclear');
      const otherNamed = jsonRules.find((r) => r.event === 'zqunknown');
      const unnamed = jsonRules.find((r) => r.event === null);
      const empty = rules.find((r) => r.data === 'empty');
      const text500 = rules.find((r) => r.data === 'text');
      if (!stream || stream.framing !== 'sse') responseFail(`stream framing ${stream?.framing ?? 'unknown'} is not generated`);
      else if (!itemType) responseFail('the stream item type was not found');
      else if (!stream.passthrough) responseFail('the SDK changes stream items before yielding them');
      else if (unclear || !otherNamed || !unnamed || !empty) responseFail(`stream rules are incomplete${unclear ? `: ${unclear.event ?? 'unnamed'} ${unclear.data} is unclear` : ''}`);
      else if (text500 && text500.outcome !== 'throw') responseFail('data that is not JSON does not end the stream with an error');
      else {
        const action = (o: string): string => `Action::${pascal(o)}`;
        const out = lowerOut(itemType, 'Item');
        const named = jsonRules.filter((r) => r.event !== null && r.event !== 'zqunknown' && r.outcome !== otherNamed.outcome);
        const done = (event: boolean): string => {
          const rule = rules.find((r) => r.data === 'done-marker' && (r.event !== null) === event);
          if (!rule) return 'None';
          const usual = event ? otherNamed.outcome : unnamed.outcome;
          const expected = usual === 'yield' ? 'throw' : usual;
          return rule.outcome === expected ? 'None' : `Some(${action(rule.outcome)})`;
        };
        text.push('', `    pub type Item = ${types.path(out)};`, '');
        text.push('    /// What the SDK does with each event, as observed.', `    pub static RULES: StreamRules = StreamRules { named: &[${named.map((r) => `(${rs(r.event!)}, ${action(r.outcome)})`).join(', ')}], other_named: ${action(otherNamed.outcome)}, unnamed: ${action(unnamed.outcome)}, empty_data: ${action(empty.outcome)}, done_marker: (${done(false)}, ${done(true)}) };`, '');
        text.push('    /// Interprets a response whose body is still arriving.', '    pub fn open(status: u16, headers: Headers, body: Box<dyn Body>) -> Result<EventStream<Item>, Error> {');
        text.push('        if !crate::meta::is_success(status) {', '            let (status, headers, body) = Response { status, headers, body }.read_all(crate::client::ERROR_BODY_LIMIT)?;', '            return Err(Error::Api(ApiError::new(status, &headers, &body, crate::meta::error_class(status))));', '        }');
        text.push('        Ok(EventStream::new(status, headers, body, &RULES, <Item as Decode>::decode))', '    }', '');
        text.push('    pub fn call<T: Transport>(client: &mut Client<T>, args: &Args) -> Result<EventStream<Item>, Error> {', '        let request = request(&client.config, args)?;', '        let response = client.transport.send(request)?;', '        open(response.status, response.headers, response.body)', '    }');
        dispatchStream.push(`        ${rs(op.id)} => ${rustPath}::open(status, headers, body).map(collect),`);
        outcome.response = 'stream';
        outcome.output = out;
      }
    } else if (ok.outcome !== 'value') responseFail('a 200 response did not produce a value');
    else if (result.kind === 'json') decodeHalf(lowerOut(result.wire, 'Output'));
    else {
      // Shaped: the SDK wraps or rearranges the body.
      const shape = ok.shape;
      const fields = shape.src === 'object' ? shape.fields : [];
      const whole = fields.filter(([, leaf]) => leaf.src === 'body' && leaf.pointer === '').map(([name]) => name);
      const variants = variantsOf(result.wire, inventory.defs) ?? [];
      let declared: TypeRef | undefined = result.bodyType;
      for (const name of declared ? [] : whole) {
        for (const variant of variants) {
          const field = variant.fields.find((f) => f.name === name);
          const t = field?.type.k === 'nullable' ? field.type.of : field?.type;
          if (t && t.k !== 'null' && t.k !== 'json' && t.k !== 'unsupported' && t.k !== 'undefined') declared ??= t;
        }
      }
      const direct = fields.filter(([name, leaf]) => leaf.src === 'body' && leaf.pointer === `/${name}`).map(([name]) => name);
      if (declared) {
        outcome.notes.push(`the SDK returns the body as member ${whole[0]} of its result; the generated function returns the body itself`);
        outcome.project = { k: 'member', name: whole[0]! };
        decodeHalf(lowerOut(declared, 'Output'));
      } else if (direct.length > 0) {
        const out = lowerOut(result.wire, 'Output');
        const item = types.structOf(out);
        if (!item) responseFail('the result type has no generated struct');
        else {
          const dropped = item.fields.filter((f) => !direct.includes(f.wire)).map((f) => f.wire);
          if (dropped.length) {
            item.fields = item.fields.filter((f) => direct.includes(f.wire));
            outcome.notes.push(`members the SDK adds to the result are not part of the body and are left out: ${dropped.join(', ')}`);
          }
          const added = fields.filter(([name]) => !direct.includes(name) && !dropped.includes(name) && !whole.includes(name)).map(([name]) => name);
          if (added.length) outcome.notes.push(`result members the SDK computes are not generated: ${added.join(', ')}`);
          outcome.project = { k: 'fields', names: direct, ignore: fields.map(([name]) => name).filter((name) => !direct.includes(name)) };
          decodeHalf(out);
        }
      } else if (result.wire.k !== 'unsupported') {
        outcome.notes.push('the SDK rearranges the body in a way that was not derived; the generated function decodes the declared type from the body');
        decodeHalf(lowerOut(result.wire, 'Output'));
      } else responseFail('the SDK rearranges the body and the declared type is unsupported');
    }
    for (const [name, leaf] of result?.extras ?? []) outcome.notes.push(`the SDK adds ${name} to the result${leaf.src === 'header' ? ` from the ${leaf.name} response header` : ''}; read it from Reply.headers`);
    text.push('}', '');
    opEntries.push({ module: opModule, name: fnName, text: text.join('\n') });
    dispatchRequest.push(`        ${rs(op.id)} => build(args, ${rustPath}::args_from_json, |a| ${rustPath}::request(config, a)),`);
    meta.push(`    (${rs(op.id)}, ${rs(model.method)}, ${rs(template)}),`);
    for (const key of types.items.keys()) if (!itemsBefore.has(key)) outcome.items.push(key);
  }

  // Exported types that no operation reached.
  for (const exported of inventory.exports) {
    if (!exported.def || !inventory.defs[exported.def]) continue;
    const def = inventory.defs[exported.def]!;
    if (def.body.k === 'class') continue;
    types.lower({ k: 'ref', id: exported.def }, { module: moduleOf(def.loc.file), hint: pascal(def.name), owner: def.name, def: def.id, loc: def.loc });
  }
  types.finish();

  // ---- files -----------------------------------------------------------------
  // The pinned inputs are named once, in PROVENANCE, so a new revision changes only the files whose content changes.
  const banner = '// Generated by ferry. Do not edit: change the generator or its inputs, which PROVENANCE names.\n';
  files.set('PROVENANCE', `${input.provenance.join('\n')}\n`);
  const itemEntries = [...types.items.values()].map((item: Item) => ({ module: item.module, name: item.name, text: types.render(item) }));
  moduleTree('src/types', `${banner}#![allow(unused_imports)]\nuse crate::rt::*;\n`, itemEntries, files);
  moduleTree('src/ops', `${banner}`, opEntries, files);

  const configLines: string[] = [banner, 'use crate::rt::Transport;', '', '/// Bytes of an error body read before a stream is abandoned.', 'pub const ERROR_BODY_LIMIT: usize = 1 << 20;', ''];
  configLines.push('/// What the SDK client is constructed with, where it reaches the request.', '#[derive(Debug, Clone, PartialEq)]', 'pub struct Config {');
  for (const field of configFields) configLines.push(`    pub ${field.rust}: ${field.required ? 'String' : 'Option<String>'},`);
  configLines.push('    /// Largest response body `call` reads into memory.', '    pub max_response_bytes: usize,', '}', '', 'impl Config {');
  const requiredConfig = configFields.filter((f) => f.required);
  configLines.push(`    pub fn new(${requiredConfig.map((f) => `${f.rust}: String`).join(', ')}) -> Config {`);
  configLines.push(`        Config { ${[...configFields.map((f) => (f.required ? f.rust : `${f.rust}: None`)), 'max_response_bytes: 64 << 20'].join(', ')} }`, '    }', '');
  configLines.push('    /// Scheme and authority requests go to.', '    pub fn origin(&self) -> &str {');
  configLines.push(originField ? `        self.${originField.rust}.as_deref().unwrap_or(${rs(facts?.origin ?? '')})` : `        ${rs(facts?.origin ?? '')}`, '    }', '}', '');
  configLines.push('/// A configuration and the transport the caller supplies.', 'pub struct Client<T: Transport> {', '    pub config: Config,', '    pub transport: T,', '}', '');
  files.set('src/client.rs', configLines.join('\n'));

  const metaLines: string[] = [banner];
  metaLines.push(`pub const API: &str = ${rs(api)};`, '', '/// Operation id, method and path template of every generated request.', 'pub const OPERATIONS: &[(&str, &str, &str)] = &[', ...meta, '];', '');
  metaLines.push(`/// The SDK treats ${successRule} as success.`, 'pub fn is_success(status: u16) -> bool {');
  metaLines.push(rangeRule ? '    (200..300).contains(&status)' : `    matches!(status, ${successes.length ? successes.join(' | ') : '0'}) && status != 0`, '}', '');
  metaLines.push('/// The error class the SDK raises for a status, where one was observed.', 'pub fn error_class(status: u16) -> Option<&\'static str> {', '    match status {');
  for (const [status, cls] of errorClasses) metaLines.push(`        ${status} => Some(${rs(cls)}),`);
  metaLines.push('        _ => None,', '    }', '}', '');
  metaLines.push('/// Statuses after which the SDK sent the request again. Retrying is left to the caller.', `pub const RETRIED_STATUSES: &[u16] = &[${[...retried].sort((a, b) => a - b).join(', ')}];`, '');
  metaLines.push('/// Headers the SDK sends that generated requests leave out.', `pub const EXCLUDED_HEADERS: &[&str] = &[${excludedHeaders.map((h) => rs(h.name)).sort().join(', ')}];`, '');
  files.set('src/meta.rs', metaLines.join('\n'));

  const table = (arms: string[]): string[] => (arms.length ? ['    Some(match op {', ...arms, '        _ => return None,', '    })'] : ['    None']);
  const dispatch: string[] = [banner, '//! Operations by SDK identifier with JSON arguments and results, for', '//! checking generated behaviour against the SDK itself.', '', 'use crate::client::Config;', 'use crate::rt::*;', ''];
  dispatch.push('fn build<A>(args: &[Json], decode: fn(&[Json], &mut Cx) -> Result<A, DecodeError>, request: impl Fn(&A) -> Result<Request, BuildError>) -> Result<(Request, Vec<Note>), Error> {');
  dispatch.push('    let mut cx = Cx::new();', '    let decoded = decode(args, &mut cx).map_err(Error::Decode)?;', '    Ok((request(&decoded)?, cx.notes().to_vec()))', '}', '');
  dispatch.push('#[allow(dead_code)]', 'fn collect<T: Encode>(mut stream: EventStream<T>) -> (Vec<Result<Json, Error>>, Vec<Note>) {', '    let mut items = Vec::new();', '    for item in stream.by_ref() {', '        items.push(item.map(|value| value.encode()));', '    }', '    (items, stream.notes)', '}', '');
  dispatch.push('/// The request for an operation, with notes on argument members the types do not declare.', '#[allow(unused_variables)]', 'pub fn request(op: &str, config: &Config, args: &[Json]) -> Option<Result<(Request, Vec<Note>), Error>> {', ...table(dispatchRequest), '}', '');
  dispatch.push('/// The decoded result of a complete response, encoded again as JSON.', '#[allow(unused_variables)]', 'pub fn response(op: &str, status: u16, headers: &[(String, String)], body: &[u8]) -> Option<Result<(Json, Vec<Note>), Error>> {', ...table(dispatchResponse), '}', '');
  dispatch.push('/// Every item of a streamed response, read to the end.', '#[allow(unused_variables, clippy::type_complexity)]', 'pub fn stream(op: &str, status: u16, headers: Headers, body: Box<dyn Body>) -> Option<Result<(Vec<Result<Json, Error>>, Vec<Note>), Error>> {', ...table(dispatchStream), '}', '');
  const baselineOf = (field: ConfigField): string => {
    const binding = (facts?.config ?? []).find((b) => b.placements[0] === field.placement);
    const value = facts?.baseline.find((b) => b.source.join('/') === binding?.source.join('/'))?.value;
    return rs(typeof value === 'string' ? value : '');
  };
  dispatch.push('/// The configuration the recorded SDK client was constructed with.', 'pub fn reference() -> Config {', `    Config::new(${configFields.filter((f) => f.required).map((f) => `${baselineOf(f)}.to_owned()`).join(', ')})`, '}', '');
  files.set('src/dispatch.rs', dispatch.join('\n'));
  files.set('src/bin/conform.rs', `${banner}\nuse ferry_${api.replace(/[^a-z0-9]/g, '_')} as sdk;\n\n${input.conform}`);

  for (const [name, text] of input.runtime) files.set(`src/rt/${name === 'lib.rs' ? 'mod.rs' : name}`, text);
  files.set(
    'src/lib.rs',
    [
      banner.trimEnd(),
      `//! Rust client for the ${api} API, generated from its TypeScript SDK and its`,
      '//! specification. `FINDINGS.md` lists what was generated, what was not and why.',
      '',
      "// Generated items follow the SDK's shapes: wide argument lists, large enum",
      "// variants, long type paths and enums whose declarations list nothing are the",
      "// SDK's, not choices made here.",
      '#![allow(',
      ...['enum_variant_names', 'large_enum_variant', 'match_single_binding', 'module_inception', 'new_without_default', 'result_large_err', 'too_many_arguments', 'type_complexity'].map((lint, n, all) => `    clippy::${lint}${n === all.length - 1 ? '' : ','}`),
      ')]',
      '',
      '#[rustfmt::skip]',
      'pub mod client;',
      '#[rustfmt::skip]',
      'pub mod dispatch;',
      '#[rustfmt::skip]',
      'pub mod meta;',
      '#[rustfmt::skip]',
      'pub mod ops;',
      'pub mod rt;',
      '#[rustfmt::skip]',
      'pub mod types;',
      '',
    ].join('\n'),
  );
  files.set('Cargo.toml', `# Generated by ferry. Do not edit.\n[package]\nname = "ferry-${api}"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n\n[lib]\npath = "src/lib.rs"\n\n# Nothing outside the standard library.\n[dependencies]\n\n# Standalone: not a member of any enclosing workspace.\n[workspace]\n`);
  files.set('clippy.toml', '# Generated code owns decoded values, request bodies and header lists on the\n# heap by design, so it does not inherit lint settings from an enclosing\n# directory.\n');
  files.set('.gitignore', '/target/\n');
  for (const outcome of outcomes) {
    if (outcome.requestWhy !== undefined) outcome.requestWhy = calm(outcome.requestWhy);
    if (outcome.responseWhy !== undefined) outcome.responseWhy = calm(outcome.responseWhy);
    for (const item of outcome.inputs) if (item.why !== undefined) item.why = calm(item.why);
    outcome.notes = outcome.notes.map(calm);
  }
  for (const entry of config) if (entry.why !== undefined) entry.why = calm(entry.why);
  return { files, ops: outcomes, types, config, excludedHeaders, errorClasses, retried: [...retried].sort((a, b) => a - b), successRule };
}

/** The item type of a stream result, looking through the members the SDK adds. */
function streamItem(t: TypeRef, inventory: Inventory, depth = 0): TypeRef | undefined {
  if (depth > 8) return undefined;
  if (t.k === 'intersection' || t.k === 'union') {
    for (const part of t.of) {
      const found = streamItem(part, inventory, depth + 1);
      if (found) return found;
    }
    return undefined;
  }
  if (t.k !== 'ref') return undefined;
  const def = inventory.defs[t.id];
  if (def?.body.k === 'class') return def.body.stream;
  if (def?.body.k === 'alias') return streamItem(def.body.of, inventory, depth + 1);
  return undefined;
}

export type { ApiFacts, Binding, Json, Operation };
