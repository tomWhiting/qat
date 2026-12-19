// Observe how each public method builds its request. The real SDK runs in the
// sandbox with recognisable inputs. Each input is then added or changed on its
// own, and the difference on the wire is attributed to it. Nothing here reads
// SDK source: the static inventory supplies types, this supplies behaviour.

import type { Def, Operation, Param, TypeRef } from './ir.ts';
import { Exemplars, JUNK_KEY, type Json, deepEqual, isDateSentinel, jsonClone, junkValue, stripJunk } from './exemplar.ts';
import type { Captured, Frame, Outcome, Sandbox } from './sandbox.ts';
import { safeText } from './sandbox.ts';
import { type Change, type WireView, diff, view } from './wire.ts';

export type Transfer =
  | { k: 'same' }
  | { k: 'object'; members: { wire: string; from: string; via: Transfer }[]; dropped: string[]; constants: [string, Json][]; rest: boolean }
  | { k: 'array'; of: Transfer }
  | { k: 'unknown'; why: string };

export type Placement =
  | { at: 'body'; key: string; via: Transfer }
  | { at: 'body-root'; via: Transfer }
  | { at: 'path'; token: string }
  | { at: 'query'; name: string; style: 'scalar' | 'repeat' | 'brackets' | 'comma' }
  | { at: 'query-entries' }
  | { at: 'header'; name: string; prefix: string; suffix: string; join?: string }
  | { at: 'header-entries' }
  | { at: 'origin' };

export interface Effect {
  slot: string;
  value: Json;
  /** The input value under which the effect was seen. */
  when: Json;
}

export interface Binding {
  /** Argument index, then member names. */
  source: string[];
  optional: boolean;
  status: 'bound' | 'none' | 'unexplained' | 'unprobed' | 'rejected';
  /** What a null value for a nullable input became: sent as null, left out, or something else. */
  nullSent?: 'null' | 'absent' | 'other';
  placements: Placement[];
  effects: Effect[];
  why?: string;
  evidence?: Change[];
}

export interface Encoding {
  /** Characters sent literally besides ASCII letters and digits. */
  safe: string;
  /** Characters the SDK refused. */
  rejected: string;
  spaceAsPlus: boolean;
  /** Text beyond ASCII is passed on as given rather than percent-encoded. */
  raw?: boolean;
  /** Why the encoding could not be derived, when it could not. */
  unknown?: string;
}

export type PathPart = { lit: string } | { source: string[]; encoding: Encoding };

export interface RequestModel {
  method: string;
  origin: string;
  path: PathPart[];
  /** Query entries present with only required inputs and not attributed to any. */
  constQuery: [string, string][];
  /** How query values are percent-encoded, when a text input reaches the query. */
  queryEncoding?: Encoding;
  /** Query names as sent, keyed by their decoded form. */
  queryNames: Record<string, string>;
  /** All headers of the baseline request, before attribution. */
  baseHeaders: [string, string][];
  /** Headers of the baseline not attributed to an input of the method. */
  constHeaders: [string, string][];
  impliedHeaders: string[];
  bodyKind: WireView['bodyKind'];
  /** Body members present with only required inputs and not attributed to any. */
  constBody: [string, Json][];
  /** Wire member order with every bound input present. */
  bodyOrder: string[];
  /** Whether the order follows the caller's member order or is fixed by the SDK. */
  bodyOrdering: 'caller' | 'fixed' | 'unknown';
  /** Arguments whose undeclared members are transmitted, and where. */
  rest: { arg: number; to: 'body' | 'query' }[];
  bindings: Binding[];
  /** Whether all bound inputs together produced the sum of their separate effects. */
  composed: boolean;
  notes: string[];
}

export interface OpProbe {
  op: string;
  status: 'wire' | 'no-request' | 'multi-request' | 'unbuildable' | 'failed';
  why?: string;
  request?: RequestModel;
  probes: number;
  stack: Frame[];
  console: string[];
  /** Baseline arguments and capture, kept as evidence. */
  sample?: { args: Json[]; request: Captured };
  /** Arguments with every composable optional input present, and the request they produced. */
  full?: { args: Json[]; request: Captured };
}

const SPECIALS = " !\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";

function isSentinel(value: Json | undefined): boolean {
  return (typeof value === 'string' && /^zq\d+qz$/.test(value)) || (typeof value === 'number' && value >= 7000000) || isDateSentinel(value);
}

function clone<T>(value: T): T {
  return value === undefined ? value : (JSON.parse(JSON.stringify(value)) as T);
}

function isObject(value: unknown): value is { [key: string]: Json } {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Relate an input value to what was sent for it, using distinct leaves. */
export function deriveTransfer(input: Json, wire: Json): Transfer {
  if (deepEqual(input, wire)) return { k: 'same' };
  if (Array.isArray(input) && Array.isArray(wire)) {
    if (input.length !== wire.length || input.length === 0) return { k: 'unknown', why: 'array length differs' };
    const first = deriveTransfer(input[0]!, wire[0]!);
    for (let i = 1; i < input.length; i += 1) {
      if (!deepEqual(deriveTransfer(input[i]!, wire[i]!), first)) return { k: 'unknown', why: 'array elements map differently' };
    }
    return { k: 'array', of: first };
  }
  if (isObject(input) && isObject(wire)) {
    const members: { wire: string; from: string; via: Transfer }[] = [];
    const used = new Set<string>();
    const dropped: string[] = [];
    let rest = false;
    const inputKeys = Object.keys(input);
    const pending: string[] = [];
    for (const key of inputKeys) {
      if (key === JUNK_KEY) {
        rest = key in wire && deepEqual(wire[key], input[key]);
        if (rest) used.add(key);
        continue;
      }
      if (key in wire && deepEqual(wire[key], input[key])) {
        members.push({ wire: key, from: key, via: { k: 'same' } });
        used.add(key);
      } else pending.push(key);
    }
    for (const key of pending) {
      const value = input[key]!;
      const exact = Object.keys(wire).filter((w) => !used.has(w) && deepEqual(wire[w], value));
      if (exact.length === 1) {
        members.push({ wire: exact[0]!, from: key, via: { k: 'same' } });
        used.add(exact[0]!);
        continue;
      }
      if (typeof value === 'object' && value !== null) {
        const candidates = Object.keys(wire).filter((w) => !used.has(w) && typeof wire[w] === 'object' && wire[w] !== null && Array.isArray(wire[w]) === Array.isArray(value));
        const ranked = [...candidates].sort((a, b) => Number(b === key) - Number(a === key));
        let found = false;
        for (const candidate of ranked) {
          const via = deriveTransfer(value, wire[candidate]!);
          if (matched(via) > 0) {
            members.push({ wire: candidate, from: key, via });
            used.add(candidate);
            found = true;
            break;
          }
        }
        if (found) continue;
      }
      dropped.push(key);
    }
    const constants: [string, Json][] = Object.keys(wire)
      .filter((w) => !used.has(w))
      .map((w) => [w, wire[w]!]);
    // Keep the order in which the SDK wrote the members.
    const order = Object.keys(wire);
    members.sort((a, b) => order.indexOf(a.wire) - order.indexOf(b.wire));
    return { k: 'object', members, dropped, constants, rest };
  }
  return { k: 'unknown', why: `sent ${safeText(wire)} for ${safeText(input)}` };
}

/** Count of input leaves a transfer accounts for. */
function matched(t: Transfer): number {
  if (t.k === 'same') return 1;
  if (t.k === 'array') return matched(t.of);
  if (t.k === 'object') return t.members.reduce((sum, m) => sum + matched(m.via), 0);
  return 0;
}

export function transferProblems(t: Transfer, path: string, out: string[]): void {
  if (t.k === 'unknown') out.push(`${path}: ${t.why}`);
  else if (t.k === 'array') transferProblems(t.of, `${path}[]`, out);
  else if (t.k === 'object') {
    for (const key of t.dropped) out.push(`${path}.${key}: not transmitted`);
    for (const [key] of t.constants) out.push(`${path}: member ${key} sent without a matching input`);
    for (const m of t.members) transferProblems(m.via, `${path}.${m.from}`, out);
  }
}

/** Attribute the differences one changed input made to that input. */
export function explainChanges(source: string[], value: Json, changes: Change[], binding: Binding): void {
  const name = source[source.length - 1]!;
  const unexplained: Change[] = [];
  for (const change of changes) {
    const after = change.after;
    if (change.slot === 'origin' && typeof value === 'string' && typeof after === 'string' && (after === value || after === value.replace(/\/$/, ''))) {
      binding.placements.push({ at: 'origin' });
      continue;
    }

      if (change.slot.startsWith('body:')) {
        const pointer = change.slot.slice(5);
        const parts = pointer.split('/').slice(1);
        if (pointer === '' && after !== undefined) {
          binding.placements.push({ at: 'body-root', via: deriveTransfer(value, after) });
          continue;
        }
        if (parts.length === 1 && after !== undefined && change.before === undefined) {
          const key = parts[0]!.replace(/~1/g, '/').replace(/~0/g, '~');
          const via = deriveTransfer(value, after);
          if (via.k === 'unknown' && !isSentinel(value) && typeof value !== 'object') {
            binding.effects.push({ slot: change.slot, value: after, when: value });
          } else binding.placements.push({ at: 'body', key, via });
          continue;
        }
        unexplained.push(change);
        continue;
      }
      if (change.slot === 'body' && after === 'json') continue;
      if (change.slot.startsWith('header:') && typeof after === 'string') {
        const header = change.slot.slice(7);
        if (typeof value === 'string' || typeof value === 'number') {
          const at = after.indexOf(String(value));
          if (at >= 0 && isSentinel(value)) {
            binding.placements.push({ at: 'header', name: header, prefix: after.slice(0, at), suffix: after.slice(at + String(value).length) });
            continue;
          }
        }
        if (Array.isArray(value) && value.length >= 2 && value.every((v) => typeof v === 'string' || typeof v === 'number')) {
          const first = String(value[0]);
          const second = String(value[1]);
          const a = after.indexOf(first);
          const b = after.indexOf(second, a + first.length);
          if (a >= 0 && b > a) {
            const join = after.slice(a + first.length, b);
            if (after === value.map(String).join(join)) {
              binding.placements.push({ at: 'header', name: header, prefix: '', suffix: '', join });
              continue;
            }
            const whole = value.map(String).join(join);
            const start = after.indexOf(whole);
            if (start >= 0) {
              binding.placements.push({ at: 'header', name: header, prefix: after.slice(0, start), suffix: after.slice(start + whole.length), join });
              continue;
            }
          }
        }
        if (isObject(value)) {
          const key = Object.keys(value).find((k) => k.toLowerCase() === header);
          if (key !== undefined && String(value[key]) === after) {
            if (!binding.placements.some((p) => p.at === 'header-entries')) binding.placements.push({ at: 'header-entries' });
            continue;
          }
        }
        if (change.before === undefined || !isSentinel(value)) {
          binding.effects.push({ slot: change.slot, value: after, when: value });
          continue;
        }
        unexplained.push(change);
        continue;
      }
      if (change.slot.startsWith('query:') && Array.isArray(after) && change.before === undefined) {
        const key = change.slot.slice(6);
        const values = after as string[];
        if ((typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean') && values.length === 1 && values[0] === String(value)) {
          binding.placements.push({ at: 'query', name: key, style: 'scalar' });
          continue;
        }
        if (Array.isArray(value) && value.every((v) => typeof v !== 'object' || v === null)) {
          const texts = value.map(String);
          if (deepEqual(values, texts)) {
            binding.placements.push({ at: 'query', name: key.replace(/\[\]$/, ''), style: key.endsWith('[]') ? 'brackets' : 'repeat' });
            continue;
          }
          if (values.length === 1 && values[0] === texts.join(',')) {
            binding.placements.push({ at: 'query', name: key, style: 'comma' });
            continue;
          }
        }
        if (isObject(value) && key in value && values.length === 1 && values[0] === String(value[key])) {
          if (!binding.placements.some((p) => p.at === 'query-entries')) binding.placements.push({ at: 'query-entries' });
          continue;
        }
        unexplained.push(change);
        continue;
      }
      unexplained.push(change);
    }
    void name;
    if (unexplained.length) {
      binding.status = 'unexplained';
      binding.evidence = unexplained.slice(0, 6);
      binding.why = unexplained.map((c) => `${c.slot} became ${safeText(c.after)}`).join('; ');
    } else if (binding.placements.length || binding.effects.length) {
      binding.status = 'bound';
      const problems: string[] = [];
      for (const p of binding.placements) if (p.at === 'body' || p.at === 'body-root') transferProblems(p.via, source.slice(1).join('.') || 'value', problems);
      if (problems.length) {
        binding.status = 'unexplained';
        binding.why = problems.slice(0, 6).join('; ');
      }
    } else binding.status = 'none';
  }

export class Prober {
  readonly sandbox: Sandbox;
  readonly exemplars: Exemplars;
  private readonly client: unknown;
  private readonly defs: Record<string, Def>;
  probes = 0;

  constructor(sandbox: Sandbox, client: unknown, defs: Record<string, Def>) {
    this.sandbox = sandbox;
    this.client = client;
    this.defs = defs;
    this.exemplars = new Exemplars(defs);
  }

  async call(op: Operation, args: (Json | undefined)[]): Promise<{ calls: Captured[]; outcome: Outcome }> {
    this.probes += 1;
    this.sandbox.calls.length = 0;
    this.sandbox.resetTimers();
    let target = this.client as Record<string, unknown>;
    for (const segment of op.path.slice(0, -1)) target = target[segment] as Record<string, unknown>;
    const fn = target[op.method] as (...a: unknown[]) => unknown;
    const given = clone(args).map((arg, i) => this.exemplars.revive(arg, op.params[i]?.type, this.sandbox.makeDate));
    const outcome = await this.sandbox.settle(() => fn.apply(target, given));
    return { calls: [...this.sandbox.calls], outcome };
  }

  private buildMin(op: Operation, salt: number, variant = 0): { ok: boolean; args: (Json | undefined)[]; why?: string } {
    this.exemplars.reset(salt);
    const args: (Json | undefined)[] = [];
    let last = -1;
    op.params.forEach((param, i) => {
      if (!param.optional && !param.rest) last = i;
    });
    for (let i = 0; i <= last; i += 1) {
      const param = op.params[i]!;
      if (param.optional) {
        args.push(undefined);
        continue;
      }
      const built = this.exemplars.build(param.type, { fullDepth: 0, variant });
      if (!built.ok) return { ok: false, args, why: `parameter ${param.name}: ${built.why}` };
      args.push(built.value!);
    }
    return { ok: true, args };
  }

  /** Set one input on a copy of the baseline arguments. */
  private withInput(base: (Json | undefined)[], source: string[], value: Json): (Json | undefined)[] {
    const args = clone(base) as (Json | undefined)[];
    const index = Number(source[0]);
    while (args.length <= index) args.push(undefined);
    if (source.length === 1) {
      args[index] = value;
      return args;
    }
    if (!isObject(args[index])) args[index] = {};
    (args[index] as { [key: string]: Json })[source[1]!] = value;
    return args;
  }

  private explain(source: string[], value: Json, changes: Change[], binding: Binding): void {
    explainChanges(source, value, changes, binding);
  }

  /** The declared type of an input, by argument index then member name. */
  private typeAt(op: Operation, source: string[]): TypeRef | undefined {
    const param = op.params[Number(source[0])];
    if (!param) return undefined;
    if (source.length === 1) return param.type;
    return this.exemplars.fieldsOf(param.type)?.find((f) => f.name === source[1])?.type;
  }

  /** Find where a required input of the baseline went. */
  private locate(source: string[], value: Json, wire: WireView, binding: Binding): void {
    if (isSentinel(value)) {
      const text = String(value);
      if (wire.path.includes(text)) binding.placements.push({ at: 'path', token: text });
      for (const [name, v] of wire.query) if (v === text) binding.placements.push({ at: 'query', name, style: 'scalar' });
      for (const name of Object.keys(wire.headers)) {
        const at = wire.headers[name]!.indexOf(text);
        if (at >= 0) binding.placements.push({ at: 'header', name, prefix: wire.headers[name]!.slice(0, at), suffix: wire.headers[name]!.slice(at + text.length) });
      }
    }
    if (wire.bodyKind === 'json' && wire.json !== undefined) {
      const name = source[source.length - 1]!;
      if (source.length === 1) {
        if (!isObject(value) || !this.hasFields(source)) {
          const via = deriveTransfer(value, wire.json);
          if (matched(via) > 0) binding.placements.push({ at: 'body-root', via });
        }
      } else if (isObject(wire.json)) {
        const body = wire.json;
        if (name in body && deepEqual(body[name], value)) binding.placements.push({ at: 'body', key: name, via: { k: 'same' } });
        else {
          const exact = Object.keys(body).filter((k) => deepEqual(body[k], value));
          if (exact.length === 1 && (isSentinel(value) || typeof value === 'object')) binding.placements.push({ at: 'body', key: exact[0]!, via: { k: 'same' } });
          else if (typeof value === 'object' && value !== null) {
            const ranked = Object.keys(body).sort((a, b) => Number(b === name) - Number(a === name));
            for (const key of ranked) {
              const via = deriveTransfer(value, body[key]!);
              if (matched(via) > 0) {
                binding.placements.push({ at: 'body', key, via });
                break;
              }
            }
          }
        }
      }
    }
    if (binding.placements.length) {
      binding.status = 'bound';
      const problems: string[] = [];
      for (const p of binding.placements) if (p.at === 'body' || p.at === 'body-root') transferProblems(p.via, source.slice(1).join('.') || 'value', problems);
      if (problems.length) {
        binding.status = 'unexplained';
        binding.why = problems.slice(0, 6).join('; ');
      }
    } else {
      binding.status = 'unexplained';
      binding.why = 'required input not found in the request';
    }
  }

  private paramOf(op: Operation, source: string[]): Param {
    return op.params[Number(source[0])]!;
  }

  private currentOp!: Operation;

  private hasFields(source: string[]): boolean {
    const param = this.paramOf(this.currentOp, source);
    return Boolean(this.exemplars.fieldsOf(param.type));
  }

  private async pathEncoding(op: Operation, base: (Json | undefined)[], source: string[], token: string, before: WireView): Promise<Encoding> {
    const encoding: Encoding = { safe: '', rejected: '', spaceAsPlus: false };
    const at = before.path.indexOf(token);
    const prefix = before.path.slice(0, at);
    const suffix = before.path.slice(at + token.length);
    for (const ch of SPECIALS) {
      const value = `zq${ch}9qz`;
      const { calls } = await this.call(op, this.withInput(base, source, value));
      if (calls.length !== 1) {
        encoding.rejected += ch;
        continue;
      }
      const path = view(calls[0]!).path;
      const raw = calls[0]!.url;
      if (!path.startsWith(prefix) || !path.endsWith(suffix)) {
        // The character changed the URL structure, so it travelled unencoded.
        if (raw.includes(value)) {
          encoding.safe += ch;
          continue;
        }
        encoding.unknown = `value ${JSON.stringify(value)} produced ${raw}`;
        continue;
      }
      const sent = path.slice(prefix.length, path.length - suffix.length);
      const percent = `zq%${ch.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}9qz`;
      if (sent === value || (sent !== percent && raw.includes(value))) encoding.safe += ch;
      else if (sent === percent) continue;
      else if (ch === ' ' && sent === 'zq+9qz') encoding.spaceAsPlus = true;
      else encoding.unknown = `value ${JSON.stringify(value)} was sent as ${sent}`;
    }
    // A multi-byte character must be sent as percent-encoded UTF-8.
    const { calls } = await this.call(op, this.withInput(base, source, 'zq\u00e99qz'));
    if (calls.length === 1) {
      const path = view(calls[0]!).path;
      const sent = path.slice(prefix.length, path.length - suffix.length);
      if (sent === 'zq\u00e99qz') encoding.raw = true;
      else if (sent !== 'zq%C3%A99qz') encoding.unknown = `non-ASCII text was sent as ${sent}`;
    } else encoding.rejected += '\u00e9';
    return encoding;
  }

  async probe(op: Operation, salt: number): Promise<OpProbe> {
    this.currentOp = op;
    const started = this.probes;
    const consoleBefore = this.sandbox.events.length;
    const result: OpProbe = { op: op.id, status: 'failed', probes: 0, stack: [], console: [] };
    const finish = (): OpProbe => {
      result.probes = this.probes - started;
      result.console = this.sandbox.events
        .slice(consoleBefore)
        .filter((e) => e.kind === 'console')
        .map((e) => e.detail);
      return result;
    };
    this.exemplars.small = false;
    let min = this.buildMin(op, salt);
    if (!min.ok) {
      result.status = 'unbuildable';
      result.why = min.why ?? 'arguments could not be built';
      return finish();
    }
    let base = await this.call(op, min.args);
    // A first shape the SDK cannot send offline is not the only shape: try the others.
    const skipped: string[] = [];
    for (let variant = 1; variant < 8 && base.calls.length !== 1; variant += 1) {
      const next = this.buildMin(op, salt, variant);
      if (!next.ok || deepEqual(next.args, min.args)) break;
      skipped.push(`shape ${variant - 1}: ${base.outcome.kind === 'throw' ? safeText(base.outcome.error) : `${base.calls.length} requests`}`);
      min = next;
      base = await this.call(op, min.args);
    }
    let numericNote: string | undefined;
    if (base.calls.length === 0 && base.outcome.kind === 'throw') {
      // The SDK may validate numbers before sending: try again with small ones.
      this.exemplars.small = true;
      const small = this.buildMin(op, salt);
      const again = small.ok ? await this.call(op, small.args) : undefined;
      if (again && again.calls.length === 1) {
        numericNote = `large numeric inputs make the method throw before sending: ${safeText(base.outcome.error)}`;
        min = small;
        base = again;
      } else this.exemplars.small = false;
    }
    if (base.calls.length === 0) {
      result.status = 'no-request';
      result.why =
        base.outcome.kind === 'throw' ? `threw ${safeText(base.outcome.error)}` : base.outcome.kind === 'stalled' ? 'did not settle' : 'returned without sending a request';
      return finish();
    }
    if (base.calls.length > 1) {
      result.status = 'multi-request';
      result.why = `sent ${base.calls.length} requests: ${base.calls.map((c) => `${c.method} ${c.url}`).join(', ')}`;
      return finish();
    }
    const captured = base.calls[0]!;
    const wire = view(captured);
    result.stack = captured.stack;
    result.sample = { args: min.args.map((a) => (a === undefined ? null : a)), request: captured };
    const model: RequestModel = {
      method: wire.method,
      origin: wire.origin,
      path: [],
      constQuery: [],
      queryNames: {},
      baseHeaders: captured.headers,
      constHeaders: [],
      impliedHeaders: captured.implied,
      bodyKind: wire.bodyKind,
      constBody: [],
      bodyOrder: [],
      bodyOrdering: 'unknown',
      rest: [],
      bindings: [],
      composed: true,
      notes: skipped.map((text) => `baseline skipped ${text}`),
    };
    result.request = model;
    result.status = 'wire';

    // Required inputs: find each distinct value in the baseline request.
    const requiredSources: { source: string[]; value: Json }[] = [];
    min.args.forEach((arg, i) => {
      if (arg === undefined) return;
      const fields = this.exemplars.fieldsOf(op.params[i]!.type);
      if (fields && isObject(arg)) for (const key of Object.keys(arg)) requiredSources.push({ source: [String(i), key], value: arg[key]! });
      else requiredSources.push({ source: [String(i)], value: arg });
    });
    for (const { source, value } of requiredSources) {
      const binding: Binding = { source, optional: false, status: 'unexplained', placements: [], effects: [] };
      this.locate(source, value, wire, binding);
      model.bindings.push(binding);
    }

    if (numericNote) model.notes.push(numericNote);
    // Optional inputs: add each alone and attribute the difference.
    const optionalSources: { source: string[]; type: TypeRef }[] = [];
    op.params.forEach((param, i) => {
      const fields = this.exemplars.fieldsOf(param.type);
      if (fields) {
        for (const field of fields) {
          const present = isObject(min.args[i]) && field.name in (min.args[i] as object);
          if (!present) optionalSources.push({ source: [String(i), field.name], type: field.type });
        }
      } else if (min.args[i] === undefined && !param.rest) optionalSources.push({ source: [String(i)], type: param.type });
    });
    const boundOptional: { source: string[]; value: Json }[] = [];
    for (const { source, type } of optionalSources) {
      const binding: Binding = { source, optional: true, status: 'unprobed', placements: [], effects: [] };
      model.bindings.push(binding);
      this.exemplars.reset(salt * 1000 + model.bindings.length);
      const built = this.exemplars.build(type, { fullDepth: 3, junkDepth: 3 });
      if (!built.ok) {
        binding.why = built.why ?? 'no value could be built';
        continue;
      }
      const value = built.value!;
      const probe = await this.call(op, this.withInput(min.args, source, value));
      if (probe.calls.length !== 1) {
        binding.status = 'rejected';
        binding.why = probe.outcome.kind === 'throw' ? `threw ${safeText(probe.outcome.error)}` : `sent ${probe.calls.length} requests`;
        continue;
      }
      const sent = jsonClone(value);
      if (sent === undefined) {
        binding.status = 'none';
        continue;
      }
      this.explain(source, sent, diff(wire, view(probe.calls[0]!)), binding);
      if (binding.status === 'unexplained' && hasJunk(sent)) {
        // Retry without undeclared members: the SDK may copy only named ones.
        const plain = stripJunk(sent);
        const again = await this.call(op, this.withInput(min.args, source, plain));
        if (again.calls.length === 1) {
          const retry: Binding = { source, optional: true, status: 'unprobed', placements: [], effects: [] };
          this.explain(source, plain, diff(wire, view(again.calls[0]!)), retry);
          if (retry.status === 'bound') {
            Object.assign(binding, retry);
            boundOptional.push({ source, value: plain });
            continue;
          }
        }
      }
      // Members the SDK does not copy are left out of the composition.
      if (binding.status === 'bound') boundOptional.push({ source, value: binding.placements.every((p) => !('via' in p) || p.via.k === 'same') ? sent : stripJunk(sent) });
    }
    // A nullable input set to null: is null sent, or is the member left out?
    for (const binding of model.bindings) {
      if (binding.status !== 'bound' || binding.placements.length !== 1 || binding.placements[0]!.at !== 'body') continue;
      const type = this.typeAt(op, binding.source);
      if (!type || type.k !== 'nullable') continue;
      const probe = await this.call(op, this.withInput(min.args, binding.source, null));
      const key = (binding.placements[0] as { key: string }).key;
      if (probe.calls.length !== 1) binding.nullSent = 'other';
      else {
        const sent = view(probe.calls[0]!).json;
        binding.nullSent = !isObject(sent) ? 'other' : !(key in sent) ? 'absent' : sent[key] === null ? 'null' : 'other';
      }
    }

    // Undeclared members: are they transmitted, and where?
    for (let i = 0; i < op.params.length; i += 1) {
      const param = op.params[i]!;
      if (!this.exemplars.fieldsOf(param.type)) continue;
      const junk = junkValue(9);
      const probe = await this.call(op, this.withInput(min.args, [String(i), JUNK_KEY], junk));
      if (probe.calls.length !== 1) continue;
      const changes = diff(wire, view(probe.calls[0]!));
      if (changes.some((c) => c.slot === `body:/${JUNK_KEY}` && deepEqual(c.after, junk))) model.rest.push({ arg: i, to: 'body' });
      else if (changes.some((c) => c.slot.startsWith(`query:${JUNK_KEY}`))) model.rest.push({ arg: i, to: 'query' });
      else if (changes.length) model.notes.push(`undeclared member of ${param.name} changed ${changes.map((c) => c.slot).join(', ')}`);
    }

    // Path template and the encoding of each path input.
    let cursor = 0;
    const inPath = model.bindings
      .flatMap((b) => b.placements.filter((p) => p.at === 'path').map((p) => ({ b, token: (p as { token: string }).token })))
      .map((entry) => ({ ...entry, at: wire.path.indexOf(entry.token) }))
      .sort((a, b) => a.at - b.at);
    for (const entry of inPath) {
      if (entry.at > cursor) model.path.push({ lit: wire.path.slice(cursor, entry.at) });
      model.path.push({ source: entry.b.source, encoding: await this.pathEncoding(op, min.args, entry.b.source, entry.token, wire) });
      cursor = entry.at + entry.token.length;
    }
    if (cursor < wire.path.length) model.path.push({ lit: wire.path.slice(cursor) });

    // Query: how a text value is encoded, taken from the first text input that reaches it.
    const queryText = model.bindings.find((b) => b.status === 'bound' && b.placements.length === 1 && b.placements[0]!.at === 'query' && b.placements[0]!.style === 'scalar');
    if (queryText) {
      const placement = queryText.placements[0] as { name: string };
      const encoding: Encoding = { safe: '', rejected: '', spaceAsPlus: false };
      for (const ch of SPECIALS) {
        const value = `zq${ch}9qz`;
        const sent = await this.call(op, this.withInput(min.args, queryText.source, value));
        if (sent.calls.length !== 1) {
          encoding.rejected += ch;
          continue;
        }
        const raw = view(sent.calls[0]!).rawQuery;
        const percent = `zq%${ch.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0')}9qz`;
        const pair = raw.split('&').find((part) => part.includes('9qz') && decodeURIComponent(part.split('=')[0]!.replace(/\+/g, ' ')) === placement.name);
        const text = pair === undefined ? undefined : pair.slice(pair.indexOf('=') + 1);
        if (text === value) encoding.safe += ch;
        else if (text === percent) continue;
        else if (ch === ' ' && text === 'zq+9qz') encoding.spaceAsPlus = true;
        else encoding.unknown = `value ${JSON.stringify(value)} was sent as ${text ?? raw}`;
      }
      model.queryEncoding = encoding;
    }

    // What the baseline carries that no input explains.
    const placed = model.bindings.filter((b) => !b.optional).flatMap((b) => b.placements);
    model.constQuery = wire.query.filter(([name]) => !placed.some((p) => p.at === 'query' && p.name === name));
    model.constHeaders = captured.headers.filter(([name]) => !placed.some((p) => p.at === 'header' && p.name === name));
    if (wire.bodyKind === 'json' && isObject(wire.json) && !placed.some((p) => p.at === 'body-root')) {
      const body = wire.json;
      model.constBody = Object.keys(body)
        .filter((key) => !placed.some((p) => p.at === 'body' && p.key === key))
        .map((key) => [key, body[key]!]);
    }

    // All bound inputs together: member order, and whether effects compose.
    // Inputs that replace a whole part of the request are left out: they do not compose.
    const composable = boundOptional.filter(({ source }) => {
      const binding = model.bindings.find((b) => b.source.join('/') === source.join('/'));
      return binding !== undefined && binding.effects.length === 0 && binding.placements.every((p) => p.at === 'body' || p.at === 'query' || p.at === 'header');
    });
    if (composable.length) {
      let args = min.args;
      for (const { source, value } of composable) args = this.withInput(args, source, value);
      const full = await this.call(op, args);
      if (full.calls.length === 1) {
        const fullWire = view(full.calls[0]!);
        result.full = { args: args.map((a) => (a === undefined ? null : a)), request: full.calls[0]! };
        if (fullWire.bodyKind === 'json' && isObject(fullWire.json)) model.bodyOrder = Object.keys(fullWire.json);
        for (const part of fullWire.rawQuery.split('&')) {
          if (!part) continue;
          const rawName = part.split('=')[0]!;
          model.queryNames[decodeURIComponent(rawName.replace(/\+/g, ' '))] = rawName;
        }
        const expected = new Set<string>();
        for (const b of model.bindings) {
          if (b.status !== 'bound') continue;
          for (const p of b.placements) {
            if (p.at === 'body') expected.add(`body:${p.key}`);
            if (p.at === 'header') expected.add(`header:${p.name}`);
            if (p.at === 'query') expected.add(`query:${p.name}`);
          }
        }
        const present = (key: string): boolean => {
          const [kind, name] = [key.slice(0, key.indexOf(':')), key.slice(key.indexOf(':') + 1)];
          if (kind === 'body') return isObject(fullWire.json) && name in fullWire.json;
          if (kind === 'header') return name in fullWire.headers;
          return fullWire.query.some(([q]) => q === name || q === `${name}[]`);
        };
        const missing = [...expected].filter((key) => !present(key));
        if (missing.length) {
          model.composed = false;
          model.notes.push(`with all inputs present these were absent: ${missing.join(', ')}`);
        }
        // Reverse the caller's member order to learn who decides wire order.
        const reversed = args.map((arg) => (isObject(arg) ? Object.fromEntries(Object.entries(arg).reverse()) : arg)) as (Json | undefined)[];
        const second = await this.call(op, reversed);
        if (second.calls.length === 1) {
          const other = view(second.calls[0]!);
          if (other.bodyKind === 'json' && isObject(other.json) && model.bodyOrder.length > 1) {
            const order = Object.keys(other.json);
            model.bodyOrdering = deepEqual(order, model.bodyOrder) ? 'fixed' : deepEqual(order, [...model.bodyOrder].reverse()) ? 'caller' : 'unknown';
          }
        }
      } else {
        model.composed = false;
        model.notes.push('all bound inputs together did not produce one request');
      }
    } else if (wire.bodyKind === 'json' && isObject(wire.json)) model.bodyOrder = Object.keys(wire.json);
    return finish();
  }
}

function hasJunk(value: Json): boolean {
  if (Array.isArray(value)) return value.some(hasJunk);
  if (isObject(value)) return JUNK_KEY in value || Object.values(value).some(hasJunk);
  return false;
}

