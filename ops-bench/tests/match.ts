// Node 26: node ops-bench/tests/match.ts
import { rankChoices } from '../ui/match.ts'

function expect(labels: readonly string[], query: string, expected: number[], limit = 32) {
  const actual = rankChoices(labels, query, limit)
  if (actual.length !== expected.length || actual.some((index, i) => index !== expected[i])) {
    throw Error(`Query "${query}", limit ${limit}: expected [${expected}], received [${actual}]`)
  }
}

// Enter accepts the first choice. A later exact result must displace earlier
// loose matches, and each equally named control must keep its own index.
const choices = Object.freeze([
  'Framework layout',
  'Edit flat comparison',
  'Flat objects',
  'FLÁT',
  'flat',
  'Nested-flat',
  'Flat objects',
  'Flat',
])
expect(choices, ' flat ', [3, 4, 7, 2, 6, 1, 5, 0])
expect(choices, 'FLAT', [3, 4], 2)
expect(choices, '  ', [0, 1, 2], 3)
expect(choices, 'unrelated', [])
expect([], '', [])

expect(['Résumé', 'RESUME', 're\u0301sume\u0301', 'A resume'], 'résumé', [0, 1, 2, 3])
expect(['Save revised layout', 'Set focus on label', 'Inspect flat-level'], 'fl la', [])
expect(['Fill slates', 'Other flat left', 'Edit flat layout', 'Flat label'], 'fl la', [2, 3, 0])
expect(['View flat-layer', 'fl layout', 'Labels first'], 'fl la', [1, 0])
expect(['toolbox', 'toast', 'truth'], 'tt', [1, 2])
expect(['abc', 'a.b', 'A.B test'], 'a.b', [1, 2])
expect(['index', '.*[', 'Nested .*[ value'], '.*[', [1, 2])
expect(['📘', '📙'], '📙', [1])

for (const limit of [0, -1, 1.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1]) {
  expect(choices, 'flat', [], limit)
}
expect(choices, 'flat', [3, 4, 7, 2, 6, 1, 5, 0], 5000)
const query = 'x'.repeat(120)
const label = query.padEnd(256, 'z')
expect([label + 'z', label], query, [1])
expect([label], query + 'z', [])
expect([label + 'z', label], '', [1])
const many = Array<string>(4097).fill('other')
many[4095] = 'Flat objects'
many[4096] = 'Flat'
expect(many, 'flat', [4095], 1)
