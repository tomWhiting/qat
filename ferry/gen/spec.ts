// Read an OpenAPI document: resolve pointers, list its operations, and name
// every operation, parameter, body, response, schema, property, variant,
// literal and constraint it declares, in document order.

import type { Constraint, Pointer, SpecItem, SpecOp, SpecParam, SpecResponse } from './contract.ts';
import type { Json } from './exemplar.ts';

type Node = { [key: string]: unknown };

export const METHODS = ['get', 'put', 'post', 'delete', 'options', 'head', 'patch', 'trace'];

export const CONSTRAINT_KEYWORDS = [
  'minLength',
  'maxLength',
  'pattern',
  'format',
  'minimum',
  'maximum',
  'exclusiveMinimum',
  'exclusiveMaximum',
  'multipleOf',
  'minItems',
  'maxItems',
  'uniqueItems',
  'minProperties',
  'maxProperties',
  'default',
];

export function isNode(value: unknown): value is Node {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

export function escapeSegment(segment: string): string {
  return segment.replace(/~/g, '~0').replace(/\//g, '~1');
}

function unescapeSegment(segment: string): string {
  return segment.replace(/~1/g, '/').replace(/~0/g, '~');
}

export function child(pointer: Pointer, ...segments: (string | number)[]): Pointer {
  let out = pointer;
  for (const segment of segments) out += `/${escapeSegment(String(segment))}`;
  return out;
}

/** The structural reading of one schema position after references and wrappers. */
export interface View {
  /** Where the structure itself is declared. */
  pointer: Pointer;
  /** Every pointer passed through to reach it, the starting position first. */
  trail: Pointer[];
  nullable: boolean;
  /** JSON kinds the schema admits: string, number, integer, boolean, array, object. Empty when unconstrained. */
  kinds: string[];
  literals?: { value: Json; pointer: Pointer }[];
  /** Non-null members of anyOf and oneOf, when there is more than one. */
  variants?: Pointer[];
  discriminator?: { propertyName: string; mapping: Record<string, Pointer> };
  /** Property name to the position that declares it, in declaration order. */
  properties: Map<string, Pointer>;
  required: Set<string>;
  /** Position of an additionalProperties schema, or whether undeclared members are allowed. */
  additional?: Pointer | boolean;
  items?: Pointer;
  prefixItems?: Pointer[];
  /** Constraints declared anywhere on the trail. */
  constraints: Constraint[];
  /** References leaving the document, which are not followed. */
  external: { pointer: Pointer; ref: string }[];
}

export class SpecDoc {
  readonly root: Node;
  private readonly views = new Map<Pointer, View>();
  private readonly building = new Set<Pointer>();

  constructor(bytes: Buffer) {
    let parsed: unknown;
    try {
      parsed = JSON.parse(bytes.toString('utf8'));
    } catch {
      throw new Error('only JSON specifications are supported: the pinned specification does not parse as JSON');
    }
    if (!isNode(parsed)) throw new Error('only JSON specifications are supported: the pinned specification is not a JSON object');
    this.root = parsed;
  }

  get(pointer: Pointer): unknown {
    if (pointer === '') return this.root;
    let current: unknown = this.root;
    for (const raw of pointer.split('/').slice(1)) {
      const segment = unescapeSegment(raw);
      if (Array.isArray(current)) current = current[Number(segment)];
      else if (isNode(current)) current = Object.prototype.hasOwnProperty.call(current, segment) ? current[segment] : undefined;
      else return undefined;
    }
    return current;
  }

  /** Pointer a local reference names, or undefined for a reference outside the document. */
  static local(ref: string): Pointer | undefined {
    if (!ref.startsWith('#')) return undefined;
    const fragment = ref.slice(1);
    try {
      return decodeURIComponent(fragment);
    } catch {
      return fragment;
    }
  }

  /** Follow references from a position to the node that is not itself a reference. */
  deref(pointer: Pointer): { pointer: Pointer; node: unknown; trail: Pointer[]; external?: string } {
    const trail: Pointer[] = [];
    let current = pointer;
    for (let hops = 0; hops < 64; hops += 1) {
      trail.push(current);
      const node = this.get(current);
      if (!isNode(node) || typeof node['$ref'] !== 'string') return { pointer: current, node, trail };
      const target = SpecDoc.local(node['$ref']);
      if (target === undefined) return { pointer: current, node, trail, external: node['$ref'] };
      if (trail.includes(target)) return { pointer: current, node: undefined, trail };
      current = target;
    }
    return { pointer: current, node: undefined, trail };
  }

  private constraintsAt(pointer: Pointer, node: Node, out: Constraint[]): void {
    for (const keyword of CONSTRAINT_KEYWORDS) {
      if (Object.prototype.hasOwnProperty.call(node, keyword)) out.push({ keyword, value: node[keyword] as Json, pointer: child(pointer, keyword) });
    }
  }

  view(start: Pointer): View {
    const cached = this.views.get(start);
    if (cached) return cached;
    const view: View = { pointer: start, trail: [], nullable: false, kinds: [], properties: new Map(), required: new Set(), constraints: [], external: [] };
    if (this.building.has(start)) return view;
    this.building.add(start);
    try {
      this.fill(view, start);
    } finally {
      this.building.delete(start);
    }
    this.views.set(start, view);
    return view;
  }

  private absorb(view: View, inner: View, structure: boolean): void {
    for (const p of inner.trail) if (!view.trail.includes(p)) view.trail.push(p);
    for (const c of inner.constraints) if (!view.constraints.some((x) => x.pointer === c.pointer)) view.constraints.push(c);
    for (const e of inner.external) view.external.push(e);
    if (inner.nullable) view.nullable = true;
    for (const kind of inner.kinds) if (!view.kinds.includes(kind)) view.kinds.push(kind);
    if (inner.literals) view.literals = [...(view.literals ?? []), ...inner.literals];
    if (inner.variants) view.variants = inner.variants;
    if (inner.discriminator) view.discriminator = inner.discriminator;
    for (const [name, pointer] of inner.properties) view.properties.set(name, pointer);
    for (const name of inner.required) view.required.add(name);
    if (inner.additional !== undefined) view.additional = inner.additional;
    if (inner.items !== undefined) view.items = inner.items;
    if (inner.prefixItems !== undefined) view.prefixItems = inner.prefixItems;
    if (structure) view.pointer = inner.pointer;
  }

  private fill(view: View, start: Pointer): void {
    // References: collect constraints written beside each one on the way.
    let current = start;
    let node: unknown;
    for (let hops = 0; ; hops += 1) {
      if (!view.trail.includes(current)) view.trail.push(current);
      node = this.get(current);
      if (!isNode(node)) break;
      this.constraintsAt(current, node, view.constraints);
      if (typeof node['$ref'] !== 'string') break;
      const target = SpecDoc.local(node['$ref']);
      if (target === undefined) {
        view.external.push({ pointer: current, ref: node['$ref'] });
        view.pointer = current;
        return;
      }
      if (view.trail.includes(target) || hops > 64) {
        view.pointer = current;
        return;
      }
      current = target;
    }
    view.pointer = current;
    if (!isNode(node)) return;
    const schema = node;

    const type = schema['type'];
    const types = Array.isArray(type) ? type.filter((t): t is string => typeof t === 'string') : typeof type === 'string' ? [type] : [];
    for (const t of types) {
      if (t === 'null') view.nullable = true;
      else if (!view.kinds.includes(t)) view.kinds.push(t);
    }
    if (schema['nullable'] === true) view.nullable = true;

    if (Array.isArray(schema['enum'])) {
      view.literals = [];
      schema['enum'].forEach((value, i) => {
        if (value === null) view.nullable = true;
        else view.literals!.push({ value: value as Json, pointer: child(current, 'enum', i) });
      });
    }
    if (Object.prototype.hasOwnProperty.call(schema, 'const')) {
      if (schema['const'] === null) view.nullable = true;
      else view.literals = [...(view.literals ?? []), { value: schema['const'] as Json, pointer: child(current, 'const') }];
    }

    if (isNode(schema['properties'])) for (const name of Object.keys(schema['properties'])) view.properties.set(name, child(current, 'properties', name));
    if (Array.isArray(schema['required'])) for (const name of schema['required']) if (typeof name === 'string') view.required.add(name);
    if (isNode(schema['additionalProperties'])) view.additional = child(current, 'additionalProperties');
    else if (typeof schema['additionalProperties'] === 'boolean') view.additional = schema['additionalProperties'];
    if (isNode(schema['items'])) view.items = child(current, 'items');
    if (Array.isArray(schema['prefixItems'])) view.prefixItems = schema['prefixItems'].map((_m, i) => child(current, 'prefixItems', i));

    const own = view.properties.size > 0 || view.items !== undefined || view.literals !== undefined || view.kinds.length > 0;

    if (Array.isArray(schema['allOf'])) {
      const members = schema['allOf'].map((_m, i) => child(current, 'allOf', i));
      const alone = members.length === 1 && !own;
      // Members first, so a member's declarations are overridden by the schema's own.
      const mine = { properties: new Map(view.properties), required: new Set(view.required) };
      view.properties.clear();
      for (const member of members) this.absorb(view, this.view(member), alone);
      for (const [name, pointer] of mine.properties) view.properties.set(name, pointer);
      for (const name of mine.required) view.required.add(name);
    }

    const alternatives: Pointer[] = [];
    for (const keyword of ['anyOf', 'oneOf']) {
      const list = schema[keyword];
      if (!Array.isArray(list)) continue;
      list.forEach((_member, i) => {
        const pointer = child(current, keyword, i);
        const inner = this.view(pointer);
        const onlyNull = inner.kinds.length === 0 && inner.nullable && !inner.literals && !inner.variants && inner.properties.size === 0;
        if (onlyNull) {
          view.nullable = true;
          for (const p of inner.trail) if (!view.trail.includes(p)) view.trail.push(p);
        } else alternatives.push(pointer);
      });
    }
    if (alternatives.length === 1 && !own && !Array.isArray(schema['allOf'])) this.absorb(view, this.view(alternatives[0]!), true);
    else if (alternatives.length > 0) view.variants = alternatives;

    if (isNode(schema['discriminator']) && typeof schema['discriminator']['propertyName'] === 'string') {
      const mapping: Record<string, Pointer> = {};
      const declared = schema['discriminator']['mapping'];
      if (isNode(declared)) {
        for (const key of Object.keys(declared)) {
          const target = typeof declared[key] === 'string' ? SpecDoc.local(declared[key] as string) : undefined;
          if (target !== undefined) mapping[key] = this.deref(target).pointer;
        }
      }
      view.discriminator = { propertyName: schema['discriminator']['propertyName'], mapping };
    }

    if (view.kinds.length === 0 && !view.variants) {
      if (view.properties.size > 0 || view.additional !== undefined) view.kinds.push('object');
      else if (view.items !== undefined || view.prefixItems !== undefined) view.kinds.push('array');
      else if (view.literals) {
        for (const literal of view.literals) {
          const kind = typeof literal.value === 'number' ? 'number' : typeof literal.value;
          if (!view.kinds.includes(kind)) view.kinds.push(kind);
        }
      }
    }
  }

  // ---- operations --------------------------------------------------------

  private params(holder: Pointer, list: unknown, into: SpecParam[]): void {
    if (!Array.isArray(list)) return;
    list.forEach((_entry, i) => {
      const position = child(holder, 'parameters', i);
      const resolved = this.deref(position);
      const node = resolved.node;
      if (!isNode(node) || typeof node['name'] !== 'string' || typeof node['in'] !== 'string') return;
      const param: SpecParam = {
        name: node['name'],
        in: node['in'] as SpecParam['in'],
        required: node['required'] === true,
        pointer: position,
        deprecated: node['deprecated'] === true,
      };
      if (node['schema'] !== undefined) param.schema = child(resolved.pointer, 'schema');
      const at = into.findIndex((p) => p.in === param.in && p.name === param.name);
      if (at >= 0) into[at] = param;
      else into.push(param);
    });
  }

  private content(holder: Pointer, node: unknown): Record<string, Pointer> {
    const out: Record<string, Pointer> = {};
    if (!isNode(node) || !isNode(node['content'])) return out;
    for (const media of Object.keys(node['content'])) {
      const entry = node['content'][media];
      out[media] = isNode(entry) && entry['schema'] !== undefined ? child(holder, 'content', media, 'schema') : '';
    }
    return out;
  }

  /** Operations under a path-item map such as /paths or /webhooks. */
  private opsUnder(base: Pointer, into: SpecOp[]): void {
    const paths = this.get(base);
    if (!isNode(paths)) return;
    for (const path of Object.keys(paths)) {
      const itemPosition = child(base, path);
      const item = this.deref(itemPosition);
      if (!isNode(item.node)) continue;
      const shared: SpecParam[] = [];
      this.params(item.pointer, item.node['parameters'], shared);
      for (const key of Object.keys(item.node)) {
        if (!METHODS.includes(key.toLowerCase())) continue;
        const pointer = child(item.pointer, key);
        const node = item.node[key];
        if (!isNode(node)) continue;
        const op: SpecOp = {
          id: `${key.toUpperCase()} ${path}`,
          method: key.toUpperCase(),
          path,
          pointer,
          deprecated: node['deprecated'] === true,
          params: [...shared],
          responses: [],
        };
        if (typeof node['operationId'] === 'string') op.operationId = node['operationId'];
        if (typeof node['summary'] === 'string') op.summary = node['summary'];
        this.params(pointer, node['parameters'], op.params);
        if (node['requestBody'] !== undefined) {
          const position = child(pointer, 'requestBody');
          const body = this.deref(position);
          op.body = { required: isNode(body.node) && body.node['required'] === true, pointer: position, content: this.content(body.pointer, body.node) };
        }
        if (isNode(node['responses'])) {
          for (const status of Object.keys(node['responses'])) {
            const position = child(pointer, 'responses', status);
            const response = this.deref(position);
            const entry: SpecResponse = { status, pointer: position, content: this.content(response.pointer, response.node), headers: [] };
            if (isNode(response.node) && isNode(response.node['headers'])) entry.headers = Object.keys(response.node['headers']);
            op.responses.push(entry);
          }
        }
        into.push(op);
      }
    }
  }

  ops(): SpecOp[] {
    const out: SpecOp[] = [];
    this.opsUnder('/paths', out);
    return out;
  }

  // ---- items -------------------------------------------------------------

  /** Everything the document declares, each pointer once, in document order. */
  items(): SpecItem[] {
    const out: SpecItem[] = [];
    const seen = new Set<Pointer>();
    const add = (kind: SpecItem['kind'], pointer: Pointer, label: string): boolean => {
      if (seen.has(pointer)) return false;
      seen.add(pointer);
      out.push({ kind, pointer, label });
      return true;
    };

    const schemaBody = (pointer: Pointer, node: unknown, label: string): void => {
      if (!isNode(node)) return;
      if (typeof node['$ref'] === 'string') {
        // Constraints may sit beside a reference; the target is listed where it lives.
        for (const keyword of CONSTRAINT_KEYWORDS) if (Object.prototype.hasOwnProperty.call(node, keyword)) add('constraint', child(pointer, keyword), `${label} ${keyword}`);
        return;
      }
      for (const key of Object.keys(node)) {
        const value = node[key];
        if (CONSTRAINT_KEYWORDS.includes(key)) add('constraint', child(pointer, key), `${label} ${key}`);
        else if (key === 'enum' && Array.isArray(value)) value.forEach((member, i) => add('literal', child(pointer, 'enum', i), `${label} = ${JSON.stringify(member)}`));
        else if (key === 'const') add('literal', child(pointer, 'const'), `${label} = ${JSON.stringify(value)}`);
        else if (key === 'properties' && isNode(value)) {
          for (const name of Object.keys(value)) {
            const at = child(pointer, 'properties', name);
            if (add('property', at, `${label}.${name}`)) schemaBody(at, value[name], `${label}.${name}`);
          }
        } else if ((key === 'anyOf' || key === 'oneOf') && Array.isArray(value)) {
          value.forEach((member, i) => {
            const at = child(pointer, key, i);
            if (add('variant', at, `${label} ${key}[${i}]`)) schemaBody(at, member, `${label}|${i}`);
          });
        } else if ((key === 'allOf' || key === 'prefixItems') && Array.isArray(value)) {
          value.forEach((member, i) => schema(child(pointer, key, i), member, `${label} ${key}[${i}]`));
        } else if (key === 'items' || key === 'additionalProperties' || key === 'not' || key === 'if' || key === 'then' || key === 'else' || key === 'propertyNames' || key === 'contains') {
          if (isNode(value)) schema(child(pointer, key), value, key === 'items' ? `${label}[]` : `${label} ${key}`);
        } else if ((key === 'patternProperties' || key === '$defs' || key === 'definitions' || key === 'dependentSchemas') && isNode(value)) {
          for (const name of Object.keys(value)) schema(child(pointer, key, name), value[name], `${label} ${key} ${name}`);
        }
      }
    };
    const schema = (pointer: Pointer, node: unknown, label: string): void => {
      if (node === undefined) return;
      if (add('schema', pointer, label)) schemaBody(pointer, node, label);
    };

    const contentSchemas = (holder: Pointer, node: unknown, label: string): void => {
      if (!isNode(node) || !isNode(node['content'])) return;
      for (const media of Object.keys(node['content'])) {
        const entry = node['content'][media];
        if (isNode(entry) && entry['schema'] !== undefined) schema(child(holder, 'content', media, 'schema'), entry['schema'], `${label} ${media}`);
      }
    };
    const headerSchemas = (holder: Pointer, node: unknown, label: string): void => {
      if (!isNode(node) || !isNode(node['headers'])) return;
      for (const name of Object.keys(node['headers'])) {
        const header = node['headers'][name];
        if (isNode(header) && header['schema'] !== undefined) schema(child(holder, 'headers', name, 'schema'), header['schema'], `${label} header ${name}`);
      }
    };
    const parameter = (pointer: Pointer, node: unknown, label: string): void => {
      if (!isNode(node)) return;
      const name = typeof node['$ref'] === 'string' ? node['$ref'] : `${String(node['in'])} ${String(node['name'])}`;
      if (!add('parameter', pointer, `${label} ${name}`)) return;
      if (node['schema'] !== undefined) schema(child(pointer, 'schema'), node['schema'], `${label} ${name}`);
      contentSchemas(pointer, node, `${label} ${name}`);
    };
    const parameters = (holder: Pointer, list: unknown, label: string): void => {
      if (Array.isArray(list)) list.forEach((entry, i) => parameter(child(holder, 'parameters', i), entry, label));
    };
    const requestBody = (pointer: Pointer, node: unknown, label: string): void => {
      if (!add('request-body', pointer, `${label} body`)) return;
      contentSchemas(pointer, node, `${label} body`);
    };
    const response = (pointer: Pointer, node: unknown, label: string): void => {
      if (!add('response', pointer, label)) return;
      contentSchemas(pointer, node, label);
      headerSchemas(pointer, node, label);
    };
    const pathItems = (base: Pointer, map: unknown, prefix = ''): void => {
      if (!isNode(map)) return;
      for (const path of Object.keys(map)) {
        const item = map[path];
        const itemPointer = child(base, path);
        if (!isNode(item)) continue;
        for (const key of Object.keys(item)) {
          if (key === 'parameters') parameters(itemPointer, item[key], `${prefix}${path}`);
          if (!METHODS.includes(key.toLowerCase())) continue;
          const op = item[key];
          const pointer = child(itemPointer, key);
          if (!isNode(op)) continue;
          const label = `${key.toUpperCase()} ${prefix}${path}`;
          add('operation', pointer, label);
          for (const part of Object.keys(op)) {
            if (part === 'parameters') parameters(pointer, op[part], label);
            else if (part === 'requestBody') requestBody(child(pointer, 'requestBody'), op[part], label);
            else if (part === 'responses' && isNode(op[part])) {
              for (const status of Object.keys(op[part])) response(child(pointer, 'responses', status), (op[part] as Node)[status], `${label} ${status}`);
            }
          }
        }
      }
    };

    for (const section of Object.keys(this.root)) {
      const value = this.root[section];
      if (section === 'paths') pathItems('/paths', value);
      else if (section === 'webhooks') pathItems('/webhooks', value, 'webhook ');
      else if (section === 'components' && isNode(value)) {
        for (const group of Object.keys(value)) {
          const entries = value[group];
          if (!isNode(entries)) continue;
          for (const name of Object.keys(entries)) {
            const pointer = child('/components', group, name);
            if (group === 'schemas') schema(pointer, entries[name], name);
            else if (group === 'parameters') parameter(pointer, entries[name], 'components');
            else if (group === 'requestBodies') requestBody(pointer, entries[name], name);
            else if (group === 'responses') response(pointer, entries[name], name);
            else if (group === 'headers' && isNode(entries[name]) && (entries[name] as Node)['schema'] !== undefined) {
              schema(child(pointer, 'schema'), (entries[name] as Node)['schema'], `header ${name}`);
            } else if (group === 'pathItems') pathItems(child('/components', group), { [name]: entries[name] });
          }
        }
      } else if (section === 'definitions' && isNode(value)) {
        for (const name of Object.keys(value)) schema(child('/definitions', name), value[name], name);
      }
    }
    return out;
  }
}
