// Run every probe for an SDK and collect what was observed.

import type { Inventory } from './ir.ts';
import { type Binding, type OpProbe, Prober, explainChanges } from './probe.ts';
import { diff, view } from './wire.ts';
import { lineageOf } from './result.ts';
import { Exemplars, jsonClone } from './exemplar.ts';
import { Interpreter, type ResultModel } from './result.ts';
import { type Inputs, type Program, SDK_ROOT } from './program.ts';
import { type Captured, type Environment, type Event, Sandbox } from './sandbox.ts';
import type { Json } from './exemplar.ts';

export interface ClientSettings {
  /** Constructor arguments for the client every probe uses. */
  construct: Json[];
}

export interface ApiFacts {
  /** The operation whose request shows client-wide behaviour. */
  reference: string;
  /** Origin of requests when the client is built from the settings alone. */
  origin: string;
  /** Headers of the reference request. */
  headers: [string, string][];
  /** Where each client constructor input reaches the request. */
  config: Binding[];
  /** Constructor inputs present in the settings, by source, with the value used. */
  baseline: { source: string[]; value: Json }[];
  /** Headers whose value depends on the host platform or runtime. */
  environmentHeaders: string[];
  /** Headers whose value differs between attempts at one request. */
  attemptHeaders: string[];
  /** Environment variables the SDK read. */
  environmentVariables: string[];
  /** What the reference operation did with statuses beyond those tried on every operation. */
  statuses: { status: number; outcome: 'value' | 'throw' | 'stalled'; lineage?: string[]; requests: number; nulls?: string[] }[];
}

export interface Observations {
  api?: ApiFacts;
  ops: Record<string, OpProbe>;
  results: Record<string, ResultModel>;
  events: Event[];
  probes: number;
}

export const ENVIRONMENT_A: Environment = { platform: 'linux', arch: 'x64', node: '26.13.1', env: {} };
export const ENVIRONMENT_B: Environment = { platform: 'darwin', arch: 'arm64', node: '24.1.0', env: {} };

export function openClient(inputs: Inputs, program: Program, entry: string, clientName: string, settings: ClientSettings, environment: Environment): { sandbox: Sandbox; client: unknown } {
  const sandbox = new Sandbox(inputs, program.options as Record<string, unknown>, environment);
  const module = sandbox.load(`${SDK_ROOT}/${entry}`) as Record<string, unknown>;
  const Client = module[clientName] as new (...args: unknown[]) => unknown;
  if (typeof Client !== 'function') throw new Error(`${clientName} is not a constructor in the loaded SDK`);
  const client = new Client(...(JSON.parse(JSON.stringify(settings.construct)) as unknown[]));
  return { sandbox, client };
}

export async function observe(inputs: Inputs, program: Program, inventory: Inventory, entry: string, settings: ClientSettings, only?: (id: string) => boolean): Promise<Observations> {
  const { sandbox, client } = openClient(inputs, program, entry, inventory.client.name, settings, ENVIRONMENT_A);
  const prober = new Prober(sandbox, client, inventory.defs);
  const ops: Record<string, OpProbe> = {};
  const results: Record<string, ResultModel> = {};
  const literalCache = new Map<string, string[]>();
  const literals = (file: string): string[] => {
    let found = literalCache.get(file);
    if (!found) {
      const text = inputs.sdk.get(file)?.toString('utf8') ?? '';
      found = [...new Set([...text.matchAll(/'([a-z][a-z0-9_.-]{1,40})'/g)].map((m) => m[1]!))];
      literalCache.set(file, found);
    }
    return found;
  };
  const interpreter = new Interpreter(prober, inventory.defs, literals);
  let salt = 0;
  for (const op of inventory.operations) {
    salt += 1;
    if (only && !only(op.id)) continue;
    if (process.env['FERRY_TRACE']) process.stderr.write(`probe ${op.id}\n`);
    const probe = await prober.probe(op, salt);
    ops[op.id] = probe;
    if (probe.status === 'wire' && probe.sample) {
      results[op.id] = await interpreter.interpret(
        op,
        probe.sample.args.map((a, i) => (a === null && op.params[i]?.optional ? undefined : a)),
      );
    }
  }
  const out: Observations = { ops, results, events: sandbox.events.filter((e) => e.kind !== 'console'), probes: prober.probes };
  const api = await observeClient(inputs, program, inventory, entry, settings, sandbox, prober, ops);
  if (api) out.api = api;
  out.probes = prober.probes;
  return out;
}

function isObject(value: unknown): value is { [key: string]: Json } {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** Client-wide behaviour: constructor inputs, environment and retries, seen on one reference operation. */
async function observeClient(
  inputs: Inputs,
  program: Program,
  inventory: Inventory,
  entry: string,
  settings: ClientSettings,
  sandbox: Sandbox,
  prober: Prober,
  ops: Record<string, OpProbe>,
): Promise<ApiFacts | undefined> {
  const reference = inventory.operations.find((op) => {
    const probe = ops[op.id];
    return probe?.status === 'wire' && probe.request!.path.length === 1 && probe.request!.bodyKind !== 'form';
  }) ?? inventory.operations.find((op) => ops[op.id]?.status === 'wire');
  if (!reference) return undefined;
  const sample = ops[reference.id]!.sample!;
  const args = sample.args.map((a, i) => (a === null && reference.params[i]?.optional ? undefined : a));
  const module = sandbox.load(`${SDK_ROOT}/${entry}`) as Record<string, unknown>;
  const Client = module[inventory.client.name] as new (...a: unknown[]) => unknown;
  const callWith = async (construct: (Json | undefined)[], target: Sandbox = sandbox, ctor = Client): Promise<{ calls: ReturnType<typeof view>[]; raw: Captured[] } | undefined> => {
    let client: unknown;
    try {
      client = new ctor(...(JSON.parse(JSON.stringify(construct.map((c) => (c === undefined ? null : c)))) as unknown[]).map((c, i) => (construct[i] === undefined ? undefined : c)));
    } catch {
      return undefined;
    }
    const local = new Prober(target, client, inventory.defs);
    const { calls } = await local.call(reference, args);
    prober.probes += 1;
    return { calls: calls.map(view), raw: calls };
  };
  const base = await callWith(settings.construct);
  if (!base || base.calls.length !== 1) return undefined;
  const wire = base.calls[0]!;
  const facts: ApiFacts = {
    reference: reference.id,
    origin: wire.origin,
    headers: base.raw[0]!.headers,
    config: [],
    baseline: [],
    environmentHeaders: [],
    attemptHeaders: [],
    environmentVariables: [...new Set(sandbox.events.filter((e) => e.kind === 'env').map((e) => e.detail))],
    statuses: [],
  };
  for (const status of [201, 202, 204, 299, 300, 304, 399, 402, 418, 499, 501, 599]) {
    sandbox.responder = () => ({ status, headers: [['content-type', 'application/json']], body: status === 204 || status === 304 ? null : '{}' });
    const got = await prober.call(reference, args);
    prober.probes += 0;
    facts.statuses.push({
      status,
      outcome: got.outcome.kind === 'throw' ? 'throw' : got.outcome.kind === 'stalled' ? 'stalled' : 'value',
      ...(got.outcome.kind === 'throw' ? { lineage: lineageOf(got.outcome.error) } : {}),
      ...(got.outcome.kind === 'value' && isObject(got.outcome.value) ? { nulls: Object.keys(got.outcome.value).filter((key) => (got.outcome as { value: Record<string, unknown> }).value[key] === null) } : {}),
      requests: got.calls.length,
    });
  }
  sandbox.responder = () => ({ status: 200, headers: [['content-type', 'application/json']], body: '{}' });
  const exemplars = new Exemplars(inventory.defs, 77);
  const leaves: { source: string[]; type: import('./ir.ts').TypeRef; optional: boolean }[] = [];
  inventory.client.constructorParams.forEach((param, i) => {
    const fields = exemplars.fieldsOf(param.type);
    if (fields) for (const field of fields) leaves.push({ source: [String(i), field.name], type: field.type, optional: true });
    else leaves.push({ source: [String(i)], type: param.type, optional: param.optional });
  });
  const withLeaf = (source: string[], value: Json): (Json | undefined)[] => {
    const next = JSON.parse(JSON.stringify(settings.construct)) as (Json | undefined)[];
    const index = Number(source[0]);
    while (next.length <= index) next.push(undefined);
    if (source.length === 1) next[index] = value;
    else {
      if (!isObject(next[index])) next[index] = {};
      (next[index] as { [key: string]: Json })[source[1]!] = value;
    }
    return next;
  };
  let salt = 0;
  for (const leaf of leaves) {
    salt += 1;
    const binding: Binding = { source: leaf.source, optional: leaf.optional, status: 'unprobed', placements: [], effects: [] };
    facts.config.push(binding);
    const index = Number(leaf.source[0]);
    const current = leaf.source.length === 1 ? settings.construct[index] : isObject(settings.construct[index]) ? (settings.construct[index] as { [key: string]: Json })[leaf.source[1]!] : undefined;
    if (current !== undefined) facts.baseline.push({ source: leaf.source, value: current });
    exemplars.reset(7700 + salt);
    const built = exemplars.build(leaf.type, { fullDepth: 1 });
    if (!built.ok) {
      binding.why = built.why ?? 'no value could be built';
      continue;
    }
    const candidates: Json[] = [built.value!];
    if (typeof built.value === 'string') candidates.push(`https://${built.value}.invalid`);
    for (const value of candidates) {
      const probe = await callWith(withLeaf(leaf.source, value));
      if (!probe || probe.calls.length !== 1) {
        binding.status = 'rejected';
        binding.why = 'the client could not be built or sent no request with this value';
        continue;
      }
      const attempt: Binding = { source: leaf.source, optional: leaf.optional, status: 'unprobed', placements: [], effects: [] };
      const sent = jsonClone(value);
      if (sent === undefined) break;
      explainChanges(leaf.source, sent, diff(wire, probe.calls[0]!), attempt);
      Object.assign(binding, attempt);
      delete binding.why;
      if (attempt.why) binding.why = attempt.why;
      if (attempt.status === 'bound') break;
    }
  }
  // The same request under another platform shows which headers describe the host.
  const other = openClient(inputs, program, entry, inventory.client.name, settings, ENVIRONMENT_B);
  const otherProber = new Prober(other.sandbox, other.client, inventory.defs);
  const elsewhere = await otherProber.call(reference, args);
  prober.probes += 1;
  if (elsewhere.calls.length === 1) {
    facts.environmentHeaders = diff(wire, view(elsewhere.calls[0]!))
      .filter((c) => c.slot.startsWith('header:'))
      .map((c) => c.slot.slice(7));
  }
  // A failing response shows which headers change between attempts.
  sandbox.responder = () => ({ status: 500, headers: [['content-type', 'application/json']], body: '{}' });
  const retried = await prober.call(reference, args);
  sandbox.responder = () => ({ status: 200, headers: [['content-type', 'application/json']], body: '{}' });
  if (retried.calls.length > 1) {
    facts.attemptHeaders = diff(view(retried.calls[0]!), view(retried.calls[1]!))
      .filter((c) => c.slot.startsWith('header:'))
      .map((c) => c.slot.slice(7));
  }
  return facts;
}
