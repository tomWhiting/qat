// Values of a declared type, built to be recognised later: every string and
// number is distinct, so wherever it reappears identifies where it came from.

import type { Def, Field, TypeRef } from './ir.ts';
import { mergedFields, variantsOf } from './shape.ts';

export type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

export interface Built {
  ok: boolean;
  value?: Json;
  /** Why no value could be built. */
  why?: string;
}

export interface BuildOptions {
  /** Include optional members down to this depth. */
  fullDepth: number;
  /** Add a member no declaration mentions to each object down to this depth. */
  junkDepth?: number;
  /** Make nullable members null down to this depth. */
  nullDepth?: number;
  /** Pick this union member, counted among buildable members, when present. */
  variant?: number;
  /** Build class instances from their data members, as a response body would carry them. */
  classes?: boolean;
}

export const JUNK_KEY = 'zqjunk';

/** A probe value for a `Date`: an instant in 2001 that names its own number. */
export function dateSentinel(n: number): string {
  return new Date(978307200000 + (n % 30000000) * 1000).toISOString();
}

export function isDateSentinel(value: unknown): boolean {
  return typeof value === 'string' && /^2001-\d\d-\d\dT\d\d:\d\d:\d\d\.000Z$/.test(value);
}

export function junkValue(tag: number): Json {
  return { inner: [tag, null, `zqjunk${tag}qz`] };
}

export class Exemplars {
  private readonly defs: Record<string, Def>;
  private counter = 0;
  private salt: number;
  /** Use small numbers, for SDKs that validate numeric inputs before sending. */
  small = false;

  constructor(defs: Record<string, Def>, salt = 0) {
    this.defs = defs;
    this.salt = salt;
  }

  reset(salt: number): void {
    this.counter = 0;
    this.salt = salt;
  }

  private next(): number {
    this.counter += 1;
    return this.salt * 100000 + this.counter;
  }

  text(): string {
    return `zq${this.next()}qz`;
  }

  /** Members of an object-like type, merged across its alternative shapes. */
  fieldsOf(t: TypeRef): Field[] | undefined {
    const variants = variantsOf(t.k === 'nullable' ? t.of : t, this.defs);
    return variants ? mergedFields(variants) : undefined;
  }

  /** Follow aliases to the first structural type. */
  resolve(t: TypeRef): TypeRef {
    let current = t;
    for (let i = 0; i < 32; i += 1) {
      if (current.k !== 'ref') return current;
      const def = this.defs[current.id];
      if (!def || def.body.k !== 'alias') return current;
      current = def.body.of;
    }
    return current;
  }

  /**
   * A JSON argument with each text at a `Date`-typed place made a `Date` by
   * `make`. A place that also admits a string keeps the string.
   */
  revive(value: unknown, t: TypeRef | undefined, make: (text: string) => unknown, depth = 0): unknown {
    if (!t || value === null || value === undefined || depth > 24) return value;
    const core = this.resolve(t.k === 'nullable' ? t.of : t);
    if (core.k === 'nullable') return this.revive(value, core.of, make, depth + 1);
    if (typeof value === 'string') {
      const members = core.k === 'union' ? core.of.map((m) => this.resolve(m)) : [core];
      const text = members.some((m) => m.k === 'string' || (m.k === 'lit' && typeof m.v === 'string') || m.k === 'json');
      return !text && members.some((m) => m.k === 'date') ? make(value) : value;
    }
    if (Array.isArray(value)) {
      if (core.k === 'array') return value.map((item) => this.revive(item, core.of, make, depth + 1));
      if (core.k === 'tuple') return value.map((item, i) => this.revive(item, core.of[i], make, depth + 1));
      return value;
    }
    if (typeof value !== 'object') return value;
    const given = value as Record<string, unknown>;
    if (core.k === 'map') return Object.fromEntries(Object.entries(given).map(([key, v]) => [key, this.revive(v, core.of, make, depth + 1)]));
    const fields = this.fieldsOf(core);
    if (!fields) return value;
    return Object.fromEntries(Object.entries(given).map(([key, v]) => [key, this.revive(v, fields.find((f) => f.name === key)?.type, make, depth + 1)]));
  }

  build(t: TypeRef, options: BuildOptions, depth = 0, seen: string[] = []): Built {
    if (t.k === 'union' || t.k === 'intersection' || t.k === 'ref') {
      const variants = variantsOf(t, this.defs);
      if (variants && (variants.length > 1 || t.k === 'intersection')) {
        const key = typeKeyOf(t);
        if (seen.filter((id) => id === key).length >= 2) return { ok: false, why: 'recursive type' };
        let why = 'no buildable shape';
        const want = options.variant ?? 0;
        let seenOk = 0;
        let last: Built | undefined;
        for (const variant of variants) {
          const built = this.object(variant.fields, options, depth, [...seen, key]);
          if (!built.ok) {
            why = built.why ?? why;
            continue;
          }
          last = built;
          if (seenOk === want) return built;
          seenOk += 1;
        }
        return last ?? { ok: false, why };
      }
    }
    switch (t.k) {
      case 'string':
        return { ok: true, value: this.text() };
      case 'number':
        return { ok: true, value: this.small ? 1000 + (this.next() % 100000) : 7000000 + this.next() };
      case 'boolean':
        return { ok: true, value: true };
      case 'null':
        return { ok: true, value: null };
      case 'lit':
        return { ok: true, value: t.v };
      case 'json':
        return { ok: true, value: { any: this.text() } };
      case 'date':
        return { ok: true, value: dateSentinel(this.next()) };
      case 'undefined':
      case 'never':
        return { ok: false, why: t.k };
      case 'unsupported':
        return { ok: false, why: `unsupported type ${t.what}` };
      case 'nullable': {
        if (options.nullDepth !== undefined && depth <= options.nullDepth && depth > 0) return { ok: true, value: null };
        const inner = this.build(t.of, options, depth, seen);
        return inner.ok ? inner : { ok: true, value: null };
      }
      case 'array': {
        const first = this.build(t.of, options, depth + 1, seen);
        if (!first.ok) return { ok: true, value: [] };
        const inner = this.resolve(t.of);
        if (inner.k === 'string' || inner.k === 'number') {
          const second = this.build(t.of, options, depth + 1, seen);
          return { ok: true, value: [first.value!, second.value!] };
        }
        return { ok: true, value: [first.value!] };
      }
      case 'tuple': {
        const items: Json[] = [];
        for (const member of t.of) {
          const built = this.build(member, options, depth + 1, seen);
          if (!built.ok) return built;
          items.push(built.value!);
        }
        return { ok: true, value: items };
      }
      case 'map': {
        const value = this.build(t.of, options, depth + 1, seen);
        if (!value.ok) return { ok: true, value: {} };
        return { ok: true, value: { [`zqkey${this.next()}`]: value.value! } };
      }
      case 'union': {
        const buildable: Built[] = [];
        let why = 'no buildable union member';
        const want = options.variant ?? 0;
        for (const member of t.of) {
          const built = this.build(member, options, depth, seen);
          if (built.ok) {
            buildable.push(built);
            if (buildable.length > want) break;
          } else why = built.why ?? why;
        }
        return buildable[Math.min(want, buildable.length - 1)] ?? { ok: false, why };
      }
      case 'intersection':
        return { ok: false, why: 'intersection of non-object types' };
      case 'ref': {
        const def = this.defs[t.id];
        if (!def) return { ok: false, why: `unknown definition ${t.id}` };
        if (def.body.k === 'alias') return this.build(def.body.of, options, depth, seen);
        if (def.body.k === 'enum') {
          const member = def.body.members[0];
          return member ? { ok: true, value: member.value } : { ok: false, why: 'empty enum' };
        }
        if (def.body.k === 'class' && !options.classes) return { ok: false, why: `class instance ${def.name}` };
        const cycles = seen.filter((id) => id === t.id).length;
        if (cycles >= 2) return { ok: false, why: `recursive type ${def.name}` };
        const built = this.object(def.body.fields, options, depth, [...seen, t.id]);
        if (built.ok && def.body.index && def.body.fields.length === 0) {
          // A map by another name: every member has the declared value type, so none is undeclared.
          delete (built.value as { [key: string]: Json })[JUNK_KEY];
          const value = this.build(def.body.index, options, depth + 1, [...seen, t.id]);
          if (value.ok) (built.value as { [key: string]: Json })[`zqkey${this.next()}`] = value.value!;
        }
        return built;
      }
      default:
        return { ok: false, why: 'unhandled type' };
    }
  }

  private object(fields: Field[], options: BuildOptions, depth: number, seen: string[]): Built {
    const out: { [key: string]: Json } = {};
    for (const field of fields) {
      if (field.type.k === 'never' || field.type.k === 'undefined') continue;
      const wanted = !field.optional || depth < options.fullDepth;
      if (!wanted) continue;
      const built = this.build(field.type, options, depth + 1, seen);
      if (!built.ok) {
        if (field.optional) continue;
        return { ok: false, why: `${field.name}: ${built.why}` };
      }
      out[field.name] = built.value!;
    }
    if (options.junkDepth !== undefined && depth <= options.junkDepth) out[JUNK_KEY] = junkValue(this.next());
    return { ok: true, value: out };
  }
}

function typeKeyOf(t: TypeRef): string {
  return t.k === 'ref' ? t.id : JSON.stringify(t).slice(0, 200);
}

export function deepEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== typeof b || a === null || b === null || typeof a !== 'object') return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) {
    const other = b as unknown[];
    return a.length === other.length && a.every((item, i) => deepEqual(item, other[i]));
  }
  const left = a as Record<string, unknown>;
  const right = b as Record<string, unknown>;
  const keys = Object.keys(left);
  return keys.length === Object.keys(right).length && keys.every((key) => key in right && deepEqual(left[key], right[key]));
}

/** What JSON.stringify would transmit, or undefined when it transmits nothing. */
export function jsonClone(value: unknown): Json | undefined {
  const text = JSON.stringify(value);
  return text === undefined ? undefined : (JSON.parse(text) as Json);
}

export function stripJunk(value: Json): Json {
  if (Array.isArray(value)) return value.map(stripJunk);
  if (value && typeof value === 'object') {
    const out: { [key: string]: Json } = {};
    for (const key of Object.keys(value)) if (key !== JUNK_KEY) out[key] = stripJunk(value[key]!);
    return out;
  }
  return value;
}
