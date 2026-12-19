// Run with node research/coast.mjs. Synthetic input, in normalised CSS pixels.
// Check the stop independently of animation frame rate and physical hardware.
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
import { landings } from '../web/travel.mjs'
const { instance: { exports: viewport } } = await WebAssembly.instantiate(
  readFileSync(
    new URL('../target/wasm32-unknown-unknown/release/lorien_web.wasm', import.meta.url),
  ),
)
const wheelLanding = landings(viewport)

let total = 0, leak = 0, blocked = 0
for (const hz of [30, 60, 90, 120, 240]) {
  for (const peak of [10, 20, 40, 80, 160]) {
    for (const tau of [80, 160, 320, 640, 900]) {
      for (const rise of [0, 50, 90, 120]) {
        for (const flight of [0, 150, 440]) {
          const gate = wheelLanding(1, 0, peak)
          total++
          for (let i = 1; i < 2 * hz; i++) {
            const t = 1000 * i / hz
            const magnitude = peak * (1 + Math.min(t, rise) / 80) *
              Math.exp(-Math.max(t - rise, 0) / tau)
            const v = Math.round(magnitude * (1 + .12 * Math.sin(i * 1.4)))
            if (v > 0 && gate(v, t, t < flight) > 0) {
              leak++
              break
            }
          }
        }
      }
    }
  }
}
console.log('Flicks: admitted any movement', leak, 'of', total)
let held = 0
for (const hz of [30, 60, 90, 120, 240]) {
  for (const peak of [3, 8, 14, 30, 60, 120]) {
    for (const jitter of [0, .08, .16]) {
      for (const flight of [0, 320]) {
        const next = wheelLanding(-1, 0, peak)
        held++
        let go = false
        for (let i = 1; i <= hz * 1.5; i++) {
          const t = i * 1000 / hz, m = peak * (1 + Math.sin(i * 1.8) * jitter)
          if (next(-Math.round(m), t, t < flight) < 0) {
            go = true
            break
          }
        }
        if (!go) blocked++
      }
    }
  }
}
console.log('Sustained: blocked for 1.5 seconds', blocked, 'of', held)
assert.equal(leak, 0)
assert.equal(blocked, 0)

// Independent cadence check. Drop every tenth delivery and include its
// distance in the next one. Run the same schedules with steady input.
let cases = 0
for (const coast of [true, false]) {
  for (const combine of [true, false]) {
    for (const hz of [45, 60, 90, 120, 144]) {
      for (const speed of [10, 18, 34, 70]) {
        for (const rise of (coast ? [0, 55, 110] : [0])) {
          for (const flight of [0, 400]) {
            for (const tau of (coast ? [100, 300, 600] : [0])) {
              const take = wheelLanding(-1, 0, speed)
              let held = 0, travel = 0
              for (let i = 1; i <= hz * 1.5; i++) {
                const now = 1000 * (i + .15 * Math.sin(i * 2)) / hz
                const level = coast
                  ? speed * (1 + Math.min(now, rise) / 70) *
                    Math.exp(-Math.max(0, now - rise) / tau)
                  : speed
                held += Math.round(level * (1 + Math.sin(i * 1.2) * .11))
                if ((combine && i % 10 === 9) || !held) continue
                travel = take(-held, now, now < flight)
                if (travel) break
                held = 0
              }
              assert.equal(
                travel < 0,
                !coast,
                JSON.stringify({ coast, combine, hz, speed, rise, flight, tau }),
              )
              cases++
            }
          }
        }
      }
    }
  }
}
console.log('Irregular event timing and paired deliveries', cases)

// A deliberate slower roll can follow a stronger initial impulse.
for (const [peak, speed] of [[40, 40], [40, 36], [60, 40]]) {
  const roll = wheelLanding(1, 0, peak)
  let first = 0
  for (let t = 16; t <= 4800; t += 16) {
    if (roll(speed, t, t < 320)) {
      first = t
      break
    }
  }
  console.log('Continued', peak, speed, first)
  assert(first > 320 && first <= 800)
}
