// A captured request as comparable slots, and the difference between two.

import type { Json } from './exemplar.ts';
import { deepEqual } from './exemplar.ts';
import type { Captured } from './sandbox.ts';

export interface WireView {
  method: string;
  origin: string;
  /** Path as sent, still percent-encoded. */
  path: string;
  /** Query string as sent, without the question mark. */
  rawQuery: string;
  /** Decoded query entries in order. */
  query: [string, string][];
  headers: Record<string, string>;
  bodyKind: 'none' | 'json' | 'text' | 'form' | 'bytes' | 'other';
  json?: Json;
  text?: string;
  form?: { name: string; value?: string; file?: { name: string; type: string; text: string } }[];
}

export function view(call: Captured): WireView {
  let origin = '';
  let path = call.url;
  let rawQuery = '';
  const scheme = /^[a-z][a-z0-9+.-]*:\/\/[^/?#]*/i.exec(call.url);
  if (scheme) {
    origin = scheme[0];
    path = call.url.slice(origin.length);
  }
  const hash = path.indexOf('#');
  if (hash >= 0) path = path.slice(0, hash);
  const mark = path.indexOf('?');
  if (mark >= 0) {
    rawQuery = path.slice(mark + 1);
    path = path.slice(0, mark);
  }
  const out: WireView = {
    method: call.method,
    origin,
    path,
    rawQuery,
    query: [...new URLSearchParams(rawQuery).entries()],
    headers: Object.fromEntries(call.headers),
    bodyKind: 'none',
  };
  if (call.body.kind === 'text') {
    out.text = call.body.text;
    out.bodyKind = 'text';
    try {
      out.json = JSON.parse(call.body.text) as Json;
      out.bodyKind = 'json';
    } catch {
      // Not JSON: stays text.
    }
  } else if (call.body.kind === 'form') {
    out.bodyKind = 'form';
    out.form = call.body.parts;
  } else if (call.body.kind === 'bytes') {
    out.bodyKind = 'bytes';
    out.text = call.body.hex;
  } else if (call.body.kind === 'other') out.bodyKind = 'other';
  return out;
}

export interface Change {
  /** method, origin, path, query:<name>, header:<name>, body, body:<pointer>, form:<name>. */
  slot: string;
  before?: Json;
  after?: Json;
}

function pointerEscape(key: string): string {
  return key.replace(/~/g, '~0').replace(/\//g, '~1');
}

function diffJson(a: Json | undefined, b: Json | undefined, pointer: string, out: Change[]): void {
  if (deepEqual(a, b)) return;
  const objects = (v: Json | undefined): v is { [key: string]: Json } => typeof v === 'object' && v !== null && !Array.isArray(v);
  if (objects(a) && objects(b)) {
    const keys = [...Object.keys(a), ...Object.keys(b).filter((k) => !(k in a))];
    for (const key of keys) diffJson(a[key], b[key], `${pointer}/${pointerEscape(key)}`, out);
    return;
  }
  if (Array.isArray(a) && Array.isArray(b) && a.length === b.length) {
    a.forEach((item, i) => diffJson(item, b[i], `${pointer}/${i}`, out));
    return;
  }
  const change: Change = { slot: `body:${pointer}` };
  if (a !== undefined) change.before = a;
  if (b !== undefined) change.after = b;
  out.push(change);
}

function group(entries: [string, string][]): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const [name, value] of entries) {
    const list = out.get(name);
    if (list) list.push(value);
    else out.set(name, [value]);
  }
  return out;
}

export function diff(a: WireView, b: WireView): Change[] {
  const out: Change[] = [];
  const scalar = (slot: string, before: string, after: string): void => {
    if (before !== after) out.push({ slot, before, after });
  };
  scalar('method', a.method, b.method);
  scalar('origin', a.origin, b.origin);
  scalar('path', a.path, b.path);
  const qa = group(a.query);
  const qb = group(b.query);
  for (const name of [...qa.keys(), ...[...qb.keys()].filter((k) => !qa.has(k))]) {
    const before = qa.get(name);
    const after = qb.get(name);
    if (deepEqual(before, after)) continue;
    const change: Change = { slot: `query:${name}` };
    if (before) change.before = before;
    if (after) change.after = after;
    out.push(change);
  }
  for (const name of [...Object.keys(a.headers), ...Object.keys(b.headers).filter((k) => !(k in a.headers))]) {
    const before = a.headers[name];
    const after = b.headers[name];
    if (before === after) continue;
    const change: Change = { slot: `header:${name}` };
    if (before !== undefined) change.before = before;
    if (after !== undefined) change.after = after;
    out.push(change);
  }
  if (a.bodyKind !== b.bodyKind) {
    const change: Change = { slot: 'body', before: a.bodyKind, after: b.bodyKind };
    out.push(change);
    if (b.bodyKind === 'json' && a.bodyKind === 'none') diffJson(undefined, b.json, '', out);
    return out;
  }
  if (a.bodyKind === 'json') diffJson(a.json, b.json, '', out);
  else if (a.bodyKind === 'form') {
    const fa = JSON.stringify(a.form);
    const fb = JSON.stringify(b.form);
    if (fa !== fb) out.push({ slot: 'form', before: fa, after: fb });
  } else if (a.text !== b.text) {
    const change: Change = { slot: 'body' };
    if (a.text !== undefined) change.before = a.text;
    if (b.text !== undefined) change.after = b.text;
    out.push(change);
  }
  return out;
}
