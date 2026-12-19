// Observe how each public method interprets a response. Canned success,
// error and streaming responses carry recognisable values; where they
// reappear in what the method returns or throws shows the interpretation.

import type { Def, Operation, TypeRef } from './ir.ts';
import { type Json, deepEqual, jsonClone } from './exemplar.ts';
import type { Prober } from './probe.ts';
import type { Canned } from './sandbox.ts';
import { safeText } from './sandbox.ts';
import { variantsOf } from './shape.ts';

export type Leaf =
  | { src: 'body'; pointer: string }
  | { src: 'text' }
  | { src: 'null' }
  | { src: 'undefined' }
  | { src: 'const'; value: Json }
  | { src: 'headers' }
  | { src: 'header'; name: string }
  | { src: 'status' }
  | { src: 'object'; cls?: string; fields: [string, Leaf][]; iterable?: boolean }
  | { src: 'array'; items: Leaf[] }
  | { src: 'opaque'; what: string };

export interface Row {
  case: string;
  status: number;
  outcome: 'value' | 'throw' | 'stalled';
  shape: Leaf;
  /** Constructor names from the thrown value up to Error. */
  lineage?: string[];
  message?: string;
  requests: number;
  /** Virtual milliseconds the SDK waited before each further attempt. */
  waits?: number[];
}

export interface StreamRule {
  /** Event name, or null for an event with no name. */
  event: string | null;
  data: 'json' | 'empty' | 'text' | 'done-marker';
  outcome: 'yield' | 'skip' | 'throw' | 'end' | 'unclear';
  lineage?: string[];
  detail?: string;
}

export interface StreamModel {
  framing: 'sse' | 'jsonl' | 'unknown';
  /** Whether yielded items equal the JSON sent. */
  passthrough: boolean;
  rules: StreamRule[];
  why?: string;
}

export interface ResultModel {
  kind: 'json' | 'shaped' | 'stream' | 'raw' | 'void' | 'unknown';
  /** The declared result without the members the SDK adds after decoding. */
  wire: TypeRef;
  /** Members the SDK adds to the result, and where their values come from. */
  extras: [string, Leaf][];
  rows: Row[];
  /** The declared type of the body, when the result wraps the whole body in one member. */
  bodyType?: TypeRef;
  /** The success body sent and what the method returned for it, as JSON. */
  sample?: { body: string; value: Json };
  stream?: StreamModel;
  why?: string;
}

export const RESPONSE_HEADERS: [string, string][] = [
  ['request-id', 'zqhdr1qz'],
  ['x-request-id', 'zqhdr2qz'],
];

export const ERROR_STATUSES = [400, 401, 403, 404, 409, 422, 429, 500, 503, 529];

export function errorBody(status: number): Json {
  return {
    type: 'error',
    error: { type: `zqerrtype${status}`, message: `zqerrmsg${status}qz` },
    name: `zqerrname${status}`,
    message: `zqtopmsg${status}qz`,
    statusCode: status,
    request_id: `zqreq${status}qz`,
    zqjunk: { inner: [status] },
  };
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

interface Context {
  body: Json | undefined;
  text: string;
  status: number;
  headers: [string, string][];
}

function headersObject(headers: [string, string][]): Record<string, string> {
  return Object.fromEntries(headers.map(([name, value]) => [name.toLowerCase(), value]));
}

function classify(value: unknown, context: Context, depth: number, key?: string): Leaf {
  if (value === undefined) return { src: 'undefined' };
  if (value === null) return { src: 'null' };
  if (typeof value === 'function') return { src: 'opaque', what: 'function' };
  if (typeof value === 'string') {
    if (context.text !== '' && value === context.text) return { src: 'text' };
    if (key !== undefined && isObject(context.body) && context.body[key] === value) return { src: 'body', pointer: `/${key}` };
    for (const [name, v] of context.headers) if (v === value) return { src: 'header', name: name.toLowerCase() };
    return { src: 'const', value };
  }
  if (typeof value === 'number') {
    if (key !== undefined && isObject(context.body) && context.body[key] === value) return { src: 'body', pointer: `/${key}` };
    if (value === context.status && context.status !== 200) return { src: 'status' };
    return { src: 'const', value };
  }
  if (typeof value === 'boolean') {
    if (key !== undefined && isObject(context.body) && context.body[key] === value) return { src: 'body', pointer: `/${key}` };
    return { src: 'const', value };
  }
  if (typeof value !== 'object') return { src: 'opaque', what: typeof value };
  if (value instanceof Headers) {
    return deepEqual(Object.fromEntries(value.entries()), headersObject(context.headers)) ? { src: 'headers' } : { src: 'opaque', what: 'Headers' };
  }
  if (value instanceof Response) return { src: 'opaque', what: 'Response' };
  const iterable = Symbol.asyncIterator in value;
  const plain = bounded(value);
  if (plain === TOO_LARGE && depth > 0) return { src: 'opaque', what: 'object graph' };
  if (plain !== TOO_LARGE) {
    if (!iterable && context.body !== undefined && plain !== undefined && deepEqual(plain, context.body)) return { src: 'body', pointer: '' };
    if (key !== undefined && isObject(context.body) && key in context.body && deepEqual(plain, context.body[key])) return { src: 'body', pointer: `/${key}` };
    if (isObject(plain) && deepEqual(plain, headersObject(context.headers))) return { src: 'headers' };
  }
  if (depth > 3) return { src: 'opaque', what: 'deep value' };
  if (Array.isArray(value)) return { src: 'array', items: value.slice(0, 4).map((item) => classify(item, context, depth + 1)) };
  const fields: [string, Leaf][] = [];
  for (const name of Object.keys(value)) {
    const leaf = classify((value as Record<string, unknown>)[name], context, depth + 1, name);
    if (leaf.src === 'opaque' && leaf.what === 'function') continue;
    fields.push([name, leaf]);
  }
  // An async iterable that carries nothing from the body is a stream of it.
  if (iterable && !fields.some(([, leaf]) => leaf.src === 'body')) return { src: 'opaque', what: 'stream' };
  const out: Leaf = { src: 'object', fields };
  const cls = (value as object).constructor?.name;
  if (cls && cls !== 'Object') out.cls = cls;
  if (iterable) out.iterable = true;
  return out;
}

const TOO_LARGE = Symbol('too large');

/** What JSON.stringify would transmit, refusing object graphs too large or cyclic to be a response body. */
function bounded(value: unknown): Json | undefined | typeof TOO_LARGE {
  let budget = 20000;
  const stack = new Set<unknown>();
  const walk = (v: unknown): Json | undefined | typeof TOO_LARGE => {
    budget -= 1;
    if (budget < 0) return TOO_LARGE;
    if (v === null) return null;
    if (typeof v === 'string' || typeof v === 'boolean') return v;
    if (typeof v === 'number') return Number.isFinite(v) ? v : null;
    if (typeof v !== 'object') return undefined;
    if (stack.has(v)) return TOO_LARGE;
    const custom = (v as { toJSON?: unknown }).toJSON;
    if (typeof custom === 'function') return jsonClone(v);
    stack.add(v);
    try {
      if (Array.isArray(v)) {
        const out: Json[] = [];
        for (const item of v) {
          const inner = walk(item);
          if (inner === TOO_LARGE) return TOO_LARGE;
          out.push(inner === undefined ? null : inner);
        }
        return out;
      }
      const out: { [key: string]: Json } = {};
      for (const key of Object.keys(v)) {
        const inner = walk((v as Record<string, unknown>)[key]);
        if (inner === TOO_LARGE) return TOO_LARGE;
        if (inner !== undefined) out[key] = inner;
      }
      return out;
    } finally {
      stack.delete(v);
    }
  };
  return walk(value);
}

export function lineageOf(error: unknown): string[] {
  const out: string[] = [];
  let proto = typeof error === 'object' && error !== null ? Object.getPrototypeOf(error) : null;
  while (proto && proto !== Object.prototype) {
    const name = proto.constructor?.name;
    if (name) out.push(name);
    proto = Object.getPrototypeOf(proto);
  }
  return out;
}

/** Whether a shape contains the whole response body, and where. */
export function bodyAt(shape: Leaf, path: string[] = []): string[] | undefined {
  if (shape.src === 'body' && shape.pointer === '') return path;
  if (shape.src === 'object') {
    for (const [name, leaf] of shape.fields) {
      const found = bodyAt(leaf, [...path, name]);
      if (found) return found;
    }
  }
  return undefined;
}

function sse(events: { event: string | null; data: string | null }[]): string {
  let out = '';
  for (const e of events) {
    if (e.event !== null) out += `event: ${e.event}\n`;
    if (e.data !== null) out += `data: ${e.data}\n`;
    out += '\n';
  }
  return out;
}

export class Interpreter {
  private readonly prober: Prober;
  private readonly defs: Record<string, Def>;
  /** String literals of the file that declares a stream class, by file. */
  private readonly literals: (file: string) => string[];

  constructor(prober: Prober, defs: Record<string, Def>, literals: (file: string) => string[]) {
    this.prober = prober;
    this.defs = defs;
    this.literals = literals;
  }

  async attempt(op: Operation, args: (Json | undefined)[], canned: Canned, drain?: boolean): Promise<{ value?: unknown; error?: unknown; stalled: boolean; requests: number; waits: number[]; items?: unknown[]; iterError?: unknown }> {
    const sandbox = this.prober.sandbox;
    sandbox.responder = () => canned;
    const { calls, outcome } = await this.prober.call(op, args);
    const waits: number[] = [];
    for (let i = 1; i < calls.length; i += 1) waits.push(calls[i]!.at - calls[i - 1]!.at);
    const out: { value?: unknown; error?: unknown; stalled: boolean; requests: number; waits: number[]; items?: unknown[]; iterError?: unknown } = {
      stalled: outcome.kind === 'stalled',
      requests: calls.length,
      waits,
    };
    if (outcome.kind === 'value') out.value = outcome.value;
    if (outcome.kind === 'throw') out.error = outcome.error;
    if (drain && outcome.kind === 'value' && typeof outcome.value === 'object' && outcome.value !== null && Symbol.asyncIterator in outcome.value) {
      const items: unknown[] = [];
      const iterable = outcome.value as AsyncIterable<unknown>;
      const drained = await sandbox.settle(async () => {
        for await (const item of iterable) {
          items.push(item);
          if (items.length > 200) break;
        }
      });
      out.items = items;
      if (drained.kind === 'throw') out.iterError = drained.error;
      if (drained.kind === 'stalled') out.stalled = true;
    }
    return out;
  }

  private row(name: string, status: number, canned: Canned, got: Awaited<ReturnType<Interpreter['attempt']>>): Row {
    const text = typeof canned.body === 'string' ? canned.body : '';
    let body: Json | undefined;
    try {
      body = text === '' ? undefined : (JSON.parse(text) as Json);
    } catch {
      body = undefined;
    }
    const context: Context = { body, text, status, headers: canned.headers ?? [] };
    const row: Row = { case: name, status, outcome: got.stalled ? 'stalled' : got.error !== undefined ? 'throw' : 'value', shape: { src: 'undefined' }, requests: got.requests };
    if (got.waits.length) row.waits = got.waits;
    if (row.outcome === 'value') row.shape = classify(got.value, context, 0);
    if (row.outcome === 'throw') {
      row.shape = classify(got.error, context, 0);
      row.lineage = lineageOf(got.error);
      const message = (got.error as { message?: unknown } | null)?.message;
      if (typeof message === 'string') row.message = message.length > 300 ? `${message.slice(0, 297)}...` : message;
    }
    return row;
  }

  private streamItem(awaited: TypeRef): { item?: TypeRef; file?: string } {
    if (awaited.k === 'intersection') {
      for (const part of awaited.of) {
        const found = this.streamItem(part);
        if (found.item) return found;
      }
      return {};
    }
    if (awaited.k !== 'ref') return {};
    const def = this.defs[awaited.id];
    if (def?.body.k === 'class' && def.body.stream) return { item: def.body.stream, file: def.loc.file };
    if (def?.body.k === 'alias') return this.streamItem(def.body.of);
    return {};
  }

  private discriminators(item: TypeRef | undefined): string[] {
    if (!item) return [];
    const variants = variantsOf(item, this.defs);
    if (!variants) return [];
    const out: string[] = [];
    for (const variant of variants) {
      for (const field of variant.fields) {
        if (field.name === 'type' && field.type.k === 'lit' && typeof field.type.v === 'string' && !out.includes(field.type.v)) out.push(field.type.v);
      }
    }
    return out;
  }

  private async stream(op: Operation, args: (Json | undefined)[]): Promise<StreamModel> {
    const { item, file } = this.streamItem(op.awaited);
    const names = this.discriminators(item);
    const model: StreamModel = { framing: 'unknown', passthrough: false, rules: [] };
    const headers: [string, string][] = [['content-type', 'text/event-stream'], ...RESPONSE_HEADERS];
    const good = (n: number, type: string | null): Json => ({ type: type ?? 'zqtype', zqseq: `zqitem${n}qz`, nested: { n: 7100000 + n } });
    // Find an event form the SDK yields.
    let carrier: string | null | undefined;
    for (const candidate of [...names.slice(0, 1), 'message', null]) {
      const data = good(1, candidate);
      const got = await this.attempt(op, args, { status: 200, headers, body: sse([{ event: candidate, data: JSON.stringify(data) }]) }, true);
      if (got.items && got.items.length === 1 && deepEqual(jsonClone(got.items[0]), data)) {
        carrier = candidate;
        break;
      }
    }
    if (carrier === undefined) {
      // Not server-sent events: try one JSON value per line.
      const lines = [good(1, null), good(2, null)];
      const got = await this.attempt(op, args, { status: 200, headers: [['content-type', 'application/x-jsonl'], ...RESPONSE_HEADERS], body: `${lines.map((l) => JSON.stringify(l)).join('\n')}\n` }, true);
      if (got.items && deepEqual(jsonClone(got.items), lines)) {
        model.framing = 'jsonl';
        model.passthrough = true;
        return model;
      }
      model.why = `no probed stream form produced items${got.iterError !== undefined ? `: ${safeText(got.iterError)}` : ''}`;
      return model;
    }
    model.framing = 'sse';
    model.passthrough = true;
    const literals = file ? this.literals(file) : [];
    const candidates: string[] = [];
    for (const name of [...names, ...literals, 'message', 'zqunknown']) if (!candidates.includes(name)) candidates.push(name);
    const tests: { event: string | null; data: StreamRule['data']; payload: string | null }[] = [];
    for (const name of candidates.slice(0, 80)) tests.push({ event: name, data: 'json', payload: JSON.stringify(good(2, name)) });
    tests.push({ event: null, data: 'json', payload: JSON.stringify(good(2, null)) });
    tests.push({ event: carrier, data: 'empty', payload: null });
    tests.push({ event: carrier, data: 'text', payload: 'zq not json' });
    tests.push({ event: null, data: 'done-marker', payload: '[DONE]' });
    tests.push({ event: carrier, data: 'done-marker', payload: '[DONE]' });
    for (const test of tests) {
      const first = good(1, carrier);
      const last = good(3, carrier);
      const body = sse([
        { event: carrier, data: JSON.stringify(first) },
        { event: test.event, data: test.payload },
        { event: carrier, data: JSON.stringify(last) },
      ]);
      const got = await this.attempt(op, args, { status: 200, headers, body }, true);
      const items = (got.items ?? []).map((i) => jsonClone(i));
      const rule: StreamRule = { event: test.event, data: test.data, outcome: 'unclear' };
      if (got.iterError !== undefined) {
        rule.outcome = 'throw';
        rule.lineage = lineageOf(got.iterError);
        rule.detail = safeText(got.iterError);
      } else if (items.length === 3 && deepEqual(items[0], first) && deepEqual(items[2], last)) {
        rule.outcome = 'yield';
        if (test.data === 'json' && !deepEqual(items[1], JSON.parse(test.payload!))) {
          rule.outcome = 'unclear';
          rule.detail = `yielded ${safeText(items[1])}`;
        }
      } else if (items.length === 2 && deepEqual(items[0], first) && deepEqual(items[1], last)) rule.outcome = 'skip';
      else if (items.length === 1 && deepEqual(items[0], first)) rule.outcome = 'end';
      else rule.detail = `yielded ${items.length} items`;
      model.rules.push(rule);
    }
    return model;
  }

  async interpret(op: Operation, args: (Json | undefined)[]): Promise<ResultModel> {
    const exemplars = this.prober.exemplars;
    const tryBody = async (wire: TypeRef): Promise<{ row: Row; value: unknown; body: Json }> => {
      exemplars.reset(900000 + this.prober.probes);
      const built = exemplars.build(wire, { fullDepth: 2, junkDepth: 0, classes: true });
      const body: Json = built.ok && built.value !== null && typeof built.value === 'object' ? built.value : { zqbody: exemplars.text(), zqjunk: { inner: [1] } };
      const canned: Canned = { status: 200, headers: [['content-type', 'application/json'], ...RESPONSE_HEADERS], body: JSON.stringify(body) };
      const got = await this.attempt(op, args, canned);
      return { row: this.row('ok', 200, canned, got), value: got.value, body };
    };
    const rows: Row[] = [];
    let wire = op.awaited;
    let first = await tryBody(wire);
    const extras: [string, Leaf][] = [];
    if (first.row.outcome === 'value' && isObject(first.value) && isObject(first.body)) {
      // Members of the declared result that the SDK sets itself are not part of the body.
      const value = first.value;
      const sent = first.body;
      const overwritten = Object.keys(sent).filter((key) => !Object.keys(value).includes(key) || !deepEqual(jsonClone(value[key]), sent[key]));
      const namesOf = (part: TypeRef): string[] => variantsOf(part, this.defs)?.flatMap((v) => v.fields.map((f) => f.name)) ?? [];
      const added: TypeRef[] = [];
      const strip = (t: TypeRef): TypeRef => {
        if (t.k === 'union') return { k: 'union', of: t.of.map(strip) };
        if (t.k === 'nullable') return { k: 'nullable', of: strip(t.of) };
        if (t.k !== 'intersection') return t;
        const kept = t.of.filter((part) => {
          const names = namesOf(part);
          const gone = names.length > 0 && names.every((name) => overwritten.includes(name));
          if (gone) added.push(part);
          return !gone;
        });
        if (kept.length === 0 || kept.length === t.of.length) return t;
        return kept.length === 1 ? kept[0]! : { k: 'intersection', of: kept };
      };
      const stripped = strip(wire);
      if (added.length > 0) {
        const context: Context = { body: undefined, text: JSON.stringify(sent), status: 200, headers: [['content-type', 'application/json'], ...RESPONSE_HEADERS] };
        for (const part of added) {
          for (const name of namesOf(part)) if (!extras.some(([n]) => n === name)) extras.push([name, classify(value[name], context, 1)]);
        }
        wire = stripped;
        first = await tryBody(wire);
      }
    }
    // A result that wraps the whole body in one member: send a body of that member's type instead.
    let bodyType: TypeRef | undefined;
    if (first.row.outcome === 'value' && first.row.shape.src === 'object') {
      const members = first.row.shape.fields.filter(([, leaf]) => leaf.src === 'body' && leaf.pointer === '').map(([name]) => name);
      for (const name of members) {
        for (const variant of variantsOf(wire, this.defs) ?? []) {
          const field = variant.fields.find((f) => f.name === name);
          const t = field?.type.k === 'nullable' ? field.type.of : field?.type;
          if (t && t.k !== 'null' && t.k !== 'json' && t.k !== 'unsupported' && t.k !== 'undefined' && t.k !== 'never') bodyType ??= t;
        }
      }
      if (bodyType) {
        const again = await tryBody(bodyType);
        const still = again.row.outcome === 'value' && again.row.shape.src === 'object' && again.row.shape.fields.some(([name, leaf]) => members.includes(name) && leaf.src === 'body' && leaf.pointer === '');
        if (still) first = again;
        else bodyType = undefined;
      }
    }
    const okRow = first.row;
    rows.push(okRow);
    const model: ResultModel = { kind: 'unknown', wire, extras, rows };
    if (bodyType) model.bodyType = bodyType;
    if (okRow.outcome === 'value') {
      const returned = bounded(first.value) ? jsonClone(first.value) : undefined;
      if (returned !== undefined) model.sample = { body: JSON.stringify(first.body), value: returned };
    }
    if (okRow.outcome === 'value') {
      const shape = okRow.shape;
      if (shape.src === 'body' && shape.pointer === '') model.kind = 'json';
      else if (shape.src === 'opaque' && shape.what === 'stream') {
        model.kind = 'stream';
        model.stream = await this.stream(op, args);
      } else if (shape.src === 'opaque' && shape.what === 'Response') model.kind = 'raw';
      else if (shape.src === 'undefined' || shape.src === 'null') model.kind = 'void';
      else if (shape.src === 'object' && (bodyAt(shape) || shape.fields.some(([, leaf]) => leaf.src === 'body'))) model.kind = 'shaped';
      else if (shape.src === 'text') model.kind = 'raw';
      else model.why = `result is ${safeText(shape).slice(0, 200)}`;
    } else model.why = okRow.outcome === 'throw' ? `a 200 response made the method throw ${okRow.message ?? ''}` : 'the method did not settle on a 200 response';
    for (const status of ERROR_STATUSES) {
      const canned: Canned = { status, headers: [['content-type', 'application/json'], ...RESPONSE_HEADERS], body: JSON.stringify(errorBody(status)) };
      rows.push(this.row(`error-${status}`, status, canned, await this.attempt(op, args, canned)));
    }
    const text: Canned = { status: 500, headers: [['content-type', 'text/plain'], ...RESPONSE_HEADERS], body: 'zq not json' };
    rows.push(this.row('error-text', 500, text, await this.attempt(op, args, text)));
    const failed: Canned = { status: 0, fail: 'zq connection failed' };
    rows.push(this.row('network', 0, failed, await this.attempt(op, args, failed)));
    this.prober.sandbox.responder = () => ({ status: 200, headers: [['content-type', 'application/json']], body: '{}' });
    return model;
  }
}
