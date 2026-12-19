// Pinned inputs. Every byte analysed comes from an archive whose SHA-256 is
// recorded in a pins file. Archives are read in memory, so an extracted tree
// on disk can never drift from the pinned bytes.

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';

export const ROOT = dirname(dirname(fileURLToPath(import.meta.url)));
export const CACHE = join(ROOT, '.cache');

export interface Pin {
  source: string;
  sha256: string;
  revision?: string;
  version?: string;
}

export interface SpecPin {
  /** "sdk" when the specification ships inside the SDK archive. */
  within?: 'sdk';
  source?: string;
  sha256?: string;
  revision?: string;
  path: string;
  gzip?: boolean;
}

export interface Pins {
  api: string;
  sdk: Pin;
  spec: SpecPin;
  /** Runtime packages the SDK imports, by bare specifier. */
  packages: Record<string, Pin>;
}

export interface Tools {
  node: string;
  packages: Record<string, Pin>;
}

export function sha256(bytes: Uint8Array): string {
  return createHash('sha256').update(bytes).digest('hex');
}

export function readJson<T>(path: string): T {
  return JSON.parse(readFileSync(path, 'utf8')) as T;
}

export function loadPins(api: string): Pins {
  return readJson<Pins>(join(ROOT, 'apis', api, 'pins.json'));
}

export function loadTools(): Tools {
  return readJson<Tools>(join(ROOT, 'tools.json'));
}

/** Every archive a generation run reads, in a fixed order. */
export function allPins(pins: Pins, tools: Tools): Pin[] {
  const out: Pin[] = [];
  for (const name of Object.keys(tools.packages).sort()) out.push(tools.packages[name]!);
  out.push(pins.sdk);
  if (pins.spec.source) out.push({ source: pins.spec.source, sha256: pins.spec.sha256! });
  for (const name of Object.keys(pins.packages).sort()) out.push(pins.packages[name]!);
  return out;
}

/** Read a pinned archive from the cache. Fails when absent or altered. */
export function readPinned(pin: Pin): Buffer {
  const path = join(CACHE, pin.sha256);
  if (!existsSync(path)) {
    throw new Error(`pinned input ${pin.source} is not cached; run "ferry fetch" while online`);
  }
  const bytes = readFileSync(path);
  const actual = sha256(bytes);
  if (actual !== pin.sha256) {
    throw new Error(`cached input ${path} has SHA-256 ${actual}, expected ${pin.sha256}`);
  }
  return bytes;
}

/** The only network access in the tool. */
export async function fetchPinned(pin: Pin): Promise<'cached' | 'fetched'> {
  const path = join(CACHE, pin.sha256);
  if (existsSync(path) && sha256(readFileSync(path)) === pin.sha256) return 'cached';
  const response = await fetch(pin.source);
  if (!response.ok) throw new Error(`${pin.source}: HTTP ${response.status}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  const actual = sha256(bytes);
  if (actual !== pin.sha256) {
    throw new Error(`${pin.source}: SHA-256 ${actual} does not match the pinned ${pin.sha256}`);
  }
  mkdirSync(CACHE, { recursive: true });
  writeFileSync(`${path}.partial`, bytes);
  renameSync(`${path}.partial`, path);
  return 'fetched';
}

export type Tree = Map<string, Buffer>;

function octal(field: Buffer): number {
  const text = field.toString('latin1').replace(/\0.*$/s, '').trim();
  return text === '' ? 0 : parseInt(text, 8);
}

function text(field: Buffer): string {
  const end = field.indexOf(0);
  return field.subarray(0, end < 0 ? field.length : end).toString('utf8');
}

/**
 * Regular files of a gzipped tar archive, with the leading path component
 * removed. Handles ustar prefixes, pax path records and GNU long names.
 */
export function untar(archive: Buffer): Tree {
  const data = gunzipSync(archive);
  const tree: Tree = new Map();
  let offset = 0;
  let longName: string | undefined;
  while (offset + 512 <= data.length) {
    const header = data.subarray(offset, offset + 512);
    offset += 512;
    if (header.every((byte) => byte === 0)) break;
    const size = octal(header.subarray(124, 136));
    const flag = String.fromCharCode(header[156]!);
    const body = data.subarray(offset, offset + size);
    offset += Math.ceil(size / 512) * 512;
    if (flag === 'x') {
      let at = 0;
      while (at < body.length) {
        const space = body.indexOf(0x20, at);
        const length = parseInt(body.subarray(at, space).toString('latin1'), 10);
        const record = body.subarray(space + 1, at + length - 1).toString('utf8');
        const equals = record.indexOf('=');
        if (record.slice(0, equals) === 'path') longName = record.slice(equals + 1);
        at += length;
      }
      continue;
    }
    if (flag === 'L') {
      longName = text(body);
      continue;
    }
    if (flag === 'g') continue;
    const prefix = text(header.subarray(345, 500));
    const name = longName ?? (prefix ? `${prefix}/${text(header.subarray(0, 100))}` : text(header.subarray(0, 100)));
    longName = undefined;
    if (flag !== '0' && flag !== '\0') continue;
    const slash = name.indexOf('/');
    if (slash < 0) continue;
    tree.set(name.slice(slash + 1), Buffer.from(body));
  }
  return tree;
}

export function gunzip(bytes: Buffer): Buffer {
  return gunzipSync(bytes);
}
