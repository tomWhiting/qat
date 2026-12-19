// The whole pipeline for one API: pinned inputs in, generated crate and
// findings out. Nothing here reads the clock, the network or the host.

import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { Reconciled } from './contract.ts';
import { type Emitted, type EmitSettings, emitRust } from './emit.ts';
import { type SurfaceSettings, takeInventory } from './inventory.ts';
import type { Inventory } from './ir.ts';
import { type ClientSettings, type Observations, observe } from './observe.ts';
import { type Inputs, type Program, SDK_ROOT, createProgram, loadInputs } from './program.ts';
import type { Mutation } from './rust.ts';
import { ROOT, loadPins, loadTools, readJson, sha256 } from './store.ts';

export interface Settings {
  surface: SurfaceSettings & { internal?: string };
  client: ClientSettings;
  emit?: EmitSettings;
}

export interface Overlay {
  /** Why the inputs are changed, for the provenance line. */
  purpose: string;
  /** SDK files to change: whole content, or text replacements that must each match once. */
  sdk?: Record<string, { content?: string; replace?: { find: string; with: string }[] }>;
  /** Specification values to set, by JSON pointer to the parent and the member name. */
  spec?: { parent: string; member: string; value: unknown }[];
}

export interface GenerateOptions {
  overlay?: string;
  mutation?: Mutation;
  spec: boolean;
  only?: (id: string) => boolean;
}

export interface Generated {
  api: string;
  inputs: Inputs;
  program: Program;
  settings: Settings;
  inventory: Inventory;
  observations: Observations;
  reconciled: Reconciled | undefined;
  emitted: Emitted;
  provenance: string[];
  files: Map<string, string>;
}

function applyOverlay(inputs: Inputs, overlay: Overlay): void {
  for (const [path, change] of Object.entries(overlay.sdk ?? {})) {
    let text = change.content ?? inputs.sdk.get(path)?.toString('utf8');
    if (text === undefined) throw new Error(`overlay: ${path} is not in the SDK and no content was given`);
    for (const edit of change.replace ?? []) {
      const at = text.indexOf(edit.find);
      if (at < 0 || text.indexOf(edit.find, at + 1) >= 0) throw new Error(`overlay: text to replace in ${path} must occur exactly once: ${edit.find.slice(0, 60)}`);
      text = text.slice(0, at) + edit.with + text.slice(at + edit.find.length);
    }
    const bytes = Buffer.from(text, 'utf8');
    inputs.sdk.set(path, bytes);
    inputs.files.set(`${SDK_ROOT}/${path}`, bytes);
  }
  if (overlay.spec?.length) {
    const document = JSON.parse(inputs.spec.toString('utf8')) as unknown;
    for (const edit of overlay.spec) {
      let node = document as Record<string, unknown>;
      for (const part of edit.parent.split('/').slice(1)) {
        const key = part.replace(/~1/g, '/').replace(/~0/g, '~');
        if (typeof node[key] !== 'object' || node[key] === null) throw new Error(`overlay: specification has no ${edit.parent}`);
        node = node[key] as Record<string, unknown>;
      }
      node[edit.member] = edit.value;
    }
    inputs.spec = Buffer.from(JSON.stringify(document), 'utf8');
  }
}

export async function generate(api: string, options: GenerateOptions): Promise<Generated> {
  const pins = loadPins(api);
  const tools = loadTools();
  const settings = readJson<Settings>(join(ROOT, 'apis', api, 'settings.json'));
  const inputs = loadInputs(pins, tools);
  const provenance = [
    `sdk ${pins.sdk.source} revision ${pins.sdk.revision ?? '-'} sha256 ${pins.sdk.sha256}`,
    `spec ${pins.spec.within === 'sdk' ? `${pins.spec.path} within the sdk archive` : `${pins.spec.source} revision ${pins.spec.revision ?? '-'} sha256 ${pins.spec.sha256}`}`,
    `typescript ${tools.packages['typescript']?.version ?? '-'} sha256 ${tools.packages['typescript']?.sha256 ?? '-'}`,
  ];
  if (options.overlay) {
    const path = join(ROOT, 'apis', api, 'overlays', `${options.overlay}.json`);
    const bytes = readFileSync(path);
    applyOverlay(inputs, JSON.parse(bytes.toString('utf8')) as Overlay);
    provenance.push(`overlay ${options.overlay} sha256 ${sha256(bytes)}`);
  }
  if (options.mutation?.dropField) provenance.push(`mutation: member ${options.mutation.dropField.field} of ${options.mutation.dropField.def} removed`);
  if (options.mutation?.dropVariant) provenance.push(`mutation: variant ${options.mutation.dropVariant.value} of ${options.mutation.dropVariant.def} removed`);
  const program = createProgram(inputs, [settings.surface.entry], settings.surface.tsconfig);
  const { inventory } = takeInventory(program, settings.surface);
  const observations = await observe(inputs, program, inventory, settings.surface.entry, settings.client, options.only);
  let reconciled: Reconciled | undefined;
  if (options.spec) {
    const { reconcile } = (await import('./reconcile.ts')) as { reconcile: (spec: Buffer, inventory: Inventory, observations: Observations) => Reconciled };
    reconciled = reconcile(inputs.spec, inventory, observations);
  }
  const runtime = new Map<string, string>();
  const runtimeDir = join(ROOT, 'runtime', 'src');
  for (const name of readdirSync(runtimeDir).sort()) if (name.endsWith('.rs')) runtime.set(name, readFileSync(join(runtimeDir, name), 'utf8'));
  const emitted = emitRust({
    api,
    inventory,
    observations,
    reconciled,
    settings: { ...(settings.emit ?? {}), ...(settings.surface.internal ? { internal: settings.surface.internal } : {}) },
    runtime,
    conform: readFileSync(join(ROOT, 'runtime', 'conform.rs'), 'utf8'),
    provenance,
    mutation: options.mutation ?? {},
  });
  return { api, inputs, program, settings, inventory, observations, reconciled, emitted, provenance, files: emitted.files };
}

/** Replace the generated tree at `out`, keeping only build products. */
export function writeTree(out: string, files: Map<string, string>): void {
  if (existsSync(out)) {
    for (const name of readdirSync(out)) if (name !== 'target' && name !== 'Cargo.lock') rmSync(join(out, name), { recursive: true, force: true });
  }
  for (const path of [...files.keys()].sort()) {
    const full = join(out, path);
    mkdirSync(dirname(full), { recursive: true });
    writeFileSync(full, files.get(path)!);
  }
}
