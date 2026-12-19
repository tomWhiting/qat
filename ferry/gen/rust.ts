// Lower SDK types to Rust items with codecs. Every item keeps what it does not
// recognise: structs carry undeclared members, enums carry unknown variants.
// A type with no faithful Rust shape is carried as raw JSON and noted.

import type { DefJoin } from './contract.ts';
import type { Def, Field, Loc, TypeRef } from './ir.ts';
import { typeKey } from './ir.ts';
import { mergedFields, variantsOf } from './shape.ts';

export type R =
  | { k: 'prim'; rust: 'String' | 'f64' | 'i64' | 'bool' | 'Json' | 'crate::rt::Timestamp' }
  | { k: 'item'; key: string }
  | { k: 'vec'; of: R }
  | { k: 'map'; of: R }
  | { k: 'nullable'; of: R }
  | { k: 'box'; of: R };

export type Literal = string | number | boolean;

export interface SField {
  wire: string;
  rust: string;
  ty: R;
  optional: boolean;
  /** A required member with one declared value: emitted and checked, not stored. */
  literal?: Literal;
  /** An optional member with one declared value: stored as present or absent. */
  flag?: Literal;
  loc?: Loc;
  /** Definition the member was declared in. */
  def?: string;
}

interface ItemBase {
  key: string;
  module: string[];
  name: string;
  loc?: Loc;
  /** SDK definition the item stands for, when it has one. */
  def?: string;
  /** TypeScript name or position, for reports. */
  origin: string;
}

export type Item = ItemBase &
  (
    | { k: 'struct'; fields: SField[] }
    | { k: 'strings'; values: { value: string; variant: string }[]; open: boolean }
    | { k: 'tagged'; tag: string; variants: { values: string[]; variant: string; ty: R }[] }
    | { k: 'kinds'; variants: { kind: 'string' | 'number' | 'bool' | 'array' | 'object'; variant: string; ty: R }[] }
  );

export interface TypeNote {
  kind: 'opaque' | 'widened' | 'excluded';
  /** Where the type sits, in TypeScript terms. */
  owner: string;
  def?: string;
  field?: string;
  op?: string;
  why: string;
  loc?: Loc;
}

export interface Ctx {
  module: string[];
  hint: string;
  owner: string;
  def?: string;
  field?: string;
  op?: string;
  loc?: Loc;
  integer?: boolean;
  /** Lower class instances from their data members, as a decoded result. */
  classes?: boolean;
  /** Key for the item this type becomes, when it is a named alias. */
  named?: string;
}

export interface Widen {
  optional?: boolean;
  nullable?: boolean;
  opaque?: boolean;
}

export interface Mutation {
  dropField?: { def: string; field: string };
  dropVariant?: { def: string; value: string };
}

const STRING: R = { k: 'prim', rust: 'String' };
const F64: R = { k: 'prim', rust: 'f64' };
const I64: R = { k: 'prim', rust: 'i64' };
const BOOL: R = { k: 'prim', rust: 'bool' };
export const JSON_R: R = { k: 'prim', rust: 'Json' };

const KEYWORDS = new Set(
  'as break const continue crate else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while async await dyn abstract become box do final macro override priv typeof unsized virtual yield try gen'.split(
    ' ',
  ),
);

/** Names generated code uses for runtime items; a generated type may not take them. */
const RESERVED = ['Json', 'Map', 'Nullable', 'Encode', 'Decode', 'Cx', 'DecodeError', 'NoteKind', 'Option', 'Vec', 'Box', 'String', 'Result', 'Some', 'None', 'Ok', 'Err', 'Self'];

function words(text: string): string[] {
  const out: string[] = [];
  for (const chunk of text.split(/[^A-Za-z0-9]+/)) {
    if (!chunk) continue;
    for (const word of chunk.replace(/([a-z0-9])([A-Z])/g, '$1 $2').replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2').split(' ')) if (word) out.push(word);
  }
  return out;
}

/** A Rust value identifier for a TypeScript name. */
export function snake(text: string): string {
  let name = words(text)
    .map((w) => w.toLowerCase())
    .join('_');
  if (!name) name = 'x';
  if (/^[0-9]/.test(name)) name = `n${name}`;
  if (name === 'self' || name === 'super' || name === 'crate' || name === 'Self') return `${name}_`;
  return KEYWORDS.has(name) ? `r#${name}` : name;
}

/** A Rust type identifier for a TypeScript name or literal value. */
export function pascal(text: string): string {
  let name = words(text)
    .map((w) => w[0]!.toUpperCase() + w.slice(1))
    .join('');
  if (!name) {
    name = [...text].map((c) => `U${c.codePointAt(0)!.toString(16)}`).join('');
    if (!name) name = 'Empty';
  }
  if (/^[0-9]/.test(name)) name = `N${name}`;
  return name === 'Self' ? 'Self_' : name;
}

/** A Rust string literal. */
export function rs(text: string): string {
  let out = '"';
  for (const ch of text) {
    const code = ch.codePointAt(0)!;
    if (ch === '"' || ch === '\\') out += `\\${ch}`;
    else if (code < 0x20 || code > 0x7e) out += `\\u{${code.toString(16)}}`;
    else out += ch;
  }
  return `${out}"`;
}

/** The Rust expression for a literal as a JSON value. */
export function literalJson(value: Literal): string {
  if (typeof value === 'string') return `api::text(${rs(value)})`;
  if (typeof value === 'boolean') return `Json::Bool(${value})`;
  return `api::number(${rs(String(value))})`;
}

/** The Rust module a source file's declarations go to. */
export function moduleOf(file: string): string[] {
  const parts = file
    .replace(/^src\//, '')
    .replace(/\.[a-z]+$/, '')
    .split('/');
  return parts.map((p) => snake(p).replace(/^r#/, '') + (KEYWORDS.has(snake(p).replace(/^r#/, '')) ? '_' : ''));
}

function isDirect(r: R): r is { k: 'item'; key: string } {
  return r.k === 'item';
}

export class RustTypes {
  readonly items = new Map<string, Item>();
  readonly notes: TypeNote[] = [];
  private readonly defs: Record<string, Def>;
  private readonly joins: Record<string, DefJoin>;
  private readonly widen: Map<string, Widen>;
  private readonly internal: RegExp | undefined;
  private readonly mutation: Mutation;
  private readonly names = new Map<string, Set<string>>();
  private readonly anon = new Map<string, string>();
  private readonly building = new Set<string>();
  /** Definitions some lowered type referred to. */
  readonly reached = new Set<string>();

  constructor(defs: Record<string, Def>, joins: Record<string, DefJoin>, widen: Map<string, Widen>, internal: RegExp | undefined, mutation: Mutation) {
    this.defs = defs;
    this.joins = joins;
    this.widen = widen;
    this.internal = internal;
    this.mutation = mutation;
  }

  private alloc(module: string[], want: string): string {
    const key = module.join('/');
    let used = this.names.get(key);
    if (!used) {
      used = new Set(RESERVED);
      this.names.set(key, used);
    }
    let name = want;
    for (let n = 2; used.has(name); n += 1) name = `${want}${n}`;
    used.add(name);
    return name;
  }

  /** The key for an item with no definition of its own: stable for the same type at the same place. */
  private anonKey(ctx: Ctx, type: string): string {
    for (let n = 1; ; n += 1) {
      const key = `${ctx.module.join('/')}#${ctx.hint}${n === 1 ? '' : `~${n}`}`;
      const held = this.anon.get(key);
      if (held === undefined) {
        this.anon.set(key, type);
        return key;
      }
      if (held === type) return key;
    }
  }

  private note(kind: TypeNote['kind'], ctx: Ctx, why: string): void {
    const note: TypeNote = { kind, owner: ctx.owner, why };
    if (ctx.def) note.def = ctx.def;
    if (ctx.field) note.field = ctx.field;
    if (ctx.op) note.op = ctx.op;
    if (ctx.loc) note.loc = ctx.loc;
    if (!this.notes.some((n) => n.kind === kind && n.owner === note.owner && n.why === why && n.def === note.def && n.field === note.field)) this.notes.push(note);
  }

  private opaque(ctx: Ctx, why: string): R {
    this.note('opaque', ctx, why);
    return JSON_R;
  }

  lower(t: TypeRef, ctx: Ctx): R {
    const inner: Ctx = { ...ctx, integer: false };
    delete inner.named;
    switch (t.k) {
      case 'string':
        return STRING;
      case 'number':
        return ctx.integer ? I64 : F64;
      case 'boolean':
        return BOOL;
      case 'json':
        return JSON_R;
      case 'date':
        return { k: 'prim', rust: 'crate::rt::Timestamp' };
      case 'array':
        return { k: 'vec', of: this.lower(t.of, { ...inner, hint: `${ctx.hint}Item` }) };
      case 'map':
        return { k: 'map', of: this.lower(t.of, { ...inner, hint: `${ctx.hint}Value` }) };
      case 'nullable': {
        const of = this.lower(t.of, ctx);
        return of.k === 'nullable' ? of : { k: 'nullable', of };
      }
      case 'lit':
      case 'union':
        return this.union(t.k === 'union' ? t.of : [t], ctx);
      case 'intersection':
        return this.shapes(t, ctx);
      case 'ref':
        return this.ref(t.id, ctx);
      case 'tuple':
        return this.opaque(ctx, 'tuple type');
      case 'unsupported':
        return this.opaque(ctx, `unsupported type ${t.what}`);
      default:
        return this.opaque(ctx, `type ${t.k} has no value`);
    }
  }

  private ref(id: string, ctx: Ctx): R {
    const def = this.defs[id];
    if (!def) return this.opaque(ctx, `unresolved reference ${id}`);
    this.reached.add(id);
    if (this.items.has(id)) return { k: 'item', key: id };
    const body = def.body;
    if (body.k === 'object' && body.fields.length === 0 && body.index) return { k: 'map', of: this.lower(body.index, { ...ctx, hint: `${pascal(def.name)}Value`, module: moduleOf(def.loc.file), integer: false }) };
    if (body.k === 'object') return this.struct(id, moduleOf(def.loc.file), pascal(def.name), def.name, body.fields, def, body.index !== undefined);
    if (body.k === 'class') {
      if (!ctx.classes) return this.opaque(ctx, `class instance ${def.name}`);
      return this.struct(id, moduleOf(def.loc.file), pascal(def.name), def.name, body.fields, def, false);
    }
    if (body.k === 'enum') {
      if (!body.members.every((m) => typeof m.value === 'string')) return this.opaque(ctx, `enum ${def.name} has numeric members`);
      return this.union(
        body.members.map((m) => ({ k: 'lit', v: m.value }) as TypeRef),
        { module: moduleOf(def.loc.file), hint: pascal(def.name), owner: def.name, def: id, named: id, loc: def.loc },
      );
    }
    if (this.building.has(id)) return this.opaque(ctx, `alias ${def.name} refers to itself`);
    this.building.add(id);
    const next: Ctx = { module: moduleOf(def.loc.file), hint: pascal(def.name), owner: def.name, def: id, named: id, loc: def.loc };
    if (ctx.classes) next.classes = true;
    if (ctx.integer) next.integer = true;
    const lowered = this.lower(body.of, next);
    this.building.delete(id);
    return lowered;
  }

  private struct(key: string, module: string[], want: string, origin: string, fields: Field[], def: Def | undefined, indexed: boolean): R {
    const held = this.items.get(key);
    if (held) return { k: 'item', key };
    const item: Item = { k: 'struct', key, module, name: this.alloc(module, want), origin, fields: [] };
    if (def) {
      item.def = def.id;
      item.loc = def.loc;
    }
    this.items.set(key, item);
    if (indexed) this.note('widened', { module, hint: want, owner: origin, ...(def ? { def: def.id, loc: def.loc } : {}) }, 'index signature: members beyond the declared ones are kept untyped');
    const used = new Set<string>(['extra']);
    for (const field of fields) {
      const source = field.from ?? def?.id;
      const ctx: Ctx = { module, hint: `${item.name}${pascal(field.name)}`, owner: `${origin}.${field.name}`, field: field.name, loc: field.loc };
      if (source) ctx.def = source;
      if (this.internal?.test(field.name)) {
        this.note('excluded', ctx, 'internal by the naming rule in the settings');
        continue;
      }
      if (field.type.k === 'undefined' || field.type.k === 'never') {
        this.note('excluded', ctx, 'declared as never present');
        continue;
      }
      if (def && this.mutation.dropField && this.mutation.dropField.def === def.id && this.mutation.dropField.field === field.name) continue;
      const widen = (source ? this.widen.get(`${source}#${field.name}`) : undefined) ?? (def ? this.widen.get(`${def.id}#${field.name}`) : undefined);
      const join = (source ? this.joins[source]?.fields[field.name] : undefined) ?? (def ? this.joins[def.id]?.fields[field.name] : undefined);
      const bare = field.type.k === 'nullable' ? field.type.of : field.type;
      if (join?.integer && bare.k === 'number') ctx.integer = true;
      let rust = snake(field.name);
      for (let n = 2; used.has(rust); n += 1) rust = `${snake(field.name).replace(/^r#/, '')}_${n}`;
      used.add(rust);
      // A member the SDK fixes to one value stays required even where the specification
      // makes it optional: the value is what selects this shape, as with an overload.
      const out: SField = { wire: field.name, rust, ty: BOOL, optional: field.optional || (widen?.optional === true && field.type.k !== 'lit'), loc: field.loc };
      if (source) out.def = source;
      if (widen?.opaque) out.ty = this.opaque(ctx, 'the SDK and the specification declare different types');
      else if (field.type.k === 'lit' && !widen?.nullable) {
        if (out.optional) out.flag = field.type.v;
        else out.literal = field.type.v;
      } else {
        out.ty = this.lower(field.type, ctx);
        if (widen?.nullable && out.ty.k !== 'nullable') out.ty = { k: 'nullable', of: out.ty };
      }
      item.fields.push(out);
    }
    return { k: 'item', key };
  }

  /** An intersection, or a union of objects with nothing to tell them apart: one struct of all members. */
  private shapes(t: TypeRef, ctx: Ctx): R {
    const variants = variantsOf(t, this.defs);
    if (!variants || variants.length === 0) return this.opaque(ctx, `${t.k} of types that are not all objects`);
    const key = ctx.named ?? this.anonKey(ctx, typeKey(t));
    if (this.items.has(key)) return { k: 'item', key };
    if (variants.length > 1) this.note('widened', ctx, `${variants.length} alternative shapes are one struct with members optional unless every shape requires them; combinations are not checked`);
    const def = ctx.named ? this.defs[ctx.named] : undefined;
    return this.struct(key, ctx.module, ctx.hint, ctx.owner, variants.length === 1 ? variants[0]!.fields : mergedFields(variants), def, variants.some((v) => v.index !== undefined));
  }

  private literals(t: TypeRef, depth = 0): string[] | undefined {
    if (t.k === 'lit') return typeof t.v === 'string' ? [t.v] : undefined;
    if (t.k === 'union') {
      const out: string[] = [];
      for (const member of t.of) {
        const values = this.literals(member, depth + 1);
        if (!values) return undefined;
        out.push(...values);
      }
      return out;
    }
    if (t.k === 'ref' && depth < 12) {
      const def = this.defs[t.id];
      if (def?.body.k === 'alias') return this.literals(def.body.of, depth + 1);
    }
    return undefined;
  }

  private union(members: TypeRef[], ctx: Ctx): R {
    const flat: TypeRef[] = [];
    const seen = new Set<string>();
    let nullable = false;
    const push = (m: TypeRef, depth: number): void => {
      if (m.k === 'union') {
        for (const of of m.of) push(of, depth + 1);
        return;
      }
      if (m.k === 'nullable') {
        nullable = true;
        push(m.of, depth + 1);
        return;
      }
      if (m.k === 'null') {
        nullable = true;
        return;
      }
      if (m.k === 'ref' && depth < 12) {
        const def = this.defs[m.id];
        if (def?.body.k === 'alias' && ['union', 'lit', 'ref', 'string', 'number', 'boolean', 'nullable'].includes(def.body.of.k)) {
          push(def.body.of, depth + 1);
          return;
        }
      }
      const key = typeKey(m);
      if (!seen.has(key)) {
        seen.add(key);
        flat.push(m);
      }
    };
    for (const member of members) push(member, 0);
    const wrap = (r: R): R => (nullable && r.k !== 'nullable' ? { k: 'nullable', of: r } : r);
    if (flat.length === 0) return this.opaque(ctx, 'union with no members');

    const strings: TypeRef[] = [];
    const numbers: TypeRef[] = [];
    const bools: TypeRef[] = [];
    const arrays: TypeRef[] = [];
    const objects: TypeRef[] = [];
    for (const m of flat) {
      if (m.k === 'string' || (m.k === 'lit' && typeof m.v === 'string')) strings.push(m);
      else if (m.k === 'number' || (m.k === 'lit' && typeof m.v === 'number')) numbers.push(m);
      else if (m.k === 'boolean' || (m.k === 'lit' && typeof m.v === 'boolean')) bools.push(m);
      else if (m.k === 'array') arrays.push(m);
      else if (m.k === 'map' || ((m.k === 'ref' || m.k === 'intersection') && variantsOf(m, this.defs) !== undefined)) objects.push(m);
      else return wrap(this.opaque(ctx, `union member ${typeKey(m).slice(0, 80)} has no single JSON shape`));
    }
    const groups = [strings, numbers, bools, arrays, objects].filter((g) => g.length > 0).length;
    const inner: Ctx = { ...ctx };
    delete inner.named;

    const stringsItem = (c: Ctx): R => {
      const lits = strings.filter((m) => m.k === 'lit').map((m) => (m as { v: string }).v);
      const open = strings.some((m) => m.k === 'string');
      if (lits.length === 0) return STRING;
      const key = c.named ?? this.anonKey(c, `strings:${lits.join('|')}:${open}`);
      if (this.items.has(key)) return { k: 'item', key };
      const used = new Set<string>(['Unknown']);
      const values: { value: string; variant: string }[] = [];
      for (const value of lits) {
        if (c.named && this.mutation.dropVariant && this.mutation.dropVariant.def === c.named && this.mutation.dropVariant.value === value) continue;
        let variant = pascal(value);
        for (let n = 2; used.has(variant); n += 1) variant = `${pascal(value)}${n}`;
        used.add(variant);
        values.push({ value, variant });
      }
      const item: Item = { k: 'strings', key, module: c.module, name: this.alloc(c.module, c.hint), origin: c.owner, values, open };
      if (c.named) item.def = c.named;
      if (c.loc) item.loc = c.loc;
      this.items.set(key, item);
      return { k: 'item', key };
    };

    const objectUnion = (c: Ctx): R => {
      if (objects.length === 1) return this.lower(objects[0]!, c);
      if (objects.some((m) => m.k === 'map')) return this.opaque(c, 'union of a map with other objects');
      const tagged = this.discriminate(objects);
      if (!tagged) return this.shapes({ k: 'union', of: objects }, c);
      const key = c.named ?? this.anonKey(c, typeKey({ k: 'union', of: objects }));
      if (this.items.has(key)) return { k: 'item', key };
      const item: Item = { k: 'tagged', key, module: c.module, name: this.alloc(c.module, c.hint), origin: c.owner, tag: tagged.tag, variants: [] };
      if (c.named) item.def = c.named;
      if (c.loc) item.loc = c.loc;
      this.items.set(key, item);
      const used = new Set<string>(['Unknown']);
      const below: Ctx = { ...c };
      delete below.named;
      objects.forEach((member, i) => {
        const values = tagged.values[i]!;
        if (c.named && this.mutation.dropVariant && this.mutation.dropVariant.def === c.named && values.includes(this.mutation.dropVariant.value)) return;
        let variant = pascal(values[0]!);
        for (let n = 2; used.has(variant); n += 1) variant = `${pascal(values[0]!)}${n}`;
        used.add(variant);
        item.variants.push({ values, variant, ty: this.lower(member, { ...below, hint: `${item.name}${variant}` }) });
      });
      return { k: 'item', key };
    };

    if (groups === 1) {
      if (strings.length) return wrap(stringsItem(ctx));
      if (numbers.length) {
        if (numbers.some((m) => m.k === 'lit')) this.note('widened', ctx, 'numeric literals are carried as a number, not enumerated');
        return wrap(ctx.integer ? I64 : F64);
      }
      if (bools.length) {
        if (bools.length === 1 && bools[0]!.k === 'lit') this.note('widened', ctx, 'a boolean literal is carried as a boolean');
        return wrap(BOOL);
      }
      if (arrays.length === 1) return wrap(this.lower(arrays[0]!, inner));
      if (arrays.length > 1) return wrap(this.opaque(ctx, 'union of several array types'));
      return wrap(objectUnion(ctx));
    }
    if (arrays.length > 1) return wrap(this.opaque(ctx, 'union of several array types'));
    const key = ctx.named ?? this.anonKey(ctx, typeKey({ k: 'union', of: flat }));
    if (this.items.has(key)) return wrap({ k: 'item', key });
    const item: Item = { k: 'kinds', key, module: ctx.module, name: this.alloc(ctx.module, ctx.hint), origin: ctx.owner, variants: [] };
    if (ctx.named) item.def = ctx.named;
    if (ctx.loc) item.loc = ctx.loc;
    this.items.set(key, item);
    if (strings.length) item.variants.push({ kind: 'string', variant: 'Text', ty: stringsItem({ ...inner, hint: `${item.name}Text` }) });
    if (numbers.length) item.variants.push({ kind: 'number', variant: 'Number', ty: F64 });
    if (bools.length) item.variants.push({ kind: 'bool', variant: 'Bool', ty: BOOL });
    if (arrays.length) item.variants.push({ kind: 'array', variant: 'Items', ty: this.lower(arrays[0]!, { ...inner, hint: `${item.name}Items` }) });
    if (objects.length) item.variants.push({ kind: 'object', variant: 'Object', ty: objectUnion({ ...inner, hint: `${item.name}Object` }) });
    return wrap({ k: 'item', key });
  }

  /** A member every object alternative declares with distinct string literals. */
  private discriminate(objects: TypeRef[]): { tag: string; values: string[][] } | undefined {
    const shapes = objects.map((m) => variantsOf(m, this.defs) ?? []);
    if (shapes.some((s) => s.length === 0)) return undefined;
    const names = shapes[0]![0]!.fields.map((f) => f.name);
    const order = [...names.filter((n) => n === 'type'), ...names.filter((n) => n !== 'type')];
    for (const tag of order) {
      const values: string[][] = [];
      const all = new Set<string>();
      let ok = true;
      for (const variants of shapes) {
        const mine: string[] = [];
        for (const variant of variants) {
          const field = variant.fields.find((f) => f.name === tag);
          const lits = field && !field.optional ? this.literals(field.type) : undefined;
          if (!lits || lits.length === 0) {
            ok = false;
            break;
          }
          for (const v of lits) if (!mine.includes(v)) mine.push(v);
        }
        if (!ok) break;
        if (mine.some((v) => all.has(v))) {
          ok = false;
          break;
        }
        for (const v of mine) all.add(v);
        values.push(mine);
      }
      if (ok) return { tag, values };
    }
    return undefined;
  }

  /** Box the references that would make an item contain itself. */
  finish(): void {
    const state = new Map<string, 1 | 2>();
    const through = (r: R): void => {
      if (r.k === 'item') {
        if (!state.has(r.key)) visit(r.key);
      } else if (r.k !== 'prim') through(r.of);
    };
    const fix = (r: R): R => {
      if (r.k === 'nullable') return { k: 'nullable', of: fix(r.of) };
      if (isDirect(r)) {
        if (state.get(r.key) === 1) return { k: 'box', of: r };
        if (!state.has(r.key)) visit(r.key);
        return r;
      }
      if (r.k === 'vec' || r.k === 'map') through(r.of);
      return r;
    };
    const visit = (key: string): void => {
      const item = this.items.get(key);
      if (!item) return;
      state.set(key, 1);
      if (item.k === 'struct') for (const field of item.fields) field.ty = fix(field.ty);
      else if (item.k === 'tagged' || item.k === 'kinds') for (const variant of item.variants) variant.ty = fix(variant.ty);
      state.set(key, 2);
    };
    for (const key of [...this.items.keys()].sort()) if (!state.has(key)) visit(key);
  }

  path(r: R): string {
    switch (r.k) {
      case 'prim':
        return r.rust;
      case 'item': {
        const item = this.items.get(r.key)!;
        return `crate::types::${[...item.module, item.name].join('::')}`;
      }
      case 'vec':
        return `Vec<${this.path(r.of)}>`;
      case 'map':
        return `Map<${this.path(r.of)}>`;
      case 'nullable':
        return `Nullable<${this.path(r.of)}>`;
      case 'box':
        return `Box<${this.path(r.of)}>`;
    }
  }

  /** The struct an input type lowers to, looking through null and boxing. */
  structOf(r: R): (Item & { k: 'struct' }) | undefined {
    if (r.k === 'nullable' || r.k === 'box') return this.structOf(r.of);
    if (r.k !== 'item') return undefined;
    const item = this.items.get(r.key);
    return item?.k === 'struct' ? item : undefined;
  }

  render(item: Item): string {
    const where = item.loc ? ` (\`${item.loc.file}:${item.loc.line}\`)` : '';
    const head = `/// \`${item.origin.replace(/`/g, "'")}\`${where}\n#[derive(Debug, Clone, PartialEq)]\n`;
    const lines: string[] = [];
    if (item.k === 'struct') {
      const stored = item.fields.filter((f) => f.literal === undefined);
      const typeOf = (f: SField): string => (f.flag !== undefined ? 'bool' : f.optional ? `Option<${this.path(f.ty)}>` : this.path(f.ty));
      lines.push(`${head}pub struct ${item.name} {`);
      for (const f of stored) lines.push(`    pub ${f.rust}: ${typeOf(f)},`);
      lines.push('    /// Members no declaration names, kept as given.', '    pub extra: Map<Json>,', '}', '');
      const required = stored.filter((f) => !f.optional && f.flag === undefined);
      lines.push(`impl ${item.name} {`, `    /// Required members only; the rest start absent.`);
      lines.push(`    pub fn new(${required.map((f) => `${f.rust}: ${typeOf(f)}`).join(', ')}) -> ${item.name} {`);
      lines.push(`        ${item.name} { ${[...stored.map((f) => (f.flag !== undefined ? `${f.rust}: false` : f.optional ? `${f.rust}: None` : f.rust)), 'extra: Vec::new()'].join(', ')} }`, '    }', '}', '');
      lines.push(`impl Encode for ${item.name} {`, '    fn encode(&self) -> Json {', '        let mut m: Map<Json> = Vec::new();');
      for (const f of item.fields) {
        if (f.literal !== undefined) lines.push(`        m.push((${rs(f.wire)}.to_owned(), ${literalJson(f.literal)}));`);
        else if (f.flag !== undefined) lines.push(`        if self.${f.rust} { m.push((${rs(f.wire)}.to_owned(), ${literalJson(f.flag)})); }`);
        else lines.push(`        api::${f.optional ? 'put_opt' : 'put'}(&mut m, ${rs(f.wire)}, &self.${f.rust});`);
      }
      lines.push('        m.extend(self.extra.iter().cloned());', '        Json::Object(m)', '    }', '}', '');
      lines.push(`impl Decode for ${item.name} {`, '    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {', '        let members = api::object(value, cx)?;');
      item.fields.forEach((f, i) => lines.push(f.literal !== undefined || f.flag !== undefined ? `        let mut f${i} = false;` : `        let mut f${i} = None;`));
      lines.push('        let mut extra = Vec::new();', '        for (key, value) in members {', '            match key.as_str() {');
      item.fields.forEach((f, i) => {
        const lit = f.literal ?? f.flag;
        if (lit !== undefined) lines.push(`                ${rs(f.wire)} => { api::literal(cx, key, value, &${literalJson(lit)})?; f${i} = true; }`);
        else lines.push(`                ${rs(f.wire)} => f${i} = Some(api::member(cx, key, value)?),`);
      });
      lines.push('                _ => api::unknown(cx, key, value, &mut extra),', '            }', '        }');
      item.fields.forEach((f, i) => {
        if (f.literal !== undefined) lines.push(`        if !f${i} { return Err(cx.missing(${rs(f.wire)})); }`);
      });
      const init = item.fields
        .map((f, i) => (f.literal !== undefined ? undefined : f.flag !== undefined || f.optional ? `${f.rust}: f${i}` : `${f.rust}: api::require(cx, ${rs(f.wire)}, f${i})?`))
        .filter((x): x is string => x !== undefined);
      lines.push(`        Ok(${item.name} { ${[...init, 'extra'].join(', ')} })`, '    }', '}');
    } else if (item.k === 'strings') {
      lines.push(`${head}pub enum ${item.name} {`);
      for (const v of item.values) lines.push(`    ${v.variant},`);
      lines.push(`    /// A value the declaration does not list${item.open ? ', which it allows' : ''}.`, '    Unknown(String),', '}', '');
      lines.push(`impl ${item.name} {`, '    pub fn as_str(&self) -> &str {', '        match self {');
      for (const v of item.values) lines.push(`            Self::${v.variant} => ${rs(v.value)},`);
      lines.push('            Self::Unknown(value) => value,', '        }', '    }', '}', '');
      lines.push(`impl Encode for ${item.name} {`, '    fn encode(&self) -> Json {', '        Json::String(self.as_str().to_owned())', '    }', '}', '');
      lines.push(`impl Decode for ${item.name} {`, '    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {', '        let Json::String(text) = value else { return Err(cx.error("string", value)); };', '        Ok(match text.as_str() {');
      for (const v of item.values) lines.push(`            ${rs(v.value)} => Self::${v.variant},`);
      lines.push(item.open ? '            _ => Self::Unknown(text.clone()),' : '            _ => { cx.note(NoteKind::UnknownVariant, text); Self::Unknown(text.clone()) }', '        })', '    }', '}');
    } else if (item.k === 'tagged') {
      lines.push(`${head}pub enum ${item.name} {`);
      for (const v of item.variants) lines.push(`    ${v.variant}(${this.path(v.ty)}),`);
      lines.push(`    /// An object whose \`${item.tag}\` the declaration does not list, kept as given.`, '    Unknown(Json),', '}', '');
      lines.push(`impl Encode for ${item.name} {`, '    fn encode(&self) -> Json {', '        match self {');
      for (const v of item.variants) lines.push(`            Self::${v.variant}(value) => value.encode(),`);
      lines.push('            Self::Unknown(value) => value.clone(),', '        }', '    }', '}', '');
      lines.push(`impl Decode for ${item.name} {`, '    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {', `        match api::tag(value, ${rs(item.tag)}) {`);
      for (const v of item.variants) lines.push(`            ${v.values.map((x) => `Some(${rs(x)})`).join(' | ')} => Ok(Self::${v.variant}(Decode::decode(value, cx)?)),`);
      lines.push(`            other => { cx.note(NoteKind::UnknownVariant, other.unwrap_or("")); Ok(Self::Unknown(value.clone())) }`, '        }', '    }', '}');
    } else {
      const arm = { string: 'Json::String(_)', number: 'Json::Number(_)', bool: 'Json::Bool(_)', array: 'Json::Array(_)', object: 'Json::Object(_)' };
      lines.push(`${head}pub enum ${item.name} {`);
      for (const v of item.variants) lines.push(`    ${v.variant}(${this.path(v.ty)}),`);
      lines.push('    /// A JSON value of a kind the declaration does not allow, kept as given.', '    Other(Json),', '}', '');
      lines.push(`impl Encode for ${item.name} {`, '    fn encode(&self) -> Json {', '        match self {');
      for (const v of item.variants) lines.push(`            Self::${v.variant}(value) => value.encode(),`);
      lines.push('            Self::Other(value) => value.clone(),', '        }', '    }', '}', '');
      lines.push(`impl Decode for ${item.name} {`, '    fn decode(value: &Json, cx: &mut Cx) -> Result<Self, DecodeError> {', '        match value {');
      for (const v of item.variants) lines.push(`            ${arm[v.kind]} => Ok(Self::${v.variant}(Decode::decode(value, cx)?)),`);
      lines.push('            other => { cx.note(NoteKind::UnknownVariant, other.kind()); Ok(Self::Other(other.clone())) }', '        }', '    }', '}');
    }
    return `${lines.join('\n')}\n`;
  }
}

/** Write items grouped by module path as a tree of Rust files under `root`. */
export function moduleTree(root: string, header: string, entries: { module: string[]; name: string; text: string }[], files: Map<string, string>): void {
  interface Node {
    items: { name: string; text: string }[];
    children: Map<string, Node>;
  }
  const top: Node = { items: [], children: new Map() };
  for (const entry of entries) {
    let node = top;
    for (const part of entry.module) {
      let next = node.children.get(part);
      if (!next) {
        next = { items: [], children: new Map() };
        node.children.set(part, next);
      }
      node = next;
    }
    node.items.push({ name: entry.name, text: entry.text });
  }
  const write = (node: Node, path: string, isRoot: boolean): void => {
    const names = [...node.children.keys()].sort();
    const body = [header, ...names.map((n) => `pub mod ${n};`), names.length ? '' : undefined, ...node.items.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0)).map((i) => i.text)]
      .filter((x): x is string => x !== undefined)
      .join('\n');
    files.set(names.length || isRoot ? `${path}/mod.rs` : `${path}.rs`, body.endsWith('\n') ? body : `${body}\n`);
    for (const name of names) write(node.children.get(name)!, `${path}/${name.replace(/^r#/, '')}`, false);
  };
  write(top, root, true);
}
