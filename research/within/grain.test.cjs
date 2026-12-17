const test = require('node:test')
const assert = require('node:assert/strict')
const { divide, route, frame } = require('./grain.js')
const { linesOf, tide, across } = require('./tide.js')

test('every cut conserves the places and the one held, even at an uneven edge', () => {
  for (const budget of [2,3,9]) {
    for (let count=1; count<=100; count++) {
      for (let held=0; held<count; held++) {
        let from = 0, to = count
        for (const spans of route(count,held,budget)) {
          assert(spans.length <= budget)
          const flat = spans.flatMap(s => Array.from({length:s.end-s.first}, (_,i) => s.first+i))
          assert.deepEqual(flat,Array.from({length:to-from},(_,i) => from+i))
          assert(spans.every(s => s.first < s.end))
          const next = spans.find(s => s.first<=held && held<s.end)
          from = next.first
          to = next.end
        }
        assert.equal(from,held)
        assert.equal(to,held+1)
      }
    }
  }
  for (const args of [[0,0,2], [0,10,1], [-1,1,2], [0,3.5,2], [1,Infinity,3]])
    assert.throws(() => divide(...args),RangeError)
  assert.throws(() => route(9,9,9), RangeError)
})

test('the last view of a billion positions visits only what it resolves', () => {
  const held = 999_999_999, seen = []
  const path = route(held+1, held, 9)
  const visible = path.at(-1).map(s => s.first)
  const view = frame(i => { seen.push(i); return i }, visible, held)
  assert.equal(path.length,10)
  assert(visible.length <= 9)
  assert.deepEqual(seen.sort(),visible)
  assert.equal(view.at(-1).held,true)
})

test('same words, two sources, three places, two directions of change', () => {
  const p = tide()
  const order = Array.from({length:9},(_,i)=>across(i))
  assert.deepEqual(order,[0,3,6,1,4,7,2,5,8])
  assert.deepEqual(order.filter(i => p.read(i) === p.read(2)),[2,5,8])
  const rows = frame(p.at,order,2)
  assert.equal(rows.findIndex(r => r.held),6)
  assert.deepEqual(rows.filter(r => r.linked).map(r => r.place),[2,8])
  for (const i of [2,8]) {
    p.write(i,String(i))
    assert.equal(p.read(10-i),String(i))
    assert.equal(p.read(5),'The light stays on.')
  }
})

test('choose and release a connection without overwriting a different line', () => {
  const p = linesOf(['same','same','other','same'])
  assert.notEqual(p.at(0),p.at(1))
  assert.equal(p.link(0,2),false)
  assert.equal(p.link(0,0),false)
  assert(p.link(0,1))
  assert(p.link(1,3))
  assert.equal(p.uses(0),3)
  p.write(3,'shared')
  p.separate(0)
  p.write(1,'two')
  assert.deepEqual([0,1,2,3].map(p.read),['shared','two','other','two'])
  assert.equal(p.uses(3),2)
  assert.equal(p.uses(0),1)
})

test('joining from either end preserves every existing connection', () => {
  const p = linesOf(Array(5).fill('same'))
  p.link(0,1)
  p.link(2,1)
  assert.equal(p.uses(0),3)
  p.link(3,4)
  assert.equal(p.link(0,4),false)
  p.write(0,'three')
  assert.deepEqual([0,1,2,3,4].map(p.read),['three','three','three','same','same'])
})

test('a dot and stem share a seam, then open without detaching from their column', () => {
  const {pack, unfold} = require('./ink.js')
  const pixels = new Uint8ClampedArray(4*6*4)
  for (const y of [0,3,4,5]) pixels[(y*4+1)*4+3] = 255
  const columns = pack(pixels,4,6)
  assert.equal(columns.length,1)
  const print = {columns,scale:1,size:6,length:4,middle:3}
  function sample(progress) {
    const parts = []
    unfold({beginPath(){},fill(){},rect(x,y,w,h){parts.push([x,y,w,h])}}, print, 0,3,progress)
    return parts
  }
  let gap = 0
  for (let step = 0; step <= 100; step++) {
    const [dot, stem] = sample(step/100 || Number.EPSILON)
    assert(dot[3] > 0 && stem[3] > 0)
    assert.equal(dot[0],stem[0])
    const next = stem[1] - dot[1] - dot[3]
    if (step === 0) assert(Math.abs(next) < 1e-9)
    assert(next >= gap-1e-9)
    gap = next
  }
  assert.deepEqual(sample(1),[[1,0,1,1],[1,3,1,3]])
})

const {cuts,trace} = require('./thread.js')
test('a line is partitioned without a gap before the words separate', () => {
  const value = '  The  light stays on.  '
  const slices = cuts(value, s => s.length, value.length, 0)
  assert.equal(slices[0].from,0)
  assert.equal(slices.at(-1).to,value.length)
  assert.equal(slices.map(s => s.segment).join(''),'Thelightstayson.')
  assert.equal(slices.at(-1).word,3)
  for (let i=1;i<slices.length;i++) {
    const a = slices[i-1], b = slices[i]
    assert(Math.abs(a.to-b.from) < 1e-9)
    if (a.word === b.word) assert.equal(a.end,b.start)
    else assert(a.end < b.start)
  }
  const joined = cuts('e\u0301  👩‍🚀',s => s.length,20,0)
  assert.deepEqual(joined.map(s => s.segment),['e\u0301','👩‍🚀'])
  assert.deepEqual(cuts('    ',s => s.length,4,0),[])
})

test('the two arms of a loop divide and meet without losing or duplicating a run', () => {
  const glyph = ['.###.', '##.##', '#...#', '##.##', '.###.']
  const data = new Uint8ClampedArray(5*5*4)
  Array.from(glyph.join('')).forEach((c,i) => { if (c === '#') data[i*4+3] = 255 })
  const [o] = trace({value:'o',length:5,offset:0,scale:1,middle:2},
    {data,width:5,height:5}, () => 5)
  assert.deepEqual(o.strokes.map(s => s.length),[1,3,3,1])
  const restored = glyph.map(() => Array(5).fill('.'))
  for (const [a,b,y] of o.strokes.flat()) {
    for (let x=a;x<b;x++) {
      assert.equal(restored[y+2][x],'.')
      restored[y+2][x] = '#'
    }
  }
  assert.deepEqual(restored.map(row => row.join('')), glyph)
})
