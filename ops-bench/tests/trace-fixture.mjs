// Four synthetic deliveries, including a public passage checked against Git.
import { execFileSync } from 'node:child_process'

const revision = '5c870c675ed8697b26386eee324e684e7cea610f'
const path = 'docs/decisions.md'
export const text = execFileSync('git', [
  '--no-lazy-fetch',
  '--no-replace-objects',
  'cat-file',
  'blob',
  revision + ':' + path,
])
  .subarray(35832, 36597).toString()
const base = { action: 'read', case: 'membership', role: 'decision', revision }
const match = { role: 'decision', path, first: 631, last: 642, byte: 35832, text }
const ok = { result: 'ok', case: 'membership', revision, matches: [match], more: false }
export function specimen() {
  return JSON.stringify({
    version: 1,
    subject: 'ops.bench.evidence',
    steps: [
      { id: 'step-1', request: { ...base, role: 'plan' }, reply: { ...ok, matches: [] } },
      { id: 'step-2', request: base, reply: ok },
      {
        id: 'step-3',
        request: { ...base, revision: '0'.repeat(40) },
        reply: { result: 'refused', reason: 'revision unavailable' },
      },
      { id: 'step-4', request: base, reply: ok },
    ],
  })
}
