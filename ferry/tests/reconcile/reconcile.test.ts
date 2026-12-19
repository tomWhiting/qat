import assert from 'node:assert/strict';
import { test } from 'node:test';

import type { Disagreement, Reconciled } from '../../gen/contract.ts';
import { reconcile } from '../../gen/reconcile.ts';
import { SPEC, id, sdk, specBytes } from './fixture.ts';

function run(): Reconciled {
  const { inventory, observations } = sdk();
  return reconcile(specBytes(), inventory, observations);
}

function find(r: Reconciled, kind: Disagreement['kind'], spec: string): Disagreement[] {
  return r.disagreements.filter((d) => d.kind === kind && d.spec === spec);
}

const CREATE = '/components/schemas/CreateThing';

test('a specification that is not JSON is rejected', () => {
  const { inventory, observations } = sdk();
  assert.throws(() => reconcile(Buffer.from('openapi: 3.1.0\ninfo:\n  title: Things\n'), inventory, observations), /only JSON specifications are supported/);
  assert.throws(() => reconcile(Buffer.from('[1, 2]'), inventory, observations), /only JSON specifications are supported/);
});

test('the document header and operations are read, with path-level parameters merged', () => {
  const r = run();
  assert.deepEqual(r.document, { title: 'Things', version: '1.2.3', openapi: '3.1.0', servers: ['https://api.example.test'] });
  assert.deepEqual(r.specOps.map((op) => op.id), [
    'POST /things',
    'POST /things?beta=true',
    'GET /things/{thing_id}',
    'GET /widgets?beta=true',
    'GET /alpha?beta=true',
    'GET /alpha',
    'GET /gizmos',
    'GET /gizmos?beta=true',
    'GET /gears',
    'GET /gears?beta=true',
  ]);
  const get = r.specOps.find((op) => op.id === 'GET /things/{thing_id}')!;
  assert.deepEqual(get.params.map((p) => [p.in, p.name, p.required, p.pointer]), [
    ['path', 'thing_id', true, '/paths/~1things~1{thing_id}/parameters/0'],
    // The operation's own declaration replaces the path-level one of the same name.
    ['query', 'expand', true, '/paths/~1things~1{thing_id}/get/parameters/0'],
  ]);
  const post = r.specOps.find((op) => op.id === 'POST /things')!;
  assert.equal(post.body?.required, true);
  assert.equal(post.body?.content['application/json'], '/paths/~1things/post/requestBody/content/application~1json/schema');
  assert.deepEqual(post.responses.map((x) => [x.status, Object.keys(x.content)]), [['200', ['application/json']], ['404', []]]);
});

test('a suffix-qualified path is preferred when the request carries its query pairs', () => {
  const r = run();
  assert.equal(r.ops['things.create#0']!.spec, 'POST /things');
  assert.equal(r.ops['beta.things.create#0']!.spec, 'POST /things?beta=true');
  assert.deepEqual(r.ops['things.create#0']!.candidates, ['POST /things', 'POST /things?beta=true']);
  assert.equal(r.ops['things.create#0']!.why, undefined);
  assert.equal(r.ops['beta.things.create#0']!.why, undefined);
  // The same holds when the suffix-keyed path is declared first.
  assert.equal(r.ops['alpha.list#0']!.spec, 'GET /alpha');
  assert.equal(r.ops['beta.alpha.list#0']!.spec, 'GET /alpha?beta=true');
  assert.deepEqual(r.ops['alpha.list#0']!.candidates, ['GET /alpha?beta=true', 'GET /alpha']);
  // A pair that was sent outranks what the result type happens to be called.
  assert.equal(r.ops['beta.gizmos.list#0']!.spec, 'GET /gizmos?beta=true');
  assert.equal(r.ops['beta.gizmos.list#0']!.why, undefined);
  assert.equal(r.disagreements.filter((d) => d.kind === 'other' && d.sdk?.op === 'beta.gizmos.list#0').length, 0);
});

test('with no pair sent, a header only one candidate declares or the result type name decides, and says so', () => {
  const r = run();
  assert.equal(r.ops['gizmos.list#0']!.spec, 'GET /gizmos');
  assert.equal(r.ops['gizmos.list#0']!.why, undefined);
  const peek = r.ops['beta.gizmos.peek#0']!;
  assert.equal(peek.spec, 'GET /gizmos?beta=true');
  assert.match(peek.why ?? '', /carries no beta=true: its success schema shares 1 type name with the SDK result, against 0 for GET \/gizmos/);
  assert.equal(find(r, 'other', '/paths/~1gizmos?beta=true/get').filter((d) => d.sdk?.op === 'beta.gizmos.peek#0').length, 1);

  assert.equal(r.ops['gears.list#0']!.spec, 'GET /gears');
  const gears = r.ops['beta.gears.list#0']!;
  assert.equal(gears.spec, 'GET /gears?beta=true');
  assert.match(gears.why ?? '', /GET \/gears does not declare 1 of the headers or query names the request carries/);
  assert.deepEqual(gears.params, [{ source: ['0', 'betas'], pointer: '/paths/~1gears?beta=true/get/parameters/0' }]);
  assert.equal(r.disagreements.filter((d) => d.kind === 'parameter-missing-in-sdk' && d.sdk?.op === 'beta.gears.list#0').length, 0);
});

test('a suffix-qualified path with unsent pairs is paired only for want of another, and says so', () => {
  const r = run();
  const join = r.ops['widgets.list#0']!;
  assert.equal(join.spec, 'GET /widgets?beta=true');
  assert.match(join.why ?? '', /carries no beta=true/);
  const noted = find(r, 'other', '/paths/~1widgets?beta=true/get');
  assert.equal(noted.length, 1);
  assert.deepEqual(noted[0]!.sdk, { op: 'widgets.list#0' });
});

test('an operation with no counterpart records the candidates and the reason', () => {
  const r = run();
  assert.deepEqual(r.ops['gadgets.list#0'], { candidates: [], params: [], why: 'no specification path has the shape /gadgets' });
  const remove = r.ops['things.remove#0']!;
  assert.equal(remove.spec, undefined);
  assert.match(remove.why ?? '', /only for GET; the SDK sent DELETE/);
  assert.equal(find(r, 'method', '/paths/~1things~1{thing_id}/get').length, 1);
  assert.deepEqual(r.unmatchedSpecOps, []);
  assert.equal(r.specOps.length, new Set(Object.values(r.ops).map((join) => join.spec).filter((spec) => spec !== undefined)).size);
});

test('inputs are related to the parameters and body properties they feed', () => {
  const r = run();
  const params = r.ops['things.create#0']!.params;
  // The member is renamed on the wire; the pairing follows the observed name.
  assert.ok(params.some((p) => p.source.join('.') === '0.replyTo' && p.pointer === `${CREATE}/properties/reply_to`));
  assert.deepEqual(r.joins[id('ThingCreateParams')]!.fields['replyTo']!.spec, [`${CREATE}/properties/reply_to`]);
  assert.equal(find(r, 'member-missing-in-sdk', `${CREATE}/properties/reply_to`).length, 0);

  assert.deepEqual(r.ops['things.retrieve#0']!.params, [{ source: ['0'], pointer: '/paths/~1things~1{thing_id}/parameters/0' }]);
  const item = r.items.find((i) => i.pointer === '/paths/~1things~1{thing_id}/parameters/0')!;
  assert.deepEqual(item.matched, { op: 'things.retrieve#0', source: ['0'] });

  // Declared and never fed; fed and never declared; declared and sent as a constant.
  assert.equal(find(r, 'parameter-missing-in-sdk', '/paths/~1things/post/parameters/1').length, 1);
  assert.equal(find(r, 'parameter-missing-in-sdk', '/paths/~1things~1{thing_id}/get/parameters/0').length, 1);
  assert.ok(r.disagreements.some((d) => d.kind === 'parameter-missing-in-spec' && d.sdk?.op === 'things.create#0' && d.sdk.field === '0.verbose'));
  assert.equal(find(r, 'parameter-missing-in-sdk', '/paths/~1things/post/parameters/0').length, 0);
});

test('optionality and nullability disagreements are recorded where they occur', () => {
  const r = run();
  const name = find(r, 'optionality', `${CREATE}/properties/name`);
  assert.equal(name.length, 1);
  assert.deepEqual(name[0]!.sdk, { def: id('ThingCreateParams'), field: 'name' });
  assert.match(name[0]!.detail, /optional in the SDK and required in the specification/);
  assert.equal(find(r, 'optionality', `${CREATE}/properties/count`).length, 0);

  const tag = find(r, 'nullability', `${CREATE}/properties/tag`);
  assert.equal(tag.length, 1);
  assert.match(tag[0]!.detail, /specification admits null and the SDK does not/);
  const note = find(r, 'nullability', `${CREATE}/properties/note`);
  assert.equal(note.length, 1);
  assert.match(note[0]!.detail, /SDK admits null and the specification does not/);
  assert.equal(r.disagreements.filter((d) => d.kind === 'nullability').length, 2);
});

test('a literal on one side only is reported from that side', () => {
  const r = run();
  const sdkOnly = find(r, 'literal-missing-in-spec', `${CREATE}/properties/mode`);
  assert.equal(sdkOnly.length, 1);
  assert.match(sdkOnly[0]!.detail, /"d"/);
  const specOnly = find(r, 'literal-missing-in-sdk', `${CREATE}/properties/mode/enum/2`);
  assert.equal(specOnly.length, 1);
  assert.match(specOnly[0]!.detail, /"c"/);
  const matched = (pointer: string): boolean => r.items.find((i) => i.pointer === pointer)!.matched !== undefined;
  assert.equal(matched(`${CREATE}/properties/mode/enum/0`), true);
  assert.equal(matched(`${CREATE}/properties/mode/enum/1`), true);
  assert.equal(matched(`${CREATE}/properties/mode/enum/2`), false);
});

test('union members pair with alternatives by discriminator literal, not by name', () => {
  const r = run();
  assert.deepEqual(r.joins[id('Round')]!.schemas, ['/components/schemas/Circle']);
  assert.deepEqual(r.joins[id('Boxy')]!.schemas, ['/components/schemas/Square']);
  assert.deepEqual(r.joins[id('Round')]!.fields['radius']!.spec, ['/components/schemas/Circle/properties/radius']);
  const missing = find(r, 'variant-missing-in-sdk', `${CREATE}/properties/shape/oneOf/2`);
  assert.equal(missing.length, 1);
  assert.match(missing[0]!.detail, /Triangle/);
  assert.equal(r.disagreements.filter((d) => d.kind === 'variant-missing-in-spec').length, 0);
  const variant = (n: number) => r.items.find((i) => i.pointer === `${CREATE}/properties/shape/oneOf/${n}`)!;
  assert.equal(variant(0).kind, 'variant');
  assert.notEqual(variant(0).matched, undefined);
  assert.notEqual(variant(1).matched, undefined);
  assert.equal(variant(2).matched, undefined);
});

test('a member is an integer only when its schema says so, and carries its constraints', () => {
  const r = run();
  const fields = r.joins[id('ThingCreateParams')]!.fields;
  assert.equal(fields['count']!.integer, true);
  assert.deepEqual(fields['count']!.constraints, [{ keyword: 'minimum', value: 0, pointer: `${CREATE}/properties/count/minimum` }]);
  assert.equal(fields['ratio']!.integer, false);
  assert.equal(fields['name']!.integer, false);
  assert.deepEqual(fields['name']!.constraints.map((c) => [c.keyword, c.value]), [['minLength', 1]]);
  assert.equal(r.joins[id('Round')]!.fields['radius']!.integer, true);
  assert.equal(r.joins[id('Boxy')]!.fields['side']!.integer, false);
  assert.notEqual(r.items.find((i) => i.pointer === `${CREATE}/properties/count/minimum`)!.matched, undefined);
});

test('allOf members are read as one object', () => {
  const r = run();
  const thing = r.joins[id('Thing')]!;
  assert.deepEqual(thing.fields['id']!.spec, ['/components/schemas/Base/properties/id']);
  assert.deepEqual(thing.fields['label']!.spec, ['/components/schemas/Thing/allOf/1/properties/label']);
  assert.equal(r.disagreements.filter((d) => (d.kind === 'member-missing-in-sdk' || d.kind === 'member-missing-in-spec') && d.sdk?.def === id('Thing')).length, 0);
  assert.equal(r.disagreements.filter((d) => d.kind === 'optionality' && d.sdk?.def === id('Thing')).length, 0);
});

test('a reference leaving the document is recorded and not followed', () => {
  const r = run();
  const external = find(r, 'other', '/components/schemas/Thing/allOf/1/properties/origin');
  assert.equal(external.length, 1);
  assert.match(external[0]!.detail, /elsewhere\.json#\/Origin/);
});

test('a recursive schema is walked once', () => {
  const r = run();
  const node = r.joins[id('Node')]!;
  assert.deepEqual(node.schemas, ['/components/schemas/Node']);
  assert.deepEqual(node.fields['children']!.spec, ['/components/schemas/Node/properties/children']);
  assert.equal(node.fields['value']!.integer, true);
});

test('every declared item is listed once, in document order', () => {
  const r = run();
  const pointers = r.items.map((i) => i.pointer);
  assert.equal(new Set(pointers).size, pointers.length);
  const at = (pointer: string): number => {
    const index = pointers.indexOf(pointer);
    assert.notEqual(index, -1, pointer);
    return index;
  };
  assert.ok(at('/paths/~1things/post') < at('/paths/~1things/post/parameters/0'));
  assert.ok(at('/paths/~1things/post/parameters/0') < at('/paths/~1things/post/requestBody'));
  assert.ok(at('/paths/~1things/post/requestBody') < at('/paths/~1things/post/responses/200'));
  assert.ok(at('/paths/~1things/post/responses/404') < at('/paths/~1things?beta=true/post'));
  assert.ok(at('/paths/~1widgets?beta=true/get') < at('/paths/~1alpha?beta=true/get'));
  assert.ok(at('/paths/~1gears?beta=true/get/responses/200') < at('/components/schemas/Gizmo'));
  assert.ok(at('/components/schemas/BetaGizmo') < at(CREATE));
  assert.ok(at(`${CREATE}/properties/name`) < at(`${CREATE}/properties/name/minLength`));
  assert.ok(at(`${CREATE}/properties/shape/oneOf/2`) < at('/components/schemas/Circle'));
  const kinds = (kind: string): number => r.items.filter((i) => i.kind === kind).length;
  assert.equal(kinds('operation'), 10);
  assert.equal(kinds('request-body'), 2);
  assert.equal(kinds('response'), 11);
  assert.equal(kinds('parameter'), 6);
  // Every property the fixture declares under components appears as a property item.
  let declared = 0;
  const count = (node: unknown): void => {
    if (Array.isArray(node)) node.forEach(count);
    else if (typeof node === 'object' && node !== null) {
      for (const [key, value] of Object.entries(node)) {
        if (key === 'properties') declared += Object.keys(value as object).length;
        count(value);
      }
    }
  };
  count(SPEC.components);
  assert.equal(kinds('property'), declared);
  assert.deepEqual(r.items.filter((i) => i.kind === 'literal').map((i) => i.pointer.replace('/components/schemas/', '')), [
    'CreateThing/properties/mode/enum/0',
    'CreateThing/properties/mode/enum/1',
    'CreateThing/properties/mode/enum/2',
    'Circle/properties/kind/const',
    'Square/properties/kind/const',
    'Triangle/properties/kind/const',
  ]);
});

test('no disagreement is recorded twice', () => {
  const r = run();
  const keys = r.disagreements.map((d) => JSON.stringify([d.kind, d.sdk ?? null, d.spec ?? null]));
  assert.equal(new Set(keys).size, keys.length);
});

test('two runs over the same inputs give identical output', () => {
  assert.equal(JSON.stringify(run()), JSON.stringify(run()));
});
