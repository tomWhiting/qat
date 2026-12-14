import { freeTop } from '../ui/margin.ts'

// A repeated mark near the bottom used to bounce between the same two
// occupied positions. Fill the column, then leave surplus steps in Transcript.
const stack = [{ left: 90, right: 370, top: 272, bottom: 387 }]
for (let i = 0; i < 13; ++i) {
  const y = freeTop(272, 334, 36, 30, 538, stack)
  if (y === undefined) {
    if (stack.length !== 12) throw Error('unused margin')
    break
  }
  if (stack.some((b) => y < b.bottom + 4 && y + 34 > b.top)) throw Error('covered caption')
  stack.push({ left: 334, right: 370, top: y, bottom: y + 30 })
}
if (freeTop(272, 12, 60, 30, 538, stack) !== 272) throw Error('independent column moved')
