// The functions visitors start with, run by the interpreter they download.
// Build it first with `pnpm build`.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import { loadSugu } from './public/engine.js'

const read = name => readFile(new URL(`public/${name}`, import.meta.url))
const page = (await read('index.html')).toString()
const lake = page.match(/<textarea[^>]*>([^]*?)<\/textarea>/)[1]
const sugu = await loadSugu(new WebAssembly.Module(await read('sugu.wasm')))

test('agents get the same guide as in the repository', async () => {
  const guide = await readFile(new URL('../../docs/for-agents.md', import.meta.url), 'utf8')
  assert.equal((await read('llms.txt')).toString(), guide)
})

const each = (count, ...args) => Array.from({ length: count }, (_, n) => [n, ...args])
const nobody = [99999, 99999]

test('everything in the picture moves', () => {
  sugu.compile(lake)
  const moves = t => ({
    water: each(250, t), sun: each(203, t), cloud: each(9, t), lean: each(10, t), boatTilt: [[t]], boatRise: [[t]],
    birdX: each(7, t, 0, ...nobody), birdY: each(7, t, 0, ...nobody), wings: each(7, t, ...nobody),
  })
  const [before, after] = [moves(0), moves(47)]
  for (const name in before) assert.notDeepEqual(sugu.call(name, before[name]), sugu.call(name, after[name]), name)
})

test('a bird flees from the cursor and then returns to its path', () => {
  sugu.compile(lake)
  const cursor = 100
  let x = 0
  for (let t = 0; t < 60; t++) [x] = sugu.call('birdX', [[0, 0, x, x - cursor, 0]])
  assert.ok(x < -300, `still at ${x}`)
  for (let t = 0; t < 200; t++) [x] = sugu.call('birdX', [[0, 0, x, ...nobody]])
  assert.ok(Math.abs(x) < 30, `stays at ${x}`)
  assert.equal(sugu.call('birdX', [[0, 0, 5, 0, 0]]).length, 1) // the cursor right on a bird
})

test('a wave with an odd length repeats without a jump', () => {
  sugu.compile(lake.replace('every: 80', 'every: 81'))
  const rows = t => [...sugu.call('water', [[0, t]])][0]
  for (let t = 0; t < 200; t++) {
    assert.equal(rows(t), rows(t + 81))
    assert.ok(Math.abs(rows(t + 1) - rows(t)) <= 5, `jumps at ${t}`)
  }
})

test('a mistake is reported with its line and column', () => {
  const source = 'fn boat(t: Int) -> Int {\n  return tt\n}'
  assert.throws(() => sugu.compile(source), /^Error: 2:10: .*`tt`/)
})

test('a function that is gone is named', () => {
  sugu.compile('fn boat(t: Int) -> Int {\n  return t\n}')
  assert.throws(() => sugu.call('sun', [[0, 0]]), /sun/)
})

test('a function that never ends is stopped', () => {
  sugu.compile('fn boat(t: Int) -> Int {\n  while true {}\n  return 0\n}')
  assert.throws(() => sugu.call('boat', [[0]]), /fuel/)
})

test('printing in every call does not fill the memory', () => {
  sugu.compile('fn water(row: Int, t: Int) -> Int {\n  print(row, t)\n  return 0\n}')
  sugu.call('water', each(250, 0))
  const before = sugu.memory.buffer.byteLength
  for (let t = 0; t < 1000; t++) sugu.call('water', each(250, t))
  assert.equal(sugu.memory.buffer.byteLength, before)
})
