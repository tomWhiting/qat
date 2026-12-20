// Relate what the SDK does to what the specification declares. Operations
// are paired by the request actually observed, inputs by where they landed on
// the wire, and types by walking both descriptions together. Everything that
// differs is recorded; nothing is resolved in favour of either side here.

import type { DefJoin, Disagreement, DisagreementKind, FieldJoin, OpJoin, Pointer, Reconciled, SpecItem, SpecOp, SpecParam } from './contract.ts';
import type { Json } from './exemplar.ts';
import type { Def, Field, Inventory, Operation, TypeRef } from './ir.ts';
import { typeKey } from './ir.ts';
import type { Observations } from './observe.ts';
import type { RequestModel, Transfer } from './probe.ts';
import { type Leaf, type ResultModel, bodyAt } from './result.ts';
import { mergedFields, variantsOf } from './shape.ts';
import { SpecDoc, type View, isNode } from './spec.ts';

type Where = { def?: string; field?: string; op?: string };

interface Member {
  /** The member as written, before aliases are followed. */
  type: TypeRef;
  /** The member with aliases and null removed. */
  core: TypeRef;
  /** Name of the definition the member refers to, when it is a reference. */
  name?: string;
}

/** Property name to every position declaring it, for one or several object schemas read as one. */
interface ObjectSchema {
  pointer: Pointer;
  properties: Map<string, Pointer[]>;
  required: Set<string>;
  additional?: Pointer | boolean;
}

function normal(name: string): string {
  return name.replace(/[^A-Za-z0-9]/g, '').toLowerCase();
}

function sameJson(a: Json, b: Json): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

export function reconcile(spec: Buffer, inventory: Inventory, observations: Observations): Reconciled {
  const doc = new SpecDoc(spec);
  const defs = inventory.defs;
  const specOps = doc.ops();
  const items = doc.items();
  const itemAt = new Map<Pointer, SpecItem>();
  for (const item of items) itemAt.set(item.pointer, item);

  const joins = new Map<string, DefJoin>();
  const integerState = new Map<string, { seen: number; integer: number }>();
  const disagreements: Disagreement[] = [];
  const disagreementKeys = new Set<string>();
  const walked = new Set<string>();
  const sdkAdded = new Set<string>();

  // ---- bookkeeping -------------------------------------------------------

  const matchedOf = (where: Where, source?: string[]): NonNullable<SpecItem['matched']> => {
    const out: NonNullable<SpecItem['matched']> = {};
    if (where.def !== undefined) out.def = where.def;
    if (where.field !== undefined) out.field = where.field;
    if (where.op !== undefined) out.op = where.op;
    if (source) out.source = source;
    return out;
  };
  const mark = (pointer: Pointer, where: Where, source?: string[]): void => {
    const item = itemAt.get(pointer);
    if (item && !item.matched) item.matched = matchedOf(where, source);
  };
  const disagree = (kind: DisagreementKind, where: Where, pointer: Pointer | undefined, detail: string): void => {
    const key = `${kind}|${where.def ?? ''}|${where.field ?? ''}|${where.op ?? ''}|${pointer ?? ''}`;
    if (disagreementKeys.has(key)) return;
    disagreementKeys.add(key);
    const entry: Disagreement = { kind, detail };
    if (where.def !== undefined || where.field !== undefined || where.op !== undefined) entry.sdk = { ...where };
    if (pointer !== undefined) entry.spec = pointer;
    disagreements.push(entry);
  };
  const markView = (view: View, where: Where): void => {
    for (const pointer of view.trail) mark(pointer, where);
    for (const constraint of view.constraints) mark(constraint.pointer, where);
    for (const external of view.external) disagree('other', where, external.pointer, `reference ${external.ref} leaves the document and was not followed`);
  };
  const joinOf = (id: string): DefJoin => {
    let join = joins.get(id);
    if (!join) {
      join = { schemas: [], fields: {}, constraints: [] };
      joins.set(id, join);
    }
    return join;
  };
  const joinDef = (id: string, view: View): void => {
    const join = joinOf(id);
    if (!join.schemas.includes(view.pointer)) join.schemas.push(view.pointer);
    for (const constraint of view.constraints) if (!join.constraints.some((c) => c.pointer === constraint.pointer)) join.constraints.push(constraint);
  };

  /** Whether the numbers a schema admits are all integers, through arrays, maps and alternatives. */
  const integerLeaf = (view: View, depth = 0): boolean => {
    if (depth > 8) return false;
    if (view.variants) return view.variants.every((p) => integerLeaf(doc.view(p), depth + 1));
    if (view.kinds.length === 1 && view.kinds[0] === 'integer') return true;
    if (view.kinds.length === 1 && view.kinds[0] === 'array' && view.items !== undefined) return integerLeaf(doc.view(view.items), depth + 1);
    if (view.kinds.length === 1 && view.kinds[0] === 'object' && view.properties.size === 0 && typeof view.additional === 'string') return integerLeaf(doc.view(view.additional), depth + 1);
    return false;
  };
  const joinField = (owners: string[], field: string, pointer: Pointer, view: View): void => {
    for (const owner of owners) {
      const join = joinOf(owner);
      let entry: FieldJoin | undefined = join.fields[field];
      if (!entry) {
        entry = { spec: [], integer: false, constraints: [] };
        join.fields[field] = entry;
      }
      if (entry.spec.includes(pointer)) continue;
      entry.spec.push(pointer);
      for (const constraint of view.constraints) if (!entry.constraints.some((c) => c.pointer === constraint.pointer)) entry.constraints.push(constraint);
      const key = `${owner}\u0000${field}`;
      const state = integerState.get(key) ?? { seen: 0, integer: 0 };
      state.seen += 1;
      if (integerLeaf(view)) state.integer += 1;
      integerState.set(key, state);
      entry.integer = state.seen > 0 && state.integer === state.seen;
    }
  };

  // ---- SDK types ---------------------------------------------------------

  /** Follow aliases and remove null. TypeScript enums read as their literal values. */
  const peel = (t: TypeRef): { core: TypeRef; nullable: boolean; aliases: string[]; name?: string } => {
    let core = t;
    let nullable = false;
    const aliases: string[] = [];
    let name: string | undefined;
    for (let i = 0; i < 48; i += 1) {
      if (core.k === 'nullable') {
        nullable = true;
        core = core.of;
        continue;
      }
      if (core.k === 'null') {
        nullable = true;
        core = { k: 'never' };
        break;
      }
      if (core.k === 'ref') {
        const def: Def | undefined = defs[core.id];
        if (!def) break;
        name ??= def.name;
        if (def.body.k === 'alias') {
          if (aliases.includes(def.id)) break;
          aliases.push(def.id);
          core = def.body.of;
          continue;
        }
        if (def.body.k === 'enum') {
          aliases.push(def.id);
          const members: TypeRef[] = def.body.members.map((m) => ({ k: 'lit', v: m.value }));
          core = members.length === 1 ? members[0]! : { k: 'union', of: members };
        }
      }
      break;
    }
    const out: { core: TypeRef; nullable: boolean; aliases: string[]; name?: string } = { core, nullable, aliases };
    if (name !== undefined) out.name = name;
    return out;
  };

  const objectish = (t: TypeRef): boolean => variantsOf(t, defs) !== undefined;

  /** Members of a union with nested and aliased unions expanded. */
  const flatten = (t: TypeRef, into: Member[], state: { nullable: boolean }, depth = 0): void => {
    const peeled = peel(t);
    if (peeled.nullable) state.nullable = true;
    if (peeled.core.k === 'never') return;
    if (peeled.core.k === 'union' && depth < 24) {
      for (const member of peeled.core.of) flatten(member, into, state, depth + 1);
      return;
    }
    const member: Member = { type: t, core: peeled.core };
    if (peeled.name !== undefined) member.name = peeled.name;
    into.push(member);
  };

  const kindOf = (core: TypeRef): string => {
    switch (core.k) {
      case 'string':
      // A Date crosses the wire as the text toISOString writes.
      case 'date':
        return 'string';
      case 'number':
        return 'number';
      case 'boolean':
        return 'boolean';
      case 'lit':
        return typeof core.v === 'number' ? 'number' : typeof core.v;
      case 'array':
      case 'tuple':
        return 'array';
      case 'map':
        return 'object';
      case 'json':
        return 'any';
      case 'unsupported':
        return 'unsupported';
      default:
        return objectish(core) ? 'object' : 'other';
    }
  };
  const admits = (view: View, kind: string): boolean => {
    if (kind === 'any' || kind === 'unsupported' || kind === 'other') return true;
    if (view.kinds.length === 0) return true;
    if (kind === 'number') return view.kinds.includes('number') || view.kinds.includes('integer');
    return view.kinds.includes(kind);
  };

  /** Definitions that declare a member of an object-like type directly. */
  const ownersOf = (t: TypeRef, field: string, out: string[] = [], seen = new Set<string>(), depth = 0): string[] => {
    if (depth > 40) return out;
    if (t.k === 'nullable') return ownersOf(t.of, field, out, seen, depth + 1);
    if (t.k === 'union' || t.k === 'intersection') {
      for (const member of t.of) ownersOf(member, field, out, seen, depth + 1);
      return out;
    }
    if (t.k !== 'ref' || seen.has(t.id)) return out;
    seen.add(t.id);
    const def = defs[t.id];
    if (!def) return out;
    if (def.body.k === 'alias') return ownersOf(def.body.of, field, out, seen, depth + 1);
    if ((def.body.k === 'object' || def.body.k === 'class') && def.body.fields.some((f) => f.name === field) && !out.includes(def.id)) out.push(def.id);
    return out;
  };
  /** Object and class definitions an object-like type is made of. */
  const partsOf = (t: TypeRef, out: string[] = [], seen = new Set<string>(), depth = 0): string[] => {
    if (depth > 40) return out;
    if (t.k === 'nullable') return partsOf(t.of, out, seen, depth + 1);
    if (t.k === 'union' || t.k === 'intersection') {
      for (const member of t.of) partsOf(member, out, seen, depth + 1);
      return out;
    }
    if (t.k !== 'ref' || seen.has(t.id)) return out;
    seen.add(t.id);
    const def = defs[t.id];
    if (!def) return out;
    if (def.body.k === 'alias') return partsOf(def.body.of, out, seen, depth + 1);
    if (def.body.k === 'object' || def.body.k === 'class') out.push(def.id);
    return out;
  };
  const fieldsOf = (t: TypeRef): Field[] | undefined => {
    const variants = variantsOf(t.k === 'nullable' ? t.of : t, defs);
    return variants ? mergedFields(variants) : undefined;
  };
  const indexOf = (t: TypeRef): TypeRef | undefined => variantsOf(t.k === 'nullable' ? t.of : t, defs)?.find((v) => v.index)?.index;
  /** Normalised names an SDK member goes by: its own and those of the definitions it is made of. */
  const namesOf = (member: Member): string[] => {
    const out: string[] = [];
    const add = (name: string): void => {
      const base = normal(name.replace(/<.*$/, '').split('.').pop() ?? '');
      if (base && !out.includes(base)) out.push(base);
    };
    if (member.name !== undefined) add(member.name);
    for (const id of partsOf(member.type)) add(defs[id]!.name);
    return out;
  };
  /** Normalised name of the component schema a pointer names, when it names one. */
  const componentOf = (pointer: Pointer): string | undefined => {
    const segments = pointer.split('/');
    return segments.length === 4 && segments[1] === 'components' && segments[2] === 'schemas' ? normal(segments[3]!) : undefined;
  };
  /** Of several SDK object shapes facing one schema, those that carry the schema's name. */
  const named = (members: Member[], view: View): Member[] => {
    const name = componentOf(view.pointer);
    return name === undefined ? [] : members.filter((m) => namesOf(m).includes(name));
  };
  const show = (t: TypeRef): string => {
    const peeled = peel(t);
    if (peeled.name !== undefined) return peeled.name;
    if (t.k === 'lit') return JSON.stringify(t.v);
    if (t.k === 'array') return `Array<${show(t.of)}>`;
    const parts = partsOf(t).map((id) => defs[id]!.name).filter((name) => !name.startsWith('~'));
    return parts.length ? parts.join(t.k === 'union' ? ' | ' : ' & ') : t.k;
  };

  // ---- specification objects ---------------------------------------------

  const objectSchema = (views: View[], pointer: Pointer): ObjectSchema => {
    const out: ObjectSchema = { pointer, properties: new Map(), required: new Set() };
    views.forEach((view, i) => {
      for (const [name, at] of view.properties) {
        const list = out.properties.get(name);
        if (list) {
          if (!list.includes(at)) list.push(at);
        } else out.properties.set(name, [at]);
      }
      if (i === 0) for (const name of view.required) out.required.add(name);
      else for (const name of [...out.required]) if (!view.required.has(name)) out.required.delete(name);
      if (view.additional !== undefined && out.additional === undefined) out.additional = view.additional;
    });
    return out;
  };
  /** Alternatives of a schema with nested alternatives expanded. */
  const alternatives = (view: View, depth = 0): Pointer[] => {
    const out: Pointer[] = [];
    for (const pointer of view.variants ?? []) {
      const inner = doc.view(pointer);
      if (inner.variants && inner.properties.size === 0 && depth < 8) {
        for (const p of alternatives(inner, depth + 1)) if (!out.includes(p)) out.push(p);
      } else if (!out.includes(pointer)) out.push(pointer);
    }
    return out;
  };

  // ---- the walk ------------------------------------------------------------

  const viaKey = (via: Transfer | undefined): string => (via === undefined || via.k === 'same' ? '' : JSON.stringify(via));

  const walkObject = (t: TypeRef, schema: ObjectSchema, via: Transfer | undefined, where: Where): void => {
    const key = `object|${typeKey(t)}|${schema.pointer}|${[...schema.properties.values()].map((p) => p[0]).join(',')}|${viaKey(via)}`;
    if (walked.has(key)) return;
    walked.add(key);
    const fields = fieldsOf(t) ?? [];
    const parts = partsOf(t);
    const here: Where = parts.length ? { def: parts[0]! } : where;
    const mapping = via && via.k === 'object' ? via : undefined;
    const consumed = new Set<string>();
    if (mapping) for (const [name] of mapping.constants) consumed.add(name);
    if (schema.properties.size === 0 && schema.additional !== false && typeof schema.additional !== 'string') {
      if (fields.length) disagree('other', here, schema.pointer, `the specification leaves the object free-form; the SDK declares ${fields.length} member${fields.length === 1 ? '' : 's'}`);
      return;
    }
    if (fields.length === 0 && !indexOf(t) && schema.properties.size > 0) {
      disagree('other', here, schema.pointer, `the SDK type has no readable members here; ${schema.properties.size} specification propert${schema.properties.size === 1 ? 'y was' : 'ies were'} not compared`);
      return;
    }
    // A part with no members at all is a type the inventory could not read.
    const blank = parts.find((id) => {
      const body = defs[id]!.body;
      return (body.k === 'object' || body.k === 'class') && body.fields.length === 0 && body.unsupported.length === 0 && !(body.k === 'object' && body.index);
    });
    for (const field of fields) {
      let wire = field.name;
      let inner: Transfer | undefined;
      if (mapping) {
        const member = mapping.members.find((m) => m.from === field.name);
        if (!member) {
          // Observed as not transmitted under any name: nothing to compare.
          if (mapping.dropped.includes(field.name) || !mapping.rest) continue;
        } else {
          wire = member.wire;
          inner = member.via;
        }
      }
      const owners = ownersOf(t, field.name);
      if (owners.length && owners.every((owner) => sdkAdded.has(`${owner}\u0000${field.name}`))) continue;
      const owner = owners[0] ?? here.def ?? where.def;
      const fieldWhere: Where = { field: field.name };
      if (owner !== undefined) fieldWhere.def = owner;
      else if (where.op !== undefined) fieldWhere.op = where.op;
      const pointers = schema.properties.get(wire);
      if (!pointers) {
        if (typeof schema.additional === 'string') {
          walk(field.type, schema.additional, inner, fieldWhere, true);
          continue;
        }
        disagree('member-missing-in-spec', fieldWhere, schema.pointer, `SDK member ${field.name}${wire !== field.name ? ` (sent as ${wire})` : ''} is not a property of the schema`);
        continue;
      }
      consumed.add(wire);
      const required = schema.required.has(wire);
      if (field.optional === required) {
        disagree('optionality', fieldWhere, pointers[0], `${field.name} is ${field.optional ? 'optional' : 'required'} in the SDK and ${required ? 'required' : 'optional'} in the specification`);
      }
      for (const pointer of pointers) {
        const view = doc.view(pointer);
        if (owners.length) joinField(owners, field.name, pointer, view);
        walk(field.type, pointer, inner, fieldWhere, true);
      }
    }
    for (const [name, pointers] of schema.properties) {
      if (consumed.has(name)) continue;
      if (blank !== undefined) {
        disagree('other', here, schema.pointer, `part of the SDK type has no readable members (${defs[blank]!.name}); specification properties without a member elsewhere in the type were not compared`);
        break;
      }
      const held = mapping?.dropped.includes(name) ? `property ${name} has no counterpart: the SDK member named ${name} was observed not to carry it` : undefined;
      disagree('member-missing-in-sdk', here, pointers[0], held ?? `property ${name} has no member in ${parts.length ? (defs[parts[0]!]?.name ?? parts[0]!) : 'the SDK type'}`);
    }
    const index = indexOf(t);
    if (index && typeof schema.additional === 'string') walk(index, schema.additional, undefined, here, true);
  };

  const compareLiterals = (literals: Member[], open: boolean, view: View | undefined, pool: { value: Json; pointer: Pointer }[] | undefined, specOpen: boolean, where: Where, pointer: Pointer): void => {
    if (pool === undefined) {
      if (!open && literals.length && view && view.kinds.length) {
        disagree('other', where, pointer, `the SDK restricts the value to ${literals.length} literal${literals.length === 1 ? '' : 's'}; the specification admits any ${view.kinds.join(' or ')}`);
      }
      return;
    }
    for (const member of literals) {
      const value = (member.core as { v: Json }).v;
      const found = pool.find((l) => sameJson(l.value, value));
      if (found) mark(found.pointer, where);
      else if (!specOpen) disagree('literal-missing-in-spec', where, pointer, `SDK literal ${JSON.stringify(value)} is not among the specification's values`);
    }
    for (const literal of pool) {
      if (literals.some((m) => sameJson((m.core as { v: Json }).v, literal.value))) continue;
      disagree('literal-missing-in-sdk', where, literal.pointer, `specification value ${JSON.stringify(literal.value)} is not among the SDK's literals${open ? ' (the SDK type is open and accepts it)' : ''}`);
    }
  };

  /** Compare members of an SDK type with one schema that has no alternatives. */
  const single = (members: Member[], view: View, via: Transfer | undefined, where: Where): void => {
    const literals = members.filter((m) => m.core.k === 'lit');
    const plain = members.filter((m) => m.core.k === 'string' || m.core.k === 'number' || m.core.k === 'boolean');
    const others = members.filter((m) => m.core.k !== 'lit' && !plain.includes(m));
    if (members.some((m) => m.core.k === 'json')) return;
    for (const kind of ['string', 'number', 'boolean']) {
      const mine = literals.filter((m) => kindOf(m.core) === kind);
      if (!mine.length) continue;
      const open = plain.some((m) => kindOf(m.core) === kind);
      if (!admits(view, kind)) {
        const values = mine.map((m) => JSON.stringify((m.core as { v: Json }).v)).join(', ');
        disagree(members.length > mine.length ? 'variant-missing-in-spec' : 'type', where, view.pointer, `the SDK has ${kind} ${values}; the specification has ${view.kinds.join(' or ')}`);
      } else compareLiterals(mine, open, view, view.literals?.filter((l) => typeof l.value === kind), false, where, view.pointer);
    }
    for (const member of plain) {
      const kind = kindOf(member.core);
      if (!admits(view, kind)) {
        disagree(members.length > 1 ? 'variant-missing-in-spec' : 'type', where, view.pointer, `the SDK has ${kind}; the specification has ${view.kinds.join(' or ')}`);
      } else if (view.literals && !literals.length && view.literals.some((l) => typeof l.value === (kind === 'number' ? 'number' : kind))) {
        disagree('other', where, view.pointer, `the specification restricts the value to ${view.literals.length} literal${view.literals.length === 1 ? '' : 's'}; the SDK accepts any ${kind}`);
      }
    }
    for (const member of others) {
      const kind = kindOf(member.core);
      if (kind === 'unsupported' || kind === 'other' || kind === 'any') continue;
      if (!admits(view, kind)) {
        disagree(members.length > 1 ? 'variant-missing-in-spec' : 'type', where, view.pointer, `the SDK has ${show(member.type)} (${kind}); the specification has ${view.kinds.join(' or ')}`);
        continue;
      }
      descend(member, view, via, where);
    }
  };

  /** Walk into the structure of one SDK member against a schema of the same kind. */
  const descend = (member: Member, view: View, via: Transfer | undefined, where: Where): void => {
    const core = member.core;
    if (core.k === 'array') {
      if (view.items !== undefined) walk(core.of, view.items, via && via.k === 'array' ? via.of : undefined, where, true);
      return;
    }
    if (core.k === 'tuple') {
      core.of.forEach((item, i) => {
        const at = view.prefixItems?.[i] ?? view.items;
        if (at !== undefined) walk(item, at, undefined, where, true);
      });
      return;
    }
    if (core.k === 'map') {
      if (typeof view.additional === 'string') walk(core.of, view.additional, undefined, where, true);
      else if (view.properties.size > 0) disagree('other', where, view.pointer, 'the SDK types a free-form map; the specification declares properties');
      return;
    }
    if (objectish(core)) {
      for (const id of partsOf(member.type)) joinDef(id, view);
      walkObject(member.type, objectSchema([view], view.pointer), via, where);
    }
  };

  /** Literal values a schema alternative carries for a discriminating property. */
  const specTags = (view: View, variant: View, property: string | undefined): string[] => {
    const out: string[] = [];
    if (view.discriminator) {
      for (const key of Object.keys(view.discriminator.mapping)) if (view.discriminator.mapping[key] === variant.pointer) out.push(key);
    }
    if (property !== undefined) {
      const at = variant.properties.get(property);
      if (at !== undefined) for (const literal of doc.view(at).literals ?? []) if (typeof literal.value === 'string' && !out.includes(literal.value)) out.push(literal.value);
    }
    return out;
  };
  const sdkTags = (member: Member, property: string): string[] => {
    const out: string[] = [];
    for (const variant of variantsOf(member.type, defs) ?? []) {
      const field = variant.fields.find((f) => f.name === property);
      if (!field) continue;
      const list: Member[] = [];
      flatten(field.type, list, { nullable: false });
      for (const m of list) if (m.core.k === 'lit' && typeof m.core.v === 'string' && !out.includes(m.core.v)) out.push(m.core.v);
    }
    return out;
  };

  /** Pair members of an SDK type with the alternatives of a schema. */
  const pair = (members: Member[], view: View, via: Transfer | undefined, where: Where): void => {
    const pointers = alternatives(view);
    const specs = pointers.map((pointer) => ({ pointer, view: doc.view(pointer), paired: false }));
    const sdk = members.map((member) => ({ member, kind: kindOf(member.core), paired: false }));
    const go = (m: (typeof sdk)[number], s: (typeof specs)[number]): void => {
      m.paired = true;
      s.paired = true;
      walk(m.member.type, s.pointer, via, where, false);
    };

    // By discriminating literal.
    let property = view.discriminator?.propertyName;
    const objectSpecs = specs.filter((s) => s.view.kinds.includes('object') || s.view.properties.size > 0);
    if (property === undefined && objectSpecs.length > 1) {
      const names = ['type', ...objectSpecs[0]!.view.properties.keys()];
      property = names.find((name) => objectSpecs.every((s) => {
        const at = s.view.properties.get(name);
        return at !== undefined && (doc.view(at).literals?.length ?? 0) > 0;
      }));
    }
    if (property !== undefined || view.discriminator) {
      const tagged = objectSpecs.map((s) => ({ s, tags: specTags(view, s.view, property) }));
      for (const m of sdk) {
        if (m.kind !== 'object') continue;
        const tags = sdkTags(m.member, property ?? 'type');
        if (!tags.length) continue;
        for (const { s, tags: theirs } of tagged) if (theirs.some((tag) => tags.includes(tag))) go(m, s);
      }
    }
    // By name.
    for (const m of sdk) {
      if (m.paired) continue;
      const mine = namesOf(m.member);
      if (!mine.length) continue;
      for (const s of specs) {
        if (s.paired) continue;
        const name = componentOf(s.view.pointer);
        if (name !== undefined && mine.includes(name)) {
          go(m, s);
          break;
        }
      }
    }
    // Literals and plain scalars.
    const literals = sdk.filter((m) => m.member.core.k === 'lit');
    for (const kind of ['string', 'number', 'boolean']) {
      const mine = literals.filter((m) => m.kind === kind);
      const plain = sdk.filter((m) => m.kind === kind && m.member.core.k !== 'lit');
      const theirs = specs.filter((s) => !s.paired && s.view.properties.size === 0 && s.view.kinds.length > 0 && s.view.kinds.every((k) => (kind === 'number' ? k === 'number' || k === 'integer' : k === kind)));
      if (!mine.length && !plain.length) continue;
      if (!theirs.length) continue;
      const pool = theirs.flatMap((s) => s.view.literals ?? []);
      const specOpen = theirs.some((s) => !s.view.literals);
      for (const s of theirs) {
        s.paired = true;
        markView(s.view, where);
      }
      for (const m of [...mine, ...plain]) m.paired = true;
      if (mine.length) compareLiterals(mine.map((m) => m.member), plain.length > 0, undefined, pool.length ? pool : specOpen ? undefined : [], specOpen, where, view.pointer);
      else if (pool.length && !specOpen) disagree('other', where, view.pointer, `the specification restricts the value to ${pool.length} literal${pool.length === 1 ? '' : 's'}; the SDK accepts any ${kind}`);
    }
    // By kind, where that is unambiguous.
    for (const kind of ['array', 'object']) {
      const mine = sdk.filter((m) => !m.paired && m.kind === kind);
      const theirs = specs.filter((s) => !s.paired && (s.view.kinds.includes(kind) || (kind === 'object' && s.view.properties.size > 0)));
      if (!mine.length || !theirs.length) continue;
      if (mine.length === 1 && theirs.length === 1) go(mine[0]!, theirs[0]!);
      else if (kind === 'object' && mine.length === 1) {
        // One SDK object for several alternatives: read the alternatives as one object.
        const m = mine[0]!;
        m.paired = true;
        for (const s of theirs) {
          s.paired = true;
          markView(s.view, where);
          for (const id of partsOf(m.member.type)) joinDef(id, s.view);
        }
        walkObject(m.member.type, objectSchema(theirs.map((s) => s.view), view.pointer), via, where);
      } else if (kind === 'object' && theirs.length === 1) {
        const s = theirs[0]!;
        s.paired = true;
        markView(s.view, where);
        const merged: TypeRef = { k: 'union', of: mine.map((m) => m.member.type) };
        for (const m of mine) {
          m.paired = true;
          for (const id of partsOf(m.member.type)) joinDef(id, s.view);
        }
        walkObject(merged, objectSchema([s.view], s.view.pointer), via, where);
      }
    }
    const sdkAny = sdk.some((m) => m.kind === 'any');
    const specAny = specs.some((s) => s.view.kinds.length === 0 && s.view.properties.size === 0 && !s.view.literals);
    for (const m of sdk) {
      if (m.paired || m.kind === 'any' || m.kind === 'unsupported' || m.kind === 'other' || specAny) continue;
      disagree('variant-missing-in-spec', where, view.pointer, `SDK alternative ${show(m.member.type)} has no counterpart among the specification's alternatives`);
    }
    for (const s of specs) {
      if (s.paired || sdkAny) continue;
      if (s.view.kinds.length === 0 && s.view.properties.size === 0 && !s.view.literals) continue;
      const name = componentOf(s.view.pointer) !== undefined ? s.view.pointer.split('/')[3]! : s.view.kinds.join(' or ') || 'schema';
      disagree('variant-missing-in-sdk', where, s.pointer, `specification alternative ${name} has no counterpart in the SDK type`);
    }
  };

  function walk(t: TypeRef, pointer: Pointer, via: Transfer | undefined, where: Where, checkNull: boolean): void {
    const key = `${typeKey(t)}|${pointer}|${viaKey(via)}`;
    if (walked.has(key)) return;
    walked.add(key);
    const view = doc.view(pointer);
    markView(view, where);
    const peeled = peel(t);
    for (const id of peeled.aliases) joinDef(id, view);
    const core = peeled.core;
    if (core.k === 'json' || core.k === 'unsupported' || core.k === 'undefined') return;
    const members: Member[] = [];
    const state = { nullable: peeled.nullable };
    flatten(t, members, state);
    if (checkNull && state.nullable !== view.nullable) {
      disagree('nullability', where, pointer, `${state.nullable ? 'the SDK admits null and the specification does not' : 'the specification admits null and the SDK does not'}`);
    }
    if (!members.length) return;
    if (view.variants) {
      pair(members, view, via, where);
      return;
    }
    if (members.length > 1 && members.every((m) => objectish(m.core))) {
      // Several SDK object shapes against one schema: read the shapes as one object.
      if (!admits(view, 'object')) {
        disagree('type', where, view.pointer, `the SDK has an object; the specification has ${view.kinds.join(' or ')}`);
        return;
      }
      const same = named(members, view);
      if (same.length) {
        // The shapes carrying the schema's name are the schema; the others have no counterpart.
        for (const member of members) {
          if (same.includes(member)) walk(member.type, pointer, via, where, false);
          else disagree('variant-missing-in-spec', where, view.pointer, `SDK alternative ${show(member.type)} has no counterpart: the specification declares one schema here`);
        }
        return;
      }
      for (const id of partsOf(t)) joinDef(id, view);
      walkObject(t, objectSchema([view], view.pointer), via, where);
      return;
    }
    single(members, view, via, where);
  }

  // ---- operations ----------------------------------------------------------

  const serverPrefixes: string[] = [''];
  const servers: string[] = [];
  if (Array.isArray(doc.root['servers'])) {
    for (const server of doc.root['servers']) {
      if (!isNode(server) || typeof server['url'] !== 'string') continue;
      servers.push(server['url']);
      const path = server['url'].replace(/^[a-z][a-z0-9+.-]*:\/\/[^/]*/i, '').replace(/\/+$/, '');
      if (path && !serverPrefixes.includes(path)) serverPrefixes.push(path);
    }
  }

  interface Shaped {
    op: SpecOp;
    template: string;
    names: string[];
    suffix: [string, string][];
  }
  const shaped: Shaped[] = specOps.map((op) => {
    const mark = op.path.indexOf('?');
    const bare = mark < 0 ? op.path : op.path.slice(0, mark);
    return {
      op,
      template: bare.replace(/\{[^}]*\}/g, '{}'),
      names: [...bare.matchAll(/\{([^}]*)\}/g)].map((m) => m[1]!),
      suffix: mark < 0 ? [] : [...new URLSearchParams(op.path.slice(mark + 1)).entries()],
    };
  });
  const byTemplate = new Map<string, Shaped[]>();
  for (const entry of shaped) {
    for (const prefix of serverPrefixes) {
      const key = `${prefix}${entry.template}`;
      const list = byTemplate.get(key);
      if (list) list.push(entry);
      else byTemplate.set(key, [entry]);
    }
  }

  /** Header and query names a request was seen to carry, constant or fed by an input. */
  const carriedBy = (request: RequestModel): string[] => {
    const out: string[] = [];
    const add = (name: string): void => {
      if (!out.includes(name)) out.push(name);
    };
    for (const [name] of request.baseHeaders) add(`header:${name.toLowerCase()}`);
    for (const [name] of request.constQuery) add(`query:${name}`);
    for (const binding of request.bindings) {
      if (binding.status !== 'bound') continue;
      for (const placement of binding.placements) {
        if (placement.at === 'header') add(`header:${placement.name.toLowerCase()}`);
        else if (placement.at === 'query') add(`query:${placement.name}`);
      }
      for (const effect of binding.effects) if (/^(header|query):/.test(effect.slot)) add(effect.slot.startsWith('header:') ? effect.slot.toLowerCase() : effect.slot);
    }
    return out;
  };

  /** The element type of a list sent as repeated or joined values. */
  const elements = (t: TypeRef, depth = 0): TypeRef => {
    const peeled = peel(t);
    if (depth > 8) return t;
    if (peeled.core.k === 'array') return peeled.core.of;
    if (peeled.core.k === 'union') return { k: 'union', of: peeled.core.of.map((m) => elements(m, depth + 1)) };
    return peeled.core;
  };

  /** The JSON schema of the lowest success response, with the response declaring it. */
  const successOf = (spec: SpecOp): { response?: SpecOp['responses'][number]; json?: Pointer; media: string[] } => {
    const numeric = spec.responses.filter((r) => /^2\d\d$/.test(r.status)).sort((a, b) => Number(a.status) - Number(b.status));
    const response = numeric[0] ?? spec.responses.find((r) => /^2xx$/i.test(r.status)) ?? spec.responses.find((r) => r.status === 'default');
    if (!response) return { media: [] };
    const media = Object.keys(response.content);
    const found = media.find((m) => m.split(';')[0]!.trim() === 'application/json') ?? media.find((m) => /json/i.test(m) && !/jsonl|ndjson/i.test(m));
    const out: { response?: SpecOp['responses'][number]; json?: Pointer; media: string[] } = { response, media };
    if (found !== undefined && response.content[found] !== '') out.json = response.content[found]!;
    return out;
  };
  /** Names of a result type and of the types its members hold. */
  const resultNames = (t: TypeRef): string[] => {
    const out: string[] = [];
    const add = (type: TypeRef): void => {
      const members: Member[] = [];
      flatten(type, members, { nullable: false });
      for (const member of members) for (const name of namesOf(member)) if (!out.includes(name)) out.push(name);
    };
    add(t);
    for (const field of fieldsOf(t) ?? []) add(elements(field.type));
    return out;
  };
  /** Names of the component schemas a schema is, or holds one level down. */
  const schemaNames = (pointer: Pointer): string[] => {
    const out: string[] = [];
    const add = (view: View): void => {
      for (const at of [view.pointer, ...alternatives(view).map((p) => doc.view(p).pointer)]) {
        const name = componentOf(at);
        if (name !== undefined && !out.includes(name)) out.push(name);
      }
    };
    const view = doc.view(pointer);
    add(view);
    for (const shape of [view, ...alternatives(view).map((p) => doc.view(p))]) {
      for (const [, at] of shape.properties) {
        const inner = doc.view(at);
        add(inner.items !== undefined ? doc.view(inner.items) : inner);
      }
    }
    return out;
  };

  const ops: Record<string, OpJoin> = {};
  const matchedSpec = new Set<string>();

  const sourceType = (op: Operation, source: string[]): { type?: TypeRef; where: Where; owners: string[]; field?: Field } => {
    const param = op.params[Number(source[0])];
    if (!param) return { where: { op: op.id }, owners: [] };
    if (source.length === 1) return { type: param.type, where: { op: op.id }, owners: [] };
    const field = fieldsOf(param.type)?.find((f) => f.name === source[1]);
    const owners = ownersOf(param.type, source[1]!);
    const where: Where = owners.length ? { def: owners[0]!, field: source[1]! } : { op: op.id, field: source.join('.') };
    const out: { type?: TypeRef; where: Where; owners: string[]; field?: Field } = { where, owners };
    if (field) {
      out.type = field.type;
      out.field = field;
    }
    return out;
  };

  const relate = (op: Operation, request: RequestModel, entry: Shaped, join: OpJoin): void => {
    const spec = entry.op;
    const fed = new Set<Pointer>();
    const feed = (param: SpecParam, source: string[], walkType: boolean, list = false): void => {
      fed.add(param.pointer);
      join.params.push({ source, pointer: param.pointer });
      const from = sourceType(op, source);
      mark(param.pointer, { op: op.id }, source);
      if (param.schema === undefined) return;
      const view = doc.view(param.schema);
      if (from.owners.length && source.length > 1) joinField(from.owners, source[1]!, param.schema, view);
      if (walkType && from.type) walk(list && !view.kinds.includes('array') ? elements(from.type) : from.type, param.schema, undefined, from.where, false);
      else markView(view, from.where);
    };
    const missing = (source: string[], what: string): void => {
      disagree('parameter-missing-in-spec', { op: op.id, field: source.join('.') }, spec.pointer, what);
    };

    // Path inputs pair with template names by position.
    let position = 0;
    for (const part of request.path) {
      if ('lit' in part) continue;
      const name = entry.names[position];
      position += 1;
      if (name === undefined) continue;
      const param = spec.params.find((p) => p.in === 'path' && p.name === name);
      if (param) feed(param, part.source, true);
      else missing(part.source, `the path names {${name}} but declares no parameter for it`);
    }

    const bodyKeys: { source: string[]; key: string; via: Transfer; optional: boolean }[] = [];
    const bodyRoots: { source: string[]; via: Transfer }[] = [];
    for (const binding of request.bindings) {
      if (binding.status !== 'bound') continue;
      for (const placement of binding.placements) {
        if (placement.at === 'query') {
          const param = spec.params.find((p) => p.in === 'query' && (p.name === placement.name || p.name === `${placement.name}[]`));
          if (param) feed(param, binding.source, true, placement.style !== 'scalar');
          else missing(binding.source, `the SDK sends query parameter ${placement.name}; the operation declares none by that name`);
        } else if (placement.at === 'header') {
          const param = spec.params.find((p) => p.in === 'header' && p.name.toLowerCase() === placement.name.toLowerCase());
          if (param) feed(param, binding.source, placement.prefix === '' && placement.suffix === '', placement.join !== undefined);
          else missing(binding.source, `the SDK sends header ${placement.name}; the operation declares none by that name`);
        } else if (placement.at === 'body') bodyKeys.push({ source: binding.source, key: placement.key, via: placement.via, optional: binding.optional });
        else if (placement.at === 'body-root') bodyRoots.push({ source: binding.source, via: placement.via });
      }
      // An input that changes a header or query value without being copied
      // into it still feeds the parameter declared for that name.
      for (const effect of binding.effects) {
        const slot = /^(header|query):(.*)$/.exec(effect.slot);
        if (!slot) continue;
        const param = spec.params.find((p) => p.in === slot[1] && (slot[1] === 'header' ? p.name.toLowerCase() === slot[2]!.toLowerCase() : p.name === slot[2]));
        if (param && !fed.has(param.pointer)) feed(param, binding.source, true, true);
      }
    }

    // Declared parameters nothing feeds.
    const baseline = new Set(request.baseHeaders.map(([name]) => name.toLowerCase()));
    for (const param of spec.params) {
      if (fed.has(param.pointer)) continue;
      if (param.in === 'header' && baseline.has(param.name.toLowerCase())) {
        mark(param.pointer, { op: op.id });
        if (param.schema !== undefined) markView(doc.view(param.schema), { op: op.id });
        continue;
      }
      if (param.in === 'query' && request.constQuery.some(([name]) => name === param.name)) {
        mark(param.pointer, { op: op.id });
        if (param.schema !== undefined) markView(doc.view(param.schema), { op: op.id });
        continue;
      }
      const named = request.bindings.find((b) => b.source[b.source.length - 1] === param.name && b.status !== 'bound');
      disagree(
        'parameter-missing-in-sdk',
        { op: op.id },
        param.pointer,
        `${param.required ? 'required' : 'optional'} ${param.in} parameter ${param.name} is fed by no SDK input${named ? ` (an input named ${param.name} exists; its probe ended ${named.status})` : ''}`,
      );
    }

    // Body.
    if (!spec.body) {
      if (request.bodyKind !== 'none' || bodyKeys.length) disagree('other', { op: op.id }, spec.pointer, 'the SDK sends a request body; the operation declares none');
      return;
    }
    mark(spec.body.pointer, { op: op.id });
    const media = Object.keys(spec.body.content);
    const json = media.find((m) => m.split(';')[0]!.trim() === 'application/json') ?? media.find((m) => /json/i.test(m));
    if (request.bodyKind !== 'json' || json === undefined || spec.body.content[json] === '') {
      if (request.bodyKind === 'none' && spec.body.required) disagree('other', { op: op.id }, spec.body.pointer, 'the operation requires a request body; the SDK sent none with required inputs only');
      return;
    }
    const pointer = spec.body.content[json]!;
    const view = doc.view(pointer);
    markView(view, { op: op.id });
    for (const root of bodyRoots) {
      const from = sourceType(op, root.source);
      if (from.type) walk(from.type, pointer, root.via, { op: op.id }, false);
    }
    if (!bodyKeys.length) return;
    const shapes = view.variants ? alternatives(view).map((p) => doc.view(p)) : [view];
    const schema = objectSchema(shapes, view.pointer);
    const consumed = new Set<string>(request.constBody.map(([name]) => name));
    for (const item of bodyKeys) {
      consumed.add(item.key);
      const from = sourceType(op, item.source);
      const pointers = schema.properties.get(item.key);
      if (!pointers) {
        if (item.source.length === 1) {
          if (typeof schema.additional === 'string' && from.type) walk(from.type, schema.additional, item.via, from.where, true);
          else disagree('member-missing-in-spec', from.where, schema.pointer, `argument ${item.source[0]} is sent as body member ${item.key}, which the request schema does not declare`);
        }
        continue;
      }
      for (const at of pointers) {
        join.params.push({ source: item.source, pointer: at });
        mark(at, from.where, item.source);
        if (item.source.length !== 1) continue;
        // A whole argument placed at one member.
        if (from.type) walk(from.type, at, item.via, from.where, true);
      }
      if (item.source.length === 1) {
        const required = schema.required.has(item.key);
        if (item.optional === required) disagree('optionality', from.where, pointers[0], `${item.key} is ${item.optional ? 'optional' : 'required'} in the SDK and ${required ? 'required' : 'optional'} in the specification`);
      }
    }
    // An argument whose members are placed in the body is walked whole, under
    // the member-to-wire mapping that was observed.
    const args = [...new Set(bodyKeys.filter((k) => k.source.length === 2).map((k) => k.source[0]!))];
    for (const arg of args) {
      const param = op.params[Number(arg)];
      if (!param) continue;
      const transfer: Transfer = { k: 'object', members: [], dropped: [], constants: [], rest: true };
      for (const item of bodyKeys) if (item.source.length === 2 && item.source[0] === arg) transfer.members.push({ wire: item.key, from: item.source[1]!, via: item.via });
      for (const binding of request.bindings) {
        if (binding.source.length !== 2 || binding.source[0] !== arg) continue;
        if (transfer.members.some((m) => m.from === binding.source[1])) continue;
        // Bound elsewhere, or seen to change nothing: not part of the body.
        if (binding.status === 'bound' || binding.status === 'none') transfer.dropped.push(binding.source[1]!);
      }
      for (const name of consumed) if (!transfer.members.some((m) => m.wire === name)) transfer.constants.push([name, null]);
      walk(param.type, pointer, transfer, { op: op.id }, false);
    }
    if (!args.length) {
      for (const [name, pointers] of schema.properties) {
        if (!consumed.has(name)) disagree('member-missing-in-sdk', { op: op.id }, pointers[0], `request property ${name} is fed by no SDK input`);
      }
    }
  };

  const streamItem = (t: TypeRef, depth = 0): TypeRef | undefined => {
    if (depth > 16) return undefined;
    if (t.k === 'intersection' || t.k === 'union') {
      for (const part of t.of) {
        const found = streamItem(part, depth + 1);
        if (found) return found;
      }
      return undefined;
    }
    if (t.k === 'nullable') return streamItem(t.of, depth + 1);
    if (t.k !== 'ref') return undefined;
    const def = defs[t.id];
    if (def?.body.k === 'class') return def.body.stream;
    if (def?.body.k === 'alias') return streamItem(def.body.of, depth + 1);
    return undefined;
  };

  const bodyDerived = (leaf: Leaf, depth = 0): boolean => {
    if (leaf.src === 'body') return true;
    if (depth > 12) return false;
    if (leaf.src === 'array') return leaf.items.some((item) => bodyDerived(item, depth + 1));
    if (leaf.src === 'object') return leaf.fields.some(([, inner]) => bodyDerived(inner, depth + 1));
    return false;
  };

  const relateResult = (op: Operation, result: ResultModel, spec: SpecOp): void => {
    const where: Where = { op: op.id };
    const found = successOf(spec);
    const success = found.response;
    for (const row of result.rows) {
      if (row.status < 400 || row.outcome === 'stalled') continue;
      const declared = spec.responses.find((r) => r.status === String(row.status));
      if (declared) mark(declared.pointer, where);
    }
    if (!success) {
      disagree('other', where, spec.pointer, 'the operation declares no success response');
      return;
    }
    mark(success.pointer, where);
    const media = found.media;
    const pick = (test: (m: string) => boolean): Pointer | undefined => {
      const at = media.find(test);
      return at !== undefined && success.content[at] !== '' ? success.content[at] : undefined;
    };
    const json = found.json;
    const ok = result.rows.find((r) => r.case === 'ok');
    if (result.kind === 'json') {
      if (json !== undefined) walk(result.wire, json, undefined, where, false);
      else if (media.length) disagree('other', where, success.pointer, `the SDK decodes JSON; the success response declares ${media.join(', ')}`);
      return;
    }
    if (result.kind === 'stream') {
      const item = streamItem(result.wire) ?? streamItem(op.awaited);
      const target = result.stream?.framing === 'jsonl' ? pick((m) => /jsonl|ndjson/i.test(m)) : pick((m) => m.split(';')[0]!.trim() === 'text/event-stream');
      if (item && target !== undefined) walk(item, target, undefined, where, false);
      else if (!media.some((m) => /event-stream|jsonl|ndjson/i.test(m))) {
        disagree('other', where, success.pointer, `the SDK returns a stream; the success response declares ${media.join(', ') || 'no content'}`);
      }
      return;
    }
    if (result.kind === 'shaped' && ok && json !== undefined) {
      const path = bodyAt(ok.shape);
      if (path && path.length) {
        // An envelope: the body is one member of the result.
        let current: TypeRef | undefined = result.wire;
        for (const segment of path) {
          const field: Field | undefined = current ? fieldsOf(current)?.find((f) => f.name === segment) : undefined;
          current = field?.type;
        }
        const core = current ? peel(current).core : undefined;
        if (current && core && core.k !== 'json' && core.k !== 'unsupported' && core.k !== 'undefined' && core.k !== 'never') {
          walk(current.k === 'nullable' ? current.of : current, json, undefined, where, false);
          return;
        }
      }
      if (ok.shape.src === 'object' && objectish(result.wire)) {
        // Members copied from the body one by one. The sample shows one
        // alternative of the result, so members it does not show are read
        // under their own names; the ones the SDK sets itself are left out.
        const transfer: Transfer = { k: 'object', members: [], dropped: [], constants: [], rest: true };
        const top = doc.view(json);
        const declared = new Set<string>();
        for (const shape of [top, ...alternatives(top).map((p) => doc.view(p))]) for (const name of shape.properties.keys()) declared.add(name);
        for (const [name, leaf] of ok.shape.fields) {
          const direct = leaf.src === 'body' && /^\/[^/]+$/.test(leaf.pointer) ? leaf.pointer.slice(1).replace(/~1/g, '/').replace(/~0/g, '~') : undefined;
          if (direct !== undefined) {
            if (direct !== name) transfer.members.push({ wire: direct, from: name, via: { k: 'same' } });
          } else if (leaf.src === 'body') transfer.dropped.push(name);
          else if (!((leaf.src === 'array' || leaf.src === 'object') && (bodyDerived(leaf) || declared.has(name)))) transfer.dropped.push(name);
        }
        for (const [name] of result.extras) if (!transfer.dropped.includes(name)) transfer.dropped.push(name);
        const plain = transfer.members.length === 0 && transfer.dropped.length === 0;
        walk(result.wire, json, plain ? undefined : transfer, where, false);
      }
    }
  };

  // Members a definition holds that the SDK was seen to set itself are not
  // part of any body, in whichever result the definition appears.
  for (const op of inventory.operations) {
    const result = observations.results[op.id];
    if (!result) continue;
    for (const [name] of result.extras) for (const owner of ownersOf(op.awaited, name)) sdkAdded.add(`${owner}\u0000${name}`);
  }

  for (const op of inventory.operations) {
    const probe = observations.ops[op.id];
    if (!probe || probe.status !== 'wire' || !probe.request) continue;
    const request = probe.request;
    const join: OpJoin = { candidates: [], params: [] };
    ops[op.id] = join;
    const template = request.path.map((part) => ('lit' in part ? part.lit : '{}')).join('');
    const shapes = byTemplate.get(template) ?? [];
    const sameMethod = shapes.filter((s) => s.op.method === request.method.toUpperCase());
    join.candidates = sameMethod.map((s) => s.op.id);
    if (!sameMethod.length) {
      if (shapes.length) {
        join.why = `the specification has ${template} only for ${[...new Set(shapes.map((s) => s.op.method))].join(', ')}; the SDK sent ${request.method}`;
        disagree('method', { op: op.id }, shapes[0]!.op.pointer, join.why);
      } else join.why = `no specification path has the shape ${template}`;
      continue;
    }
    // A query suffix in a path key is satisfied by constant query pairs of the
    // request. Among candidates the one declaring more of the headers and
    // query names the request was seen to carry is preferred, then the one
    // whose success schema shares more type names with the SDK result, then
    // the one with fewer unsatisfied pairs, then the one with more pairs.
    const sent = request.constQuery;
    const carried = carriedBy(request);
    const observed = observations.results[op.id];
    const mine = sameMethod.length > 1 ? resultNames(observed ? observed.wire : op.awaited) : [];
    const ranked = sameMethod.map((candidate, order) => {
      const success = mine.length ? successOf(candidate.op).json : undefined;
      const theirs = success !== undefined ? schemaNames(success) : [];
      const declared = new Set<string>();
      for (const param of candidate.op.params) {
        if (param.in === 'header') declared.add(`header:${param.name.toLowerCase()}`);
        else if (param.in === 'query') declared.add(`query:${param.name.replace(/\[\]$/, '')}`);
      }
      for (const [name] of candidate.suffix) declared.add(`query:${name}`);
      return {
        candidate,
        order,
        undeclared: carried.filter((name) => !declared.has(name)).length,
        shared: theirs.filter((name) => mine.includes(name)).length,
        unsatisfied: candidate.suffix.filter(([name, value]) => !sent.some(([n, v]) => n === name && v === value)).length,
      };
    });
    ranked.sort((a, b) => a.undeclared - b.undeclared || b.shared - a.shared || a.unsatisfied - b.unsatisfied || b.candidate.suffix.length - a.candidate.suffix.length || a.order - b.order);
    const chosen = ranked[0]!;
    const best = chosen.candidate;
    const plain = ranked.filter((r) => r.unsatisfied === 0).sort((a, b) => b.candidate.suffix.length - a.candidate.suffix.length || a.order - b.order)[0];
    const over = (other: (typeof ranked)[number]): string =>
      other.undeclared > chosen.undeclared
        ? `${other.candidate.op.id} does not declare ${other.undeclared - chosen.undeclared} of the headers or query names the request carries`
        : `its success schema shares ${chosen.shared} type name${chosen.shared === 1 ? '' : 's'} with the SDK result, against ${other.shared} for ${other.candidate.op.id}`;
    if (chosen.unsatisfied > 0) {
      const pairs = best.suffix.filter(([name, value]) => !sent.some(([n, v]) => n === name && v === value)).map(([name, value]) => `${name}=${value}`).join('&');
      join.why = `paired although the request carries no ${pairs}: ${plain ? over(plain) : 'no candidate has its query pairs sent'}`;
      disagree('other', { op: op.id }, best.op.pointer, `the specification keys the operation with ?${pairs}; the SDK sends no such query pair`);
    } else if (plain && plain.candidate !== best) {
      join.why = `preferred to ${plain.candidate.op.id}: ${over(plain)}`;
    }
    join.spec = best.op.id;
    matchedSpec.add(best.op.id);
    mark(best.op.pointer, { op: op.id });
    relate(op, request, best, join);
    const result = observations.results[op.id];
    if (result) relateResult(op, result, best.op);
  }

  const info = isNode(doc.root['info']) ? doc.root['info'] : {};
  const orderedJoins: Record<string, DefJoin> = {};
  for (const id of [...joins.keys()].sort()) orderedJoins[id] = joins.get(id)!;
  return {
    document: {
      title: typeof info['title'] === 'string' ? info['title'] : '',
      version: typeof info['version'] === 'string' ? info['version'] : '',
      openapi: typeof doc.root['openapi'] === 'string' ? doc.root['openapi'] : typeof doc.root['swagger'] === 'string' ? (doc.root['swagger'] as string) : '',
      servers,
    },
    specOps,
    ops,
    unmatchedSpecOps: specOps.filter((s) => !matchedSpec.has(s.id)).map((s) => s.id),
    joins: orderedJoins,
    disagreements,
    items,
  };
}
