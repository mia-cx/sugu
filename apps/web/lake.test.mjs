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

test('everything in the picture moves', () => {
  sugu.compile(lake)
  for (const [name, count] of [['water', 250], ['sun', 203], ['cloud', 9], ['birdX', 7], ['birdY', 7], ['wings', 7], ['boatTilt', 0], ['boatRise', 0]])
    assert.notDeepEqual(sugu.call(name, count, 0), sugu.call(name, count, 47), name)
})

test('a wave with an odd length repeats without a jump', () => {
  sugu.compile(lake.replace('every: 80', 'every: 81'))
  const rows = t => [...sugu.call('water', 1, t)][0]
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
  assert.throws(() => sugu.call('sun', 1, 0), /sun/)
})

test('a function that never ends is stopped', () => {
  sugu.compile('fn boat(t: Int) -> Int {\n  while true {}\n  return 0\n}')
  assert.throws(() => sugu.call('boat', 0, 0), /fuel/)
})

test('printing in every call does not fill the memory', () => {
  sugu.compile('fn water(row: Int, t: Int) -> Int {\n  print(row, t)\n  return 0\n}')
  sugu.call('water', 250, 0)
  const before = sugu.memory.buffer.byteLength
  for (let t = 0; t < 1000; t++) sugu.call('water', 250, t)
  assert.equal(sugu.memory.buffer.byteLength, before)
})
