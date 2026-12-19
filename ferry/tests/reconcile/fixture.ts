// A small specification and the SDK facts and observations to set beside it.

import type { Def, Field, Inventory, Loc, Operation, TypeRef } from '../../gen/ir.ts';
import type { Observations } from '../../gen/observe.ts';
import type { Binding, OpProbe, PathPart, Placement, RequestModel } from '../../gen/probe.ts';
import type { ResultModel } from '../../gen/result.ts';

export const LOC: Loc = { file: 'src/things.ts', start: 0, end: 1, line: 1, col: 1, endLine: 1, endCol: 2 };

export const str: TypeRef = { k: 'string' };
export const num: TypeRef = { k: 'number' };
export const ref = (id: string): TypeRef => ({ k: 'ref', id });
export const lit = (v: string | number | boolean): TypeRef => ({ k: 'lit', v });
export const union = (...of: TypeRef[]): TypeRef => ({ k: 'union', of });
export const array = (of: TypeRef): TypeRef => ({ k: 'array', of });
export const nullable = (of: TypeRef): TypeRef => ({ k: 'nullable', of });

export function field(name: string, type: TypeRef, optional = false): Field {
  return { name, optional, type, loc: LOC };
}

export function object(name: string, fields: Field[]): Def {
  return { id: `src/things.ts#${name}`, name, loc: LOC, body: { k: 'object', fields, unsupported: [] } };
}

export function alias(name: string, of: TypeRef): Def {
  return { id: `src/things.ts#${name}`, name, loc: LOC, body: { k: 'alias', of } };
}

export const id = (name: string): string => `src/things.ts#${name}`;

export function operation(opId: string, params: { name: string; type: TypeRef; optional?: boolean }[], awaited: TypeRef): Operation {
  const path = opId.split('#')[0]!.split('.');
  return {
    id: opId,
    path,
    owner: 'Things',
    method: path[path.length - 1]!,
    overload: 0,
    overloads: 1,
    loc: LOC,
    params: params.map((p) => ({ name: p.name, optional: p.optional === true, rest: false, type: p.type, loc: LOC })),
    returns: awaited,
    awaited,
    throws: [],
    aliases: [],
    calls: [],
    literals: [],
    touched: [],
  };
}

export function inventory(defs: Def[], operations: Operation[]): Inventory {
  const byId: Record<string, Def> = {};
  for (const def of defs) byId[def.id] = def;
  return { client: { name: 'Things', loc: LOC, constructorParams: [], properties: [] }, operations, defs: byId, exports: [], diagnostics: [] };
}

export function bound(source: string[], placement: Placement, optional = false): Binding {
  return { source, optional, status: 'bound', placements: [placement], effects: [] };
}

export const body = (source: string[], key = source[source.length - 1]!): Binding => bound(source, { at: 'body', key, via: { k: 'same' } });

export function request(method: string, path: (string | string[])[], options: Partial<RequestModel> = {}): RequestModel {
  const parts: PathPart[] = path.map((part) =>
    typeof part === 'string' ? { lit: part } : { source: part, encoding: { safe: '', rejected: '', spaceAsPlus: false } },
  );
  return {
    method,
    origin: 'https://api.example.test',
    path: parts,
    constQuery: [],
    queryNames: {},
    baseHeaders: [],
    constHeaders: [],
    impliedHeaders: [],
    bodyKind: options.bindings?.some((b) => b.placements.some((p) => p.at === 'body')) ? 'json' : 'none',
    constBody: [],
    bodyOrder: [],
    bodyOrdering: 'caller',
    rest: [],
    bindings: [],
    composed: true,
    notes: [],
    ...options,
  };
}

export function json(wire: TypeRef): ResultModel {
  return { kind: 'json', wire, extras: [], rows: [{ case: 'ok', status: 200, outcome: 'value', shape: { src: 'body', pointer: '' }, requests: 1 }] };
}

export function observations(entries: Record<string, { request: RequestModel; result?: ResultModel }>): Observations {
  const ops: Record<string, OpProbe> = {};
  const results: Record<string, ResultModel> = {};
  for (const opId of Object.keys(entries)) {
    const entry = entries[opId]!;
    ops[opId] = { op: opId, status: 'wire', request: entry.request, probes: 1, stack: [], console: [] };
    if (entry.result) results[opId] = entry.result;
  }
  return { ops, results, events: [], probes: Object.keys(entries).length };
}

export const SPEC = {
  openapi: '3.1.0',
  info: { title: 'Things', version: '1.2.3' },
  servers: [{ url: 'https://api.example.test' }],
  paths: {
    '/things': {
      post: {
        operationId: 'createThing',
        parameters: [
          { name: 'X-Version', in: 'header', required: false, schema: { type: 'string' } },
          { name: 'expand', in: 'query', required: false, schema: { type: 'string' } },
        ],
        requestBody: { required: true, content: { 'application/json': { schema: { $ref: '#/components/schemas/CreateThing' } } } },
        responses: {
          '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/Thing' } } } },
          '404': { description: 'missing' },
        },
      },
    },
    '/things?beta=true': {
      post: {
        operationId: 'createThingBeta',
        requestBody: { required: true, content: { 'application/json': { schema: { $ref: '#/components/schemas/CreateThing' } } } },
        responses: { '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/Thing' } } } } },
      },
    },
    '/things/{thing_id}': {
      parameters: [
        { name: 'thing_id', in: 'path', required: true, schema: { type: 'string', maxLength: 64 } },
        { name: 'expand', in: 'query', required: false, schema: { type: 'string' } },
      ],
      get: {
        operationId: 'getThing',
        parameters: [{ name: 'expand', in: 'query', required: true, schema: { type: 'boolean' } }],
        responses: { '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/Thing' } } } } },
      },
    },
    '/widgets?beta=true': {
      get: {
        operationId: 'listWidgets',
        responses: { '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/Node' } } } } },
      },
    },
    // The suffix-keyed path comes first, so document order cannot stand in for the rule.
    '/alpha?beta=true': { get: { responses: { '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/Node' } } } } } } },
    '/alpha': { get: { responses: { '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/Node' } } } } } } },
    '/gizmos': { get: { responses: { '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/Gizmo' } } } } } } },
    '/gizmos?beta=true': { get: { responses: { '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/BetaGizmo' } } } } } } },
    '/gears': { get: { responses: { '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/Node' } } } } } } },
    '/gears?beta=true': {
      get: {
        parameters: [{ name: 'X-Beta', in: 'header', required: false, schema: { type: 'array', items: { type: 'string' } } }],
        responses: { '200': { description: 'ok', content: { 'application/json': { schema: { $ref: '#/components/schemas/Node' } } } } },
      },
    },
  },
  components: {
    schemas: {
      Gizmo: { type: 'object', required: ['id'], properties: { id: { type: 'string' } } },
      BetaGizmo: { type: 'object', required: ['id'], properties: { id: { type: 'string' } } },
      CreateThing: {
        type: 'object',
        required: ['name', 'count'],
        properties: {
          name: { type: 'string', minLength: 1 },
          count: { type: 'integer', minimum: 0 },
          ratio: { type: 'number' },
          tag: { type: ['string', 'null'] },
          note: { type: 'string' },
          mode: { type: 'string', enum: ['a', 'b', 'c'] },
          reply_to: { type: 'string' },
          shape: {
            oneOf: [{ $ref: '#/components/schemas/Circle' }, { $ref: '#/components/schemas/Square' }, { $ref: '#/components/schemas/Triangle' }],
            discriminator: { propertyName: 'kind', mapping: { circle: '#/components/schemas/Circle', square: '#/components/schemas/Square', triangle: '#/components/schemas/Triangle' } },
          },
        },
      },
      Circle: { type: 'object', required: ['kind', 'radius'], properties: { kind: { const: 'circle' }, radius: { type: 'integer' } } },
      Square: { type: 'object', required: ['kind', 'side'], properties: { kind: { const: 'square' }, side: { type: 'number' } } },
      Triangle: { type: 'object', required: ['kind'], properties: { kind: { const: 'triangle' } } },
      Base: { type: 'object', required: ['id'], properties: { id: { type: 'string' } } },
      Thing: {
        allOf: [{ $ref: '#/components/schemas/Base' }, { type: 'object', required: ['label'], properties: { label: { type: 'string' }, origin: { $ref: 'elsewhere.json#/Origin' } } }],
      },
      Node: { type: 'object', required: ['value'], properties: { value: { type: 'integer' }, children: { type: 'array', items: { $ref: '#/components/schemas/Node' } } } },
    },
  },
};

export const specBytes = (): Buffer => Buffer.from(JSON.stringify(SPEC));

/** SDK facts for the specification above, with the differences the tests look for. */
export function sdk(): { inventory: Inventory; observations: Observations } {
  const defs = [
    object('ThingCreateParams', [
      field('name', str, true), // required in the specification
      field('count', num),
      field('ratio', num, true),
      field('tag', str, true), // nullable in the specification
      field('note', nullable(str), true), // not nullable in the specification
      field('mode', union(lit('a'), lit('b'), lit('d')), true),
      field('replyTo', str, true),
      field('shape', ref(id('Shape')), true),
      field('verbose', { k: 'boolean' }, true),
    ]),
    alias('Shape', union(ref(id('Round')), ref(id('Boxy')))),
    object('Round', [field('kind', lit('circle')), field('radius', num)]),
    object('Boxy', [field('kind', lit('square')), field('side', num)]),
    object('Thing', [field('id', str), field('label', str), field('origin', str, true)]),
    object('Node', [field('value', num), field('children', array(ref(id('Node'))), true)]),
    object('Gizmo', [field('id', str)]),
    object('BetaGizmo', [field('id', str)]),
    object('GearListParams', [field('betas', array(str), true)]),
  ];
  const create = (opId: string): Operation => operation(opId, [{ name: 'params', type: ref(id('ThingCreateParams')) }], ref(id('Thing')));
  const createBindings = (): Binding[] => [
    body(['0', 'name']),
    body(['0', 'count']),
    body(['0', 'ratio']),
    body(['0', 'tag']),
    body(['0', 'note']),
    body(['0', 'mode']),
    body(['0', 'replyTo'], 'reply_to'),
    body(['0', 'shape']),
    bound(['0', 'verbose'], { at: 'query', name: 'verbose', style: 'scalar' }, true),
  ];
  const operations = [
    create('things.create#0'),
    create('beta.things.create#0'),
    operation('things.retrieve#0', [{ name: 'thingID', type: str }], ref(id('Thing'))),
    operation('widgets.list#0', [], ref(id('Node'))),
    operation('things.remove#0', [{ name: 'thingID', type: str }], ref(id('Thing'))),
    operation('gadgets.list#0', [], ref(id('Node'))),
    operation('alpha.list#0', [], ref(id('Node'))),
    operation('beta.alpha.list#0', [], ref(id('Node'))),
    operation('beta.gizmos.list#0', [], ref(id('Gizmo'))),
    operation('beta.gizmos.peek#0', [], ref(id('BetaGizmo'))),
    operation('gizmos.list#0', [], ref(id('Gizmo'))),
    operation('gears.list#0', [], ref(id('Node'))),
    operation('beta.gears.list#0', [{ name: 'params', type: ref(id('GearListParams')), optional: true }], ref(id('Node'))),
  ];
  return {
    inventory: inventory(defs, operations),
    observations: observations({
      'things.create#0': { request: request('POST', ['/things'], { bindings: createBindings(), baseHeaders: [['x-version', '1']] }), result: json(ref(id('Thing'))) },
      'beta.things.create#0': { request: request('POST', ['/things'], { bindings: createBindings(), constQuery: [['beta', 'true']] }), result: json(ref(id('Thing'))) },
      'things.retrieve#0': { request: request('GET', ['/things/', ['0']]), result: json(ref(id('Thing'))) },
      'widgets.list#0': { request: request('GET', ['/widgets']), result: json(ref(id('Node'))) },
      'things.remove#0': { request: request('DELETE', ['/things/', ['0']]) },
      'gadgets.list#0': { request: request('GET', ['/gadgets']) },
      'alpha.list#0': { request: request('GET', ['/alpha']), result: json(ref(id('Node'))) },
      'beta.alpha.list#0': { request: request('GET', ['/alpha'], { constQuery: [['beta', 'true']] }), result: json(ref(id('Node'))) },
      // Sends the pair, although its result type carries the other schema's name.
      'beta.gizmos.list#0': { request: request('GET', ['/gizmos'], { constQuery: [['beta', 'true']] }), result: json(ref(id('Gizmo'))) },
      // Sends nothing that tells the two apart; only the result type's name does.
      'beta.gizmos.peek#0': { request: request('GET', ['/gizmos']), result: json(ref(id('BetaGizmo'))) },
      'gizmos.list#0': { request: request('GET', ['/gizmos']), result: json(ref(id('Gizmo'))) },
      'gears.list#0': { request: request('GET', ['/gears']), result: json(ref(id('Node'))) },
      // The input is joined into a header only the suffix-keyed operation declares.
      'beta.gears.list#0': {
        request: request('GET', ['/gears'], {
          bindings: [{ source: ['0', 'betas'], optional: true, status: 'bound', placements: [], effects: [{ slot: 'header:x-beta', value: 'zq1qz,fixed', when: ['zq1qz'] }] }],
        }),
        result: json(ref(id('Node'))),
      },
    }),
  };
}
