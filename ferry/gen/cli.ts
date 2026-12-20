// ferry: fetch pinned inputs once, then generate offline.

import { join } from 'node:path';
import { type Fixture, recordFixtures, recordRaw, replayCases, runConform, transcript } from './conform.ts';
import { ERROR_STATUSES, RESPONSE_HEADERS, errorBody } from './result.ts';
import { generate, writeTree } from './generate.ts';
import { buildLedger, ledgerText } from './ledger.ts';
import { takeInventory } from './inventory.ts';
import type { Mutation } from './rust.ts';
import { observe } from './observe.ts';
import { createProgram, loadInputs } from './program.ts';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { CACHE, ROOT, allPins, fetchPinned, loadPins, loadTools, readJson, sha256 } from './store.ts';

const [command, api, ...rest] = process.argv.slice(2);

function flagOf(args: string[], name: string): string | undefined {
  const at = args.indexOf(name);
  return at >= 0 ? args[at + 1] : undefined;
}

async function main(): Promise<void> {
  if (!command || !api) {
    process.stderr.write('usage: ferry <fetch|inventory|generate> <api> [options]\n');
    process.exitCode = 2;
    return;
  }
  const pins = loadPins(api);
  const tools = loadTools();
  if (command === 'fetch') {
    for (const pin of allPins(pins, tools)) process.stdout.write(`${await fetchPinned(pin)} ${pin.sha256} ${pin.source}\n`);
    return;
  }
  if (command === 'pin') {
    // Online: record an npm package the SDK's lockfile names, by content hash.
    const pinsPath = join(ROOT, 'apis', api, 'pins.json');
    for (const spec of rest) {
      const at = spec.lastIndexOf('@');
      const name = spec.slice(0, at);
      const version = spec.slice(at + 1);
      const source = `https://registry.npmjs.org/${name}/-/${name.split('/').pop()}-${version}.tgz`;
      const response = await fetch(source);
      if (!response.ok) throw new Error(`${source}: HTTP ${response.status}`);
      const bytes = Buffer.from(await response.arrayBuffer());
      const digest = sha256(bytes);
      mkdirSync(CACHE, { recursive: true });
      writeFileSync(join(CACHE, digest), bytes);
      pins.packages[name] = { source, version, sha256: digest };
      process.stdout.write(`pinned ${name}@${version} ${digest}\n`);
    }
    const ordered: Record<string, unknown> = {};
    for (const name of Object.keys(pins.packages).sort()) ordered[name] = pins.packages[name];
    writeFileSync(pinsPath, `${JSON.stringify({ ...pins, packages: ordered }, null, 2)}\n`);
    return;
  }
  if (command === 'generate') {
    const flag = (name: string): string | undefined => {
      const at = rest.indexOf(name);
      return at >= 0 ? rest[at + 1] : undefined;
    };
    const mutation: Mutation = {};
    const dropField = flag('--drop-field');
    if (dropField) mutation.dropField = { def: dropField.slice(0, dropField.lastIndexOf('.')), field: dropField.slice(dropField.lastIndexOf('.') + 1) };
    const dropVariant = flag('--drop-variant');
    if (dropVariant) mutation.dropVariant = { def: dropVariant.slice(0, dropVariant.lastIndexOf('=')), value: dropVariant.slice(dropVariant.lastIndexOf('=') + 1) };
    const overlay = flag('--overlay');
    const generated = await generate(api, { spec: !rest.includes('--no-spec'), mutation, ...(overlay ? { overlay } : {}) });
    const out = flag('--out') ?? join(ROOT, 'out', api);
    generated.files.set('ledger.json', ledgerText(buildLedger(generated, overlay)));
    writeTree(out, generated.files);
    const ops = generated.emitted.ops;
    process.stdout.write(`${api}: ${generated.files.size} files to ${out}; operations ${ops.length}, requests generated ${ops.filter((o) => o.request === 'generated').length}, responses generated ${ops.filter((o) => o.response === 'generated' || o.response === 'stream' || o.response === 'raw').length}; rust items ${generated.emitted.types.items.size}\n`);
    return;
  }
  if (command === 'check') {
    // Generate, then check the crate against the SDK: every probe replayed and every fixture.
    const overlay = flagOf(rest, '--overlay');
    const generated = await generate(api, { spec: !rest.includes('--no-spec'), ...(overlay ? { overlay } : {}) });
    const out = flagOf(rest, '--out') ?? join(ROOT, 'out', api);
    generated.files.set('ledger.json', ledgerText(buildLedger(generated, overlay)));
    writeTree(out, generated.files);
    mkdirSync(join(CACHE, 'conform'), { recursive: true });
    const tag = `${api}${overlay ? `-${overlay}` : ''}`;
    const replayPath = join(CACHE, 'conform', `${tag}-replay.json`);
    writeFileSync(replayPath, transcript(api, replayCases(generated)));
    const replayed = runConform(out, replayPath);
    const fixtures = existsSync(join(ROOT, 'apis', api, 'fixtures.json')) ? readJson<Fixture[]>(join(ROOT, 'apis', api, 'fixtures.json')) : [];
    // An overlay brings the scenarios for what it adds.
    if (overlay) fixtures.push(...(readJson<{ fixtures?: Fixture[] }>(join(ROOT, 'apis', api, 'overlays', `${overlay}.json`)).fixtures ?? []));
    // A scenario for an operation with no generated request cannot be checked; it is counted, not run.
    const usable = fixtures.filter((f) => generated.emitted.ops.some((o) => o.id === f.op && o.request === 'generated'));
    const skipped = fixtures.filter((f) => !usable.includes(f));
    const fixturePath = join(CACHE, 'conform', `${tag}-fixtures.json`);
    writeFileSync(fixturePath, transcript(api, await recordFixtures(generated, usable)));
    const fixed = runConform(out, fixturePath);
    const line = (tier: string, r: { name: string; op: string; request: string; response: string; failures: string[] }): string => JSON.stringify({ tier, name: r.name, op: r.op, request: r.request, response: r.response, failures: r.failures });
    writeFileSync(join(out, 'verified.json'), `{"cases":[\n${[...replayed.results.map((r) => line('replay', r)), ...fixed.results.map((r) => line('fixture', r))].join(',\n')}\n]}\n`);
    const bad = (rs: { failures: string[] }[]): number => rs.filter((r) => r.failures.length > 0).length;
    process.stdout.write(`${api}: ${generated.files.size} files; replay ${replayed.results.length - bad(replayed.results)}/${replayed.results.length} cases pass; fixtures ${fixed.results.length - bad(fixed.results)}/${fixed.results.length} pass${skipped.length ? `; ${skipped.length} not run, no generated request: ${skipped.map((f) => f.op).join(', ')}` : ''}\n`);
    if (replayed.results.length === 0) process.stdout.write(replayed.stderr.slice(0, 3000));
    if (bad(replayed.results) + bad(fixed.results) > 0 || replayed.results.length === 0) process.exitCode = 1;
    return;
  }
  if (command === 'verify') {
    // Check the generated crate against independent fixtures run through the real SDK.
    const mutation: Mutation = {};
    const dropField = flagOf(rest, '--drop-field');
    if (dropField) mutation.dropField = { def: dropField.slice(0, dropField.lastIndexOf('.')), field: dropField.slice(dropField.lastIndexOf('.') + 1) };
    const dropVariant = flagOf(rest, '--drop-variant');
    if (dropVariant) mutation.dropVariant = { def: dropVariant.slice(0, dropVariant.lastIndexOf('=')), value: dropVariant.slice(dropVariant.lastIndexOf('=') + 1) };
    const generated = await generate(api, { spec: !rest.includes('--no-spec'), mutation });
    const out = flagOf(rest, '--out') ?? join(ROOT, 'out', api);
    if ((mutation.dropField || mutation.dropVariant) && out === join(ROOT, 'out', api)) throw new Error('a mutated crate must be written somewhere else: pass --out');
    writeTree(out, generated.files);
    const fixtures = readJson<Fixture[]>(join(ROOT, 'apis', api, 'fixtures.json'));
    const cases = await recordFixtures(generated, fixtures);
    mkdirSync(join(CACHE, 'conform'), { recursive: true });
    const path = join(CACHE, 'conform', `${api}-fixtures.json`);
    writeFileSync(path, transcript(api, cases));
    const { results, status, stderr } = runConform(out, path);
    if (results.length !== cases.length) process.stdout.write(stderr.slice(0, 4000));
    for (const r of results) {
      const bad = r.failures.length > 0 || r.request === 'not-generated' || r.response === 'not-generated';
      process.stdout.write(`${bad ? 'FAIL' : 'ok  '} ${r.name} [${r.op}] request ${r.request}, response ${r.response}\n`);
      for (const f of r.failures) process.stdout.write(`       ${f.slice(0, 600)}\n`);
    }
    const failed = results.filter((r) => r.failures.length > 0 || r.request === 'not-generated' || r.response === 'not-generated').length;
    process.stdout.write(`${api}: ${results.length - failed} of ${cases.length} fixtures pass (runner exit ${status})\n`);
    if (failed > 0 || results.length !== cases.length) process.exitCode = 1;
    return;
  }
  if (command === 'replay') {
    // Check the generated crate against the generator's own probes of the SDK.
    const generated = await generate(api, { spec: !rest.includes('--no-spec') });
    const out = join(ROOT, 'out', api);
    writeTree(out, generated.files);
    const cases = replayCases(generated);
    mkdirSync(join(CACHE, 'conform'), { recursive: true });
    const path = join(CACHE, 'conform', `${api}-replay.json`);
    writeFileSync(path, transcript(api, cases));
    const { results, status, stderr } = runConform(out, path);
    const count = (key: 'request' | 'response'): string => {
      const tally: Record<string, number> = {};
      for (const r of results) tally[r[key]] = (tally[r[key]] ?? 0) + 1;
      return Object.keys(tally).sort().map((k) => `${k} ${tally[k]}`).join(', ');
    };
    process.stdout.write(`${api}: ${cases.length} cases, ${results.length} results, exit ${status}\n  requests: ${count('request')}\n  responses: ${count('response')}\n`);
    if (results.length === 0) process.stdout.write(stderr.slice(0, 4000));
    const kinds = new Map<string, { n: number; first: string }>();
    for (const r of results) {
      for (const f of r.failures) {
        const key = f.replace(/zq[0-9a-z]*qz|[0-9]{3,}/g, '#').slice(0, 110);
        const held = kinds.get(key) ?? { n: 0, first: `${r.name}: ${f}` };
        held.n += 1;
        kinds.set(key, held);
      }
    }
    for (const [key, held] of [...kinds.entries()].sort((a, b) => b[1].n - a[1].n).slice(0, Number(flagOf(rest, '--show') ?? 12))) process.stdout.write(`  ${held.n}x ${key}\n      ${held.first.slice(0, 700)}\n`);
    if (status !== 0) process.exitCode = 1;
    return;
  }
  const settings = readJson<any>(join(ROOT, 'apis', api, 'settings.json'));
  const inputs = loadInputs(pins, tools);
  if (command === 'inventory') {
    const program = createProgram(inputs, [settings.surface.entry], settings.surface.tsconfig);
    const { inventory } = takeInventory(program, settings.surface);
    if (rest.includes('--json')) process.stdout.write(`${JSON.stringify(inventory, null, 1)}\n`);
    else {
      const kinds: Record<string, number> = {};
      for (const def of Object.values(inventory.defs)) kinds[def.body.k] = (kinds[def.body.k] ?? 0) + 1;
      process.stdout.write(`operations ${inventory.operations.length} defs ${JSON.stringify(kinds)} exports ${inventory.exports.length} diagnostics ${inventory.diagnostics.length}\n`);
    }
    return;
  }
  if (command === 'facts') {
    // Everything the Rust stages need, as files: what was declared, what was observed, the
    // specification as given and what the SDK did with each fixture. While the TypeScript
    // stages still exist, `--reference` also writes what they make of the same facts.
    const overlay = flagOf(rest, '--overlay');
    const only = flagOf(rest, '--only');
    const generated = await generate(api, { spec: true, ...(overlay ? { overlay } : {}), ...(only ? { only: (id: string) => id === only } : {}) });
    const dir = flagOf(rest, '--out') ?? join(CACHE, 'facts', `${api}${overlay ? `-${overlay}` : ''}`);
    mkdirSync(dir, { recursive: true });
    const emit = { ...(settings.emit ?? {}), ...(settings.surface.internal ? { internal: settings.surface.internal } : {}) };
    const canned = { responseHeaders: RESPONSE_HEADERS, errorStatuses: ERROR_STATUSES, errorBodies: ERROR_STATUSES.map((status) => [status, errorBody(status)]) };
    writeFileSync(join(dir, 'facts.json'), `${JSON.stringify({ api, overlay: overlay ?? null, provenance: generated.provenance, settings: emit, canned, inventory: generated.inventory, observations: generated.observations })}\n`);
    writeFileSync(join(dir, 'spec.json'), generated.inputs.spec);
    const fixtures = only ? [] : existsSync(join(ROOT, 'apis', api, 'fixtures.json')) ? readJson<Fixture[]>(join(ROOT, 'apis', api, 'fixtures.json')) : [];
    if (overlay) fixtures.push(...(readJson<{ fixtures?: Fixture[] }>(join(ROOT, 'apis', api, 'overlays', `${overlay}.json`)).fixtures ?? []));
    const runnable = fixtures.filter((f) => generated.observations.ops[f.op]?.status === 'wire');
    writeFileSync(join(dir, 'recorded.json'), `{"skipped":${JSON.stringify(fixtures.filter((f) => !runnable.includes(f)).map((f) => ({ name: f.name, op: f.op })))},"fixtures":[\n${(await recordRaw(generated, runnable)).map((r) => JSON.stringify(r)).join(',\n')}\n]}\n`);
    if (rest.includes('--reference')) {
      const ref = join(dir, 'reference');
      generated.files.set('ledger.json', ledgerText(buildLedger(generated, overlay)));
      writeTree(join(ref, 'tree'), generated.files);
      writeFileSync(join(ref, 'reconciled.json'), `${JSON.stringify(generated.reconciled)}\n`);
      writeFileSync(join(ref, 'replay.json'), transcript(api, replayCases(generated)));
      const usable = fixtures.filter((f) => generated.emitted.ops.some((o) => o.id === f.op && o.request === 'generated'));
      writeFileSync(join(ref, 'fixtures.json'), transcript(api, await recordFixtures(generated, usable)));
    }
    process.stdout.write(`${dir}\n`);
    return;
  }
  if (command === 'explain') {
    // Everything known about one operation, from the same stages `check` runs, for working on one gap.
    // Exit 0 when its request and response are both generated.
    const id = rest.find((r) => !r.startsWith('--') && r !== flagOf(rest, '--overlay'));
    if (!id) throw new Error('usage: explain <api> <operation id> [--overlay name]');
    const overlay = flagOf(rest, '--overlay');
    const generated = await generate(api, { spec: !rest.includes('--no-spec'), only: (op) => op === id, ...(overlay ? { overlay } : {}) });
    const operation = generated.inventory.operations.find((op) => op.id === id);
    if (!operation) throw new Error(`the SDK has no operation ${id}; \`inventory ${api}\` lists them`);
    const outcome = generated.emitted.ops.find((op) => op.id === id)!;
    const join = generated.reconciled?.ops[id];
    const row = (buildLedger(generated, overlay)['operations'] as { id: string }[]).find((op) => op.id === id);
    const source = outcome.rust ? [...generated.files].find(([path]) => path.startsWith('src/ops/') && generated.files.get(path)!.includes(`pub const ID: &str = ${JSON.stringify(id)};`))?.[0] : undefined;
    process.stdout.write(`${JSON.stringify({ summary: row, declared: { params: operation.params, returns: operation.returns }, observed: generated.observations.ops[id] ?? null, specification: join ?? null, generated: { ...outcome, argTypes: undefined, output: undefined, file: source ?? null } }, null, 1)}\n`);
    if (outcome.request !== 'generated' || outcome.response === 'gap' || outcome.response === 'none') process.exitCode = 1;
    return;
  }
  if (command === 'observe') {
    const program = createProgram(inputs, [settings.surface.entry], settings.surface.tsconfig);
    const { inventory } = takeInventory(program, settings.surface);
    const filter = rest.find((r) => !r.startsWith('--'));
    const observations = await observe(inputs, program, inventory, settings.surface.entry, settings.client, filter ? (id) => id.startsWith(filter) : undefined);
    process.stdout.write(`${JSON.stringify(observations, null, 1)}\n`);
    return;
  }
  throw new Error(`unknown command ${command}`);
}

main().catch((error: unknown) => {
  process.stderr.write(`ferry: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}\n`);
  process.exitCode = 1;
});
