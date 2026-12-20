// Cases for the conformance runner. A case pairs arguments with the request
// the TypeScript SDK sent for them and, optionally, a response with what the
// SDK made of it. The generated crate's `conform` binary replays them.

import { spawnSync } from 'node:child_process';
import type { Json } from './exemplar.ts';
import type { Generated } from './generate.ts';
import { ERROR_STATUSES, RESPONSE_HEADERS, errorBody } from './result.ts';
import type { Captured } from './sandbox.ts';
import { ENVIRONMENT_A, openClient } from './observe.ts';
import { Prober } from './probe.ts';
import { lineageOf } from './result.ts';
import { deepEqual, jsonClone } from './exemplar.ts';

export interface Case {
  name: string;
  op: string;
  args: Json[];
  request?: { method: string; url: string; headers: [string, string][]; body: string | null };
  response?: { status: number; headers: [string, string][]; body: string };
  expect?:
    | { kind: 'value'; value: Json; members?: string[] }
    | { kind: 'error'; status: number; class?: string; body?: Json }
    | { kind: 'stream'; items: Json[]; error: boolean };
  /** The generated builder is expected to refuse these arguments. */
  refused?: boolean;
  /** Member names and variant values the generated types need not declare. */
  allow: string[];
}

export interface CaseResult {
  name: string;
  op: string;
  request: 'absent' | 'bytes' | 'semantic' | 'refused' | 'fail' | 'not-generated';
  response: 'absent' | 'ok' | 'fail' | 'not-generated';
  failures: string[];
}

export function expectedRequest(captured: Captured): Case['request'] | undefined {
  if (captured.body.kind !== 'none' && captured.body.kind !== 'text') return undefined;
  return { method: captured.method, url: captured.url, headers: captured.headers, body: captured.body.kind === 'text' ? captured.body.text : null };
}

/** Cases taken from the generator's own probes: every generated operation, its fullest request and each error status. */
export function replayCases(g: Generated): Case[] {
  const cases: Case[] = [];
  const headers: [string, string][] = [['content-type', 'application/json'], ...RESPONSE_HEADERS];
  for (const outcome of g.emitted.ops) {
    if (outcome.request !== 'generated') continue;
    const probe = g.observations.ops[outcome.id];
    const result = g.observations.results[outcome.id];
    const sample = probe?.full ?? probe?.sample;
    if (!sample) continue;
    const main: Case = { name: `replay ${outcome.id}`, op: outcome.id, args: sample.args, allow: ['zqjunk'] };
    const request = expectedRequest(sample.request);
    if (request) main.request = request;
    if (outcome.response === 'generated' && result?.sample && outcome.project) {
      main.response = { status: 200, headers, body: result.sample.body };
      const value = result.sample.value;
      if (outcome.project.k === 'whole') main.expect = { kind: 'value', value };
      else if (outcome.project.k === 'member') main.expect = { kind: 'value', value: (value as { [key: string]: Json })[outcome.project.name] ?? null };
      else {
        main.expect = { kind: 'value', value, members: outcome.project.names };
        main.allow.push(...outcome.project.ignore);
      }
    }
    cases.push(main);
    if (outcome.response !== 'generated' || !result) continue;
    for (const row of result.rows) {
      if (!ERROR_STATUSES.includes(row.status) || row.case === 'error-text' || row.case === 'ok') continue;
      const wholeBody = row.shape.src === 'object' && row.shape.fields.some(([, leaf]) => leaf.src === 'body' && leaf.pointer === '');
      if (!wholeBody) continue;
      const body = errorBody(row.status);
      const expect: Case['expect'] = { kind: 'error', status: row.status, body };
      if (row.outcome === 'throw' && row.lineage?.[0]) expect.class = row.lineage[0];
      cases.push({ name: `replay ${outcome.id} status ${row.status}`, op: outcome.id, args: [], response: { status: row.status, headers, body: JSON.stringify(body) }, expect, allow: [] });
    }
  }
  return cases;
}

export function transcript(api: string, cases: Case[]): string {
  return `{"api":${JSON.stringify(api)},"cases":[\n${cases.map((c) => JSON.stringify(c)).join(',\n')}\n]}\n`;
}

/** Build the generated crate and run its conformance binary over a transcript. */
export function runConform(crate: string, path: string): { results: CaseResult[]; status: number; stderr: string } {
  const run = spawnSync('cargo', ['run', '--offline', '--quiet', '--bin', 'conform', '--', path], { cwd: crate, encoding: 'utf8', maxBuffer: 1 << 30 });
  const results: CaseResult[] = [];
  for (const line of (run.stdout ?? '').split('\n')) if (line.startsWith('{')) results.push(JSON.parse(line) as CaseResult);
  return { results, status: run.status ?? -1, stderr: run.stderr ?? '' };
}

export interface Fixture {
  name: string;
  /** Where the response body comes from. */
  source: string;
  op: string;
  args: Json[];
  response: { status: number; headers?: [string, string][]; body?: Json; sse?: { event?: string; data: Json }[] };
  allow?: string[];
}

/** What the SDK did with one scenario, before anything about the generated code is known. */
export interface Recorded {
  name: string;
  op: string;
  args: Json[];
  allow: string[];
  response: { status: number; headers: [string, string][]; body: string };
  request?: Case['request'];
  got: { kind: 'value'; value: Json } | { kind: 'error'; status: number; class: string; body?: Json } | { kind: 'stream'; items: Json[]; error: boolean };
}

/**
 * Run hand-written scenarios through the real SDK and record what it sent and
 * returned. Nothing here depends on what is generated: a result is read as a
 * stream when the SDK's own result for the operation was observed to be one.
 */
export async function recordRaw(g: Pick<Generated, 'inputs' | 'program' | 'settings' | 'inventory' | 'observations'>, fixtures: Fixture[]): Promise<Recorded[]> {
  const { sandbox, client } = openClient(g.inputs, g.program, g.settings.surface.entry, g.inventory.client.name, g.settings.client, ENVIRONMENT_A);
  const prober = new Prober(sandbox, client, g.inventory.defs);
  const out: Recorded[] = [];
  for (const fixture of fixtures) {
    const op = g.inventory.operations.find((o) => o.id === fixture.op);
    if (!op) throw new Error(`fixture ${fixture.name}: the SDK has no operation ${fixture.op}`);
    const sse = fixture.response.sse;
    const body = sse
      ? sse.map((e) => `${e.event ? `event: ${e.event}\n` : ''}data: ${typeof e.data === 'string' ? e.data : JSON.stringify(e.data)}\n\n`).join('')
      : typeof fixture.response.body === 'string'
        ? fixture.response.body
        : JSON.stringify(fixture.response.body ?? null);
    const headers: [string, string][] = fixture.response.headers ?? [
      ['content-type', sse ? 'text/event-stream' : 'application/json'],
      ['request-id', 'req_fixture'],
    ];
    const status = fixture.response.status;
    sandbox.responder = () => ({ status, headers, body });
    const args = fixture.args.map((a, i) => (a === null && op.params[i]?.optional ? undefined : a));
    const { calls, outcome: got } = await prober.call(op, args);
    if (calls.length === 0) throw new Error(`fixture ${fixture.name}: the SDK sent no request${got.kind === 'throw' ? `: ${String(got.error)}` : ''}`);
    if (got.kind === 'stalled') throw new Error(`fixture ${fixture.name}: the SDK did not settle`);
    const entry: Omit<Recorded, 'got'> = { name: fixture.name, op: fixture.op, args: fixture.args, allow: fixture.allow ?? [], response: { status, headers, body } };
    const request = expectedRequest(calls[0]!);
    if (request) entry.request = request;
    if (got.kind === 'throw') {
      const error = got.error as { status?: unknown; error?: unknown };
      if (typeof error.status !== 'number') throw new Error(`fixture ${fixture.name}: the SDK threw ${String(got.error)}`);
      const sent = jsonClone(error.error);
      out.push({ ...entry, got: { kind: 'error', status: error.status, class: lineageOf(got.error)[0]!, ...(sent !== undefined ? { body: sent } : {}) } });
    } else if (g.observations.results[fixture.op]?.kind === 'stream') {
      const items: Json[] = [];
      const iterable = got.value as AsyncIterable<unknown>;
      const drained = await sandbox.settle(async () => {
        for await (const item of iterable) items.push(jsonClone(item) ?? null);
      });
      out.push({ ...entry, got: { kind: 'stream', items, error: drained.kind === 'throw' } });
    } else out.push({ ...entry, got: { kind: 'value', value: jsonClone(got.value) ?? null } });
  }
  return out;
}

/** Run hand-written scenarios through the real SDK and record what it sent and returned. */
export async function recordFixtures(g: Generated, fixtures: Fixture[]): Promise<Case[]> {
  const { sandbox, client } = openClient(g.inputs, g.program, g.settings.surface.entry, g.inventory.client.name, g.settings.client, ENVIRONMENT_A);
  const prober = new Prober(sandbox, client, g.inventory.defs);
  const cases: Case[] = [];
  for (const fixture of fixtures) {
    const op = g.inventory.operations.find((o) => o.id === fixture.op);
    if (!op) throw new Error(`fixture ${fixture.name}: the SDK has no operation ${fixture.op}`);
    const outcome = g.emitted.ops.find((o) => o.id === fixture.op);
    const sse = fixture.response.sse;
    const body = sse
      ? sse.map((e) => `${e.event ? `event: ${e.event}\n` : ''}data: ${typeof e.data === 'string' ? e.data : JSON.stringify(e.data)}\n\n`).join('')
      : typeof fixture.response.body === 'string'
        ? fixture.response.body
        : JSON.stringify(fixture.response.body ?? null);
    const headers: [string, string][] = fixture.response.headers ?? [
      ['content-type', sse ? 'text/event-stream' : 'application/json'],
      ['request-id', 'req_fixture'],
    ];
    const status = fixture.response.status;
    sandbox.responder = () => ({ status, headers, body });
    const args = fixture.args.map((a, i) => (a === null && op.params[i]?.optional ? undefined : a));
    const { calls, outcome: got } = await prober.call(op, args);
    const entry: Case = { name: fixture.name, op: fixture.op, args: fixture.args, allow: fixture.allow ?? [], response: { status, headers, body } };
    if (calls.length === 0) throw new Error(`fixture ${fixture.name}: the SDK sent no request${got.kind === 'throw' ? `: ${String(got.error)}` : ''}`);
    const request = expectedRequest(calls[0]!);
    if (request) entry.request = request;
    let parsed: Json | undefined;
    try {
      parsed = JSON.parse(body) as Json;
    } catch {
      parsed = undefined;
    }
    if (got.kind === 'stalled') throw new Error(`fixture ${fixture.name}: the SDK did not settle`);
    if (got.kind === 'throw') {
      const error = got.error as { status?: unknown; error?: unknown };
      if (typeof error.status !== 'number') throw new Error(`fixture ${fixture.name}: the SDK threw ${String(got.error)}`);
      entry.expect = { kind: 'error', status: error.status, class: lineageOf(got.error)[0]! };
      const sent = jsonClone(error.error);
      if (sent !== undefined) entry.expect.body = sent;
    } else if (outcome?.response === 'stream') {
      const items: Json[] = [];
      const iterable = got.value as AsyncIterable<unknown>;
      const drained = await sandbox.settle(async () => {
        for await (const item of iterable) items.push(jsonClone(item) ?? null);
      });
      entry.expect = { kind: 'stream', items, error: drained.kind === 'throw' };
    } else {
      const value = got.value as { [key: string]: unknown };
      const project = outcome?.project ?? { k: 'whole' as const };
      if (project.k === 'member' && (value[project.name] === null || value[project.name] === undefined)) {
        const carried = Object.keys(value).some((key) => parsed !== undefined && deepEqual(jsonClone(value[key]), parsed));
        if (!carried) throw new Error(`fixture ${fixture.name}: the SDK result has no ${project.name} and does not carry the body`);
        entry.expect = { kind: 'error', status, ...(parsed !== undefined ? { body: parsed } : {}) };
      } else if (project.k === 'member') entry.expect = { kind: 'value', value: jsonClone(value[project.name]) ?? null };
      else if (project.k === 'fields') entry.expect = { kind: 'value', value: jsonClone(value) ?? null, members: project.names };
      else entry.expect = { kind: 'value', value: jsonClone(value) ?? null };
    }
    cases.push(entry);
  }
  return cases;
}
