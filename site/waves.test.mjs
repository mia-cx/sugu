// The function visitors start with, run by the interpreter they download.
// Build it first: ./site/build.sh && node --test site/waves.test.mjs
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import { loadSugu } from './public/engine.js'

const read = name => readFile(new URL(`public/${name}`, import.meta.url))
const page = (await read('index.html')).toString()
const waves = page.match(/<textarea[^>]*>([^]*?)<\/textarea>/)[1]
const sugu = await loadSugu(new WebAssembly.Module(await read('sugu.wasm')))

test('the starting waves move from one frame to the next', () => {
  sugu.compile(waves)
  assert.notDeepEqual(sugu.moveRows(250, 0), sugu.moveRows(250, 1))
})

test('a mistake is reported with its line and column', () => {
  assert.throws(() => sugu.compile(waves.replace('return arc', 'return ark')), /^Error: 8:10: .*`ark`/)
})

test('a function that never ends is stopped', () => {
  sugu.compile('fn pixel(x: Int, y: Int, t: Int) -> Int {\n  while true {}\n  return 0\n}')
  assert.throws(() => sugu.moveRows(1, 0), /fuel/)
})
