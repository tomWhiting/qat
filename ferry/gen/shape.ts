// Object shapes of a declared type. Unions and intersections of object types
// are expanded to the alternative member sets a value may have.

import type { Def, Field, TypeRef } from './ir.ts';
import { typeKey } from './ir.ts';

export interface Variant {
  fields: Field[];
  index?: TypeRef;
}

const MAX_VARIANTS = 48;

function absent(t: TypeRef): boolean {
  return t.k === 'never' || t.k === 'undefined';
}

function mergeFields(into: Field[], from: Field[]): Field[] {
  const out = [...into];
  for (const field of from) {
    const at = out.findIndex((f) => f.name === field.name);
    if (at < 0) out.push(field);
    else if (absent(out[at]!.type) || !absent(field.type)) out[at] = field.optional && !out[at]!.optional && !absent(out[at]!.type) ? out[at]! : field;
  }
  return out;
}

/** The alternative object shapes of a type, or undefined when it is not made of objects. */
export function variantsOf(t: TypeRef, defs: Record<string, Def>, guard = 0): Variant[] | undefined {
  if (guard > 40) return undefined;
  switch (t.k) {
    case 'ref': {
      const def = defs[t.id];
      if (!def) return undefined;
      if (def.body.k === 'object') return [def.body.index ? { fields: def.body.fields, index: def.body.index } : { fields: def.body.fields }];
      if (def.body.k === 'class') return [{ fields: def.body.fields }];
      if (def.body.k === 'alias') return variantsOf(def.body.of, defs, guard + 1);
      return undefined;
    }
    case 'union': {
      const out: Variant[] = [];
      for (const member of t.of) {
        const inner = variantsOf(member, defs, guard + 1);
        if (!inner) return undefined;
        out.push(...inner);
        if (out.length > MAX_VARIANTS) return [{ fields: mergedFields(out) }];
      }
      return out;
    }
    case 'intersection': {
      let out: Variant[] = [{ fields: [] }];
      for (const member of t.of) {
        const inner = variantsOf(member, defs, guard + 1);
        if (!inner) return undefined;
        const next: Variant[] = [];
        for (const a of out) {
          for (const b of inner) {
            const merged: Variant = { fields: mergeFields(a.fields, b.fields) };
            const index = b.index ?? a.index;
            if (index) merged.index = index;
            next.push(merged);
          }
        }
        out = next.length > MAX_VARIANTS ? [{ fields: mergedFields(next) }] : next;
      }
      return out;
    }
    default:
      return undefined;
  }
}

/**
 * One member list covering every variant. A member is optional unless every
 * variant requires it, and its type is the union of the types it has.
 */
export function mergedFields(variants: Variant[]): Field[] {
  const order: string[] = [];
  const seen = new Map<string, { field: Field; types: TypeRef[]; required: number; present: number }>();
  for (const variant of variants) {
    for (const field of variant.fields) {
      if (absent(field.type)) {
        if (!seen.has(field.name)) {
          order.push(field.name);
          seen.set(field.name, { field, types: [], required: 0, present: 0 });
        }
        continue;
      }
      let entry = seen.get(field.name);
      if (!entry) {
        order.push(field.name);
        entry = { field, types: [], required: 0, present: 0 };
        seen.set(field.name, entry);
      }
      if (absent(entry.field.type)) entry.field = field;
      entry.present += 1;
      if (!field.optional) entry.required += 1;
      if (!entry.types.some((x) => typeKey(x) === typeKey(field.type))) entry.types.push(field.type);
    }
  }
  const out: Field[] = [];
  for (const name of order) {
    const entry = seen.get(name)!;
    if (entry.types.length === 0) continue;
    out.push({
      ...entry.field,
      optional: entry.required < variants.length,
      type: entry.types.length === 1 ? entry.types[0]! : joinTypes(entry.types),
    });
  }
  return out;
}

/** A union that keeps null apart, as the lowering does. */
export function joinTypes(types: TypeRef[]): TypeRef {
  const flat: TypeRef[] = [];
  let nullable = false;
  const push = (t: TypeRef): void => {
    if (t.k === 'union') t.of.forEach(push);
    else if (t.k === 'nullable') {
      nullable = true;
      push(t.of);
    } else if (t.k === 'null') nullable = true;
    else if (!flat.some((x) => typeKey(x) === typeKey(t))) flat.push(t);
  };
  types.forEach(push);
  const core: TypeRef = flat.length === 0 ? { k: 'null' } : flat.length === 1 ? flat[0]! : { k: 'union', of: flat };
  return nullable && core.k !== 'null' ? { k: 'nullable', of: core } : core;
}
