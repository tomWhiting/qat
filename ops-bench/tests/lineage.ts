// Node 26: node ops-bench/tests/lineage.ts
// B Counterpoint, C Hinge and D Fulcrum are real proposal names. All
// versions, component contracts, content keys and remarks here are synthetic.
import { Lineage, type Version } from '../ui/lineage.ts'

function equal(actual: unknown, expected: unknown) {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) {
    throw Error(JSON.stringify({ actual, expected }))
  }
}
function refuses(act: () => unknown, message: string) {
  try {
    act()
  } catch (error) {
    if (error instanceof RangeError && error.message === message) return
    throw error
  }
  throw Error('Expected ' + message)
}

const graph = new Lineage()
const contract = { inputs: 'R52', state: 'workload', host: 'svg' }
function page(pin: string, parents: string[] = [], influence: string[] = []) {
  graph.add({ pin, bytes: pin, parents, influence })
}
function part(pin: string, frame: string, parents: string[] = [], overrides: Partial<Version> = {}) {
  graph.add({ pin, frame, contract, bytes: 'same plot', parents, influence: [], ...overrides })
}

page('B1')
part('B1/plot', 'B1')
page('C1')
part('C1/plot', 'C1')
page('D1')
part('D1/plot', 'D1')
// Observed saves and matching digests alone give no ancestry, even on D.
graph.add({ pin: 'D2', bytes: 'D1', parents: [], influence: [] })
part('D2/plot', 'D2')
equal(graph.history('D2'), ['D2'])
equal(graph.history('D2/plot'), ['D2/plot'])

const parents = ['D1']
page('D3', parents, ['B1'])
parents[0] = 'D2'
part('D3/chart', 'D3', ['D1/plot'], { influence: ['B1/plot'], bytes: 'redrawn' })
part('D3/title', 'D3', [], { contract: { ...contract, inputs: 'heading' } })
page('D4', ['D1'])
part('D4/flat', 'D4', ['D1/plot'])
part('D4/nested', 'D4', ['D1/plot'])
equal(graph.history('D3'), ['D3', 'D1'])
equal(graph.influence('D3'), ['B1'])
equal(graph.history('D3/chart'), ['D3/chart', 'D1/plot'])
equal(graph.influence('D3/chart'), ['B1/plot'])
equal(graph.successors('D1/plot', 'D3'), ['D3/chart'])
equal(graph.successors('D1/plot', 'D4'), ['D4/flat', 'D4/nested'])
equal(graph.successors('D2/plot', 'D4'), [])

const comments = [
  { on: 'B1/plot', text: 'inspiration' },
  { on: 'D1', text: 'page' },
  { on: 'D2/plot', text: 'identical bytes' },
  { on: 'D4/flat', text: 'other branch' },
  { on: 'D1/plot', text: 'late remark on the old plot' },
]
equal(graph.feedback('D3/chart', comments), [comments[4]])
equal(graph.feedback('D1/plot', comments), [comments[4]])
equal(graph.feedback('D2/plot', comments), [comments[2]])

equal(graph.tryPart('D3/chart', 'C1/plot'), {
  kind: 'experiment',
  frame: 'D3',
  slot: 'D3/chart',
  substitute: 'C1/plot',
})
equal(graph.history('D3/chart'), ['D3/chart', 'D1/plot'])
equal(graph.feedback('D3/chart', comments), [comments[4]])
for (const key of ['inputs', 'state', 'host'] as const) {
  const pin = 'C1/' + key
  part(pin, 'C1', [], { contract: { ...contract, [key]: 'changed' } })
  refuses(() => graph.tryPart('D3/chart', pin), 'Incompatible ' + key)
}
refuses(() => graph.tryPart('D3', 'C1/plot'), 'Expected component')
refuses(() => page('D3'), 'Duplicate version')
refuses(() => page('D5', ['D5']), 'Unknown version')
refuses(() => page('D5', ['D3/chart']), 'Invalid parent')
refuses(() => part('D5/chart', 'D3/title'), 'Expected proposal')
refuses(() => graph.successors('D3', 'D4'), 'Expected component')
refuses(() => graph.successors('D3/chart', 'D3/title'), 'Expected proposal')
refuses(() => graph.history('D3/chart', 1), 'History incomplete')
refuses(() => graph.history('D3/chart', Number.NaN), 'History incomplete')
equal(graph.history('D3/chart', 2), ['D3/chart', 'D1/plot'])

// A rejoined chart has two parents but one original observation.
page('D5', ['D3', 'D4'])
part('D5/plot', 'D5', ['D3/chart', 'D4/nested'])
equal(graph.history('D5/plot'), ['D5/plot', 'D3/chart', 'D4/nested', 'D1/plot'])
equal(graph.feedback('D5/plot', comments), [comments[4]])
refuses(() => page(''), 'Invalid field')
const full = new Lineage()
for (let i = 1; i <= 128; i++) {
  full.add({ pin: String(i), bytes: 'same', parents: i === 1 ? [] : [String(i - 1)], influence: [] })
}
refuses(() => full.add({ pin: '129', bytes: 'same', parents: [], influence: [] }), 'Declaration limit')
equal(full.history('128').length, 128)
